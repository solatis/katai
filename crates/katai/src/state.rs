//! The state says where everything stands, and the program builds it from
//! the logs alone. Each log has a `LogCursor` and a state of its own: the
//! root log folds into the repositories, and a thread's log into its
//! thread, and no log reads the state of another (ADR-5). `catch_up` reads
//! the lines after the cursor's offset and applies each event through its
//! log's `Folds::apply`, and `Folds::answer` answers a query on the state with a
//! copy of only what it asks. The server's start is one call of
//! `load_logs`, which catches each log up from its first line and opens it
//! for writes. `load_thread` does this for one thread, at the start and at
//! a thread's first event in a running server, before that event is
//! written.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::event::{Event, EventId, LineError, Log, RecordedEvent, RootLog, ThreadLog};
use crate::folders::{
    CheckoutPath, FoldersError, ThreadKey, claim_thread_folder, list_threads, make_folder,
    root_log_path, thread_log_path, threads_folder,
};
use crate::log::{LogError, MissingFile, OpenLog, Truncation, open_log, read_after};

#[cfg(test)]
pub(crate) mod tests;

/// A repository as its latest event names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    pub checkout: CheckoutPath,
    pub remote: Option<String>,
}

/// A thread whose log holds the event that started it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    /// The id of the event that started it.
    pub started: EventId,
}

/// The repositories that the root log names, by the name of each
/// repository's folder.
pub type Repositories = BTreeMap<String, Repository>;

/// A log whose events fold into a state of its own, which only its
/// projection holds and which a query reads.
pub trait Folds: Log + Clone + Send + Sync + 'static {
    /// The state of the log's events.
    type State: fmt::Debug + Send + 'static;
    /// A question that the projection answers on the state.
    type Query: Send + 'static;
    /// The answer to a query: a copy of only what it asks.
    type Answer: Send + 'static;

    /// Applies one recorded event of the log to `s` and returns it. It
    /// writes no file and sends nothing. In the program only `catch_up`
    /// calls it, so that every event reaches the state from its log on the
    /// disk (ADR-5).
    fn apply(s: Self::State, e: &RecordedEvent) -> Self::State;

    /// Answers `q` on `s` with a copy of only what it asks.
    fn answer(s: &Self::State, q: &Self::Query) -> Self::Answer;
}

/// What a check before a write of the root log asks.
#[derive(Debug)]
pub enum RootQuery {
    /// The repository of this folder's name, as the latest event names it.
    Repository(String),
}

/// What a check before a write of a thread's log asks.
#[derive(Debug)]
pub enum ThreadQuery {
    /// The thread, where an event started it.
    Started,
}

impl Folds for RootLog {
    type State = Repositories;
    type Query = RootQuery;
    type Answer = Option<Repository>;

    fn apply(mut s: Repositories, e: &RecordedEvent) -> Repositories {
        match &e.event {
            // A repository that is seen again replaces what the state held
            // of it, so its latest path and remote count.
            Event::RepositorySeen(r) => {
                s.insert(
                    r.repository.clone(),
                    Repository {
                        checkout: r.checkout.clone(),
                        remote: r.remote.clone(),
                    },
                );
            }
            // An event of a thread's kind cannot come here, because the read
            // of the root log refuses such a line and the compiler refuses
            // such a write. The case leaves the state as it is, so that a
            // new kind does not compile until it has a case.
            Event::ThreadStarted(_) => {}
        }
        s
    }

    fn answer(s: &Repositories, q: &RootQuery) -> Option<Repository> {
        match q {
            RootQuery::Repository(name) => s.get(name).cloned(),
        }
    }
}

impl Folds for ThreadLog {
    type State = Option<Thread>;
    type Query = ThreadQuery;
    type Answer = Option<Thread>;

