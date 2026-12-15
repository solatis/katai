//! How a command reaches the server: it finds the server of its data
//! folder and greets it at `/api/v1/agent/hello`, the greeting of its API
//! version (ADR-7).

use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};

use crate::folders::{
    FoldersError, KataiFolders, canonical_or_given, lock_file_of, lock_without_wait, read_from,
    same_path_text, server_record_place,
};
use crate::log::KATAI_VERSION;
use crate::server::{API_V1_PREFIX, HELLO_ROUTE, HelloAnswer, HelloRequest, ServerRecord};
use crate::settings::{SettingsError, read_settings};

#[cfg(test)]
mod tests;

/// The prefix of the routes of the API version that this command speaks,
/// which `katai status` also prints.
pub const API_PREFIX: &str = API_V1_PREFIX;

/// How long a command waits for each answer of a greeting. A server that
/// answers later counts as one that does not answer (ADR-6). Three seconds
/// cover a loaded machine and keep a refused command quick.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(3);

/// Why a command could not reach the server.
#[derive(Debug)]
pub enum ClientError {
    Settings(SettingsError),
    /// The record could not be read, or the lock could not be taken.
    Folders(FoldersError),
    /// The record at `place` is there and is no record.
    RecordUnreadable {
        place: PathBuf,
        source: serde_json::Error,
    },
    /// The HTTP client could not be built.
    NoClient(reqwest::Error),
    /// No server answered in time at `asked`, and no process holds the
    /// data folder's lock (ADR-7).
    NoServer {
        asked: SocketAddr,
    },
    /// A katai server answered at `asked`, and it serves
    /// `other_data_folder`, another folder than this command's data folder
    /// (ADR-7). Example: a build from a clone with `--home /tmp/k` asks the
    /// default port, where the installed server answers for the user's own
    /// data folder. A server of the same data folder, also one that names
    /// it through a link or in another case, counts as this command's
    /// server and never gives this error.
    OtherDataFolder {
        asked: SocketAddr,
        other_data_folder: String,
    },
    /// Another process holds the lock of `data_folder`, which the command
    /// tried to take and give back at once, and no server of this katai and
    /// data folder answered at `asked`. `asked` is the address that the
    /// record names, or the address of the settings where there is no
    /// record.
    ServerSilent {
        data_folder: PathBuf,
        asked: SocketAddr,
    },
    /// The server at `asked` does not serve this command's API version.
    /// `server_version` is the version that the record names, where the
    /// record names `asked` (ADR-7).
    OtherApiVersion {
        asked: SocketAddr,
        server_version: Option<String>,
    },
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings(e) => write!(f, "{e}"),
            Self::Folders(e) => write!(f, "{e}"),
            Self::RecordUnreadable { place, source } => write!(
                f,
                "the server's record {} cannot be read: {source}",
                place.display()
            ),
            Self::NoClient(e) => write!(f, "cannot build the HTTP client: {e}"),
            Self::NoServer { asked } => write!(
                f,
                "no katai server answers at {asked}; start one with `katai serve`"
            ),
            Self::OtherDataFolder {
                asked,
                other_data_folder,
            } => write!(
                f,
                "the katai server at {asked} serves the data folder {other_data_folder}; \
                 give this command that server's home, or give the settings of this home \
                 another address"
            ),
            Self::ServerSilent { data_folder, asked } => write!(
                f,
                "the lock of the data folder {} is held and no server of this katai answers \
                 at {asked}; a server may still be starting, or another command held the lock \
                 for a moment; run the command again",
                data_folder.display()
            ),
            Self::OtherApiVersion {
                asked,
                server_version,
            } => {
                write!(f, "the server at {asked} ")?;
                if let Some(v) = server_version {
                    write!(f, "(katai {v}) ")?;
                }
                write!(
                    f,
                    "does not serve {API_PREFIX}, which katai {KATAI_VERSION} speaks; where it \
                     is an older katai, stop it and start `katai serve` of this katai, and where \
                     it is another program, give this home another address"
                )
            }
        }
    }
}

impl Error for ClientError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Settings(e) => Some(e),
            Self::Folders(e) => Some(e),
            Self::RecordUnreadable { source, .. } => Some(source),
            Self::NoClient(e) => Some(e),
            Self::NoServer { .. }
            | Self::OtherDataFolder { .. }
            | Self::ServerSilent { .. }
            | Self::OtherApiVersion { .. } => None,
        }
    }
}

/// A server that answered the greeting: the address where it answered and
/// its answer.
pub struct Reached {
    pub address: SocketAddr,
    pub answer: HelloAnswer,
}

/// Returns the address that a command asks for the address `a`: the
/// loopback address of the same family where `a` binds every address of
/// the machine, and `a` itself otherwise.
fn address_to_ask(a: SocketAddr) -> SocketAddr {
    if !a.ip().is_unspecified() {
        return a;
    }
    let loopback = match a {
        SocketAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        SocketAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
    };
    SocketAddr::new(loopback, a.port())
}

