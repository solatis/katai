//! Where everything stands, built from the logs alone. The state is a
//! projection of the events: each log has a `Projection`, and `catch_up`
//! reads the lines after its offset and applies each event through
//! `apply`, which takes the state and one recorded event and returns the
//! state. The server's start is one call of `load_state`, which catches
//! each projection up from the first line of its log. A thread stands, as
//! `ThreadState::Standing`, once its log holds the event that starts it,
//! and the state keeps the id of that event.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::mem;
use std::path::{Path, PathBuf};

use crate::event::{Event, EventId, LineError, Log, Recorded, RootLog, ThreadLog};
use crate::folders::{
    CheckoutPath, FoldersError, ThreadKey, claim_thread_folder, list_threads, make_folder,
    root_log_place, thread_log_place, threads_folder,
};
use crate::log::{Cut, LogError, MissingFile, OpenLog, open_log, read_after};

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
    /// The thread's log could not be read. The error names the file, and
    /// for a line that cannot be read, the line and why.
    Damaged(LogError),
}

/// Where everything stands, built from the logs alone (ADR-5).
#[derive(Debug, Default)]
pub struct State {
    /// Each repository that was seen, by the name of its folder.
    pub repositories: BTreeMap<String, Repository>,
    /// Each thread that was started, or whose log cannot be read. A
    /// thread's folder whose log holds no thread started is no thread
    /// here.
    pub threads: BTreeMap<ThreadKey, ThreadState>,
}

