//! The event store: the logs of a running server,
//! with the tasks that write and read them.
//!
//! Each log has two tasks:
//! - The writer owns the open file, takes append messages from its mailbox
//!   one at a time and publishes how far the log is synced.
//! - The projection owns the log's read model and folds the lines up to that
//!   offset into it. It publishes the offset it folded to, and answers typed
//!   queries from its mailbox with a copy of only what each asks.
//!
//! Nothing else reaches a log's read model: no lock and no snapshot (ADR-17).
//!
//! A request checks an event against the read model before it sends the
//! append, and the writer never does. The request answers once the projection
//! folded past its event, so the event reaches the read model from the disk
//! first (ADR-5).
//!
//! Three more tasks belong to no log:
//! - The unit starter makes each new unit's log, starts the unit's two tasks
//!   and appends its first event, one unit at a time.
//! - The turn queue gives a turn to each caller that asks for one, one at a
//!   time. Where two callers that pass the same check would do harm, each takes
//!   a turn before it checks, so that neither writes between the other's check
//!   and its write.
//! - The index keeps the `WorkUnitSummary` of every unit and answers the
//!   lists of units. The unit's projection sends the summary after each fold.
//!
//! A damaged unit, whose log the start could not load, has no tasks, so the
//! index holds its error from the start on. An append reaches only a unit
//! whose tasks run.
//!
//! The stop closes every mailbox. Each writer then ends after the messages
//! before the close, each projection once it has read past the writer's last
//! publish, and the index after the last projection of a unit. A caller that
//! asked for a turn before the close still gets it, but each write that it
//! begins after the close fails. The turn queue ends once the last of these
//! callers dropped its turn.

pub mod messages;
mod projection;
mod turn_queue;
mod work_unit_index;
mod writer;

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::event::{
    AgentSessionKey, EventKind, RecordedEvent, RepositorySeen, RootLog, WorkUnitLog,
    WorkUnitStarted,
};
use crate::files::{MainWorktreePath, WorkUnitKey, repository_folder_name, work_unit_log_path};
use crate::log::{EventFile, EventOrigin, LogError, OpenLog};
use crate::read_model::{
    Folds, LoadedLog, LoadedLogs, LogCursor, Repository, RootQuery, WorkUnit, WorkUnitQuery,
    WorkUnitSummary, claim_work_unit_number, open_log_at_cursor,
};
use messages::{
    AppendError, AppendMessage, FailedTruncation, FindWorkUnitError, OnFoldFn, ProjectionChannels,
    ProjectionStatus, QueryMessage, StartWorkUnitMessage, Stopped, WorkUnitIndexMessage, WriteFn,
    WriterChannels, query, request_reply, run_blocking, spawn_guarded,
};
use projection::run_projection;
use turn_queue::{Turn, run_turn_queue};
use work_unit_index::run_work_unit_index;
use writer::run_writer;

#[cfg(test)]
pub(crate) mod tests;

/// The handles of one log while the server runs: the writer's mailbox, the
/// projection's mailbox and the status the projection publishes. Every
/// clone reaches the same two tasks.
#[derive(Clone)]
struct LogHandle<L: Folds> {
    appends: mpsc::UnboundedSender<AppendMessage<L>>,
    queries: mpsc::UnboundedSender<QueryMessage<L>>,
    projection_status: watch::Receiver<ProjectionStatus>,
}

/// What the server runs for a unit that the start loaded or the unit starter
/// made.
enum WorkUnitTasks {
    /// The handles of the unit's log. The log may hold no event that starts the
    /// unit, as after a start of a unit whose first event failed.
    Running(LogHandle<WorkUnitLog>),
    /// The start found the unit damaged, so no task runs for it and it takes no
    /// command (ADR-5). The index holds the error.
    Damaged,
}

/// The handles of the root log and of every unit, the mailboxes of the unit
/// starter, of the index of the units and of the turn queue, and their tasks,
/// which `close` takes out together. The task of a caller that holds a turn is
/// not among them. The turn queue ends only after that turn is dropped, so a
/// wait for these tasks waits for that caller's writes too.
struct TaskHandles {
    root_log: LogHandle<RootLog>,
    work_units: BTreeMap<WorkUnitKey, WorkUnitTasks>,
    work_unit_starts: mpsc::UnboundedSender<StartWorkUnitMessage>,
    work_unit_index: mpsc::UnboundedSender<WorkUnitIndexMessage>,
    /// Takes the sender on which a caller gets its turn.
    turn_requests: mpsc::UnboundedSender<oneshot::Sender<Turn>>,
    tasks: JoinSet<Option<FailedTruncation>>,
}

