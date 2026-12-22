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
//! writer loads the log as the server's start does. The stop closes every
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

use crate::event::{RecordedEvent, RootLog, RootLogKind, WorkUnitLog, WorkUnitLogKind};
use crate::folders::{WorkUnitKey, work_unit_folder, work_unit_log_path};
use crate::log::{EventFile, OpenLog, Origin};
use crate::state::{
    Folds, LoadedLog, LoadedLogs, LogCursor, LogLoad, LogLoadError, WorkUnitLoad, WorkUnitStatus,
    load_work_unit, open_caught_up,
};
use messages::{
    AppendError, AppendMessage, PanicGuard, ProjectionChannels, ProjectionStatus, QueryMessage,
    TaskWarnings, Write, WriterChannels, run_blocking,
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

/// The handles of the root log and of every unit, and every task, which
/// `close` takes out together.
struct LogsAndTasks {
    root: LogHandle<RootLog>,
    work_units: BTreeMap<WorkUnitKey, WorkUnitStatus<LogHandle<WorkUnitLog>>>,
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
/// through `start_log_tasks`, and returns the running logs of
/// `data_folder` and the receiver of the notice that a task panicked.
pub fn start_running(
    l: LoadedLogs,
    data_folder: PathBuf,
) -> (Arc<RunningLogs>, mpsc::UnboundedReceiver<()>) {
    let (panicked, notices) = mpsc::unbounded_channel();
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
    let logs = RunningLogs {
        data_folder,
        logs: Mutex::new(Some(LogsAndTasks {
            root,
            work_units,
            tasks,
        })),
        panicked,
    };
    (Arc::new(logs), notices)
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
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no route or command appends an event yet")
    )]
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

    /// Takes every handle out of the running logs and returns the set of
    /// every task. Each writer's mailbox closes once no append holds it, and
    /// a projection's mailbox once its writer ended too.
    pub fn close(&self) -> JoinSet<TaskWarnings> {
        self.locked().take().map_or_else(JoinSet::new, |l| l.tasks)
    }
}
