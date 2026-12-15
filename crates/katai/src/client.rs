//! How a command reaches the server: it finds the server of its data
//! folder and greets it at the greeting of its API version (ADR-7).

use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::blocking::{Client, Response};

use crate::folders::{KataiFolders, canonical_or_given, same_path_text};
use crate::log::KATAI_VERSION;
use crate::server::{API_V1_PREFIX, HELLO_ROUTE, HelloAnswer, HelloRequest};
use crate::settings::{SettingsError, read_settings};

#[cfg(test)]
mod tests;

/// The prefix of the routes of the API version that this command speaks,
/// which `katai status` also prints.
pub const API_PREFIX: &str = API_V1_PREFIX;

/// How long a command waits for each answer of a greeting. A server that
/// answers later counts as silent (ADR-6).
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(3);

/// Why a command could not reach the server.
#[derive(Debug)]
pub enum ClientError {
    Settings(SettingsError),
    /// The HTTP client could not be built.
    NoClient(reqwest::Error),
    /// No server answered in time at `asked` (ADR-7).
    NoServer {
        asked: SocketAddr,
    },
    /// A katai server answered at `asked`, and it serves
    /// `other_data_folder`, which is not this command's (ADR-7).
    OtherDataFolder {
        asked: SocketAddr,
        other_data_folder: String,
    },
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings(e) => write!(f, "{e}"),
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
        }
    }
}

impl Error for ClientError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Settings(e) => Some(e),
            Self::NoClient(e) => Some(e),
            Self::NoServer { .. } | Self::OtherDataFolder { .. } => None,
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
/// canonical form of the data folder that it names, or nothing that is a
/// greeting.
enum Heard {
    Answer(HelloAnswer, PathBuf),
    NoAnswer,
}

/// Greets the server at `address` with this katai's version, and returns
/// what it heard.
fn ask_hello(c: &Client, address: SocketAddr) -> Heard {
    let url = format!("http://{address}{API_PREFIX}{HELLO_ROUTE}");
    let request = HelloRequest {
        version: KATAI_VERSION.to_owned(),
    };
    let answer = c
        .post(url)
        .json(&request)
        .send()
        .and_then(Response::error_for_status)
        .and_then(Response::json::<HelloAnswer>);
    match answer {
        Ok(a) => {
            // The answer's data folder is resolved here, where the command
            // reads, so that the sort of the answer compares texts alone.
            let d = canonical_or_given(Path::new(&a.data_folder));
            Heard::Answer(a, d)
        }
        // A refused connection, a timeout, an error status and a body that
        // is no greeting all mean that no katai server answers there
        // (ADR-6).
        Err(_) => Heard::NoAnswer,
    }
}

/// What a command learned at one address: a server of its data folder, a
/// katai server of another data folder, or no answer.
enum AtAddress {
    Ours(Reached),
    /// The text of the data folder of the server that answered.
    OtherDataFolder(String),
    NoAnswer,
}

/// Sorts what the command heard at `address` against its canonical data
/// folder `ours`.
fn classify_heard(h: Heard, address: SocketAddr, ours: &Path) -> AtAddress {
    match h {
        Heard::Answer(answer, d) if same_path_text(&d, ours) => {
            AtAddress::Ours(Reached { address, answer })
        }
        Heard::Answer(answer, _) => AtAddress::OtherDataFolder(answer.data_folder),
        Heard::NoAnswer => AtAddress::NoAnswer,
    }
}

/// Decides what a command reports from what it learned at the address
/// `asked` of the settings, `at_settings`. Returns the server of this data
/// folder, or the error that names why there is none.
fn server_or_reason(at_settings: AtAddress, asked: SocketAddr) -> Result<Reached, ClientError> {
    match at_settings {
        AtAddress::Ours(r) => Ok(r),
        // A katai server answers here, so the line says whose it is, where
        // the line of no server would send the user to a `katai serve` that
        // cannot bind this address (ADR-7).
        AtAddress::OtherDataFolder(other_data_folder) => Err(ClientError::OtherDataFolder {
            asked,
            other_data_folder,
        }),
        AtAddress::NoAnswer => Err(ClientError::NoServer { asked }),
    }
}

/// Finds the server of the data folder of `f`, greets it and returns where
/// it answered and its answer. Waits at most `t` for each answer. Fails
/// with the error that `server_or_reason` gives, and with `Settings` or
/// `NoClient` where a step cannot run.
pub fn reach_server(f: &KataiFolders, t: Duration) -> Result<Reached, ClientError> {
    // We greet the address of the settings, and `server_or_reason` decides
    // from what we heard (ADR-7).
    //
    // 1. We read the settings and greet their address. The command's data
    //    folder is resolved once, so that each answer is compared with its
    //    canonical form.
    // 2. We hand what we learned to `server_or_reason`, which returns the
    //    server or the error.

    // 1. greet the address of the settings
    let settings = read_settings(f.settings_file()).map_err(ClientError::Settings)?;
    let c = hello_client(t)?;
    let ours = canonical_or_given(f.data_folder());
    let asked = address_to_ask(settings.bind_or_default());
    let at_settings = classify_heard(ask_hello(&c, asked), asked, &ours);

    // 2. decide
    server_or_reason(at_settings, asked)
}