/// Every log of the running server.
pub struct EventStore {
    data_folder: PathBuf,
    // The field is `None` after `close`, so a clone of the router that
    // outlives the serve reaches no mailbox.
    handles: Mutex<Option<TaskHandles>>,
    panic_notices: mpsc::UnboundedSender<()>,
}

/// Starts the two tasks of the log `log`, which `l` holds loaded and open,
/// and returns the log's handles. It spawns the writer and the projection
/// into `tasks`, and a panic of either sends a notice on `panic_notices`.
/// The projection calls `on_fold` with the read model after each fold. The
/// tasks run on the runtime whose context the caller runs in.
fn start_log_tasks<L: Folds>(
    log: L,
    l: LoadedLog<L>,
    on_fold: OnFoldFn<L>,
    tasks: &mut JoinSet<Option<FailedTruncation>>,
    panic_notices: &mpsc::UnboundedSender<()>,
) -> LogHandle<L> {
    let path = l.writable_log.path().to_path_buf();
    let offset = l.cursor.offset();
    let (appends, appends_received) = mpsc::unbounded_channel();
    let (queries, queries_received) = mpsc::unbounded_channel();
    let (synced_offset, synced_offset_followed) = watch::channel(offset);
    let (projection_status, projection_status_followed) = watch::channel(ProjectionStatus {
        offset,
        error: None,
    });
    let writer_channels = WriterChannels {
        appends: appends_received,
        synced_offset,
        projection_status: projection_status_followed.clone(),
    };
    spawn_guarded(
        tasks,
        panic_notices,
        run_writer(path, log, l.writable_log, writer_channels),
    );
    let projection_channels = ProjectionChannels {
        synced_offset: synced_offset_followed,
        queries: queries_received,
        projection_status,
        on_fold,
    };
    spawn_guarded(
        tasks,
        panic_notices,
        run_projection(l.cursor, l.read_model, projection_channels),
    );
    LogHandle {
        appends,
        queries,
        projection_status: projection_status_followed,
    }
}

/// Returns the function that the projection of the unit `u` calls after a
/// fold. The function sends the unit's summary to `index`.
fn index_updater(
    index: mpsc::UnboundedSender<WorkUnitIndexMessage>,
    u: WorkUnitKey,
) -> OnFoldFn<WorkUnitLog> {
    Box::new(move |read_model| {
        // A log without the event that starts the unit holds no unit, and a
        // list leaves it out.
        if let Some(unit) = read_model {
            // The index ends only after every unit's projection dropped its
            // sender, so a send fails only after a panic of the index, which
            // stops the server.
            index
                .send(WorkUnitIndexMessage::Update {
                    work_unit: u.clone(),
                    summary: unit.summary(),
                })
                .ok();
        }
    })
}

