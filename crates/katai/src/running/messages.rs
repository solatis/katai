//! The messages between the running logs and both tasks of each log, and
//! what else they share: the errors of an append, the messages to a writer,
//! to a projection and to the unit starter, the status that a projection
//! publishes, the
//! channels of each task, the warnings that a task ends with, the guard
//! that reports a panic, the run of a blocking call, and the join of the
//! tasks. It uses neither task nor the running logs, so the dependencies
//! point one way (ADR-17).

use std::any::Any;
use std::error::Error;
use std::fmt;
use std::io;
use std::panic;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;

use crate::event::RecordedEvent;
use crate::folders::WorkUnitKey;
use crate::log::{LogError, OpenLog, Origin};
use crate::state::{Folds, LogTruncation, MissingFileInLog, StateError};

/// An append that did not happen or whose event the projection could not
/// read, or the claim of a new unit's number that failed before the unit's
/// first append.
#[derive(Debug)]
pub enum AppendError {
    /// The write, the sync, the open or the truncation failed. After a
    /// failed write, the writer truncated the log to the synced offset in
    /// the same call. Where that truncation failed, the writer truncates at
    /// its next message.
    Append(LogError),
    /// The projection could not read the running log. The next append
    /// makes it try again.
    Read(Arc<LogError>),
    /// The unit's log could not be read, truncated or opened at the start or
    /// at its first event, so the unit takes no event while the server
    /// runs. The error is in the warnings of the start or of the stop.
    WorkUnitDamaged { work_unit: WorkUnitKey },
    /// No claim made the unit's folder yet. The claim of a unit's
    /// number, `claim_work_unit`, makes its folder, and an append after it
    /// finds the folder.
    Unclaimed { work_unit: WorkUnitKey },
    /// The look for the unit's folder failed. The next append looks
    /// again.
    WorkUnitFolder {
        work_unit: WorkUnitKey,
        source: io::Error,
    },
    /// The claim of a new unit's number failed, so the unit has no log and
    /// no event. The source names the folder that could not be made or
    /// synced, or says that no number is left.
    Claim(StateError),
    /// The server stopped before the append or the start of a unit.
    Stopped,
}

impl fmt::Display for AppendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Append(e) => write!(f, "{e}"),
            Self::Read(e) => write!(f, "cannot read the log after the append: {e}"),
            Self::WorkUnitDamaged { work_unit } => {
                write!(f, "{work_unit} is damaged and takes no event")
            }
            Self::Unclaimed { work_unit } => {
                write!(f, "{work_unit} has no folder, because no claim made it")
            }
            Self::WorkUnitFolder { work_unit, source } => {
                write!(f, "cannot look for the folder of {work_unit}: {source}")
            }
            Self::Claim(e) => write!(f, "{e}"),
            Self::Stopped => write!(f, "the server stopped"),
        }
    }
}

impl Error for AppendError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Append(e) => Some(e),
            Self::Read(e) => Some(e.as_ref()),
            Self::WorkUnitFolder { source, .. } => Some(source),
            Self::Claim(e) => Some(e),
            Self::WorkUnitDamaged { .. } | Self::Unclaimed { .. } | Self::Stopped => None,
        }
    }
}

/// What a projection publishes after each read: the offset that it folded
/// the log to, and the error of its last read, where it failed. It holds no
/// part of the log's state. Each publish replaces the one before, so a read that succeeds
/// clears the error. A new unit's projection publishes nothing until its
/// writer has loaded the unit's log and handed it over, and its channel
/// holds offset 0 until then.
#[derive(Clone, Debug)]
pub struct ProjectionStatus {
    pub offset: u64,
    pub error: Option<Arc<LogError>>,
}

impl ProjectionStatus {
    /// Says whether a waiter for `target` is done: the projection folded to
    /// `target`, or an error of its read is present.
    pub fn reached(&self, target: u64) -> bool {
        // An error ends every wait, whatever offset the waiter wants. The
        // writer writes only while no error is present, so an error that a
        // request meets came from a read of its own event or of a later one.
        // The writer's own wait meets an error of the read toward the synced
        // offset, and `wait_for_projection` then publishes the synced offset
        // again, which makes the projection read once more.
        self.error.is_some() || self.offset >= target
    }
}

/// A query to a projection and the oneshot of its answer.
pub struct QueryMessage<L: Folds> {
    pub query: L::Query,
    pub reply: oneshot::Sender<L::Answer>,
}

/// The write of an open log: the log's own append, which the caller built
/// from the event's kind.
pub type WriteFn<L> =
    Box<dyn FnOnce(OpenLog<L>) -> Result<(OpenLog<L>, RecordedEvent), LogError> + Send>;

/// The write of a checked event: the log's own append, built from the
/// answer to the check's query.
pub type CheckedWriteFn<L> = Box<
    dyn FnOnce(<L as Folds>::Answer, OpenLog<L>) -> Result<(OpenLog<L>, RecordedEvent), LogError>
        + Send,
>;

/// The write of one event, and where it is checked, the query whose answer
/// it gets. The writer sends the query once the projection has folded what
/// is synced, so the check reads the state that the write follows (ADR-5).
pub enum Write<L: Folds> {
    Unchecked(WriteFn<L>),
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "no append of the server is checked yet; the commands that check build it"
        )
    )]
    Checked {
        query: L::Query,
        write: CheckedWriteFn<L>,
    },
}

