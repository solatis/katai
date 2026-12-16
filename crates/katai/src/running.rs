//! The logs of a running server. Each log has two tasks: a writer task,
//! which owns the open file, takes append messages from its mailbox one at
//! a time and publishes how far the log is synced, and a projection task,
//! which owns the log's state, folds the lines up to that offset into it,
//! publishes the offset it folded to, and answers typed queries from its
//! mailbox with a copy of only what each asks. Nothing else reaches a
//! log's state: no lock and no snapshot (ADR-17). The writer checks an
//! append through a query once the projection has folded what is synced. A
//! request appends through the writer and answers once the projection
//! folded past its event, so the event reaches the state from the disk
//! first (ADR-5). A thread's first event starts its two tasks, and its
//! writer loads the log as the server's start does. The stop closes every mailbox:
//! each writer ends after the messages before it, and each projection after
//! it read past the writer's last publish.

mod projection;
pub mod shared;
mod writer;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;

use crate::event::{Recorded, RootKind, RootLog, ThreadKind, ThreadLog};
use crate::folders::{ThreadKey, thread_folder, thread_log_place};
use crate::log::{EventFile, OpenLog, Origin};
use crate::state::{
    Folds, FoundThread, LoadedLog, LoadedLogs, Projection, StandingOrDamaged, load_thread,
    open_caught_up,
};
use projection::{ProjectionStart, run_projection};
use shared::{
    Append, AppendError, Ask, Folded, PanicNotice, ProjectionEnds, TaskEnd, Write, WriterEnds,
    run_blocking,
};
use writer::{Damage, Load, Loaded, WriterFile, run_writer};

#[cfg(test)]
mod tests;

/// The handles of one log while the server runs: the writer's mailbox, the
/// projection's mailbox and the offset the projection folded to. Every
/// clone reaches the same two tasks.
#[derive(Clone)]
struct RunningLog<L: Folds> {
    appends: mpsc::UnboundedSender<Append<L>>,
    asks: mpsc::UnboundedSender<Ask<L>>,
    folded: watch::Receiver<Folded>,
}

/// The handles of the root log and of every thread, and every task, which
/// `close` takes out together.
struct LogsAndTasks {
    root: RunningLog<RootLog>,
    threads: BTreeMap<ThreadKey, StandingOrDamaged<RunningLog<ThreadLog>>>,
    tasks: JoinSet<TaskEnd>,
}

/// Every log of the running server.
pub struct RunningLogs {
    data_folder: PathBuf,
    // `None` after `close`, so a clone of the router that outlives the
    // serve reaches no mailbox. The lock guards the handles and the tasks,
    // never a log's state. No lock is held across an await and no disk is
    // touched under it, and a task that starts is closed with the others.
    logs: Mutex<Option<LogsAndTasks>>,
    panicked: mpsc::UnboundedSender<()>,
}

/// How a log's tasks begin: with the log as the start loaded it, or with
/// the load of a new thread's log, which its writer runs at its first
/// message.
enum LogStart<L: Folds> {
    Loaded(LoadedLog<L>),
    NotLoaded(Load<L>),
}

