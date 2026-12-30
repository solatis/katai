//! What the event store and its tasks share: their messages, channels and
//! errors, and the functions that spawn a task, send it a message and wait
//! for it.
//!
//! It uses no task and not the event store, so the dependencies point one way
//! (ADR-17).

use std::any::Any;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::panic;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{JoinError, JoinHandle, JoinSet};

use crate::event::{AgentSessionKey, RecordedEvent};
use crate::files::{FileError, WorkUnitKey};
use crate::log::{EventOrigin, LogError, OpenLog};
use crate::read_model::{Folds, WorkUnitSummary};

/// The server stopped before it answered. A read that only a stop makes
/// fail, such as a list of the units, fails with it alone.
#[derive(Debug)]
pub struct Stopped;

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the server stopped")
    }
}

impl Error for Stopped {}

/// Writes to `f` that the server runs no unit `u`, in the words that an
/// append and a read share.
fn fmt_unknown_work_unit(f: &mut fmt::Formatter<'_>, u: &WorkUnitKey) -> fmt::Result {
    write!(f, "{u} is no unit that the server runs")
}

/// An append that did not happen or whose event the projection could not
/// read, or the claim of a new unit's number that failed before the unit's
/// first append.
#[derive(Debug)]
pub enum AppendError {
    /// The write, the sync, the open or the truncation failed. After a
    /// failed write, the writer truncated the log to the synced offset in
    /// the same call. Where that truncation failed, the writer truncates at
    /// its next message.
    Write(LogError),
    /// The projection could not read the log. The next append
    /// makes it try again.
    Read(Arc<LogError>),
    /// The unit's log could not be read, truncated or opened at the start
    /// of the server, so the unit takes no event while the server runs. The
    /// error is in the warnings of the start.
    WorkUnitDamaged { work_unit: WorkUnitKey },
    /// The server runs no tasks for the unit, because its start did not
    /// load it and no start of a unit made it since. That holds also where a start
    /// of a unit made the unit's folder and then failed before it started
    /// the unit's tasks.
    UnknownWorkUnit { work_unit: WorkUnitKey },
    /// The claim of a new unit's number failed, so the unit has no log and
    /// no event. The source names the folder that could not be made or
    /// synced.
    Claim(FileError),
    /// The server stopped before it answered the append, the start of a unit
    /// or a query. The event may be on the disk all the same.
    Stopped,
}

impl fmt::Display for AppendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(e) => write!(f, "{e}"),
            Self::Read(e) => write!(f, "cannot read the log after the append: {e}"),
            Self::WorkUnitDamaged { work_unit } => {
                write!(f, "{work_unit} is damaged and takes no event")
            }
            Self::UnknownWorkUnit { work_unit } => fmt_unknown_work_unit(f, work_unit),
            Self::Claim(e) => write!(f, "{e}"),
            Self::Stopped => fmt::Display::fmt(&Stopped, f),
        }
    }
}

impl Error for AppendError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Write(e) => Some(e),
            Self::Read(e) => Some(e.as_ref()),
            Self::Claim(e) => Some(e),
            Self::WorkUnitDamaged { .. } | Self::UnknownWorkUnit { .. } | Self::Stopped => None,
        }
    }
}

/// The read of a unit that failed: the lookup of the handles of its log, or
/// the question for its read model.
#[derive(Debug)]
pub enum FindWorkUnitError {
    /// The server runs no tasks for the unit, for the reasons that
    /// `AppendError::UnknownWorkUnit` names. A question for the unit's read
    /// model fails with it too where the unit's log holds no event that
    /// starts the unit.
    UnknownWorkUnit { work_unit: WorkUnitKey },
    /// The start of the server found the unit damaged, as
    /// `AppendError::WorkUnitDamaged` says, so the unit has no read model
    /// while the server runs.
    WorkUnitDamaged { work_unit: WorkUnitKey },
    /// The server stopped before the answer.
    Stopped,
}

impl fmt::Display for FindWorkUnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownWorkUnit { work_unit } => fmt_unknown_work_unit(f, work_unit),
            Self::WorkUnitDamaged { work_unit } => {
                write!(f, "{work_unit} is damaged and cannot be read")
            }
            Self::Stopped => fmt::Display::fmt(&Stopped, f),
        }
    }
}

impl Error for FindWorkUnitError {}

/// What the event store refuses a command that checks and writes in a turn: a
/// read of a unit, a write, or the turn itself. The error of each such command
/// has one case that holds it, and says there what was written by then.
#[derive(Debug)]
pub enum TurnError {
    FindWorkUnit(FindWorkUnitError),
    Append(AppendError),
    /// The server stopped before the command got its turn, or before an answer
    /// that is neither the read of a unit nor a write.
    Stopped,
}

impl fmt::Display for TurnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FindWorkUnit(e) => write!(f, "{e}"),
            Self::Append(e) => write!(f, "{e}"),
            Self::Stopped => fmt::Display::fmt(&Stopped, f),
        }
    }
}