/// Starts the writer task and the projection task of each log of `l`
/// through `start_log_tasks`, the index of the units with what `l` holds of
/// them, the turn queue and the unit starter. It returns the event store of
/// `data_folder` and the receiver of the notice that a task panicked.
pub fn start_event_store(
    l: LoadedLogs,
    data_folder: PathBuf,
) -> (Arc<EventStore>, mpsc::UnboundedReceiver<()>) {
    // 1. We fill the index with the loaded units and start it. It is filled
    //    before any other task runs, so a list right after the start is
    //    complete.
    // 2. We start the two tasks of each log. The projection of a unit
    //    reports to the index.
    // 3. We start the turn queue and build the event store with its mailbox.
    //    The unit starter comes last, because it holds the event store.
    let (panic_notices, panic_notices_received) = mpsc::unbounded_channel();
    let (work_unit_starts, work_unit_starts_received) = mpsc::unbounded_channel();
    let (work_unit_index, work_unit_index_received) = mpsc::unbounded_channel();

    // 1. fill the index and start it
    let loaded_units = l
        .work_units
        .iter()
        .filter_map(|(u, loaded)| {
            let summary = match loaded {
                // The load keeps only a log whose events started a unit, so
                // `?` leaves no unit out.
                Ok(log) => Ok(log.read_model.as_ref()?.summary()),
                Err(e) => Err(Arc::clone(e)),
            };
            Some((u.clone(), summary))
        })
        .collect();
    let mut tasks = JoinSet::new();
    spawn_guarded(
        &mut tasks,
        &panic_notices,
        run_work_unit_index(loaded_units, work_unit_index_received),
    );

    // 2. start the tasks of each log
    // Only a unit has a summary, so the root log's projection reports nothing.
    let root_log = start_log_tasks(
        RootLog,
        l.root_log,
        Box::new(|_| {}),
        &mut tasks,
        &panic_notices,
    );
    let mut work_units = BTreeMap::new();
    for (u, loaded) in l.work_units {
        let unit_tasks = match loaded {
            Ok(log) => WorkUnitTasks::Running(start_log_tasks(
                WorkUnitLog(u.clone()),
                log,
                index_updater(work_unit_index.clone(), u.clone()),
                &mut tasks,
                &panic_notices,
            )),
            // The index got the error in step 1.
            Err(_) => WorkUnitTasks::Damaged,
        };
        work_units.insert(u, unit_tasks);
    }

    // 3. start the turn queue and the unit starter
    let (turn_requests, turn_requests_received) = mpsc::unbounded_channel();
    spawn_guarded(
        &mut tasks,
        &panic_notices,
        run_turn_queue(turn_requests_received),
    );
    let store = Arc::new(EventStore {
        data_folder,
        handles: Mutex::new(Some(TaskHandles {
            root_log,
            work_units,
            work_unit_starts,
            work_unit_index,
            turn_requests,
            tasks,
        })),
        panic_notices,
    });
    // The block gives the lock back before the event store is returned.
    {
        let mut locked = store.lock();
        // No caller holds the `Arc` yet, so nothing has closed the logs.
        let l = locked
            .as_mut()
            .expect("no caller closes the event store before its start returns");
        spawn_guarded(
            &mut l.tasks,
            &store.panic_notices,
            run_work_unit_starter(Arc::clone(&store), work_unit_starts_received),
        );
    }
    (store, panic_notices_received)
}

/// Claims the next number of a new unit of the repository whose folder is
/// named `repository_folder_name`, in `data_folder` after the `known` units,
/// makes the unit's log and opens it, and returns the unit's key with its
/// log, which holds no event. Fails with `Claim`
/// where the number cannot be taken, and with `Write` where the log cannot
/// be made or opened. The claimed folder then stays.
fn create_work_unit_log(
    data_folder: &Path,
    known: &[WorkUnitKey],
    repository_folder_name: &str,
) -> Result<(WorkUnitKey, LoadedLog<WorkUnitLog>), AppendError> {
    let u = claim_work_unit_number(data_folder, known, repository_folder_name)
        .map_err(AppendError::Claim)?;
    let cursor = LogCursor::new(work_unit_log_path(data_folder, &u), WorkUnitLog(u.clone()));
    // The read model is `None`, because no event of the new log started the
    // unit yet. The open made the log, so nothing followed offset 0, and it
    // reports no truncation.
    let (log, _) = open_log_at_cursor(cursor, None).map_err(AppendError::Write)?;
    Ok((u, log))
}

/// Sends the write `w` to the writer of `l`, and returns its event once the
/// projection's folded offset reached the end of the event. Fails with
/// `Write` where the write failed, with `Read` where the projection could
/// not read the log, and with `Stopped` where the server stopped.
async fn append<L: Folds>(l: LogHandle<L>, w: WriteFn<L>) -> Result<RecordedEvent, AppendError> {
    // 1. We send the write with a oneshot for its reply. A closed mailbox
    //    means that the server stopped. The writer runs the message to its
    //    end also where this caller leaves.
    // 2. We wait for the writer's reply, the event and the offset after it.
    // 3. We wait until the projection reached that offset, or fail where
    //    its read failed before it. We answer only then, so the event
    //    reaches the read model from the disk first (ADR-5).

    // 1. send the write
    let LogHandle {
        appends,
        queries,
        mut projection_status,
    } = l;
    // This caller drops its handle of the projection's mailbox at once, so
    // that while it waits it does not keep the mailbox open after a close.
    drop(queries);
    let replied = request_reply(&appends, |reply| AppendMessage { write: w, reply })
        .map_err(|Stopped| AppendError::Stopped)?;
    // The handle of the mailbox goes at once, so a close that comes
    // meanwhile ends the writer after this message.
    drop(appends);

    // 2. wait for the reply
    let (recorded, end) = replied.await.map_err(|_| AppendError::Stopped)??;

    // 3. wait for the projection
    let reached = projection_status
        .wait_for(|f| f.reached_or_failed(end))
        .await
        .map_err(|_| AppendError::Stopped)?;
    // A failure that stands beside an offset past the event came from a
    // later read, and the event was folded before it.
    match &reached.error {
        Some(e) if reached.offset < end => Err(AppendError::Read(e.clone())),
        _ => Ok(recorded),
    }
}