    fn apply(s: Option<Thread>, e: &RecordedEvent) -> Option<Thread> {
        match &e.event {
            // Only the first event that starts the thread counts. A second
            // one changes nothing, so the id that a thread holds never
            // changes.
            Event::ThreadStarted(_) => s.or(Some(Thread { started: e.id })),
            // An event of the root log's kind cannot come here, because the
            // read of a thread's log refuses such a line and the compiler
            // refuses such a write. The case leaves the state as it is, so
            // that a new kind does not compile until it has a case.
            Event::RepositorySeen(_) => s,
        }
    }

    fn answer(s: &Option<Thread>, q: &ThreadQuery) -> Option<Thread> {
        match q {
            ThreadQuery::Started => s.clone(),
        }
    }
}

/// Returns the number that the next thread of `repository` asks for: one
/// more than the highest of the `known` threads, the usable ones and the
/// damaged ones, and 1 for a repository without a thread.
pub fn next_thread_number<'a>(
    known: impl IntoIterator<Item = &'a ThreadKey>,
    repository: &str,
) -> u32 {
    known
        .into_iter()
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
    /// The root log could not be read or opened for writes, or holds a
    /// line that cannot be read.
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
                write!(f, "cannot read the root log: {source}")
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
/// and returns the thread's key, whose folder `thread_folder` names. The
/// number starts after the highest of the `known` threads, and the claim
/// skips a number whose folder is already there. That holds also for a
/// folder that no known thread names, which a claim leaves when the program
/// ends before the thread's first event. Fails with `Folders`, as
/// `claim_thread_folder` does.
pub fn claim_thread<'a>(
    data_folder: &Path,
    known: impl IntoIterator<Item = &'a ThreadKey>,
    repository: &str,
) -> Result<ThreadKey, StateError> {
    // The claim also returns the folder that it made, which `thread_folder`
    // gives again from the key.
    let (number, _) = claim_thread_folder(
        &threads_folder(data_folder, repository),
        next_thread_number(known, repository),
    )
    .map_err(StateError::Folders)?;
    Ok(ThreadKey {
        repository: repository.to_owned(),
        number,
    })
}

/// A reader's position in one log: where the log lies, which log it is,
/// and how far a state has applied the log.
#[derive(Debug)]
pub struct LogCursor<L> {
    path: PathBuf,
    log: L,
    /// The offset in bytes after the line feed of the last line that was
    /// applied, so that a read after it starts at a whole line.
    offset: u64,
    /// The number of lines before `offset`, so that a line that cannot be
    /// read is named by its line in the file.
    line_count: usize,
}

impl<L> LogCursor<L> {
    /// Returns the cursor of the log `log` at `path` that has applied none
    /// of its lines yet.
    pub(crate) fn new(path: PathBuf, log: L) -> Self {
        Self {
            path,
            log,
            offset: 0,
            line_count: 0,
        }
    }

    /// Returns the offset after the last line that the cursor applied.
    pub(crate) fn offset(&self) -> u64 {
        self.offset
    }
}

/// What `catch_up` gives beside the state: the cursor moved past the lines
/// that it read and each file that an event of the lines names and that is
/// gone, or the error of the read.
pub type CatchUpResult<L> = Result<(LogCursor<L>, Vec<MissingFile>), LogError>;

/// Reads the lines of the log of `c` after its offset and applies each
/// event to `s`, and returns the state with the cursor moved past the lines
/// and each file that an event of the lines names and that is gone. It is
/// the one way an event reaches a state. Where the read fails, it returns
/// `s` unchanged beside the error.
pub fn catch_up<L: Folds>(s: L::State, c: &LogCursor<L>) -> (L::State, CatchUpResult<L>) {
    // The events are applied only once the whole read succeeded, so a log
    // with a line that cannot be read changes nothing in the state, and its
    // cursor stays where it was.
    match read_after(&c.path, &c.log, c.offset, c.line_count) {
        Ok(read) => {
            let s = read.events.iter().fold(s, L::apply);
            let moved = LogCursor {
                path: c.path.clone(),
                log: c.log.clone(),
                offset: read.offset,
                line_count: read.line_count,
            };
            (s, Ok((moved, read.missing)))
        }
        Err(e) => (s, Err(e)),
    }
}

