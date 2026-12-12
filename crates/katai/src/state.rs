//! Where everything stands, built from the logs alone. The state is a
//! projection of the events: `apply` takes the state and one recorded
//! event and returns the state. A start is one call of `load_state`,
//! which the server makes when it starts. A thread stands where its log
//! was read and holds the event that starts it. The state keeps the id of
//! that event.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::mem;
use std::path::{Path, PathBuf};

use crate::event::{Event, EventId, LineError, Recorded, RootLog, ThreadLog};
use crate::folders::{
    CheckoutPath, FoldersError, ThreadKey, claim_thread_folder, list_threads, thread_log_place,
    threads_folder,
};
use crate::log::{Cut, LogError, MissingFile, OpenLog, Opened, open_root_log, open_thread_log};

#[cfg(test)]
mod tests;

/// A repository as its latest event names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    pub checkout: CheckoutPath,
    pub remote: Option<String>,
}

/// A thread that stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    /// The id of the event that started it.
    pub started: EventId,
}

/// A thread in the state. A damaged thread takes no command, and the
/// others are served (ADR-5).
#[derive(Debug)]
pub enum ThreadState {
    Standing(Thread),
    /// The thread's log could not be opened. The error names the file,
    /// and for a line that cannot be read, the line and why.
    Damaged(LogError),
}

/// Where everything stands, built from the logs alone (ADR-5).
#[derive(Debug, Default)]
pub struct State {
    /// Each repository that was seen, by the name of its folder.
    pub repositories: BTreeMap<String, Repository>,
    /// Each thread that was started, or whose log cannot be opened. A
    /// thread's folder whose log holds no thread started is no thread
    /// here.
    pub threads: BTreeMap<ThreadKey, ThreadState>,
}

/// Applies one recorded event to the state and returns the state. It
/// writes no file and sends nothing to a session or a page. The read of the logs and a new event both go through it
/// (ADR-5).
pub fn apply(mut s: State, e: &Recorded) -> State {
    // The thread of an event is the one that its line names under `meta`,
    // and an event of the log without a thread names none.
    match (&e.meta.thread, &e.event) {
        // Only the first event that starts a thread counts. A second one in
        // the same log changes nothing, so the id that a thread holds never
        // changes.
        (Some(t), Event::ThreadStarted(_)) => {
            s.threads
                .entry(t.clone())
                .or_insert(ThreadState::Standing(Thread { started: e.id }));
        }
        // A repository that is seen again replaces what the state held of
        // it, so its latest path and remote count.
        (None, Event::RepositorySeen(r)) => {
            s.repositories.insert(
                r.repository.clone(),
                Repository {
                    checkout: r.checkout.clone(),
                    remote: r.remote.clone(),
                },
            );
        }
        // An event of a thread's kind that names no thread cannot come
        // here, and neither can an event of the other log's kind that names
        // one, because the read of a log refuses such a line and the
        // compiler refuses such a write. The case names each such pair and
        // leaves the state as it is, so that a new kind does not compile
        // until it has a case.
        (None, Event::ThreadStarted(_)) | (Some(_), Event::RepositorySeen(_)) => {}
    }
    s
}

/// Returns the number that the next thread of `repository` asks for: one
/// more than the highest that the state knows, standing or damaged, and 1
/// for a repository without a thread.
pub fn next_thread_number(s: &State, repository: &str) -> u32 {
    s.threads
        .keys()
        .filter(|t| t.repository == repository)
        .map(|t| t.number)
        .max()
        // The addition stops at the highest number there is, and the claim
        // of the folder then fails with `NoThreadNumberLeft`.
        .map_or(1, |highest| highest.saturating_add(1))
}

