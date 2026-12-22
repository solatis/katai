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
//! first (ADR-5). A unit's first event starts its two tasks, and its
//! writer loads the log as the server's start does. One more task, the unit
//! starter, makes each new unit's log, starts the unit's two tasks and
//! appends its first event, one unit at a time. The stop closes every
//! mailbox. Each writer then ends after the messages before the close, and
//! each projection once it has read past the writer's last publish.

pub mod messages;
mod projection;
mod writer;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;

use crate::event::{
    RecordedEvent, RootLog, RootLogKind, WorkUnitLog, WorkUnitLogKind, WorkUnitStarted,
};
use crate::folders::{WorkUnitKey, work_unit_folder, work_unit_log_path};
use crate::log::{EventFile, OpenLog, Origin};
use crate::state::{
    Folds, LoadedLog, LoadedLogs, LogCursor, LogLoad, LogLoadError, WorkUnitLoad, WorkUnitStatus,
    claim_work_unit, load_work_unit, open_caught_up,
};
use messages::{
    AppendError, AppendMessage, PanicGuard, ProjectionChannels, ProjectionStatus, QueryMessage,
    StartWorkUnitMessage, TaskWarnings, Write, WriterChannels, run_blocking,
};
use projection::{ProjectionStart, run_projection};
use writer::{Loader, WriterLog, run_writer};

#[cfg(test)]
mod tests;

/// The handles of one log while the server runs: the writer's mailbox, the
/// projection's mailbox and the status the projection publishes. Every
/// clone reaches the same two tasks.
#[derive(Clone)]
struct LogHandle<L: Folds> {
    appends: mpsc::UnboundedSender<AppendMessage<L>>,
    queries: mpsc::UnboundedSender<QueryMessage<L>>,
    folded: watch::Receiver<ProjectionStatus>,
}

/// The handles of the root log and of every unit, the mailbox of the unit
/// starter, and every task, which `close` takes out together.
struct LogsAndTasks {
    root: LogHandle<RootLog>,
    work_units: BTreeMap<WorkUnitKey, WorkUnitStatus<LogHandle<WorkUnitLog>>>,
    starts: mpsc::UnboundedSender<StartWorkUnitMessage>,
    tasks: JoinSet<TaskWarnings>,
}

/// Every log of the running server.
pub struct RunningLogs {
    data_folder: PathBuf,
    // The field is `None` after `close`, so a clone of the router that
    // outlives the serve reaches no mailbox.
    logs: Mutex<Option<LogsAndTasks>>,
    panicked: mpsc::UnboundedSender<()>,
}

/// How a log's tasks begin: with the log as the start loaded it, or with
/// the loader of a new unit's log, which its writer runs at its first
/// message.
enum LogStart<L: Folds> {
    Loaded(LoadedLog<L>),
    Unloaded(Loader<L>),
}

/// Starts the two tasks of the log `log` at `path` and returns the log's
/// handles. It makes the log's channels, and for an `Unloaded` start the
/// handover, the oneshot through which the writer hands the cursor and its
/// state over after its load. It spawns the writer and the projection into
/// `tasks`, each with a guard that sends on `panicked`. The synced offset
/// starts at the loaded cursor's offset, or at 0. The tasks run on the
/// runtime whose context the caller runs in.
fn start_log_tasks<L: Folds>(
    path: PathBuf,
    log: L,
    start: LogStart<L>,
    tasks: &mut JoinSet<TaskWarnings>,
    panicked: &mpsc::UnboundedSender<()>,
) -> LogHandle<L> {
    let (file, projection_start, offset) = match start {
        LogStart::Loaded(l) => {
            let offset = l.cursor.offset();
            (
                WriterLog::Open(l.open),
                ProjectionStart::Loaded {
                    cursor: l.cursor,
                    state: l.state,
                },
                offset,
            )
        }
        // Both offsets begin at 0, which no waiter relies on, because the
        // writer publishes the offset of its load, and writes only once the
        // projection published that it holds the load.
        LogStart::Unloaded(load) => {
            let (handover, received) = oneshot::channel();
            (
                WriterLog::Unloaded { load, handover },
                ProjectionStart::AwaitLoad(received),
                0,
            )
        }
    };
    let (appends, appends_received) = mpsc::unbounded_channel();
    let (queries, queries_received) = mpsc::unbounded_channel();
    let (synced, synced_followed) = watch::channel(offset);
    let (folded, folded_followed) = watch::channel(ProjectionStatus {
        offset,
        error: None,
    });
    tasks.spawn(run_writer(
        path,
        log,
        file,
        WriterChannels {
            appends: appends_received,
            synced,
            folded: folded_followed.clone(),
            queries: queries.clone(),
            guard: PanicGuard(panicked.clone()),
        },
    ));
    tasks.spawn(run_projection(
        projection_start,
        ProjectionChannels {
            synced: synced_followed,
            queries: queries_received,
            folded,
            guard: PanicGuard(panicked.clone()),
        },
    ));
    LogHandle {
        appends,
        queries,
        folded: folded_followed,
    }
}