/// Returns the error of an append to a unit whose lookup failed with `e`.
fn to_append_error(e: FindWorkUnitError) -> AppendError {
    match e {
        FindWorkUnitError::UnknownWorkUnit { work_unit } => {
            AppendError::UnknownWorkUnit { work_unit }
        }
        FindWorkUnitError::WorkUnitDamaged { work_unit } => {
            AppendError::WorkUnitDamaged { work_unit }
        }
        FindWorkUnitError::Stopped => AppendError::Stopped,
    }
}

impl EventStore {
    /// Returns the data folder that the server serves. The event store
    /// keeps it, because it creates the logs of new units, and the rest of the
    /// server reads it from here, so that the server keeps it in one place.
    pub fn data_folder(&self) -> &Path {
        &self.data_folder
    }

    /// Takes the lock of the handles and the tasks. The lock guards these
    /// alone and never a log's read model. No caller holds it across an await
    /// or touches the disk under it, and a task that starts under it is closed
    /// with the others.
    fn lock(&self) -> MutexGuard<'_, Option<TaskHandles>> {
        // The code under the lock only reads and changes the maps, sends a
        // message to the unit starter, the index or the turn queue, and spawns
        // tasks on the runtime that it runs on. None of that panics, so a
        // poisoned lock holds handles that are whole.
        self.handles.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the handles of the root log. Fails with `Stopped` after the
    /// close.
    fn root_log(&self) -> Result<LogHandle<RootLog>, Stopped> {
        self.lock()
            .as_ref()
            .map(|l| l.root_log.clone())
            .ok_or(Stopped)
    }

    /// Returns the handles of the unit `u`. Fails with `UnknownWorkUnit`
    /// where no tasks run for it, with `WorkUnitDamaged` where the start
    /// found it damaged, and with `Stopped` after the close.
    fn work_unit_log(&self, u: &WorkUnitKey) -> Result<LogHandle<WorkUnitLog>, FindWorkUnitError> {
        let locked = self.lock();
        match locked
            .as_ref()
            .ok_or(FindWorkUnitError::Stopped)?
            .work_units
            .get(u)
        {
            // Only the server's start and the unit starter start a unit's
            // tasks, so a unit that has none is no unit of the running
            // server, whatever its folder holds.
            None => Err(FindWorkUnitError::UnknownWorkUnit {
                work_unit: u.clone(),
            }),
            Some(WorkUnitTasks::Running(l)) => Ok(l.clone()),
            Some(WorkUnitTasks::Damaged) => Err(FindWorkUnitError::WorkUnitDamaged {
                work_unit: u.clone(),
            }),
        }
    }

    /// Records the event `k` of the root log, as `o` describes it, and
    /// returns it once the root log's projection folded it. Fails with
    /// `Write`, `Read` or `Stopped`.
    pub async fn append_to_root_log(
        &self,
        k: impl EventKind<Log = RootLog> + Send + 'static,
        o: EventOrigin,
    ) -> Result<RecordedEvent, AppendError> {
        let write = Box::new(move |open: OpenLog<RootLog>| open.append(k, o));
        let l = self.root_log().map_err(|Stopped| AppendError::Stopped)?;
        append(l, write).await
    }