/// A log as a load leaves it: its cursor, the state that the cursor's
/// reads built, and the log open for writes at the cursor's offset.
#[derive(Debug)]
pub struct LoadedLog<L: Folds> {
    pub cursor: LogCursor<L>,
    pub state: L::State,
    pub open: OpenLog<L>,
}

/// Opens the log of the cursor `c` for writes at the offset that `c`
/// reached, and returns it with `c` and its state `s`, and with what the
/// open truncated after that offset, or `None` where nothing followed it.
/// Fails as `open_log` does.
pub(crate) fn open_caught_up<L: Folds>(
    c: LogCursor<L>,
    s: L::State,
) -> Result<(LoadedLog<L>, Option<Truncation>), LogError> {
    let (open, truncation) = open_log(&c.path, c.log.clone(), c.offset)?;
    Ok((
        LoadedLog {
            cursor: c,
            state: s,
            open,
        },
        truncation,
    ))
}

/// An end without a line feed that the open of a log truncated, at a
/// start or at a thread's first event in a running server, with the log it
/// was truncated off.
#[derive(Debug)]
pub struct LogTruncation {
    pub path: PathBuf,
    pub truncation: Truncation,
}

/// A file that an event of a log names and that a start or a thread's
/// first event found gone.
#[derive(Debug)]
pub struct MissingFileInLog {
    pub log_path: PathBuf,
    pub file: MissingFile,
}

/// Pairs the truncation `t` that the open of the log at `path` made with
/// that path, where there is one.
fn attach_log_path(path: &Path, t: Option<Truncation>) -> Option<LogTruncation> {
    t.map(|truncation| LogTruncation {
        path: path.to_path_buf(),
        truncation,
    })
}

/// Returns each file of `missing` as a file of the log at `path`.
fn missing_at(path: &Path, missing: Vec<MissingFile>) -> Vec<MissingFileInLog> {
    missing
        .into_iter()
        .map(|file| MissingFileInLog {
            log_path: path.to_path_buf(),
            file,
        })
        .collect()
}

/// The status of a thread as the start or the running server holds it:
/// usable, with what it holds, or damaged, with the error that damaged it.
/// A damaged thread takes no command (ADR-5). At the start a usable thread
/// holds its loaded log, whose events started it. While the server runs, a
/// usable thread holds the handles of its log's tasks. Its log may then
/// hold no event that starts it, as after a claim or a first event that
/// failed.
#[derive(Debug)]
pub enum ThreadStatus<T> {
    Ok(T),
    /// The error names the file, and for a line that cannot be read, the
    /// line and why.
    Damaged(LogError),
}

/// Every log as the start leaves it. `run` hands each to its tasks.
#[derive(Debug)]
pub struct LoadedLogs {
    pub root: LoadedLog<RootLog>,
    /// Each thread that was started, or whose log cannot be read. A
    /// thread's folder whose log holds no thread started is no thread
    /// here.
    pub threads: BTreeMap<ThreadKey, ThreadStatus<LoadedLog<ThreadLog>>>,
}

/// What a start found that the user should know: each end that it
/// truncated, each file that an event names and that is gone, and each
/// thread's folder that holds no started thread. Only the server's start
/// reads it, once, to print its warnings. The first append makes it stale,
/// so it stays apart from the logs that the server runs on.
#[derive(Debug, Default)]
pub struct StartReport {
    pub truncations: Vec<LogTruncation>,
    pub missing: Vec<MissingFileInLog>,
    /// Each thread's folder that has no log, or a log whose events start no
    /// thread, as after a crash at its first event.
    pub folders_without_thread: Vec<ThreadKey>,
}