/// What a projection publishes after each read: the offset that it folded
/// the log to, and the error of its last read, where it failed. It holds no
/// part of the log's read model. Each publish replaces the one before, so a
/// read that succeeds clears the error.
#[derive(Clone, Debug)]
pub struct ProjectionStatus {
    pub offset: u64,
    pub error: Option<Arc<LogError>>,
}

impl ProjectionStatus {
    /// Says whether a waiter for `target` is done: the projection folded to
    /// `target`, or an error of its read is present.
    pub fn reached_or_failed(&self, target: u64) -> bool {
        // An error ends every wait, whatever offset the waiter wants. The
        // writer writes only while no error is present, so an error that a
        // request meets came from a read of its own event or of a later one.
        self.error.is_some() || self.offset >= target
    }
}

/// A query to a projection and the oneshot of its answer.
pub struct QueryMessage<L: Folds> {
    pub query: L::Query,
    pub reply: oneshot::Sender<L::Answer>,
}

/// The write of an open log. The caller builds it from the event's kind,
/// and it calls the log's own append and does nothing else. A check of the
/// event against the read model has no place in it, because the writer's task
/// runs it, and such a check is done before the message is sent (ADR-17).
pub type WriteFn<L> =
    Box<dyn FnOnce(OpenLog<L>) -> Result<(OpenLog<L>, RecordedEvent), LogError> + Send>;

/// A message to a writer. It carries the write and the oneshot on which the
/// writer replies the event and the offset after it. The writer finishes a
/// message also where its caller left, so the next write starts only once
/// this one is done.
pub struct AppendMessage<L: Folds> {
    pub write: WriteFn<L>,
    pub reply: oneshot::Sender<Result<(RecordedEvent, u64), AppendError>>,
}

/// Asks the unit starter for a new unit. `repository_folder_name` names the
/// folder of the unit's repository, and `origin` is what the caller knows of
/// the unit's first event. A message whose caller left is served all the same.
/// A message that still waits in the mailbox at the close is answered with
/// `Stopped`.
pub struct StartWorkUnitMessage {
    pub repository_folder_name: String,
    pub origin: EventOrigin,
    /// The unit's key with its first event.
    pub reply: oneshot::Sender<Result<(WorkUnitKey, RecordedEvent), AppendError>>,
}

/// A message to the index of the units. Updates and lists share one mailbox,
/// so a list sees each update that was sent before it (ADR-17).
pub enum WorkUnitIndexMessage {
    /// The new summary of a unit.
    Update {
        work_unit: WorkUnitKey,
        summary: WorkUnitSummary,
    },
    /// Asks for the units of the repository whose folder is named
    /// `repository_folder_name`: the last summary of each unit that has one,
    /// and the error of each damaged unit. A list is of one repository, so
    /// that the answer copies only what is asked.
    List {
        repository_folder_name: String,
        reply: oneshot::Sender<BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>>,
    },
    /// Asks for the units that `session` holds, in all repositories. A damaged
    /// unit is not among them, because its log cannot say who holds it.
    ListByHolder {
        session: AgentSessionKey,
        reply: oneshot::Sender<Vec<WorkUnitKey>>,
    },
}

/// The warning that the writer of the log at `path` leaves for the owner
/// when it ends and the log may still hold bytes of a failed write. After
/// such a write, the writer opens the log again, which truncates it to
/// `synced_offset`. That open failed after the write, at each later
/// message and when the writer ended, and `error` is its last error. The
/// next start reads what the write left after `synced_offset`.
#[derive(Debug)]
pub struct FailedTruncation {
    pub path: PathBuf,
    pub synced_offset: u64,
    pub error: LogError,
}

/// Returns the text that the panic `p` carries, or a fixed text where it
/// carries none.
fn panic_text(p: &(dyn Any + Send)) -> String {
    // `panic!` with a literal carries a `&str`, and with a format a
    // `String`.
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic that carries no text".to_owned())
}

/// The panic of a task, such as one of the event store or the call of a stage:
/// the panic's text, or a fixed text where the panic carried none.
#[derive(Debug)]
pub struct TaskPanic(pub String);

impl TaskPanic {
    /// Makes the value of the panic whose payload is `p`.
    fn from_payload(p: &(dyn Any + Send)) -> Self {
        Self(panic_text(p))
    }
}

impl fmt::Display for TaskPanic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Error for TaskPanic {}

/// The guard that `spawn_guarded` puts into the future of a task of the
/// event store: where it drops while its thread panics, it sends a notice on
/// its channel. `server::serve` waits for that notice, and stops the server
/// when it comes.
struct PanicGuard(mpsc::UnboundedSender<()>);

impl Drop for PanicGuard {
    fn drop(&mut self) {
        // The guard drops while the panic of its task's poll unwinds, on the
        // thread that polls it, so only a panic sends.
        if thread::panicking() {
            // A closed channel means that `serve` no longer waits for a
            // notice, and the join of the close reads the panic from the
            // task's join error.
            self.0.send(()).ok();
        }
    }
}

