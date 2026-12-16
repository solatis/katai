//! `katai serve`: the start of the server, which takes the data folder's
//! lock, reads the logs and binds the listener, and the run of the
//! listener until the user stops it or a task of a log panics. One server
//! serves one data folder (ADR-7, ADR-17).

use std::error::Error;
use std::fmt;
use std::future::Future;
use std::io;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::folders::{
    FoldersError, HeldLock, KataiFolders, ThreadKey, folder_of, lock_without_wait,
    server_record_place, thread_folder, write_whole,
};
use crate::log::{KATAI_VERSION, LogError};
use crate::running::messages::{LogWarning, Panicked, TaskWarnings, join_all_tasks};
use crate::running::{RunningLogs, start_running};
use crate::settings::{Settings, SettingsError, read_settings};
use crate::state::{
    CutLog, LoadedLogs, MissingFileOf, StartReport, StateError, ThreadStatus, load_logs,
};

#[cfg(test)]
pub(crate) mod tests;

/// What the server writes into `server.json` after the bind, so that a
/// command can find a server that listens elsewhere than the settings say.
/// The record stays after the server stops or crashes, so it may name a
/// server that no longer runs.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ServerRecord {
    process_id: u32,
    pub(crate) address: SocketAddr,
    pub(crate) version: String,
}

/// What a command sends to the greeting: its katai version (ADR-7).
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct HelloRequest {
    pub(crate) version: String,
}

/// What the greeting answers: the text of the path of the data folder that
/// the server serves, and its katai version.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct HelloAnswer {
    pub(crate) data_folder: String,
    pub(crate) version: String,
}

/// Answers a command's greeting with the data folder of the running logs
/// `l` that the server serves, and its katai version (ADR-7).
async fn hello(
    State(l): State<Arc<RunningLogs>>,
    Json(_): Json<HelloRequest>,
) -> Json<HelloAnswer> {
    // The request is parsed so that a body without the command's version
    // is refused, and no answer depends on the version yet.
    Json(HelloAnswer {
        // serde writes no path that is not UTF-8 as JSON, so the answer
        // carries the path's text. A command makes the text of its own path
        // the same way before it compares the two.
        data_folder: l.data_folder().to_string_lossy().into_owned(),
        version: KATAI_VERSION.to_owned(),
    })
}

/// The prefix under which `router` mounts the routes of version 1 of the
/// API, and which a command of that version asks.
pub(crate) const API_V1_PREFIX: &str = "/api/v1";

/// The route of the greeting below the prefix of each version.
pub(crate) const HELLO_ROUTE: &str = "/agent/hello";

/// Returns the routes of version 1 of the API, which `router` mounts under
/// `API_V1_PREFIX`.
fn v1_routes() -> Router<Arc<RunningLogs>> {
    Router::new().route(HELLO_ROUTE, post(hello))
}

/// Returns the router of the server, which mounts each version of the API
/// under its prefix, and whose routes serve the running logs `l`. A server
/// keeps each version that it ever served (ADR-7).
fn router(l: Arc<RunningLogs>) -> Router {
    Router::new().nest(API_V1_PREFIX, v1_routes()).with_state(l)
}

/// What failed at the start of the server.
#[derive(Debug)]
pub enum StartError {
    Settings(SettingsError),
    /// The data folder or the lock file could not be made or opened, or
    /// the record could not be written.
    Folders(FoldersError),
    /// Another process holds the lock of `data_folder`.
    AlreadyRunning {
        data_folder: PathBuf,
    },
    State(StateError),
    Bind {
        address: SocketAddr,
        source: io::Error,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings(e) => write!(f, "{e}"),
            Self::Folders(e) => write!(f, "{e}"),
            Self::AlreadyRunning { data_folder } => write!(
                f,
                "a server already runs on the data folder {}",
                data_folder.display()
            ),
            Self::State(e) => write!(f, "{e}"),
            Self::Bind { address, source } => write!(f, "cannot listen on {address}: {source}"),
        }
    }
}