/// Starts the two tasks of the log `log` at `place` and returns the log's
/// handles. It makes the log's channels, and for a `NotLoaded` start the
/// handover, the oneshot through which the writer hands the projection and
/// its state over after its load. It spawns the writer and the projection
/// into `tasks`, each with a guard that sends on `panicked`, and returns the
/// log's
/// handles. The synced offset starts at the loaded projection's offset, or
/// at 0. The tasks run on the runtime whose context the caller runs in.
fn start_log_tasks<L: Folds>(
    place: PathBuf,
    log: L,
    start: LogStart<L>,
    tasks: &mut JoinSet<TaskEnd>,
    panicked: &mpsc::UnboundedSender<()>,
) -> RunningLog<L> {
    let (file, projection_start, offset) = match start {
        LogStart::Loaded(l) => {
            let offset = l.projection.offset();
            (
                WriterFile::Open(l.open),
                ProjectionStart::Loaded {
                    projection: l.projection,
                    state: l.state,
                },
                offset,
            )
        }
        // Both offsets begin at 0, which no waiter relies on: the writer
        // publishes the offset of its load, and writes only once the
        // projection published that it holds the load.
        LogStart::NotLoaded(load) => {
            let (handover, received) = oneshot::channel();
            (
                WriterFile::NotLoaded { load, handover },
                ProjectionStart::AwaitLoad(received),
                0,
            )
        }
    };
    let (appends, appends_received) = mpsc::unbounded_channel();
    let (asks, asks_received) = mpsc::unbounded_channel();
    let (synced, synced_followed) = watch::channel(offset);
    let (folded, folded_followed) = watch::channel(Folded {
        offset,
        failed: None,
    });
    tasks.spawn(run_writer(
        place,
        log,
        file,
        WriterEnds {
            appends: appends_received,
            synced,
            folded: folded_followed.clone(),
            asks: asks.clone(),
            notice: PanicNotice(panicked.clone()),
        },
    ));
    tasks.spawn(run_projection(
        projection_start,
        ProjectionEnds {
            synced: synced_followed,
            asks: asks_received,
            folded,
            notice: PanicNotice(panicked.clone()),
        },
    ));
    RunningLog {
        appends,
        asks,
        folded: folded_followed,
    }
}

/// Starts the writer task and the projection task of each log of `l`
/// through `start_log_tasks`, and returns the running logs of
/// `data_folder` and the receiver of the notice that a task panicked.
pub fn start_running(
    l: LoadedLogs,
    data_folder: PathBuf,
) -> (Arc<RunningLogs>, mpsc::UnboundedReceiver<()>) {
    let (panicked, notices) = mpsc::unbounded_channel();
    let mut tasks = JoinSet::new();
    let root_place = l.root.open.place().to_path_buf();
    let root = start_log_tasks(
        root_place,
        RootLog,
        LogStart::Loaded(l.root),
        &mut tasks,
        &panicked,
    );
    let mut threads = BTreeMap::new();
    for (t, s) in l.threads {
        let running = match s {
            StandingOrDamaged::Standing(log) => StandingOrDamaged::Standing(start_log_tasks(
                log.open.place().to_path_buf(),
                ThreadLog(t.clone()),
                LogStart::Loaded(log),
                &mut tasks,
                &panicked,
            )),
            StandingOrDamaged::Damaged(e) => StandingOrDamaged::Damaged(e),
        };
        threads.insert(t, running);
    }
    let logs = RunningLogs {
        data_folder,
        logs: Mutex::new(Some(LogsAndTasks {
            root,
            threads,
            tasks,
        })),
        panicked,
    };
    (Arc::new(logs), notices)
}

/// Loads the log of the new thread `t` in `data_folder` through
/// `load_thread`, and opens a fresh projection's log where the folder holds
/// none, as after a claim.
fn load_new_thread(data_folder: &Path, t: &ThreadKey) -> Result<Loaded<ThreadLog>, Damage> {
    match load_thread(data_folder, t) {
        // A log that is not there has nothing to cut, and the open makes it.
        // Its state is `None`, because no event of it started the thread
        // yet.
        FoundThread::NoLog => open_caught_up(
            Projection::new(thread_log_place(data_folder, t), ThreadLog(t.clone())),
            None,
        )
        .map(|(log, _)| Loaded {
            log,
            cut: None,
            missing: Vec::new(),
        })
        .map_err(|error| Damage {
            error,
            missing: Vec::new(),
        }),
        FoundThread::Loaded { log, cut, missing } => Ok(Loaded { log, cut, missing }),
        FoundThread::Failed { error, missing } => Err(Damage { error, missing }),
    }
}