    /// Returns the repository whose main worktree is `main_worktree`, or `None` where
    /// katai has not recorded it. It records nothing, so a call that names a
    /// unit of a repository that katai has not seen leaves no event. Where the
    /// projection could not read a new line of the log, the answer leaves that
    /// line out until the next append makes the projection read again. Fails
    /// with `Stopped` after the close.
    pub async fn find_repository(
        &self,
        main_worktree: &MainWorktreePath,
    ) -> Result<Option<Repository>, Stopped> {
        // The query needs the projection's mailbox alone. The other handles
        // drop here, before the wait, so that the query does not keep the
        // writer's mailbox open at a close.
        let queries = self.root_log()?.queries;
        let answer = query(
            &queries,
            RootQuery::RepositoryByMainWorktree(main_worktree.clone()),
        )
        .await?;
        // The answer to this query has at most one repository.
        Ok(answer.into_iter().next())
    }

    /// Returns every repository that katai recorded, in no order that a caller
    /// may rely on. A line of the log that the projection could not read is left
    /// out, as in `find_repository`. Fails with `Stopped` after the close.
    pub async fn list_repositories(&self) -> Result<Vec<Repository>, Stopped> {
        // The query needs the projection's mailbox alone, as in
        // `find_repository`.
        let queries = self.root_log()?.queries;
        query(&queries, RootQuery::AllRepositories).await
    }

    /// Returns the repository whose main worktree is `main_worktree`, and records it
    /// first, with an event as `o` describes it, where katai does not know
    /// it. A command that starts something in a repository, such as a unit, calls it, and
    /// one that only reads calls `find_repository`. Fails with `Write`,
    /// `Read` or `Stopped`, as `append_to_root_log` does. After `Read` or
    /// `Stopped` the event may be on the disk all the same. The repository
    /// is then found after the next append, or after a restart of the server.
    pub async fn find_or_record_repository(
        &self,
        main_worktree: &MainWorktreePath,
        o: EventOrigin,
    ) -> Result<Repository, AppendError> {
        let known = self
            .find_repository(main_worktree)
            .await
            .map_err(|Stopped| AppendError::Stopped)?;
        if let Some(r) = known {
            return Ok(r);
        }
        let seen = RepositorySeen {
            folder_name: repository_folder_name(main_worktree),
            main_worktree: main_worktree.clone(),
        };
        self.append_to_root_log(seen, o).await?;
        // Another request may have recorded the worktree after the lookup
        // above, perhaps in another case of its path. The first line of a
        // worktree counts, so we ask the read model for the repository that
        // it holds.
        let recorded = self
            .find_repository(main_worktree)
            .await
            .map_err(|Stopped| AppendError::Stopped)?;
        // An append returns only once the read model has folded its event, so
        // the read model holds a repository at `main_worktree`.
        Ok(recorded.expect("the read model holds the worktree that was just recorded"))
    }

    /// Returns the read model of the unit `u`. Fails with `UnknownWorkUnit`
    /// where the server runs no such unit, or its log holds no event that
    /// starts it, with `WorkUnitDamaged` for a damaged unit, and with
    /// `Stopped` after the close.
    pub(crate) async fn find_work_unit(
        &self,
        u: &WorkUnitKey,
    ) -> Result<WorkUnit, FindWorkUnitError> {
        // The query needs the projection's mailbox alone, as in
        // `find_repository`.
        let queries = self.work_unit_log(u)?.queries;
        query(&queries, WorkUnitQuery::WholeWorkUnit)
            .await
            .map_err(|Stopped| FindWorkUnitError::Stopped)?
            .ok_or_else(|| FindWorkUnitError::UnknownWorkUnit {
                work_unit: u.clone(),
            })
    }

    /// Records the event `k` of the unit `u`, with the files that it names,
    /// and returns it once the unit's projection folded it. Fails
    /// with `WorkUnitDamaged`, `UnknownWorkUnit`, `Write`, `Read` or
    /// `Stopped`.
    pub async fn append_to_work_unit_log(
        &self,
        u: &WorkUnitKey,
        k: impl EventKind<Log = WorkUnitLog> + Send + 'static,
        o: EventOrigin,
        files: Vec<EventFile>,
    ) -> Result<RecordedEvent, AppendError> {
        let l = self.work_unit_log(u).map_err(to_append_error)?;
        let write = Box::new(move |open: OpenLog<WorkUnitLog>| open.append(k, o, files));
        append(l, write).await
    }

