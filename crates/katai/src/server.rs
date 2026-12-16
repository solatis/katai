//! `katai serve`: the start of the server, which takes the data folder's
//! lock, reads the logs and binds the listener, and the run of the
//! listener until the user stops it. One server serves one data folder
//! (ADR-7).

use std::error::Error;
use std::fmt;
use std::future::Future;
use std::io;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::mpsc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::folders::{
    FoldersError, HeldLock, KataiFolders, ThreadKey, folder_of, lock_without_wait,
    server_record_place, thread_folder, write_whole,
};
use crate::log::{KATAI_VERSION, LogError};
use crate::settings::{Settings, SettingsError, read_settings};
use crate::state::{
    CutLog, LoadedLogs, MissingFileOf, StandingOrDamaged, StartReport, StateError, load_logs,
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

/// Answers a command's greeting with the data folder `d` that the server
/// serves and its katai version (ADR-7).
async fn hello(State(d): State<PathBuf>, Json(_): Json<HelloRequest>) -> Json<HelloAnswer> {
    // The request is parsed so that a body without the command's version
    // is refused, and no answer depends on the version yet.
    Json(HelloAnswer {
        // serde writes no path that is not UTF-8 as JSON, so the answer
        // carries the path's text. A command makes the text of its own path
        // the same way before it compares the two.
        data_folder: d.to_string_lossy().into_owned(),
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
fn v1_routes() -> Router<PathBuf> {
    Router::new().route(HELLO_ROUTE, post(hello))
}

/// Returns the router of the server, which mounts each version of the API
/// under its prefix, and whose routes serve the data folder `d`. A server
/// keeps each version that it ever served (ADR-7).
fn router(d: PathBuf) -> Router {
    Router::new().nest(API_V1_PREFIX, v1_routes()).with_state(d)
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
    format!(
        "thread {} of {} is damaged and takes no command: {e}",
        t.number, t.repository
    )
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
        StandingOrDamaged::Damaged(e) => Some(damaged_warning(t, e)),
        StandingOrDamaged::Standing(_) => None,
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
    /// Every log as the start loaded it, which the server holds in its
    /// memory (ADR-7).
    loaded: LoadedLogs,
    /// The data folder that the server serves, which the greeting names.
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
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Runtime(e) => write!(f, "cannot build the runtime of the server: {e}"),
            Self::Listener(e) => write!(f, "cannot hand the listener to the runtime: {e}"),
            Self::Stop(e) => write!(f, "cannot wait for the signal to stop: {e}"),
        }
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Runtime(e) | Self::Listener(e) | Self::Stop(e) => Some(e),
        }
    }
}

/// Serves the started server until `stop` resolves, then gives the lock
/// back. A connection that cannot be accepted is tried again and ends
/// nothing. Fails with `Listener` where the listener cannot be handed to
/// the runtime, and with `Stop` where `stop` resolves to an error, after
/// the listener closed.
pub async fn run(
    s: Started,
    stop: impl Future<Output = io::Result<()>> + Send + 'static,
) -> Result<(), RunError> {
    // We serve until `stop` resolves, and then let a new server in only
    // once this one has closed everything it holds.
    //
    // 1. We hand the listener to tokio, which takes a listener of the
    //    standard library only in non-blocking mode.
    // 2. We serve until `stop` resolves. The shutdown keeps the outcome of
    //    `stop`, so that a stop that fails, as a signal handler that could
    //    not be set up does at once, still ends the run and is reported
    //    after it.
    // 3. We close the logs that the state keeps open, and only then give
    //    the lock back. A new server then opens the logs and binds only
    //    after this one closed them and its listener (ADR-7).
    // 4. We return the outcome of `stop`.

    // Temporary: no route reads the state yet, so the run only keeps it
    // until the listener closed. The first route that reads the state
    // takes it from here as the router's state.
    let Started {
        lock,
        listener,
        loaded,
        data_folder,
        ..
    } = s;

    // 1. hand the listener to tokio
    listener.set_nonblocking(true).map_err(RunError::Listener)?;
    let listener = tokio::net::TcpListener::from_std(listener).map_err(RunError::Listener)?;

    // 2. serve until the stop
    let (outcome, stopped) = mpsc::channel();
    let shutdown = async move {
        // The receiver lives until the end of `run`, so the send cannot
        // fail.
        outcome.send(stop.await).ok();
    };
    // On tokio's listener, axum's serve tries a failed accept again and
    // returns no error. Its signature still names one, which `Listener`
    // carries.
    axum::serve(listener, router(data_folder))
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(RunError::Listener)?;

    // 3. close the logs, then give the lock back
    drop(loaded);
    drop(lock);

    // 4. return the outcome of the stop
    // The serve returns only after the shutdown ran, so the outcome is
    // always there. An empty channel would count as a stop without error.
    stopped.try_recv().unwrap_or(Ok(())).map_err(RunError::Stop)
}