impl Error for StartError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Settings(e) => Some(e),
            Self::Folders(e) => Some(e),
            Self::AlreadyRunning { .. } => None,
            Self::State(e) => Some(e),
            Self::Bind { source, .. } => Some(source),
        }
    }
}

/// Returns the warning of the cut `c`.
fn cut_warning(c: &CutLog) -> String {
    format!(
        "cut {} bytes without a line feed from the end of {}",
        c.cut.length,
        c.place.display()
    )
}

/// Returns the warning of the missing file `m`.
fn missing_warning(m: &MissingFileOf) -> String {
    // The path of a file is relative to the folder of the log that names
    // it.
    format!(
        "the file {}, which an event of {} names, is gone",
        m.file.path.below(folder_of(&m.place)).display(),
        m.place.display()
    )
}

/// Returns the warning of the thread `t`, damaged by the error `e`.
fn damaged_warning(t: &ThreadKey, e: &LogError) -> String {
    format!("{t} is damaged and takes no command: {e}")
}

/// Returns one line for each thing that the read of the logs `l` in
/// `data_folder` found and that the user should know, from its report `r`
/// and its damaged threads: each log end that it cut, each file that an
/// event names and that is gone, each damaged thread and each thread
/// folder that holds no thread.
fn warnings_of(data_folder: &Path, l: &LoadedLogs, r: &StartReport) -> Vec<String> {
    let cuts = r.cuts.iter().map(cut_warning);
    let missing = r.missing.iter().map(missing_warning);
    let damaged = l.threads.iter().filter_map(|(t, s)| match s {
        ThreadStatus::Damaged(e) => Some(damaged_warning(t, e)),
        ThreadStatus::Ok(_) => None,
    });
    let without_thread = r.folders_without_thread.iter().map(|t| {
        format!(
            "the folder {} holds no thread",
            thread_folder(data_folder, t).display()
        )
    });
    cuts.chain(missing)
        .chain(damaged)
        .chain(without_thread)
        .collect()
}

/// Returns the address that the user opens: `public_url` where the
/// settings set it, and else `http://` and the address the listener bound.
fn printed_address(s: &Settings, bound: SocketAddr) -> String {
    match &s.public_url {
        Some(u) => u.as_str().to_owned(),
        None => format!("http://{bound}"),
    }
}

/// A server that took its lock, read the logs, bound its listener and
/// wrote its record, and that does not serve yet. `run` serves it.
pub struct Started {
    /// The lock lives as long as this value, so that no second server
    /// starts while this one runs.
    lock: HeldLock,
    listener: TcpListener,
    /// Every log as the start loaded it, which `run` hands to the tasks of
    /// the logs (ADR-17).
    loaded: LoadedLogs,
    /// The data folder that the server serves, where the running logs
    /// place a new thread's log and which the greeting names.
    data_folder: PathBuf,
    pub printed_address: String,
    pub warnings: Vec<String>,
}