/// Starts the writer task and the projection task of each log of `l`
/// through `start_log_tasks`, and the unit starter, and returns the running
/// logs of `data_folder` and the receiver of the notice that a task
/// panicked.
pub fn start_running(
    l: LoadedLogs,
    data_folder: PathBuf,
) -> (Arc<RunningLogs>, mpsc::UnboundedReceiver<()>) {
    let (panicked, notices) = mpsc::unbounded_channel();
    let (starts, starts_received) = mpsc::unbounded_channel();
    let mut tasks = JoinSet::new();
    let root_path = l.root.open.path().to_path_buf();
    let root = start_log_tasks(
        root_path,
        RootLog,
        LogStart::Loaded(l.root),
        &mut tasks,
        &panicked,
    );
    let mut work_units = BTreeMap::new();
    for (u, s) in l.work_units {
        let running = match s {
            WorkUnitStatus::Ok(log) => WorkUnitStatus::Ok(start_log_tasks(
                log.open.path().to_path_buf(),
                WorkUnitLog(u.clone()),
                LogStart::Loaded(log),
                &mut tasks,
                &panicked,
            )),
            WorkUnitStatus::Damaged(e) => WorkUnitStatus::Damaged(e),
        };
        work_units.insert(u, running);
    }
    let logs = Arc::new(RunningLogs {
        data_folder,
        logs: Mutex::new(Some(LogsAndTasks {
            root,
            work_units,
            starts,
            tasks,
        })),
        panicked,
    });
    // The unit starter holds the running logs, so it is spawned once they
    // are built. No caller holds the `Arc` yet, so the logs cannot be closed
    // here, and the case of closed logs has nothing to do.
    if let Some(l) = logs.locked().as_mut() {
        l.tasks.spawn(run_work_unit_starter(
            Arc::clone(&logs),
            starts_received,
            PanicGuard(logs.panicked.clone()),
        ));
    }
    (logs, notices)
}

/// Loads the log of the new unit `u` in `data_folder` through
/// `load_work_unit`. Where the folder holds no log, as after a claim, it
/// creates the log and opens it with a cursor at its start.
fn load_new_work_unit(
    data_folder: &Path,
    u: &WorkUnitKey,
) -> Result<LogLoad<WorkUnitLog>, LogLoadError> {
    match load_work_unit(data_folder, u) {
        // A folder without a log was claimed and not yet written, so the
        // unit's first event creates its log here.
        WorkUnitLoad::NoLog => open_caught_up(
            LogCursor::new(work_unit_log_path(data_folder, u), WorkUnitLog(u.clone())),
            // No event of the new log started the unit yet.
            None,
        )
        .map(|(log, _)| LogLoad {
            log,
            truncation: None,
            missing: Vec::new(),
        })
        .map_err(|error| LogLoadError {
            error,
            missing: Vec::new(),
        }),
        WorkUnitLoad::Loaded(l) => Ok(l),
        WorkUnitLoad::Failed(e) => Err(e),
    }
}

/// Claims the next number of a new unit of `repository` in `data_folder`
/// after the `known` units, makes the unit's log and opens it, and returns
/// the unit's key with its log, which holds no event. Fails with `Claim`
/// where the number cannot be taken, and with `Append` where the log cannot
/// be made or opened. The claimed folder then stays.
fn open_new_work_unit(
    data_folder: &Path,
    known: &[WorkUnitKey],
    repository: &str,
) -> Result<(WorkUnitKey, LoadedLog<WorkUnitLog>), AppendError> {
    let u = claim_work_unit(data_folder, known, repository).map_err(AppendError::Claim)?;
    let cursor = LogCursor::new(work_unit_log_path(data_folder, &u), WorkUnitLog(u.clone()));
    // The state is `None`, because no event of the new log started the unit
    // yet. The open made the log, so nothing followed offset 0, and it
    // reports no truncation.
    let (log, _) = open_caught_up(cursor, None).map_err(AppendError::Append)?;
    Ok((u, log))
}