/// Applies one recorded event to the state and returns the state. It
/// writes no file and sends nothing to a session or a page. In the program
/// only `catch_up` calls it, so that every event reaches the state from its
/// log on the disk (ADR-5).
fn apply(mut s: State, e: &Recorded) -> State {
    // The thread of an event is the one that its line names under `meta`,
    // and an event of the root log names none.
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

/// The projection of one log: where the log lies, which log it is, and how
/// far it has applied the log to the state.
#[derive(Debug)]
pub struct Projection<L> {
    place: PathBuf,
    log: L,
    /// The offset in bytes after the line feed of the last line that was
    /// applied, so that a read after it starts at a whole line.
    offset: u64,
    /// The number of lines before `offset`, so that a line that cannot be
    /// read is named by its line in the file.
    line_count: usize,
}

impl<L> Projection<L> {
    /// Returns the projection of the log `log` at `place` that has applied
    /// none of its lines yet.
    fn new(place: PathBuf, log: L) -> Self {
        Self {
            place,
            log,
            offset: 0,
            line_count: 0,
        }
    }
}

/// What `catch_up` gives beside the state: the projection moved past the
/// lines that it read and each file that an event of the lines names and
/// that is gone, or the error of the read.
pub type CaughtUp<L> = Result<(Projection<L>, Vec<MissingFile>), LogError>;

/// Reads the lines of the log of `p` after its offset and applies each
/// event to `s`, and returns the state with the projection moved past the
/// lines and each file that an event of the lines names and that is gone.
/// It is the one way an event reaches the state. Where the read fails, it
/// returns `s` unchanged beside the error.
pub fn catch_up<L: Log + Clone>(s: State, p: &Projection<L>) -> (State, CaughtUp<L>) {
    // The events are applied only once the whole read succeeded, so a log
    // with a line that cannot be read changes nothing in the state, and its
    // projection stays where it was.
    match read_after(&p.place, &p.log, p.offset, p.line_count) {
        Ok(read) => {
            let s = read.recorded.iter().fold(s, apply);
            let moved = Projection {
                place: p.place.clone(),
                log: p.log.clone(),
                offset: read.offset,
                line_count: read.line_count,
            };
            (s, Ok((moved, read.missing)))
        }
        Err(e) => (s, Err(e)),
    }
}

/// A log that is open for writes, with the projection that follows it.
/// Only `follow` makes one, so the two name the same log.
#[derive(Debug)]
pub struct FollowedLog<L> {
    projection: Projection<L>,
    log: OpenLog<L>,
}

/// Opens the log of the projection `p` for writes at the offset that `p`
/// reached, and returns the two together with the cut. Fails as
/// `open_log` does.
fn follow<L: Log + Clone>(p: Projection<L>) -> Result<(FollowedLog<L>, Option<Cut>), LogError> {
    let (log, cut) = open_log(&p.place, p.log.clone(), p.offset)?;
    Ok((FollowedLog { projection: p, log }, cut))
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

/// What `load_state` gives at the server's start: the state, each log with
/// its projection, and what the start has to say about what it found,
/// which its caller prints as warnings. Each log stays open for writes,
/// and its projection keeps its offset, so that the next event of a log is
/// read from where the last one ended.
#[derive(Debug)]
pub struct LoadedState {
    pub state: State,
    pub root: FollowedLog<RootLog>,
    /// The log of each thread that stands. A damaged thread has none, so
    /// it takes no event.
    pub threads: BTreeMap<ThreadKey, FollowedLog<ThreadLog>>,
    pub cuts: Vec<CutLog>,
    pub missing: Vec<MissingFileOf>,
    /// Each thread's folder that holds no started thread: it has no log,
    /// or a log without a thread started, as after a crash at its first
    /// event.
    pub folders_without_thread: Vec<ThreadKey>,
}

/// What the look into one thread's folder found.
#[derive(Debug)]
enum ThreadLogRead {
    /// The folder holds no log.
    NoLog,
    /// The projection of the log, which has read none of its lines yet.
    Present(Projection<ThreadLog>),
}

/// Looks whether the log of the thread `t` is there. It makes no log, so a
/// folder that was claimed before a crash stays as it is.
fn read_thread_log(data_folder: &Path, t: &ThreadKey) -> ThreadLogRead {
    let place = thread_log_place(data_folder, t);
    match place.try_exists() {
        Ok(false) => ThreadLogRead::NoLog,
        // A place that the disk refuses to look at counts as a log that is
        // there, and the read of its lines then fails and says why.
        Ok(true) | Err(_) => ThreadLogRead::Present(Projection::new(place, ThreadLog(t.clone()))),
    }
}

/// Adds what the open of the log at `place` cut and what the read of it
/// found missing to what the start reports.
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
    // We read the thread's log into the state and only then open it for
    // writes, so that the cut of an unfinished end drops only what the
    // projection did not apply.
    //
    // 1. We catch the log's projection up. A folder without a log holds no
    //    thread yet, and the start reports it.
    // 2. We sort the outcome of the read. A newer version ends the start,
    //    and any other failure damages this thread alone.
    // 3. We open the log for writes at the projection's offset, report its
    //    cut and its missing files, and keep it open where its thread
    //    stands.

    // 1. catch the projection up
    let unread = match read {
        ThreadLogRead::NoLog => {
            l.folders_without_thread.push(t);
            return Ok(l);
        }
        ThreadLogRead::Present(p) => p,
    };
    let place = unread.place.clone();
    let (state, caught_up) = catch_up(mem::take(&mut l.state), &unread);
    l.state = state;

    // 2. sort the outcome of the read
    let (moved, missing) = match caught_up {
        Ok(read) => read,
        // This program would show the thread of a newer katai wrong.
        Err(
            source @ LogError::UnreadableLine {
                source: LineError::NewerVersion { .. },
                ..
            },
        ) => return Err(StateError::NewerVersion { thread: t, source }),
        // An unknown kind and a version below the first damage the thread
        // as well. ADR-5 stops a start only for a newer version of a kind,
        // and says why there.
        Err(e) => {
            l.state.threads.insert(t, ThreadState::Damaged(e));
            return Ok(l);
        }
    };

    // 3. open for writes and keep where the thread stands
    match follow(moved) {
        // A log that cannot be cut or opened damages its thread, which then
        // takes no event. The files that its read found missing are still
        // reported.
        Err(e) => {
            report_log(&mut l, &place, None, missing);
            l.state.threads.insert(t, ThreadState::Damaged(e));
        }
        Ok((followed, cut)) => {
            report_log(&mut l, &place, cut, missing);
            // The log stays open where its thread now stands. A log whose
            // events start no thread, as one that was cut back to nothing,
            // is closed, and the start reports its folder.
            if matches!(l.state.threads.get(&t), Some(ThreadState::Standing(_))) {
                l.threads.insert(t, followed);
            } else {
                l.folders_without_thread.push(t);
            }
        }
    }
    Ok(l)
}

/// Builds the state from every log of the data folder, and returns it with
/// the root log and the log of each thread that stands, each open for
/// writes with its projection. A thread whose log cannot be read is damaged
/// in the state, and the others are read. A call writes only the data
/// folder and a first, empty root log where they are missing, and the cut
/// of each unfinished end, so a second call on the same files writes
/// nothing.
///
/// Fails with `RootLog` where the root log cannot be read or opened for
/// writes. Fails with `NewerVersion` where a thread's log has a line that
/// cannot be read, and the first such line names a version of its kind
/// that only a newer katai knows. Fails with `Folders` where the threads
/// cannot be listed.
pub fn load_state(data_folder: &Path) -> Result<LoadedState, StateError> {
    // We catch the projection of each log up from its first line, and only
    // then open the log for writes, so that the cut of an unfinished end
    // drops only what no projection applied.
    //
    // 1. We catch the root log's projection up. A line that cannot be read
    //    there ends the call, as ADR-5 rules for that log.
    // 2. We open the root log for writes at the projection's offset, which
    //    cuts an unfinished end. The first start of a user finds no data
    //    folder, so we make it first, and the log is the first file in it.
    // 3. We list the folders of the threads.
    // 4. We catch each thread's projection up, and open its log for writes
    //    where its thread stands. No log refers to an event of another, so
    //    the order of the threads changes nothing.

    // 1. the root log's projection
    let root_log_error = |source| StateError::RootLog { source };
    let (state, caught_up) = catch_up(
        State::default(),
        &Projection::new(root_log_place(data_folder), RootLog),
    );
    let (projection, missing) = caught_up.map_err(root_log_error)?;

    // 2. open the root log for writes
    make_folder(data_folder).map_err(|e| root_log_error(LogError::Folders(e)))?;
    let (root, cut) = follow(projection).map_err(root_log_error)?;
    let root_place = root.log.place().to_path_buf();
    let mut loaded = LoadedState {
        state,
        root,
        threads: BTreeMap::new(),
        cuts: Vec::new(),
        missing: Vec::new(),
        folders_without_thread: Vec::new(),
    };
    report_log(&mut loaded, &root_place, cut, missing);

    // 3. list the threads
    let threads = list_threads(data_folder).map_err(StateError::Folders)?;

    // 4. each thread's projection and log
    threads.into_iter().try_fold(loaded, |l, t| {
        let read = read_thread_log(data_folder, &t);
        with_thread(l, t, read)
    })
}