/// Starts the server on the folders `f`: reads the settings, takes the
/// data folder's lock, reads every log, binds the listener and writes the
/// record. Fails with `AlreadyRunning` where another server holds the
/// lock, and with `Settings`, `Folders`, `State` or `Bind` where a step
/// fails. A failed start writes no record, except where the flush of the
/// data folder after the record's rename fails, which leaves the new
/// record in place.
pub fn start(f: &KataiFolders) -> Result<Started, StartError> {
    // The start reads and checks everything before it listens, so that a
    // server that answers has its lock and its state.
    //
    // 1. We read the settings first, so that a settings file with a
    //    mistake is reported whether or not a server runs.
    // 2. We take the lock of the data folder without waiting, and stop
    //    where another server holds it. It comes before the read of the
    //    logs, so that two servers never cut the same log (ADR-7).
    // 3. We read every log of the data folder, which gives the loaded logs
    //    and what the read found.
    // 4. We bind the listener on the address of the settings.
    // 5. We write the record with the address that the listener bound,
    //    which differs from the settings where they name port 0.

    // 1. read the settings
    let s = read_settings(f.settings_file()).map_err(StartError::Settings)?;

    // 2. take the lock
    let data_folder = f.data_folder();
    let record_place = server_record_place(data_folder);
    // `None` means that another process holds the lock.
    let lock = lock_without_wait(&record_place)
        .map_err(StartError::Folders)?
        .ok_or_else(|| StartError::AlreadyRunning {
            data_folder: data_folder.clone(),
        })?;

    // 3. read the logs
    let (loaded, report) = load_logs(data_folder).map_err(StartError::State)?;

    // 4. bind
    let address = s.bind_or_default();
    let bind_error = |source| StartError::Bind { address, source };
    let listener = TcpListener::bind(address).map_err(bind_error)?;
    let bound = listener.local_addr().map_err(bind_error)?;

    // 5. write the record
    let record = ServerRecord {
        process_id: process::id(),
        address: bound,
        version: KATAI_VERSION.to_owned(),
    };
    // `serde_json` encodes a number, a socket address and a text without
    // failing, so the encoding cannot fail.
    let bytes = serde_json::to_vec(&record).expect("a server record encodes as JSON");
    write_whole(&record_place, &bytes).map_err(StartError::Folders)?;
    Ok(Started {
        lock,
        listener,
        warnings: warnings_of(data_folder, &loaded, &report),
        loaded,
        data_folder: data_folder.clone(),
        printed_address: printed_address(&s, bound),
    })
}

/// What failed while the server ran.
#[derive(Debug)]
pub enum RunError {
    /// The runtime that runs the listener could not be built. `serve` of
    /// `main.rs` builds it before it calls `run`, and reports this failure
    /// as one of the run.
    Runtime(io::Error),
    /// The listener could not be handed to the runtime.
    Listener(io::Error),
    /// The stop resolved to an error, as where the signal of Ctrl-C could
    /// not be set up.
    Stop(io::Error),
    /// A task of the logs panicked, which stopped the server. `first` is the
    /// first panic that the join of the tasks met, and `rest` holds the
    /// others in order. `stop` holds the error of the run beside the
    /// panics, where it failed too.
    Task {
        first: Panicked,
        rest: Vec<Panicked>,
        stop: Option<Box<RunError>>,
    },
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Runtime(e) => write!(f, "cannot build the runtime of the server: {e}"),
            Self::Listener(e) => write!(f, "cannot hand the listener to the runtime: {e}"),
            Self::Stop(e) => write!(f, "cannot wait for the signal to stop: {e}"),
            Self::Task { first, rest, stop } => {
                // One line per panic, and the line of a failed stop last.
                let lines = std::iter::once(first)
                    .chain(rest)
                    .map(|p| format!("a task of the logs panicked: {p}"))
                    .chain(stop.iter().map(ToString::to_string));
                write!(f, "{}", lines.collect::<Vec<_>>().join("\n"))
            }
        }
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Runtime(e) | Self::Listener(e) | Self::Stop(e) => Some(e),
            Self::Task { first, .. } => Some(first),
        }
    }
}

/// What a run ended with: a warning for each thing that the tasks of the
/// logs left for the user, and the outcome of the stop.
#[derive(Debug)]
pub struct RunOutcome {
    pub warnings: Vec<String>,
    pub outcome: Result<(), RunError>,
}

/// Returns the warning of `w`, in the words of the start's warnings where
/// the start has one of its kind.
fn task_warning(w: &LogWarning) -> String {
    match w {
        LogWarning::TruncatedAtLoad(c) => cut_warning(c),
        LogWarning::MissingAtLoad(m) => missing_warning(m),
        LogWarning::DamagedAtLoad { thread, error } => damaged_warning(thread, error),
        LogWarning::TruncateFailed {
            place,
            synced,
            error,
        } => format!(
            "the log {} holds bytes that a failed write left after offset {synced}, the end of its last synced line, and the next start reads them as a line or cuts them: {error}",
            place.display()
        ),
    }
}

