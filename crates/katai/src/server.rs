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

use axum::Router;
use serde::Serialize;

use crate::folders::{
    FoldersError, HeldLock, KataiFolders, folder_of, lock_without_wait, server_record_place,
    thread_folder, write_whole,
};
use crate::log::KATAI_VERSION;
use crate::settings::{Settings, SettingsError, read_settings};
use crate::state::{LoadedState, StateError, ThreadState, load_state};

#[cfg(test)]
mod tests;

/// What the server writes into `server.json` after the bind, so that a
/// command can find a server that listens elsewhere than the settings say.
/// The record stays after the server stops or crashes, so a command asks
/// the server at the record's address before it relies on the record.
#[derive(Debug, Serialize)]
struct ServerRecord {
    process_id: u32,
    address: SocketAddr,
    version: &'static str,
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

/// Returns one line for each thing that the read of the logs in
/// `data_folder` found and that the user should know: each log end that it
/// cut, each file that an event names and that is gone, each damaged
/// thread and each thread folder that holds no thread.
fn warnings_of(data_folder: &Path, l: &LoadedState) -> Vec<String> {
    let cuts = l.cuts.iter().map(|c| {
        format!(
            "cut {} bytes without a line feed from the end of {}",
            c.cut.length,
            c.place.display()
        )
    });
    // The path of a file is relative to the folder of the log that names
    // it.
    let missing = l.missing.iter().map(|m| {
        format!(
            "the file {}, which an event of {} names, is gone",
            m.file.path.below(folder_of(&m.place)).display(),
            m.place.display()
        )
    });
    let damaged = l.state.threads.iter().filter_map(|(t, s)| match s {
        ThreadState::Damaged(e) => Some(format!(
            "thread {} of {} is damaged and takes no command: {e}",
            t.number, t.repository
        )),
        ThreadState::Standing(_) => None,
    });
    let without_thread = l.folders_without_thread.iter().map(|t| {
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
    /// The state that the server holds in its memory (ADR-7).
    loaded: LoadedState,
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
    // 3. We read every log of the data folder into the state.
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
    let loaded = load_state(data_folder).map_err(StartError::State)?;

    // 4. bind
    let address = s.bind_or_default();
    let bind_error = |source| StartError::Bind { address, source };
    let listener = TcpListener::bind(address).map_err(bind_error)?;
    let bound = listener.local_addr().map_err(bind_error)?;

    // 5. write the record
    let record = ServerRecord {
        process_id: process::id(),
        address: bound,
        version: KATAI_VERSION,
    };
    // JSON writes a number, a socket address and a text, so the encoding
    // cannot fail.
    let bytes = serde_json::to_vec(&record).expect("a server record encodes as JSON");
    write_whole(&record_place, &bytes).map_err(StartError::Folders)?;
    Ok(Started {
        lock,
        listener,
        warnings: warnings_of(data_folder, &loaded),
        loaded,
        printed_address: printed_address(&s, bound),
    })
}

/// What failed while the server ran.
#[derive(Debug)]
pub enum RunError {
    /// The runtime that runs the listener could not be built. `main`
    /// builds it before it calls `run`, and reports this failure as one of
    /// the run.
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
    // Temporary: no route reads the state yet, so the run only keeps it
    // until the listener closed. The first route that reads the state
    // takes it from here as the router's state.
    let Started {
        lock,
        listener,
        loaded,
        ..
    } = s;
    // tokio takes a listener of the standard library only in non-blocking
    // mode.
    listener.set_nonblocking(true).map_err(RunError::Listener)?;
    let listener = tokio::net::TcpListener::from_std(listener).map_err(RunError::Listener)?;
    // The shutdown keeps the outcome of `stop`, so that a signal handler
    // that could not be set up still ends the run and is reported after
    // it. Such a stop fails at once, and the server closes before it
    // serves a request. The receiver lives until the end of `run`, so the
    // send cannot fail.
    let (outcome, stopped) = mpsc::channel();
    let shutdown = async move {
        outcome.send(stop.await).ok();
    };
    // The router has no route yet, so every request gets 404. axum's serve
    // tries a failed accept again and returns `Ok`, so its error, the
    // error of a listener's input and output, does not come with the
    // listener of tokio.
    axum::serve(listener, Router::new())
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(RunError::Listener)?;
    // The logs that the state keeps open close before the lock is given
    // back, so that a new server opens them only after this one closed
    // them (ADR-7).
    drop(loaded);
    // The lock is given back only after the listener closed, so that a new
    // server cannot bind while this one still answers.
    drop(lock);
    // The serve returns only after the shutdown ran, so its outcome is
    // always there. An empty channel would count as a stop without error.
    stopped.try_recv().unwrap_or(Ok(())).map_err(RunError::Stop)
}