    /// Serves one start of a unit of the repository whose folder is named
    /// `repository_folder_name`, for the unit starter, and returns the unit's
    /// key with its first event, recorded as `o` describes it.
    ///
    /// Fails with `Claim` where the unit's number cannot be taken, with
    /// `Write` where its log cannot be made or opened, with `Stopped` where
    /// the server closed, and with `Write` or `Read` as an append does. A
    /// failure after the claim leaves the claimed folder. The folder holds
    /// a unit only where the first event's line reached the disk, as it has
    /// after `Read`.
    async fn serve_work_unit_start(
        &self,
        repository_folder_name: String,
        o: EventOrigin,
    ) -> Result<(WorkUnitKey, RecordedEvent), AppendError> {
        // 1. We copy the keys of the units that the server knows, under the
        //    lock. The lock is given back before the claim, because no caller
        //    touches the disk under it. The unit starter serves one start at
        //    a time, so no other start adds a key meanwhile.
        // 2. On a blocking thread, we claim the next number after those
        //    keys and make and open the unit's log. The folder and the log
        //    are made before the unit's tasks start, so that the tasks begin
        //    with an open log, as the tasks of a unit that the server's start
        //    loaded do.
        // 3. Under the lock again, we start the unit's two tasks, with a
        //    projection that sends the unit's summary to the index, and keep
        //    their handles.
        // 4. We append the unit's first event through the unit's writer. Its
        //    fold brings the unit into the index.

        // 1. copy the known keys
        let known: Vec<WorkUnitKey> = self
            .lock()
            .as_ref()
            .ok_or(AppendError::Stopped)?
            .work_units
            .keys()
            .cloned()
            .collect();

        // 2. claim the number and open the log
        let data_folder = self.data_folder.clone();
        let (u, log) = run_blocking(move || {
            create_work_unit_log(&data_folder, &known, &repository_folder_name)
        })
        .await?;

        // 3. start the tasks
        // The block gives the lock back before the append awaits.
        {
            let mut locked = self.lock();
            let l = locked.as_mut().ok_or(AppendError::Stopped)?;
            let handle = start_log_tasks(
                WorkUnitLog(u.clone()),
                log,
                index_updater(l.work_unit_index.clone(), u.clone()),
                &mut l.tasks,
                &self.panic_notices,
            );
            l.work_units
                .insert(u.clone(), WorkUnitTasks::Running(handle));
        }

        // 4. append the first event
        // The append looks the unit up again, as every later append does,
        // and so gives `Stopped` where the server closed since step 3.
        let first = self
            .append_to_work_unit_log(&u, WorkUnitStarted {}, o, Vec::new())
            .await?;
        Ok((u, first))
    }

    /// Starts a new unit of the repository whose folder is named
    /// `repository_folder_name`, with a first event as `o` describes it, and
    /// returns the unit's key with that event. The unit starter
    /// serves the starts one at a time, also where this caller leaves. A start
    /// ends with `Stopped` where the server closes before its first event is
    /// sent to the unit's writer.
    ///
    /// Fails with `Claim` where the unit's number cannot be taken, with
    /// `Write` where its log cannot be made or opened, with `Write` or `Read`
    /// as an append does, and with `Stopped` where the server stopped. A
    /// failure after the claim leaves the claimed folder, which holds a unit
    /// only where the first event's line reached the disk, as it has after
    /// `Read`.
    pub async fn start_work_unit(
        &self,
        repository_folder_name: &str,
        o: EventOrigin,
    ) -> Result<(WorkUnitKey, RecordedEvent), AppendError> {
        // The message is sent under the lock, where the unit starter's
        // mailbox lies, and a closed server has none.
        let replied = request_reply(
            &self
                .lock()
                .as_ref()
                .ok_or(AppendError::Stopped)?
                .work_unit_starts,
            |reply| StartWorkUnitMessage {
                repository_folder_name: repository_folder_name.to_owned(),
                origin: o,
                reply,
            },
        )
        .map_err(|Stopped| AppendError::Stopped)?;
        // A dropped reply means that the unit starter ended before it served
        // the message, which only a panic of it brings.
        replied.await.map_err(|_| AppendError::Stopped)?
    }

    /// Returns the units that the session `s` holds, in all repositories,
    /// without the damaged ones. The answer includes the event of every append
    /// that returned before the call. Fails with `Stopped` after the close.
    pub(crate) async fn find_held_work_units(
        &self,
        s: &AgentSessionKey,
    ) -> Result<Vec<WorkUnitKey>, Stopped> {
        let replied = request_reply(
            &self.lock().as_ref().ok_or(Stopped)?.work_unit_index,
            |reply| WorkUnitIndexMessage::ListByHolder {
                session: s.clone(),
                reply,
            },
        )?;
        replied.await.map_err(|_| Stopped)
    }