/// What failed at a start, or at the claim of a thread's number.
#[derive(Debug)]
pub enum StateError {
    /// The log without a thread could not be opened, or holds a line that
    /// cannot be read.
    RootLog { source: LogError },
    /// A thread's log holds an event in a version that a newer katai
    /// wrote. The source names the file and the line.
    NewerVersion { thread: ThreadKey, source: LogError },
    /// The folders code failed. It could not list the threads, or it
    /// could not claim a thread's folder.
    Folders(FoldersError),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RootLog { source } => {
                write!(f, "cannot read the log that has no thread: {source}")
            }
            Self::NewerVersion { thread, source } => write!(
                f,
                "a newer katai wrote the log of thread {} of {}: {source}",
                thread.number, thread.repository
            ),
            Self::Folders(e) => write!(f, "{e}"),
        }
    }
}

impl Error for StateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::RootLog { source } | Self::NewerVersion { source, .. } => Some(source),
            Self::Folders(e) => Some(e),
        }
    }
}

/// Takes the number of a new thread of `repository` by making its folder,
/// and returns the thread's key, whose folder `thread_folder` names. A
/// folder that is already there keeps its number. That holds also for a
/// folder that the state does not know, which a claim leaves when the
/// program ends before the thread's first event. Fails with `Folders`, as
/// `claim_thread_folder` does.
pub fn claim_thread(
    data_folder: &Path,
    s: &State,
    repository: &str,
) -> Result<ThreadKey, StateError> {
    let (number, _) = claim_thread_folder(
        &threads_folder(data_folder, repository),
        next_thread_number(s, repository),
    )
    .map_err(StateError::Folders)?;
    Ok(ThreadKey {
        repository: repository.to_owned(),
        number,
    })
}

/// An end without a line feed that a start cut out of a log.
#[derive(Debug)]
pub struct CutLog {
    pub place: PathBuf,
    pub cut: Cut,
}

/// A file that an event of a log names and that is gone.
#[derive(Debug)]
pub struct MissingFileOf {
    pub place: PathBuf,
    pub file: MissingFile,
}

/// What a start gives: the state, each open log for its next event, and
/// what the start has to say about what it found, which its caller prints
/// as warnings. The logs stay open, so that the next event of a thread
/// needs no second read of its log.
#[derive(Debug)]
pub struct LoadedState {
    pub state: State,
    pub root_log: OpenLog<RootLog>,
    /// The log of each thread that stands. A damaged thread has none, so
    /// it takes no event.
    pub thread_logs: BTreeMap<ThreadKey, OpenLog<ThreadLog>>,
    pub cuts: Vec<CutLog>,
    pub missing: Vec<MissingFileOf>,
    /// Each thread's folder that holds no started thread: it has no log,
    /// or a log without a thread started, as after a crash at its first
    /// event.
    pub folders_without_thread: Vec<ThreadKey>,
}

/// What the read of one thread's folder found.
#[derive(Debug)]
enum ThreadLogRead {
    /// The folder holds no log.
    NoLog,
    /// The log could not be looked at or opened.
    Failed(LogError),
    Opened(Opened<ThreadLog>),
}

/// Looks for the log of the thread `t` and opens it where it is there. It
/// makes no log, so a folder that was claimed before a crash stays as it
/// is.
fn read_thread_log(data_folder: &Path, t: &ThreadKey) -> ThreadLogRead {
    let place = thread_log_place(data_folder, t);
    match place.try_exists() {
        Ok(false) => ThreadLogRead::NoLog,
        Ok(true) => match open_thread_log(data_folder, t) {
            Ok(opened) => ThreadLogRead::Opened(opened),
            Err(e) => ThreadLogRead::Failed(e),
        },
        // A place that the disk refuses to look at counts as a log that
        // could not be opened.
        Err(source) => ThreadLogRead::Failed(LogError::NotOpened { place, source }),
    }
}

/// Adds what the open of the log at `place` cut and found missing to what
/// the start reports.
fn report_log(l: &mut LoadedState, place: &Path, cut: Option<Cut>, missing: Vec<MissingFile>) {
    l.cuts.extend(cut.map(|cut| CutLog {
        place: place.to_path_buf(),
        cut,
    }));
    l.missing
        .extend(missing.into_iter().map(|file| MissingFileOf {
            place: place.to_path_buf(),
            file,
        }));
}