/// Returns the outcome of a run. Each `LogWarning` that the tasks left in
/// `task_warnings` gives a warning, in the words of the start's warnings.
/// Where the tasks panicked, `panics` holds their texts, and the outcome is
/// `Task` with every panic, and with `stopped` beside them where the serve
/// or the stop failed. Otherwise the outcome is `stopped`.
fn outcome_of(
    task_warnings: Vec<TaskWarnings>,
    panics: Vec<Panicked>,
    stopped: Result<(), RunError>,
) -> RunOutcome {
    let warnings = task_warnings
        .into_iter()
        .flat_map(|e| e.0)
        .map(|w| task_warning(&w))
        .collect();
    let mut panics = panics.into_iter();
    let outcome = match panics.next() {
        None => stopped,
        Some(first) => Err(RunError::Task {
            first,
            rest: panics.collect(),
            stop: stopped.err().map(Box::new),
        }),
    };
    RunOutcome { warnings, outcome }
}

/// Serves the started server until `stop` resolves or a task of a log
/// panics, then closes every log, waits for its tasks and gives the lock
/// back. A connection that cannot be accepted is tried again and ends
/// nothing. Returns the warnings of the tasks beside the outcome, which is
/// `Listener` where the listener cannot be handed to the runtime, `Task`
/// where a task panicked, and `Stop` where `stop` resolves to an error.
pub async fn run(
    s: Started,
    stop: impl Future<Output = io::Result<()>> + Send + 'static,
) -> RunOutcome {
    // We start the tasks of the logs, serve until `stop` resolves or a task
    // of a log panics, and let a new server in only once every task ended
    // and so closed its log.
    //
    // 1. We hand the listener to tokio, which takes a listener of the
    //    standard library only in non-blocking mode.
    // 2. We start the two tasks of each log: the writer, and the
    //    projection, which owns the log's state. They start here and not in
    //    `start`, because only `run` has a runtime.
    // 3. We serve until `stop` resolves or a task's panic notice comes,
    //    whichever comes first. A stop that fails, as a signal handler that
    //    could not be set up does at once, still ends the run, and the
    //    shutdown keeps its error for the end of the run.
    // 4. We close the mailboxes of the tasks and join every task, and only
    //    then give the data folder's lock back (ADR-7). After the serve, a
    //    connection's task may still hold a copy of the router's state, and
    //    an append that it makes then gets `Stopped`.
    // 5. We return the outcome of the run, with the warnings that the tasks
    //    left and every panic.

    let Started {
        lock,
        listener,
        loaded,
        data_folder,
        ..
    } = s;

    // 1. hand the listener to tokio
    let handed = listener
        .set_nonblocking(true)
        .and_then(|()| tokio::net::TcpListener::from_std(listener));
    let listener = match handed {
        Ok(l) => l,
        Err(e) => {
            return RunOutcome {
                warnings: Vec::new(),
                outcome: Err(RunError::Listener(e)),
            };
        }
    };

    // 2. start the tasks of the logs
    let (logs, mut panicked) = start_running(loaded, data_folder);

    // 3. serve until the stop or a panic
    let (outcome, mut stopped) = oneshot::channel();
    let shutdown = async move {
        tokio::select! {
            // The receiver lives until the end of `run`, so the send cannot
            // fail.
            s = stop => {
                outcome.send(s).ok();
            }
            // The running logs hold a sender until the close, so the
            // channel gives no `None` while the serve runs.
            Some(()) = panicked.recv() => {}
        }
    };
    // On tokio's listener, axum's serve tries a failed accept again and
    // returns no error. Its signature still names one, which `Listener`
    // carries.
    let served = axum::serve(listener, router(Arc::clone(&logs)))
        .with_graceful_shutdown(shutdown)
        .await;

    // 4. close the mailboxes, join the tasks, then unlock
    let (task_warnings, panics) = join_all_tasks(logs.close()).await;
    drop(lock);

    // 5. return the outcome of the run
    // A stop by a panic sends no outcome, and it counts as a stop without
    // error. A failed serve would drop the outcome of `stop`, but the serve
    // returns no error on tokio's listener, as the note above the serve
    // says.
    let stopped = served
        .map_err(RunError::Listener)
        .and_then(|()| stopped.try_recv().unwrap_or(Ok(())).map_err(RunError::Stop));
    outcome_of(task_warnings, panics, stopped)
}