    /// Returns the units of the repository whose folder is named
    /// `repository_folder_name`, each with its summary or with the error that
    /// damaged it. Once an append has returned, every later list shows it.
    /// Where a projection could not read a new line, the list shows the unit's
    /// last summary, or leaves a new unit out, until a read works again. A
    /// unit whose log holds no event that starts it is left out too. Fails with
    /// `Stopped` after the close.
    pub async fn list_work_units(
        &self,
        repository_folder_name: &str,
    ) -> Result<BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>, Stopped> {
        let replied = request_reply(
            &self.lock().as_ref().ok_or(Stopped)?.work_unit_index,
            |reply| WorkUnitIndexMessage::List {
                repository_folder_name: repository_folder_name.to_owned(),
                reply,
            },
        )?;
        replied.await.map_err(|_| Stopped)
    }

    /// Asks for a turn, and returns the receiver on which it comes. Turns come
    /// one at a time, in the order of the calls of this function.
    ///
    /// A caller checks only once it has its turn, and keeps the `Turn` until
    /// its last append has returned, because only then does the read model hold
    /// the event. The next turn and the stop of the server wait until the
    /// `Turn` is dropped, or the receiver where nothing awaited it.
    ///
    /// Fails with `Stopped` after the close. The receiver fails only where the
    /// turn queue is gone, as where the runtime ends.
    pub fn request_turn(&self) -> Result<oneshot::Receiver<Turn>, Stopped> {
        request_reply(
            &self.lock().as_ref().ok_or(Stopped)?.turn_requests,
            |reply| reply,
        )
    }

    /// Runs `work` in a task of its own once its turn comes, and returns the
    /// task. The turn is asked for before this returns, so two calls get their
    /// turns in their order. The task goes on where the caller leaves. It holds
    /// the turn until `work` ends, so an append of `work` has returned before the
    /// next turn.
    ///
    /// Fails with `Stopped` after the close. The task returns `Stopped` where the
    /// turn never came. A panic of `work` ends the task, and `await_task` raises
    /// it again in the caller that waits for the task.
    pub fn spawn_in_turn<F, T>(
        self: &Arc<Self>,
        work: impl FnOnce(Arc<Self>) -> F + Send + 'static,
    ) -> Result<JoinHandle<Result<T, Stopped>>, Stopped>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        // The turn is asked for before the spawn, because two spawned tasks can
        // reach the turn queue in either order.
        let turn = self.request_turn()?;
        let store = Arc::clone(self);
        // If the work ended with its caller, an event could still be on its way to
        // the disk, and the next turn would not see it.
        Ok(tokio::spawn(async move {
            let _turn = turn.await.map_err(|_| Stopped)?;
            Ok(work(store).await)
        }))
    }

    /// Takes every handle out of the event store and returns the set of
    /// every task. A log's two mailboxes each close once no request holds a
    /// handle of them. The mailboxes of the unit starter and of the turn queue
    /// close at once, and that of the index once every projection of a unit
    /// ended.
    pub fn close(&self) -> JoinSet<Option<FailedTruncation>> {
        self.lock().take().map_or_else(JoinSet::new, |l| l.tasks)
    }
}

/// Runs the unit starter, the task that starts every unit of the event store
/// `store`. It serves the messages of its mailbox one at a time with
/// `serve_work_unit_start`, until the mailbox is closed and empty, and
/// replies to each. It leaves no warning.
pub async fn run_work_unit_starter(
    store: Arc<EventStore>,
    mut starts: mpsc::UnboundedReceiver<StartWorkUnitMessage>,
) -> Option<FailedTruncation> {
    // The task holds the event store, which holds its mailbox. The close
    // drops the mailbox, the loop then ends, and the task drops the event
    // store.
    while let Some(m) = starts.recv().await {
        let started = store
            .serve_work_unit_start(m.repository_folder_name, m.origin)
            .await;
        // A closed oneshot means the caller left, and the start has done its
        // work all the same.
        m.reply.send(started).ok();
    }
    None
}