/// Takes what the read of the thread `t` found into what the start has
/// built so far. Fails with `NewerVersion`.
fn with_thread(
    mut l: LoadedState,
    t: ThreadKey,
    read: ThreadLogRead,
) -> Result<LoadedState, StateError> {
    match read {
        // The folder holds no thread yet, and the start reports it.
        ThreadLogRead::NoLog => l.folders_without_thread.push(t),
        // A log of a newer katai ends the start, because this program
        // would show the thread wrong. An older version is a failure like
        // any other.
        ThreadLogRead::Failed(
            source @ LogError::UnreadableLine {
                source: LineError::NewerVersion { .. },
                ..
            },
        ) => return Err(StateError::NewerVersion { thread: t, source }),
        // Any other failure damages this thread alone. None of the log's
        // events is applied, so the thread never shows as standing at an
        // older moment. An unknown kind is such a failure too. ADR-5 stops
        // a start for a newer version alone, and one line of an unknown
        // kind would otherwise stop every thread.
        ThreadLogRead::Failed(e) => {
            l.state.threads.insert(t, ThreadState::Damaged(e));
        }
        ThreadLogRead::Opened(opened) => {
            l.state = opened.recorded.iter().fold(mem::take(&mut l.state), apply);
            report_log(&mut l, opened.log.place(), opened.cut, opened.missing);
            // The log stays open where its thread now stands. A log whose
            // events start no thread, as one that was cut back to nothing,
            // is closed, and the start reports its folder.
            if matches!(l.state.threads.get(&t), Some(ThreadState::Standing(_))) {
                l.thread_logs.insert(t, opened.log);
            } else {
                l.folders_without_thread.push(t);
            }
        }
    }
    Ok(l)
}

/// Builds the state from every log of the data folder, and returns it with
/// the open log without a thread and the open log of each thread that
/// stands. A thread whose log cannot be opened is damaged in the state,
/// and the others are read. A call writes only a first, empty log without
/// a thread and the cut of each unfinished end, so a second call on the
/// same files writes nothing.
///
/// Fails with `RootLog` where the log without a thread cannot be opened or
/// read. Fails with `NewerVersion` where a thread's log has a line that
/// cannot be read, and the first such line names a version of its kind
/// that only a newer katai knows. Fails with `Folders` where the threads
/// cannot be listed.
pub fn load_state(data_folder: &Path) -> Result<LoadedState, StateError> {
    // We read the logs one after another and apply each event through
    // `apply`, the function that also applies a new event.
    //
    // 1. We open the log without a thread and apply its events. A line
    //    that cannot be read there ends the call, as ADR-5 rules for that
    //    log. An unfinished end after lines that all read is cut and
    //    reported.
    // 2. We list the folders of the threads.
    // 3. We open each thread's log and apply its events in the order of
    //    their lines, and keep the log open where its thread stands. No
    //    log refers to an event of another, so the order of the threads
    //    changes nothing.

    // 1. the log without a thread
    let root = open_root_log(data_folder).map_err(|source| StateError::RootLog { source })?;
    let root_place = root.log.place().to_path_buf();
    let mut loaded = LoadedState {
        state: root.recorded.iter().fold(State::default(), apply),
        root_log: root.log,
        thread_logs: BTreeMap::new(),
        cuts: Vec::new(),
        missing: Vec::new(),
        folders_without_thread: Vec::new(),
    };
    report_log(&mut loaded, &root_place, root.cut, root.missing);

    // 2. list the threads
    let threads = list_threads(data_folder).map_err(StateError::Folders)?;

    // 3. each thread's log
    threads.into_iter().try_fold(loaded, |l, t| {
        let read = read_thread_log(data_folder, &t);
        with_thread(l, t, read)
    })
}