/// Builds the HTTP client of a command: no proxy, and the timeout `t` for
/// the whole request. Fails where reqwest cannot build its client.
fn hello_client(t: Duration) -> Result<Client, ClientError> {
    Client::builder()
        // A proxy that the environment names must not carry a request to
        // the server's address, which is local to this machine.
        .no_proxy()
        .timeout(t)
        .build()
        .map_err(ClientError::NoClient)
}

/// What a command heard at one address: an answer of the greeting with the
/// canonical form of the data folder that it names, the answer 404, or
/// nothing that is a greeting.
enum Heard {
    Answer(HelloAnswer, PathBuf),
    NotServed,
    NoAnswer,
}

/// Greets the server at `address` with this katai's version, and returns
/// what it heard.
fn ask_hello(c: &Client, address: SocketAddr) -> Heard {
    let url = format!("http://{address}{API_PREFIX}{HELLO_ROUTE}");
    let request = HelloRequest {
        version: KATAI_VERSION.to_owned(),
    };
    let sent = c.post(url).json(&request).send();
    // The server there serves no greeting of this API version, which is an
    // answer of its own.
    if matches!(&sent, Ok(r) if r.status() == StatusCode::NOT_FOUND) {
        return Heard::NotServed;
    }
    let answer = sent
        .and_then(Response::error_for_status)
        .and_then(Response::json::<HelloAnswer>);
    match answer {
        Ok(a) => {
            // The answer's data folder is resolved here, where the command
            // reads the disk, so that `classify_heard` only compares the
            // texts of two canonical paths.
            let d = canonical_or_given(Path::new(&a.data_folder));
            Heard::Answer(a, d)
        }
        // A refused connection, a timeout, another error status and a body
        // that is no greeting all mean that no katai server answers there
        // (ADR-6).
        Err(_) => Heard::NoAnswer,
    }
}

/// Returns the record in `data_folder`, with the address and the version of
/// the server that wrote it, or `None` where there is no record. Fails with
/// `Folders` where the file cannot be read, and with `RecordUnreadable`
/// where it is no record.
fn read_record(data_folder: &Path) -> Result<Option<ServerRecord>, ClientError> {
    let place = server_record_place(data_folder);
    let Some(bytes) = read_from(&place, FROM_THE_START).map_err(ClientError::Folders)? else {
        return Ok(None);
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|source| ClientError::RecordUnreadable { place, source })
}

/// The byte offset at the start of a file, from which `read_record` reads
/// the whole record.
const FROM_THE_START: u64 = 0;

/// Takes the lock of the data folder `data_folder` for a moment and gives
/// it back, where its lock file exists, and returns whether another process
/// held it. Returns `false` where there is no lock file. Fails where the
/// lock file cannot be locked.
fn lock_is_held(data_folder: &Path) -> Result<bool, ClientError> {
    let record_place = server_record_place(data_folder);
    // Taking the lock would make the data folder and the lock file, so a
    // home where no server ever ran is not tested and stays as it was. A
    // server makes the lock file at its start, before it reads the logs of
    // the data folder, so where the file is missing no server holds the
    // lock.
    if !lock_file_of(&record_place).exists() {
        return Ok(false);
    }
    // `lock_without_wait` takes the place of the record and locks the lock
    // file beside it. `None` means that another process holds the lock.
    // `Some` holds the lock that this call took, which is given back when
    // the value drops at the end of the statement.
    Ok(lock_without_wait(&record_place)
        .map_err(ClientError::Folders)?
        .is_none())
}

/// What a command learned at one address: a server of its data folder, a
/// katai server of another data folder, a server that does not serve its
/// API version, or no answer.
enum AtAddress {
    Ours(Reached),
    /// The text of the data folder of the server that answered.
    OtherDataFolder(String),
    NotServed,
    NoAnswer,
}

/// Sorts what the command heard at `address` against its canonical data
/// folder `ours`.
fn classify_heard(h: Heard, address: SocketAddr, ours: &Path) -> AtAddress {
    match h {
        // katai counts two paths that differ only in case as one folder,
        // on every system.
        Heard::Answer(answer, d) if same_path_text(&d, ours) => {
            AtAddress::Ours(Reached { address, answer })
        }
        Heard::Answer(answer, _) => AtAddress::OtherDataFolder(answer.data_folder),
        Heard::NotServed => AtAddress::NotServed,
        Heard::NoAnswer => AtAddress::NoAnswer,
    }
}

/// What the command found of the data folder's lock. `NotHeld` covers a
/// free lock, and a lock that the command did not test, because a server of
/// this data folder answered at the settings' address or no lock file is
/// there. `Held` carries what the command learned at the record's address,
/// where there is a record.
enum LockFound {
    NotHeld,
    /// The record's address in the form that the command asks, the version
    /// that the record names, and what answered there.
    Held(Option<(SocketAddr, String, AtAddress)>),
}