/// Spawns `task` into `tasks` with a `PanicGuard` in its future, so that a
/// panic of the task sends a notice on `panic_notices`. A task that ends or
/// is dropped without a panic sends none. The task runs on the runtime whose
/// context the caller runs in.
pub fn spawn_guarded(
    tasks: &mut JoinSet<Option<FailedTruncation>>,
    panic_notices: &mpsc::UnboundedSender<()>,
    task: impl Future<Output = Option<FailedTruncation>> + Send + 'static,
) {
    let guard = PanicGuard(panic_notices.clone());
    tasks.spawn(async move {
        // The binding keeps the guard in the spawned future for as long as
        // `task` runs. A panic of `task` unwinds through this block and
        // drops the guard on its way.
        let _guard = guard;
        task.await
    });
}

/// The channels of a writer: its mailbox, the synced offset it publishes,
/// and the projection's status.
pub struct WriterChannels<L: Folds> {
    pub appends: mpsc::UnboundedReceiver<AppendMessage<L>>,
    pub synced_offset: watch::Sender<u64>,
    pub projection_status: watch::Receiver<ProjectionStatus>,
}

/// The function that a projection calls with the read model of its log after
/// each fold that succeeded, before it publishes the offset. For a unit's log
/// it sends the unit's summary to the index, and for the root log it does
/// nothing.
pub type OnFoldFn<L> = Box<dyn Fn(&<L as Folds>::ReadModel) + Send>;

/// The channels of a projection: the synced offset it follows, its
/// mailbox, the status it publishes, and the function that takes the read
/// model after each fold.
pub struct ProjectionChannels<L: Folds> {
    pub synced_offset: watch::Receiver<u64>,
    pub queries: mpsc::UnboundedReceiver<QueryMessage<L>>,
    pub projection_status: watch::Sender<ProjectionStatus>,
    pub on_fold: OnFoldFn<L>,
}

/// Waits for `task` and returns what it returned, or the payload of its panic.
async fn join_task<T>(task: JoinHandle<T>) -> Result<T, Box<dyn Any + Send>> {
    // Only a panic or a cancel gives a join error, and a cancel comes only from a
    // shutdown of the runtime, which also drops the task that awaits this call. So
    // `into_panic` meets a panic alone.
    task.await.map_err(JoinError::into_panic)
}

/// Waits for `task` and returns what it returned. A panic of the task goes on
/// in the caller.
pub async fn await_task<T>(task: JoinHandle<T>) -> T {
    join_task(task)
        .await
        .unwrap_or_else(|p| panic::resume_unwind(p))
}

/// Waits for `task` and returns what it returned, or its panic.
pub async fn catch_task_panic<T>(task: JoinHandle<T>) -> Result<T, TaskPanic> {
    join_task(task)
        .await
        .map_err(|p| TaskPanic::from_payload(&*p))
}

/// Runs `f` on a blocking thread of tokio and returns its result, with the
/// panic of `f` resumed in the caller.
pub async fn run_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    // `spawn_blocking` reaches the runtime of the task that awaits it, a
    // process-wide service that changes no result, so no handle is passed.
    await_task(tokio::task::spawn_blocking(f)).await
}

/// Sends to `mailbox` the message that `message` makes around the sender of
/// its reply, and returns the receiver of the reply. Fails with `Stopped`
/// where the task of the mailbox is gone. It does not wait, so a caller can
/// send under the lock of the event store and await the reply after it.
pub fn request_reply<M, A>(
    mailbox: &mpsc::UnboundedSender<M>,
    message: impl FnOnce(oneshot::Sender<A>) -> M,
) -> Result<oneshot::Receiver<A>, Stopped> {
    let (reply, replied) = oneshot::channel();
    mailbox.send(message(reply)).map_err(|_| Stopped)?;
    Ok(replied)
}

/// Sends `q` to the projection whose mailbox is `queries` and returns its
/// answer. Fails with `Stopped` where the projection is gone.
pub async fn query<L: Folds>(
    queries: &mpsc::UnboundedSender<QueryMessage<L>>,
    q: L::Query,
) -> Result<L::Answer, Stopped> {
    let answer = request_reply(queries, |reply| QueryMessage { query: q, reply })?;
    answer.await.map_err(|_| Stopped)
}

/// Joins every task of `tasks` and returns each warning that a task left
/// and every panic's text.
pub async fn join_all_tasks(
    mut tasks: JoinSet<Option<FailedTruncation>>,
) -> (Vec<FailedTruncation>, Vec<TaskPanic>) {
    let (mut warnings, mut panics) = (Vec::new(), Vec::new());
    // `JoinSet::join_all` panics where a task panicked, so each task is
    // joined on its own and its panic kept.
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(w) => warnings.extend(w),
            Err(e) if e.is_panic() => panics.push(TaskPanic::from_payload(&*e.into_panic())),
            // A cancel comes only from a shutdown of the runtime, which
            // also drops this call.
            Err(_) => {}
        }
    }
    (warnings, panics)
}