/// Returns the handles of the unit `u` in `l` where its tasks run, and
/// `None` where it has none. Fails with `WorkUnitDamaged` where the start
/// found it damaged.
fn handles_of(
    l: &LogsAndTasks,
    u: &WorkUnitKey,
) -> Result<Option<LogHandle<WorkUnitLog>>, AppendError> {
    match l.work_units.get(u) {
        None => Ok(None),
        Some(WorkUnitStatus::Ok(r)) => Ok(Some(r.clone())),
        Some(WorkUnitStatus::Damaged(_)) => Err(AppendError::WorkUnitDamaged {
            work_unit: u.clone(),
        }),
    }
}

/// Sends the write `w` to the writer of `l`, and returns its event once the
/// projection's folded offset reached the end of the event.
async fn append<L: Folds>(l: LogHandle<L>, w: Write<L>) -> Result<RecordedEvent, AppendError> {
    // We hand the write to the writer and answer only once the projection
    // folded the event, so the event reaches the state from the disk first
    // (ADR-5).
    //
    // 1. We send the write with a oneshot for its reply. A closed mailbox
    //    means that the server stopped. The writer runs the message to its
    //    end also where this caller leaves.
    // 2. We wait for the writer's reply, the event and the offset after it.
    // 3. We wait until the projection's status reached that offset, and
    //    take a failure of its read that stands.

    // 1. send the write
    let LogHandle {
        appends,
        queries,
        mut folded,
    } = l;
    // This caller drops its handle of the projection's mailbox at once, so
    // that while it waits it does not keep the mailbox open. At a close the
    // writer drops its own handle when it ends, and the projection can
    // then end.
    drop(queries);
    let (reply, replied) = oneshot::channel();
    appends
        .send(AppendMessage { write: w, reply })
        .map_err(|_| AppendError::Stopped)?;
    // The handle of the mailbox goes at once, so a close that comes
    // meanwhile ends the writer after this message.
    drop(appends);

    // 2. wait for the reply
    let (recorded, end) = replied.await.map_err(|_| AppendError::Stopped)??;

    // 3. wait for the projection
    let reached = folded
        .wait_for(|f| f.reached(end))
        .await
        .map_err(|_| AppendError::Stopped)?;
    // A failure that stands beside an offset past the event came from a
    // later read, and the event was folded before it.
    match &reached.error {
        Some(e) if reached.offset < end => Err(AppendError::Read(e.clone())),
        _ => Ok(recorded),
    }
}

impl RunningLogs {
    /// Returns the data folder that the server serves. The running logs
    /// keep it to create a new unit's log, and the route of the greeting
    /// reads it from here, so the server keeps it in one place.
    pub fn data_folder(&self) -> &Path {
        &self.data_folder
    }

    /// Takes the lock of the handles and the tasks. The lock guards these
    /// alone and never a log's state. No caller holds it across an await or
    /// touches the disk under it, and a task that starts under it is closed
    /// with the others.
    fn locked(&self) -> MutexGuard<'_, Option<LogsAndTasks>> {
        // The code under the lock only reads and changes the maps and
        // spawns tasks on the runtime that it runs on, and none of that
        // panics, so a poisoned lock holds handles that are whole.
        self.logs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the handles of the root log. Fails with `Stopped` after the
    /// close.
    fn root(&self) -> Result<LogHandle<RootLog>, AppendError> {
        self.locked()
            .as_ref()
            .map(|l| l.root.clone())
            .ok_or(AppendError::Stopped)
    }

    /// Returns the handles of the unit `u` where its tasks run, and `None`
    /// where no tasks run for it, whether or not a claim made its folder.
    /// Fails with `WorkUnitDamaged` where the start found it damaged, and with
    /// `Stopped` after the close.
    fn lookup(&self, u: &WorkUnitKey) -> Result<Option<LogHandle<WorkUnitLog>>, AppendError> {
        let locked = self.locked();
        handles_of(locked.as_ref().ok_or(AppendError::Stopped)?, u)
    }