/// Returns the handles of the thread `t` in `l` where its tasks run, and
/// `None` where it has none. Fails with `ThreadDamaged` where the start
/// found it damaged.
fn handles_of(
    l: &LogsAndTasks,
    t: &ThreadKey,
) -> Result<Option<RunningLog<ThreadLog>>, AppendError> {
    match l.threads.get(t) {
        None => Ok(None),
        Some(StandingOrDamaged::Standing(r)) => Ok(Some(r.clone())),
        Some(StandingOrDamaged::Damaged(_)) => {
            Err(AppendError::ThreadDamaged { thread: t.clone() })
        }
    }
}

/// Sends the write `w` to the writer of `l`, and returns its event once the
/// projection's folded offset reached the end of the event.
async fn append<L: Folds>(l: RunningLog<L>, w: Write<L>) -> Result<Recorded, AppendError> {
    // We hand the write to the writer and answer only once the projection
    // folded the event, so the event reaches the state from the disk first
    // (ADR-5).
    //
    // 1. We send the write with a oneshot for its reply. A closed mailbox
    //    means that the server stopped. The writer runs the message to its
    //    end also where this caller leaves.
    // 2. We wait for the writer's reply, the event and the offset after it.
    // 3. We wait until the projection's folded offset covers that offset,
    //    and take a failure of its read that stands.

    // 1. send the write
    let RunningLog {
        appends,
        asks,
        mut folded,
    } = l;
    // This caller's handle of the projection's mailbox goes at once. At a
    // close, the writer's own handle of that mailbox goes when the writer
    // ends, and then nothing of this caller keeps the mailbox open while it
    // waits.
    drop(asks);
    let (reply, replied) = oneshot::channel();
    appends
        .send(Append { write: w, reply })
        .map_err(|_| AppendError::Stopped)?;
    // The handle of the mailbox goes at once, so a close that comes
    // meanwhile ends the writer after this message.
    drop(appends);

    // 2. wait for the reply
    let (recorded, end) = replied.await.map_err(|_| AppendError::Stopped)??;

    // 3. wait for the projection
    let reached = folded
        .wait_for(|f| f.covers(end))
        .await
        .map_err(|_| AppendError::Stopped)?;
    // A failure that stands beside an offset past the event came from a
    // later read, and the event was folded before it.
    match &reached.failed {
        Some(e) if reached.offset < end => Err(AppendError::Read(e.clone())),
        _ => Ok(recorded),
    }
}

impl RunningLogs {
    /// Returns the data folder that the server serves. The running logs
    /// keep it to place a new thread's log, and the greeting reads it from
    /// here, so the router keeps it in one place.
    pub fn data_folder(&self) -> &Path {
        &self.data_folder
    }

    /// Takes the lock of the handles and the tasks.
    fn locked(&self) -> MutexGuard<'_, Option<LogsAndTasks>> {
        // The code under the lock only reads and changes the maps and
        // spawns tasks on the runtime that it runs on, and none of that
        // panics, so a poisoned lock holds handles that are whole.
        self.logs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the handles of the root log. Fails with `Stopped` after the
    /// close.
    fn root(&self) -> Result<RunningLog<RootLog>, AppendError> {
        self.locked()
            .as_ref()
            .map(|l| l.root.clone())
            .ok_or(AppendError::Stopped)
    }

    /// Returns the handles of the thread `t` where its tasks run, and `None`
    /// where no tasks run for it, whether or not a claim made its folder.
    /// Fails with `ThreadDamaged` where the start found it damaged, and with
    /// `Stopped` after the close.
    fn lookup(&self, t: &ThreadKey) -> Result<Option<RunningLog<ThreadLog>>, AppendError> {
        let locked = self.locked();
        handles_of(locked.as_ref().ok_or(AppendError::Stopped)?, t)
    }