/// A log that a load caught up and opened, with what the load reports: the
/// truncation of an end without a line feed, and the files that its events
/// name and that are gone. `load_thread` gives it to the start and to the
/// writer of a new thread's log, so a thread's log loads one way.
#[derive(Debug)]
pub struct LogLoad<L: Folds> {
    pub log: LoadedLog<L>,
    pub truncation: Option<LogTruncation>,
    pub missing: Vec<MissingFileInLog>,
}

/// A load that could not read, truncate or open its log: the error, and
/// the missing files of a read that succeeded before it failed.
#[derive(Debug)]
pub struct LogLoadError {
    pub error: LogError,
    pub missing: Vec<MissingFileInLog>,
}

/// What `load_thread` found in a thread's folder.
#[derive(Debug)]
pub enum ThreadLoad {
    /// The folder holds no log, as after a claim.
    NoLog,
    /// The log, caught up and open. Its state is `None` where its lines
    /// start no thread.
    Loaded(LogLoad<ThreadLog>),
    /// The read, the truncation or the open failed.
    Failed(LogLoadError),
}

/// Looks for the log of the thread `t` in `data_folder`, catches it up from
/// its first line and opens it at its end. The start and the load of a new
/// thread in a running server call it, so both load a thread's log one way.
/// It makes no log, so a folder that was claimed before a crash stays as it
/// is.
pub fn load_thread(data_folder: &Path, t: &ThreadKey) -> ThreadLoad {
    // We read the thread's log into its state and only then open it for
    // writes, so that the truncation of an unfinished end drops only what
    // the state did not apply.
    //
    // 1. We look whether the log is there.
    // 2. We catch a cursor of the log up from its first line.
    // 3. We open the log for writes at the cursor's offset.

    // 1. look for the log
    let path = thread_log_path(data_folder, t);
    // A path that the disk refuses to look at counts as a log that is
    // there, and the read of its lines then fails and says why.
    if let Ok(false) = path.try_exists() {
        return ThreadLoad::NoLog;
    }

    // 2. catch the cursor up
    let unread = LogCursor::new(path.clone(), ThreadLog(t.clone()));
    let (state, caught_up) = catch_up(None, &unread);
    let (moved, missing) = match caught_up {
        Ok(read) => read,
        // A read that fails reports no missing file, because the read did
        // not finish.
        Err(error) => {
            return ThreadLoad::Failed(LogLoadError {
                error,
                missing: Vec::new(),
            });
        }
    };
    let missing = missing_at(&path, missing);

    // 3. open for writes
    // A failed open still reports the missing files that the read found.
    match open_caught_up(moved, state) {
        Ok((log, truncation)) => ThreadLoad::Loaded(LogLoad {
            log,
            truncation: attach_log_path(&path, truncation),
            missing,
        }),
        Err(error) => ThreadLoad::Failed(LogLoadError { error, missing }),
    }
}