    /// Starts the two tasks of the unit `u` and returns their handles,
    /// unless another request started them meanwhile. The writer of the
    /// tasks loads the unit's log at its first message, through
    /// `load_new_work_unit`. Fails with `WorkUnitDamaged` or `Stopped` as
    /// `lookup` does.
    fn start_work_unit_once(&self, u: &WorkUnitKey) -> Result<LogHandle<WorkUnitLog>, AppendError> {
        let mut locked = self.locked();
        let l = locked.as_mut().ok_or(AppendError::Stopped)?;
        if let Some(r) = handles_of(l, u)? {
            return Ok(r);
        }
        let (data_folder, key) = (self.data_folder.clone(), u.clone());
        let load: Loader<WorkUnitLog> = Box::new(move || load_new_work_unit(&data_folder, &key));
        let r = start_log_tasks(
            work_unit_log_path(&self.data_folder, u),
            WorkUnitLog(u.clone()),
            LogStart::Unloaded(load),
            &mut l.tasks,
            &self.panicked,
        );
        // The entry stays where the load fails later. The writer then
        // refuses every event of the unit with `WorkUnitDamaged`.
        l.work_units
            .insert(u.clone(), WorkUnitStatus::Ok(r.clone()));
        Ok(r)
    }

    /// Returns the handles of the unit `u`, and starts its two tasks
    /// where it has none and the claim of its number made its folder. Fails
    /// with `WorkUnitDamaged`, `Unclaimed`, `WorkUnitFolder` or `Stopped`.
    async fn find_or_start_work_unit(
        &self,
        u: &WorkUnitKey,
    ) -> Result<LogHandle<WorkUnitLog>, AppendError> {
        // We start a unit's tasks only where a claim made its folder, and
        // only once. Its writer loads the log, so two requests cannot both
        // load it and truncate each other's line.
        //
        // 1. We look the unit up under the lock. A damaged unit fails,
        //    and a running one is returned.
        // 2. Without the lock, on a blocking thread, we look for the
        //    unit's folder, and stop where it is missing or the look
        //    fails.
        // 3. We start the unit's tasks under the lock, unless another
        //    request started them since step 1.

        // 1. look the unit up
        if let Some(found) = self.lookup(u)? {
            return Ok(found);
        }

        // 2. look for its folder
        let folder = work_unit_folder(&self.data_folder, u);
        match run_blocking(move || folder.try_exists()).await {
            Ok(true) => {}
            Ok(false) => {
                return Err(AppendError::Unclaimed {
                    work_unit: u.clone(),
                });
            }
            Err(source) => {
                return Err(AppendError::WorkUnitFolder {
                    work_unit: u.clone(),
                    source,
                });
            }
        }

        // 3. start its tasks once
        self.start_work_unit_once(u)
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
        k: impl RootLogKind + Send + 'static,
        o: Origin,
    ) -> Result<RecordedEvent, AppendError> {
        let write = Write::Unchecked(Box::new(move |open: OpenLog<RootLog>| open.append(k, o)));
        append(self.root()?, write).await
    }

    /// Records the event `k` of the unit `u`, with the files that it
    /// brings, and returns it once the unit's projection folded it. Fails
    /// with `WorkUnitDamaged`, `Unclaimed`, `WorkUnitFolder`, `Append`, `Read`
    /// or `Stopped`.
    pub async fn append_work_unit(
        &self,
        u: &WorkUnitKey,
        k: impl WorkUnitLogKind + Send + 'static,
        o: Origin,
        files: Vec<EventFile>,
    ) -> Result<RecordedEvent, AppendError> {
        let l = self.find_or_start_work_unit(u).await?;
        let write = Write::Unchecked(Box::new(move |open: OpenLog<WorkUnitLog>| {
            open.append(k, o, files)
        }));
        append(l, write).await
    }