/// Decides what a command reports. `at_settings` is what it learned at
/// `asked`, the address of the settings, and `lock` is what it found of the
/// lock of `data_folder`. Returns the server of this data folder, or the
/// error that names why there is none.
fn server_or_reason(
    at_settings: AtAddress,
    asked: SocketAddr,
    lock: LockFound,
    data_folder: &Path,
) -> Result<Reached, ClientError> {
    // The first case that applies decides. An address that does not serve
    // this API version comes after a server of ours and before a held lock,
    // and the record's address is checked before the settings' address. A
    // held lock comes before another data folder, and another data folder
    // comes before no server.
    match (at_settings, lock) {
        // A server of this data folder answered at the settings' address or
        // at the record's address, and either one is the server.
        (AtAddress::Ours(r), _) | (_, LockFound::Held(Some((_, _, AtAddress::Ours(r))))) => Ok(r),
        // A server answered at the record's address, most likely an older
        // katai, as after an update while the old server still runs. The
        // server's version comes from the record, so the error's line names
        // both versions.
        (_, LockFound::Held(Some((at_record, server_version, AtAddress::NotServed)))) => {
            Err(ClientError::OtherApiVersion {
                asked: at_record,
                server_version: Some(server_version),
            })
        }
        // A server answered at the settings' address, most likely an older
        // katai. Its line asks for a restart, where the line of a held lock
        // only asks to run the command again.
        (AtAddress::NotServed, lock) => Err(ClientError::OtherApiVersion {
            asked,
            // Where the record names this same address, the line takes the
            // server's version from the record, also where the server
            // stopped before the command greeted the record's address.
            server_version: match lock {
                LockFound::Held(Some((at_record, v, _))) if at_record == asked => Some(v),
                _ => None,
            },
        }),
        // A held lock means that a process of this data folder runs or
        // starts, whatever answers elsewhere. The line names the record's
        // address, or the settings' address where there is no record.
        (_, LockFound::Held(record)) => Err(ClientError::ServerSilent {
            data_folder: data_folder.to_path_buf(),
            asked: record.map_or(asked, |(at_record, _, _)| at_record),
        }),
        // A katai server answers here, so the line says whose it is, where
        // the line of no server would send the user to a `katai serve` that
        // cannot bind this address (ADR-7).
        (AtAddress::OtherDataFolder(other_data_folder), _) => Err(ClientError::OtherDataFolder {
            asked,
            other_data_folder,
        }),
        (AtAddress::NoAnswer, _) => Err(ClientError::NoServer { asked }),
    }
}

/// Finds the server of the data folder of `f`, greets it and returns where
/// it answered and its answer. Waits at most `t` for each answer. Fails
/// with the error that `server_or_reason` gives, with `Settings`, `Folders`
/// or `NoClient` where a step cannot run, and with `RecordUnreadable` where
/// the record is there and is no record.
pub fn reach_server(f: &KataiFolders, t: Duration) -> Result<Reached, ClientError> {
    // We ask the address of the settings first, and the address of the
    // record only where a process holds the data folder's lock.
    // `server_or_reason` decides from what we learned (ADR-7).
    //
    // 1. We read the settings and greet their address. The command's data
    //    folder is resolved once, so that each answer is compared with its
    //    canonical form.
    // 2. Where nothing of ours answered, we take the lock for a moment, and
    //    where it is held we greet the address of the record, where there
    //    is one. A record stays after its server stops, so only a held lock
    //    says that its address may answer. A `katai serve` that starts
    //    while this step holds the lock fails once, and the user runs it
    //    again.
    // 3. We decide from both steps together, because a held lock outranks
    //    some of what answered at the settings' address.

    // 1. greet the address of the settings
    let settings = read_settings(f.settings_file()).map_err(ClientError::Settings)?;
    let c = hello_client(t)?;
    let ours = canonical_or_given(f.data_folder());
    let asked = address_to_ask(settings.bind_or_default());
    let at_settings = classify_heard(ask_hello(&c, asked), asked, &ours);

    // 2. test the lock and greet the record
    let lock = match at_settings {
        AtAddress::Ours(_) => LockFound::NotHeld,
        _ if lock_is_held(f.data_folder())? => {
            LockFound::Held(read_record(f.data_folder())?.map(|r| {
                // The server may have bound every address of the machine,
                // and its record then names `0.0.0.0` or `[::]`.
                let at_record = address_to_ask(r.address);
                let heard = ask_hello(&c, at_record);
                (
                    at_record,
                    r.version,
                    classify_heard(heard, at_record, &ours),
                )
            }))
        }
        _ => LockFound::NotHeld,
    };

    // 3. decide
    server_or_reason(at_settings, asked, lock, f.data_folder())
}