/// A message to a writer: the write, and the oneshot of its reply, the
/// event and the offset after it. A message whose caller left still runs
/// to its end, so a half-done write never meets the next one.
pub struct AppendMessage<L: Folds> {
    pub write: Write<L>,
    pub reply: oneshot::Sender<Result<(RecordedEvent, u64), AppendError>>,
}

/// A message to the unit starter: the name of the folder of the repository
/// that gets a new unit, what the caller knows of the unit's first event,
/// and the oneshot of its reply, the recorded first event. A message whose
/// caller left still runs to its end, as an append does.
pub struct StartWorkUnitMessage {
    pub repository: String,
    pub origin: Origin,
    pub reply: oneshot::Sender<Result<RecordedEvent, AppendError>>,
}

/// What a task of the logs leaves for the user. A new unit's load leaves
/// what it truncated, each file it found missing, and the error that damaged
/// the unit. A writer leaves `TruncateFailed` where a failed write left
/// bytes after `synced` in the log at `path`, and the truncation of those
/// bytes failed at the writer's last message and again at the stop, so the
/// next start reads them.
#[derive(Debug)]
pub enum LogWarning {
    TruncatedAtLoad(LogTruncation),
    MissingAtLoad(MissingFileInLog),
    DamagedAtLoad {
        work_unit: WorkUnitKey,
        error: LogError,
    },
    TruncateFailed {
        path: PathBuf,
        synced: u64,
        error: LogError,
    },
}

/// The warnings that a task of the logs leaves when it ends.
#[derive(Debug, Default)]
pub struct TaskWarnings(pub Vec<LogWarning>);

/// A task of the running logs panicked. It holds the panic's text, or a
/// fixed text where the panic carried none.
#[derive(Debug)]
pub struct Panicked(pub String);

impl fmt::Display for Panicked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Error for Panicked {}

/// A guard that each task of the logs holds: where it drops while its
/// thread panics, it sends a notice on its channel. The server's `run`
/// waits for that notice, and stops the server when it comes.
pub struct PanicGuard(pub mpsc::UnboundedSender<()>);

impl Drop for PanicGuard {
    fn drop(&mut self) {
        // tokio drops a task's future while the panic of its poll unwinds,
        // on the thread that polls it, so only a panic sends.
        if thread::panicking() {
            // A closed channel means that `run` no longer waits for a
            // notice, and the join of the close reads the panic from the
            // task's join error.
            self.0.send(()).ok();
        }
    }
}

/// The channels of a writer: its mailbox, the synced offset it publishes,
/// the projection's status and mailbox, and its guard.
pub struct WriterChannels<L: Folds> {
    pub appends: mpsc::UnboundedReceiver<AppendMessage<L>>,
    pub synced: watch::Sender<u64>,
    pub folded: watch::Receiver<ProjectionStatus>,
    pub queries: mpsc::UnboundedSender<QueryMessage<L>>,
    #[expect(
        dead_code,
        reason = "the guard acts only when it drops. The projection binds its own guard by name, and the writer keeps its guard in its channels"
    )]
    pub guard: PanicGuard,
}

/// The channels of a projection: the synced offset it follows, its
/// mailbox, the status it publishes, and its guard.
pub struct ProjectionChannels<L: Folds> {
    pub synced: watch::Receiver<u64>,
    pub queries: mpsc::UnboundedReceiver<QueryMessage<L>>,
    pub folded: watch::Sender<ProjectionStatus>,
    pub guard: PanicGuard,
}

/// Runs `f` on a blocking thread of tokio and returns its result, with the
/// panic of `f` resumed in the caller.
pub async fn run_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    // `spawn_blocking` reaches the runtime of the task that awaits it, a
    // process-wide service that changes no result, so no handle is passed.
    match tokio::task::spawn_blocking(f).await {
        Ok(t) => t,
        // Only a panic or a cancel gives a join error, and a cancel comes
        // only from a shutdown of the runtime, which also drops the task
        // that awaits this call. So `into_panic` meets a panic alone.
        Err(e) => panic::resume_unwind(e.into_panic()),
    }
}

/// Sends `q` to the projection whose mailbox is `queries` and returns its
/// answer. Fails with `Stopped` where the projection is gone.
pub async fn query<L: Folds>(
    queries: &mpsc::UnboundedSender<QueryMessage<L>>,
    q: L::Query,
) -> Result<L::Answer, AppendError> {
    let (reply, answer) = oneshot::channel();
    queries
        .send(QueryMessage { query: q, reply })
        .map_err(|_| AppendError::Stopped)?;
    answer.await.map_err(|_| AppendError::Stopped)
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

/// Joins every task of `tasks` and returns every task's warnings and every
/// panic's text.
pub async fn join_all_tasks(
    mut tasks: JoinSet<TaskWarnings>,
) -> (Vec<TaskWarnings>, Vec<Panicked>) {
    let (mut warnings, mut panics) = (Vec::new(), Vec::new());
    // `JoinSet::join_all` panics where a task panicked, so each task is
    // joined on its own and its panic kept.
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(w) => warnings.push(w),
            Err(e) if e.is_panic() => panics.push(Panicked(panic_text(&*e.into_panic()))),
            // A cancel comes only from a shutdown of the runtime, which
            // also drops this call.
            Err(_) => {}
        }
    }
    (warnings, panics)
}