    /// Serves one start of a unit of the repository whose folder is named
    /// `repository`, for the unit starter: takes the next free number, makes
    /// the unit's log, starts the unit's two tasks, records the unit's
    /// first event as `o` describes it, and returns that event. Fails with
    /// `Claim` where the number cannot be taken, with `Stopped` where the
    /// server closed, and with `Append` or `Read` as an append does. A
    /// failure after the claim leaves the claimed folder, which holds no
    /// unit unless the first event's line reached the disk, as it has after
    /// `Read`.
    async fn serve_work_unit_start(
        &self,
        repository: String,
        o: Origin,
    ) -> Result<RecordedEvent, AppendError> {
        // We make the unit's folder and log on the disk before its tasks
        // start, so that the tasks begin with an open log, as the tasks of a
        // unit that the server's start loaded do.
        //
        // 1. We copy the keys of the units that the server knows, under the
        //    lock. A closed server fails here, before any folder is made.
        //    The lock is given back before the claim, because no caller
        //    touches the disk under it. The unit starter serves one start at
        //    a time, so no other start adds a key meanwhile.
        // 2. On a blocking thread, we claim the next number after those
        //    keys and make and open the unit's log.
        // 3. Under the lock again, we start the unit's two tasks on the open
        //    log and keep their handles. A server that closed since step 1
        //    fails here, and the folder stays.
        // 4. We append the unit's first event through the unit's writer, so
        //    the event's line is written as every later one is.

        // 1. copy the known keys
        let known: Vec<WorkUnitKey> = self
            .locked()
            .as_ref()
            .ok_or(AppendError::Stopped)?
            .work_units
            .keys()
            .cloned()
            .collect();

        // 2. claim the number and open the log
        let data_folder = self.data_folder.clone();
        let (u, log) =
            run_blocking(move || open_new_work_unit(&data_folder, &known, &repository)).await?;

        // 3. start the tasks
        // The block gives the lock back before the append awaits.
        {
            let mut locked = self.locked();
            let l = locked.as_mut().ok_or(AppendError::Stopped)?;
            let handle = start_log_tasks(
                log.open.path().to_path_buf(),
                WorkUnitLog(u.clone()),
                LogStart::Loaded(log),
                &mut l.tasks,
                &self.panicked,
            );
            l.work_units.insert(u.clone(), WorkUnitStatus::Ok(handle));
        }

        // 4. append the first event
        self.append_work_unit(&u, WorkUnitStarted {}, o, Vec::new())
            .await
    }

    /// Starts a new unit of the repository whose folder is named
    /// `repository`, with a first event as `o` describes it, and returns
    /// that event, whose `meta` names the unit. The unit starter serves the
    /// start, one start at a time, also where this caller leaves. Fails as
    /// `serve_work_unit_start` does.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no route or command starts a unit yet")
    )]
    pub async fn start_work_unit(
        &self,
        repository: &str,
        o: Origin,
    ) -> Result<RecordedEvent, AppendError> {
        let (reply, replied) = oneshot::channel();
        // The message is sent under the lock, where the unit starter's
        // mailbox lies, and a closed server has none.
        self.locked()
            .as_ref()
            .ok_or(AppendError::Stopped)?
            .starts
            .send(StartWorkUnitMessage {
                repository: repository.to_owned(),
                origin: o,
                reply,
            })
            .map_err(|_| AppendError::Stopped)?;
        // A dropped reply means that the unit starter ended before it served
        // the message, which only a panic of it brings.
        replied.await.map_err(|_| AppendError::Stopped)?
    }

    /// Takes every handle out of the running logs and returns the set of
    /// every task. Each writer's mailbox closes once no append holds it, and
    /// a projection's mailbox once its writer ended too. The unit starter's
    /// mailbox closes at once.
    pub fn close(&self) -> JoinSet<TaskWarnings> {
        self.locked().take().map_or_else(JoinSet::new, |l| l.tasks)
    }
}

/// Runs the unit starter, the task that starts every unit of the running
/// logs `logs`. It serves the messages of its mailbox one at a time with
/// `serve_work_unit_start`, until the mailbox is closed and empty, and
/// replies to each. It leaves no warning.
pub async fn run_work_unit_starter(
    logs: Arc<RunningLogs>,
    mut starts: mpsc::UnboundedReceiver<StartWorkUnitMessage>,
    _guard: PanicGuard,
) -> TaskWarnings {
    // The task holds the running logs, which hold its mailbox. The close
    // drops the mailbox, the loop then ends, and the task drops the running
    // logs.
    while let Some(m) = starts.recv().await {
        let started = logs.serve_work_unit_start(m.repository, m.origin).await;
        // A closed oneshot means the caller left, and the start has done its
        // work all the same.
        m.reply.send(started).ok();
    }
    TaskWarnings::default()
}