    /// Starts the two tasks of the thread `t` and returns their handles,
    /// unless another request started them meanwhile. The writer of the
    /// tasks loads the thread's log at its first message, through
    /// `load_new_thread`. Fails with `ThreadDamaged` or `Stopped` as `lookup`
    /// does.
    fn start_thread_once(&self, t: &ThreadKey) -> Result<RunningLog<ThreadLog>, AppendError> {
        let mut locked = self.locked();
        let l = locked.as_mut().ok_or(AppendError::Stopped)?;
        if let Some(r) = handles_of(l, t)? {
            return Ok(r);
        }
        let (data_folder, key) = (self.data_folder.clone(), t.clone());
        let load: Load<ThreadLog> = Box::new(move || load_new_thread(&data_folder, &key));
        let r = start_log_tasks(
            thread_log_place(&self.data_folder, t),
            ThreadLog(t.clone()),
            LogStart::NotLoaded(load),
            &mut l.tasks,
            &self.panicked,
        );
        // The entry stays where the load fails later. The writer then
        // refuses every event of the thread with `ThreadDamaged`.
        l.threads
            .insert(t.clone(), StandingOrDamaged::Standing(r.clone()));
        Ok(r)
    }

    /// Returns the handles of the thread `t`, and starts its two tasks
    /// where it has none and the claim of its number made its folder. Fails with
    /// `ThreadDamaged`, `Unclaimed`, `ThreadFolder` or `Stopped`.
    async fn find_or_start_thread(
        &self,
        t: &ThreadKey,
    ) -> Result<RunningLog<ThreadLog>, AppendError> {
        // We start a thread's tasks only where a claim made its folder, and
        // only once. Its writer loads the log, so two requests cannot both
        // load it and cut each other's line.
        //
        // 1. We look the thread up under the lock. A damaged thread fails,
        //    and a running one is returned.
        // 2. Without the lock, on a blocking thread, we look for the
        //    thread's folder. A failed look fails with `ThreadFolder`, a
        //    missing folder with `Unclaimed`, and neither starts anything.
        // 3. We start the thread's tasks under the lock, unless another
        //    request started them since step 1.

        // 1. look the thread up
        if let Some(found) = self.lookup(t)? {
            return Ok(found);
        }

        // 2. look for its folder
        let folder = thread_folder(&self.data_folder, t);
        match run_blocking(move || folder.try_exists()).await {
            Ok(true) => {}
            Ok(false) => return Err(AppendError::Unclaimed { thread: t.clone() }),
            Err(source) => {
                return Err(AppendError::ThreadFolder {
                    thread: t.clone(),
                    source,
                });
            }
        }

        // 3. start its tasks once
        self.start_thread_once(t)
    }

    /// Records the event `k` of the root log, as `o` describes it, and
    /// returns it once the root log's projection folded it. Fails with
    /// `Append`, `Read` or `Stopped`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no route or command appends an event yet")
    )]
    pub async fn append_root(
        &self,
        k: impl RootKind + Send + 'static,
        o: Origin,
    ) -> Result<Recorded, AppendError> {
        let write = Write::Unchecked(Box::new(move |open: OpenLog<RootLog>| open.append(k, o)));
        append(self.root()?, write).await
    }

    /// Records the event `k` of the thread `t`, with the files that it
    /// brings, and returns it once the thread's projection folded it. Fails
    /// with `ThreadDamaged`, `Unclaimed`, `ThreadFolder`, `Append`, `Read` or
    /// `Stopped`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no route or command appends an event yet")
    )]
    pub async fn append_thread(
        &self,
        t: &ThreadKey,
        k: impl ThreadKind + Send + 'static,
        o: Origin,
        files: Vec<EventFile>,
    ) -> Result<Recorded, AppendError> {
        let l = self.find_or_start_thread(t).await?;
        let write = Write::Unchecked(Box::new(move |open: OpenLog<ThreadLog>| {
            open.append(k, o, files)
        }));
        append(l, write).await
    }

    /// Takes every handle out of the running logs and returns the set of
    /// every task. Each writer's mailbox closes once no append holds it, and
    /// a projection's mailbox once its writer ended too.
    pub fn close(&self) -> JoinSet<TaskEnd> {
        self.locked().take().map_or_else(JoinSet::new, |l| l.tasks)
    }
}