/// Takes what the load of the thread `t` found into what the start of
/// `data_folder` has built so far, the logs `l` and the report `r`. Fails
/// with `NewerVersion`.
fn with_thread(
    data_folder: &Path,
    (mut l, mut r): (LoadedLogs, StartReport),
    t: ThreadKey,
) -> Result<(LoadedLogs, StartReport), StateError> {
    // We load the thread's log and sort what the load found by the start's
    // rule: which thread is started, which is damaged, which stops the
    // start, and what the start reports.
    //
    // 1. We load the log through `load_thread`, which catches it up and
    //    opens it.
    // 2. We sort the outcome. A newer version ends the start, any other
    //    failure damages this thread alone, and a folder whose log starts
    //    no thread is reported.
    // 3. We report the truncation and the missing files of the log.

    // 1. load the log
    let found = load_thread(data_folder, &t);

    // 2. sort the outcome
    let (truncation, missing) = match found {
        ThreadLoad::NoLog => {
            r.folders_without_thread.push(t);
            return Ok((l, r));
        }
        // This program would show the thread of a newer katai wrong.
        ThreadLoad::Failed(LogLoadError {
            error:
                source @ LogError::UnreadableLine {
                    source: LineError::NewerVersion { .. },
                    ..
                },
            ..
        }) => return Err(StateError::NewerVersion { thread: t, source }),
        // An unknown kind, a version below the first, or a log that cannot
        // be read, truncated or opened. ADR-5 stops a start only for a newer
        // version of a kind, so that the user runs the newer katai, which
        // reads the thread.
        ThreadLoad::Failed(LogLoadError { error, missing }) => {
            l.threads.insert(t, ThreadStatus::Damaged(error));
            // The files that a read found missing are still reported.
            (None, missing)
        }
        // A log whose events start no thread, as one that was truncated to
        // nothing, is closed when this arm drops it, and the start reports
        // its folder.
        ThreadLoad::Loaded(LogLoad {
            log,
            truncation,
            missing,
        }) => {
            if log.state.is_some() {
                l.threads.insert(t, ThreadStatus::Ok(log));
            } else {
                r.folders_without_thread.push(t);
            }
            (truncation, missing)
        }
    };

    // 3. report the truncation and the missing files
    r.truncations.extend(truncation);
    r.missing.extend(missing);
    Ok((l, r))
}

/// Loads every log of the data folder, and returns the root log and each
/// thread's log, each caught up and open for writes, with the report of
/// what the start found. A thread whose log cannot be read is damaged, and
/// the others are read. A call writes only the data folder and a first,
/// empty root log where they are missing, and truncates each unfinished
/// end, so a second call on the same files writes nothing.
///
/// Fails with `RootLog` where the root log cannot be read or opened for
/// writes, or the data folder that holds it cannot be made. Fails with
/// `NewerVersion` where a thread's log has a line that
/// cannot be read, and the first such line names a version of its kind
/// that only a newer katai knows. Fails with `Folders` where the threads
/// cannot be listed.
pub fn load_logs(data_folder: &Path) -> Result<(LoadedLogs, StartReport), StateError> {
    // We catch a cursor of each log up from its first line, and only then
    // open the log for writes, so that the truncation of an unfinished end
    // drops only what no state applied.
    //
    // 1. We catch the root log's cursor up. A line that cannot be read there
    //    ends the call, as ADR-5 rules for that log. A root log that is not
    //    there reads as one without lines, so the read can come before its
    //    folder is made.
    // 2. We open the root log for writes at the cursor's offset, which
    //    truncates an unfinished end. The first start of a user finds no
    //    data folder, so we make it first, and the log is the first file in
    //    it.
    // 3. We list the folders of the threads.
    // 4. We load each thread's log through `with_thread`. No log refers to
    //    an event of another, so the order of the threads changes nothing.

    // 1. the root log's cursor
    let root_log_error = |source| StateError::RootLog { source };
    let path = root_log_path(data_folder);
    let (state, caught_up) = catch_up(Repositories::new(), &LogCursor::new(path.clone(), RootLog));
    let (cursor, missing) = caught_up.map_err(root_log_error)?;

    // 2. open the root log for writes
    make_folder(data_folder).map_err(|e| root_log_error(LogError::Folders(e)))?;
    let (root, truncation) = open_caught_up(cursor, state).map_err(root_log_error)?;
    let report = StartReport {
        truncations: attach_log_path(&path, truncation).into_iter().collect(),
        missing: missing_at(&path, missing),
        folders_without_thread: Vec::new(),
    };
    let loaded = LoadedLogs {
        root,
        threads: BTreeMap::new(),
    };

    // 3. list the threads
    let threads = list_threads(data_folder).map_err(StateError::Folders)?;

    // 4. load each thread's log
    threads
        .into_iter()
        .try_fold((loaded, report), |l, t| with_thread(data_folder, l, t))
}
