//! How a command reaches the server. It finds the server of its data
//! folder and greets it at `/api/v1/agent/hello`, the greeting of its API
//! version (ADR-7). Then it sends its request. Two headers of the request name
//! the calling session (ADR-4), except where the answer is the same for every
//! session. The client uses `src/server.rs`, and the server uses nothing of the
//! client.

use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::de::DeserializeOwned;

use crate::files::{
    FileError, KataiPaths, MainWorktreePath, canonical_or_given, lock_file_path,
    paths_eq_ignore_case, read_file, server_record_path, try_lock,
};
use crate::log::KATAI_VERSION;
use crate::programs::escape_control_characters;
use crate::server::{
    AGENT_HEADER, API_V1_PREFIX, ErrorResponse, HELLO_ROUTE, HelloRequest, HelloResponse,
    SESSION_HEADER, SETTINGS_ROUTE, STATUS_CORRECTION_ROUTE, STATUS_ROUTE, STEP_ROUTE,
    ServerRecord, SetSettingsRequest, SetSettingsResponse, StatusCorrectionRequest, StatusQuery,
    StatusResponse, StepRequest, WORK_ITEM_ACTIVITY_ROUTE, WORK_UNIT_BRANCHES_ROUTE,
    WORK_UNIT_HOLDER_CHECK_ROUTE, WORK_UNIT_LIST_ROUTE, WorkItemActivityRequest,
    WorkUnitBranchesResponse, WorkUnitListQuery, WorkUnitListResponse, WorkUnitRequestQuery,
};
use crate::session::CallingSession;
use crate::settings::{SettingsFileError, parse_owner_settings, read_settings_file};
use crate::stage_calls::StepResponse;
use crate::word_enum::WordEnum;
use crate::work_unit_change::WorkUnitChanges;

#[cfg(test)]
pub(crate) mod tests;

/// The prefix of the routes of the API version that this command speaks,
/// which `katai status` also prints.
pub const API_PREFIX: &str = API_V1_PREFIX;

/// How long a command waits for the head of each response, of the greeting
/// and of the request after it, and once more for its body. A server that
/// takes longer counts as one that does not respond (ADR-29). Three seconds
/// cover a loaded machine and keep a refused command quick.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

/// How a request to the server failed, once it was built.
#[derive(Debug)]
pub enum RequestError {
    /// No connection was made, no whole response came in time, or its body
    /// is not the answer.
    NoValidResponse(reqwest::Error),
    /// The server answered with the error status `status`. `response` is there
    /// where the body is an `ErrorResponse`, as a route of the API sends it.
    ErrorStatus {
        status: StatusCode,
        response: Option<ErrorResponse>,
    },
}

/// Why a command got no answer to its request from the server.
#[derive(Debug)]
pub enum ClientError {
    SettingsFile(SettingsFileError),
    /// The server's record, `server.json`, could not be read, or the lock
    /// file of the data folder could not be locked. A lock that another
    /// process holds is no such error.
    File(FileError),
    /// The record at `path` is there and is no record.
    InvalidServerRecord {
        path: PathBuf,
        source: serde_json::Error,
    },
    /// The HTTP client could not be built.
    HttpClientNotBuilt(reqwest::Error),
    /// No katai server answered in time at `address`, and no process holds
    /// the data folder's lock (ADR-7).
    NoServer {
        address: SocketAddr,
    },
    /// A katai server answered at `address`, and it serves
    /// `other_data_folder`, another folder than this command's data folder
    /// (ADR-7).
    WrongDataFolder {
        address: SocketAddr,
        other_data_folder: String,
    },
    /// Another process holds the lock of `data_folder`, and no server that
    /// serves this command's API version and data folder answered at
    /// `address`. `address` is the address that the record names, or the
    /// address of the settings where there is no record.
    LockHeldWithoutServer {
        data_folder: PathBuf,
        address: SocketAddr,
    },
    /// The server at `address` does not serve this command's API version.
    /// `server_katai_version` is the version that the record names, where the
    /// data folder's lock is held and the record names `address` (ADR-7).
    UnsupportedApiVersion {
        address: SocketAddr,
        server_katai_version: Option<String>,
    },
    /// The id of the calling session holds a character that no header can
    /// carry, so the request after the greeting was not sent.
    InvalidSessionId(CallingSession),
    /// The server at `address` answered the greeting, and the request after it
    /// failed.
    RequestFailed {
        address: SocketAddr,
        error: RequestError,
    },
}

/// Returns the last error in the chain of sources of `e`. reqwest's own text
/// says which request failed, and the root cause says why.
fn root_cause(e: &reqwest::Error) -> &dyn Error {
    let mut last: &dyn Error = e;
    while let Some(source) = last.source() {
        last = source;
    }
    last
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SettingsFile(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::InvalidServerRecord { path, source } => write!(
                f,
                "the server's record {} cannot be read: {source}",
                path.display()
            ),
            Self::HttpClientNotBuilt(e) => write!(f, "cannot build the HTTP client: {e}"),
            Self::NoServer { address } => write!(
                f,
                "no katai server answers at {address}; start one with `katai serve`"
            ),
            Self::WrongDataFolder {
                address,
                other_data_folder,
            } => write!(
                f,
                "the katai server at {address} serves the data folder {other_data_folder}; \
                 give this command that server's home, or give the settings of this home \
                 another address"
            ),
            Self::LockHeldWithoutServer {
                data_folder,
                address,
            } => write!(
                f,
                "the lock of the data folder {} is held and no server of this katai and data \
                 folder answers at {address}; a server may still be starting, or another command held the lock \
                 for a moment; run the command again",
                data_folder.display()
            ),
            Self::UnsupportedApiVersion {
                address,
                server_katai_version,
            } => {
                write!(f, "the server at {address} ")?;
                if let Some(v) = server_katai_version {
                    write!(f, "(katai {v}) ")?;
                }
                write!(
                    f,
                    "does not serve {API_PREFIX}, which katai {KATAI_VERSION} speaks; where it \
                     is an older katai, stop it and start `katai serve` of this katai, and where \
                     it is another program, give this home another address"
                )
            }
            Self::InvalidSessionId(a) => write!(
                f,
                "the id of the calling {} session holds a control character, which no request \
                 can carry: {}",
                a.agent.word(),
                escape_control_characters(&a.id)
            ),
            // An error answer of katai already says what went wrong, so its text
            // is printed alone. For each other failure the message names the
            // address of the server and the cause, as far as it is known.
            Self::RequestFailed {
                error:
                    RequestError::ErrorStatus {
                        response: Some(response),
                        ..
                    },
                ..
            } => write!(f, "{response}"),
            Self::RequestFailed {
                address,
                error:
                    RequestError::ErrorStatus {
                        status,
                        response: None,
                    },
            } => write!(
                f,
                "the katai server at {address} answered {status} and gave no reason"
            ),
            Self::RequestFailed {
                address,
                error: RequestError::NoValidResponse(e),
            } => write!(
                f,
                "the katai server at {address} gave no valid response to the request: {}",
                root_cause(e)
            ),
        }
    }
}

impl Error for ClientError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SettingsFile(e) => Some(e),
            Self::File(e) => Some(e),
            Self::InvalidServerRecord { source, .. } => Some(source),
            Self::HttpClientNotBuilt(e)
            | Self::RequestFailed {
                error: RequestError::NoValidResponse(e),
                ..
            } => Some(e),
            Self::NoServer { .. }
            | Self::WrongDataFolder { .. }
            | Self::LockHeldWithoutServer { .. }
            | Self::UnsupportedApiVersion { .. }
            | Self::InvalidSessionId(_)
            | Self::RequestFailed {
                error: RequestError::ErrorStatus { .. },
                ..
            } => None,
        }
    }
}

impl ClientError {
    /// Returns the error answer of the server, or `None` where it gave none that
    /// can be read.
    pub fn error_response(&self) -> Option<&ErrorResponse> {
        match self {
            Self::RequestFailed {
                error: RequestError::ErrorStatus { response, .. },
                ..
            } => response.as_ref(),
            _ => None,
        }
    }
}

/// A server that responded to the greeting: the address where it responded,
/// its response, and the HTTP client that greeted it, which sends each request
/// after the greeting with the timeout that `discover_server` got.
pub struct DiscoveredServer {
    pub address: SocketAddr,
    pub response: HelloResponse,
    client: Client,
}

/// Returns the address that a command connects to for the address `a`: the
/// loopback address of the same family where `a` binds every address of
/// the machine, and `a` itself otherwise.
fn connect_address(a: SocketAddr) -> SocketAddr {
    if !a.ip().is_unspecified() {
        return a;
    }
    let loopback = match a {
        SocketAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        SocketAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
    };
    SocketAddr::new(loopback, a.port())
}

/// Builds the HTTP client of a command: no proxy, and the timeout `t` for the
/// head of a response and once more for its body. Fails where reqwest cannot
/// build its client.
fn http_client(t: Duration) -> Result<Client, ClientError> {
    Client::builder()
        // A proxy that the environment names must not carry a request to
        // the server's address, which is local to this machine.
        .no_proxy()
        .timeout(t)
        .build()
        .map_err(ClientError::HttpClientNotBuilt)
}

/// Reads the answer of type `T` from what came of a sent request. Fails with
/// `NoValidResponse` or `ErrorStatus`.
fn read_response<T: DeserializeOwned>(sent: reqwest::Result<Response>) -> Result<T, RequestError> {
    let r = sent.map_err(RequestError::NoValidResponse)?;
    let status = r.status();
    if status.is_client_error() || status.is_server_error() {
        // An error status whose body is no `ErrorResponse` gives `ErrorStatus`
        // without one, and its line names the status.
        let response = r.json().ok();
        return Err(RequestError::ErrorStatus { status, response });
    }
    r.json().map_err(RequestError::NoValidResponse)
}

/// Returns the record in `data_folder`, with the address and the version of
/// the server that wrote it, or `None` where there is no record. Fails with
/// `File` where the file cannot be read, and with `InvalidServerRecord`
/// where it is no record.
fn read_server_record(data_folder: &Path) -> Result<Option<ServerRecord>, ClientError> {
    let path = server_record_path(data_folder);
    let Some(bytes) = read_file(&path).map_err(ClientError::File)? else {
        return Ok(None);
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|source| ClientError::InvalidServerRecord { path, source })
}

/// Takes the lock of the data folder `data_folder` for a moment and gives
/// it back, where its lock file exists, and returns whether another process
/// held it. Returns `false` where there is no lock file. Fails where the
/// lock file cannot be locked.
fn lock_is_held(data_folder: &Path) -> Result<bool, ClientError> {
    let record_path = server_record_path(data_folder);
    // Taking the lock would make the data folder and the lock file, so a
    // home where no server ever ran is not tested and stays as it was. A
    // server makes the lock file at its start, so where the file is
    // missing no server holds the lock.
    if !lock_file_path(&record_path).exists() {
        return Ok(false);
    }
    // `try_lock` locks the lock file beside the record. `None` means that
    // another process holds the lock, and `Some` holds this call's lock,
    // which is given back when the value drops at the end of the statement.
    Ok(try_lock(&record_path).map_err(ClientError::File)?.is_none())
}

/// What a command learned at one address: a server of its data folder, a
/// katai server of another data folder, a server that does not serve its
/// API version, or no valid response.
enum AddressStatus {
    Ours(DiscoveredServer),
    /// The text of the data folder of the server that responded.
    WrongDataFolder(String),
    UnsupportedApiVersion,
    NoValidResponse,
}

/// Sends the greeting with this katai's version to the server at
/// `address`, and returns what the command learned there. `ours` is the
/// command's data folder in its canonical form.
fn send_hello(c: &Client, address: SocketAddr, ours: &Path) -> AddressStatus {
    let url = format!("http://{address}{API_PREFIX}{HELLO_ROUTE}");
    let request = HelloRequest {
        version: KATAI_VERSION.to_owned(),
    };
    match read_response::<HelloResponse>(c.post(url).json(&request).send()) {
        Ok(response) => {
            // A server names its data folder as it was given, also through
            // a link, so the response's folder is resolved before the
            // comparison.
            let theirs = canonical_or_given(Path::new(&response.data_folder));
            // katai counts two paths that differ only in case as one folder,
            // on every system.
            if paths_eq_ignore_case(&theirs, ours) {
                AddressStatus::Ours(DiscoveredServer {
                    address,
                    response,
                    // A clone is a second handle of the same client.
                    client: c.clone(),
                })
            } else {
                AddressStatus::WrongDataFolder(response.data_folder)
            }
        }
        // The server there serves no greeting of this API version, which is
        // an outcome of its own.
        Err(RequestError::ErrorStatus {
            status: StatusCode::NOT_FOUND,
            ..
        }) => AddressStatus::UnsupportedApiVersion,
        // A refused connection, a timeout, another error status and a body
        // that is no response to the greeting all mean that no katai server
        // answers there (ADR-29).
        Err(_) => AddressStatus::NoValidResponse,
    }
}

/// What the command learned at the address of the server's record.
struct RecordGreeting {
    /// The record's address in the form that the command asks.
    address: SocketAddr,
    /// The version that the record names.
    server_katai_version: String,
    /// What answered at the address.
    status: AddressStatus,
}

/// What the command found of the data folder's lock. `NotHeld` covers a
/// free lock, and a lock that the command did not test, because a server of
/// this data folder answered at the settings' address or no lock file is
/// there. `Held` carries what the command learned at the record's address,
/// where there is a record.
enum LockStatus {
    NotHeld,
    Held(Option<RecordGreeting>),
}

/// Decides what a command reports. `at_settings` is what it learned at
/// `address`, the address of the settings, and `lock` is what it found of the
/// lock of `data_folder`. Returns the server of this data folder, or the
/// error that names why there is none.
fn discovery_result(
    at_settings: AddressStatus,
    address: SocketAddr,
    lock: LockStatus,
    data_folder: &Path,
) -> Result<DiscoveredServer, ClientError> {
    match (at_settings, lock) {
        // A server of this data folder answered at the settings' address or
        // at the record's address, and either one is the server.
        (AddressStatus::Ours(r), _)
        | (
            _,
            LockStatus::Held(Some(RecordGreeting {
                status: AddressStatus::Ours(r),
                ..
            })),
        ) => Ok(r),
        // A server answered at the record's address, most likely an older
        // katai, as after an update while the old server still runs.
        (
            _,
            LockStatus::Held(Some(RecordGreeting {
                address: at_record,
                server_katai_version,
                status: AddressStatus::UnsupportedApiVersion,
            })),
        ) => Err(ClientError::UnsupportedApiVersion {
            address: at_record,
            server_katai_version: Some(server_katai_version),
        }),
        // A server answered at the settings' address, most likely an older
        // katai. Its line asks for a restart, where the line of a held lock
        // only asks to run the command again.
        (AddressStatus::UnsupportedApiVersion, lock) => Err(ClientError::UnsupportedApiVersion {
            address,
            // Where the record names this same address, the line takes the
            // server's katai version from the record, also where the server
            // stopped before the command greeted the record's address.
            server_katai_version: match lock {
                LockStatus::Held(Some(r)) if r.address == address => Some(r.server_katai_version),
                _ => None,
            },
        }),
        // A held lock means that a process of this data folder runs or
        // starts, whatever answers elsewhere. The line names the record's
        // address, or the settings' address where there is no record.
        (_, LockStatus::Held(record)) => Err(ClientError::LockHeldWithoutServer {
            data_folder: data_folder.to_path_buf(),
            address: record.map_or(address, |r| r.address),
        }),
        // A katai server answers here, so the line says whose it is, where
        // the line of no server would send the owner to a `katai serve` that
        // cannot bind this address (ADR-7).
        (AddressStatus::WrongDataFolder(other_data_folder), _) => {
            Err(ClientError::WrongDataFolder {
                address,
                other_data_folder,
            })
        }
        (AddressStatus::NoValidResponse, _) => Err(ClientError::NoServer { address }),
    }
}

/// Finds the server of the data folder of `f`, greets it and returns where
/// it responded and its response. Waits `t` for each response as
/// `http_client` says, and so does each request to the returned server.
///
/// Fails with `SettingsFile`, `File` or `HttpClientNotBuilt` where a step
/// cannot run.
/// Where no server of this data folder answers, it fails with the first of
/// these that applies:
///
/// - `InvalidServerRecord` where a process holds the lock of the data folder
///   and the server's record in it is no record.
/// - `UnsupportedApiVersion` where a server answers that does not serve
///   this command's API version, at the address of the record or at the
///   address of the settings. Where both do, the error names the address
///   of the record.
/// - `LockHeldWithoutServer` where a process holds the lock of the data
///   folder.
/// - `WrongDataFolder` where a katai server of another data folder answers
///   at the address of the settings.
/// - `NoServer` otherwise.
pub fn discover_server(f: &KataiPaths, t: Duration) -> Result<DiscoveredServer, ClientError> {
    // 1. We read the settings and greet their address. The command's data
    //    folder is resolved once, so that each response is compared with
    //    its canonical form.
    // 2. Where nothing of ours answered, we take the lock for a moment, and
    //    where it is held we greet the address of the record, where there
    //    is one. A record stays after its server stops, so only a held lock
    //    says that its address may answer. A `katai serve` that starts
    //    while this step holds the lock fails once, and the owner runs it
    //    again.
    // 3. We decide from both steps together, because a held lock outranks
    //    some of what answered at the settings' address (ADR-7).

    // 1. greet the address of the settings
    let settings = read_settings_file(f.owner_settings_file(), parse_owner_settings)
        .map_err(ClientError::SettingsFile)?;
    let c = http_client(t)?;
    let ours = canonical_or_given(f.data_folder());
    let address = connect_address(settings.bind_or_default());
    let at_settings = send_hello(&c, address, &ours);

    // 2. test the lock and greet the record
    let lock = match at_settings {
        AddressStatus::Ours(_) => LockStatus::NotHeld,
        _ if lock_is_held(f.data_folder())? => {
            LockStatus::Held(read_server_record(f.data_folder())?.map(|r| {
                // The server may have bound every address of the machine,
                // and its record then names `0.0.0.0` or `[::]`.
                let address = connect_address(r.address);
                RecordGreeting {
                    address,
                    server_katai_version: r.version,
                    status: send_hello(&c, address, &ours),
                }
            }))
        }
        _ => LockStatus::NotHeld,
    };

    // 3. decide
    discovery_result(at_settings, address, lock, f.data_folder())
}

/// Returns the headers with the name and the id of the session `c`. Fails
/// with `InvalidSessionId` where the id cannot be a header. HTTP drops a
/// space or a tab at either end of an id, and the agents write theirs
/// without one.
fn session_headers(c: &CallingSession) -> Result<HeaderMap, ClientError> {
    let name = HeaderValue::from_static(c.agent.word());
    // The id goes by its bytes, because the conversion from a text refuses
    // every letter beyond ASCII. The server reads the value as UTF-8.
    let session = HeaderValue::from_bytes(c.id.as_bytes())
        .map_err(|_| ClientError::InvalidSessionId(c.clone()))?;
    Ok(HeaderMap::from_iter([
        (HeaderName::from_static(AGENT_HEADER), name),
        (HeaderName::from_static(SESSION_HEADER), session),
    ]))
}

/// Sends the request that `build` makes for the URL of `route` on the server
/// `s`, with the headers of the calling session `caller`, and returns its
/// answer. Waits as the HTTP client of `s` does. Fails with `InvalidSessionId`
/// or `RequestFailed`.
fn send_http_request<T: DeserializeOwned>(
    s: &DiscoveredServer,
    route: &str,
    caller: Option<&CallingSession>,
    build: impl FnOnce(&Client, &str) -> RequestBuilder,
) -> Result<T, ClientError> {
    let headers = caller.map(session_headers).transpose()?.unwrap_or_default();
    let url = format!("http://{}{API_PREFIX}{route}", s.address);
    let sent = build(&s.client, &url).headers(headers).send();
    read_response(sent).map_err(|error| ClientError::RequestFailed {
        address: s.address,
        error,
    })
}

/// Asks the server `s` for its status. The request names the calling session
/// `caller` and the main worktree `main_worktree` of the repository whose units
/// the answer holds. `main_worktree` is `None` for a command that runs outside a
/// repository or could not find the main worktree, and the answer then holds no
/// units. Waits and fails as `send_http_request` does.
pub fn request_status(
    s: &DiscoveredServer,
    main_worktree: Option<&MainWorktreePath>,
    caller: Option<&CallingSession>,
) -> Result<StatusResponse, ClientError> {
    // A query without a main worktree adds no parameter to the URL.
    let q = StatusQuery {
        main_worktree: main_worktree.cloned(),
    };
    send_http_request(s, STATUS_ROUTE, caller, |c, url| c.get(url).query(&q))
}

/// Asks the server `s` for the units that `q` selects. Waits and fails as
/// `send_http_request` does. The request names no session, because every session
/// gets the same answer.
pub fn request_work_unit_list(
    s: &DiscoveredServer,
    q: &WorkUnitListQuery,
) -> Result<WorkUnitListResponse, ClientError> {
    send_http_request(s, WORK_UNIT_LIST_ROUTE, None, |c, url| c.get(url).query(q))
}

/// Asks the server `s` to correct the status that `r` names, for the calling
/// session `caller` or for none, and returns what changed. Waits and fails as
/// `send_http_request` does. After a `RequestFailed` without an answer the server
/// may have corrected the status. The same request can be sent again, because a
/// status that already holds is not corrected and not refused (ADR-26).
pub fn request_status_correction(
    s: &DiscoveredServer,
    r: &StatusCorrectionRequest,
    caller: Option<&CallingSession>,
) -> Result<WorkUnitChanges, ClientError> {
    send_http_request(s, STATUS_CORRECTION_ROUTE, caller, |c, url| {
        c.post(url).json(r)
    })
}

/// Asks the server `s` to set the settings of `r`, for the calling session
/// `caller`, of which the server only checks that the headers are right. Waits
/// and fails as `send_http_request` does. After a `RequestFailed` without an
/// answer the server may still write the settings.
pub fn request_settings_change(
    s: &DiscoveredServer,
    r: &SetSettingsRequest,
    caller: Option<&CallingSession>,
) -> Result<SetSettingsResponse, ClientError> {
    send_http_request(s, SETTINGS_ROUTE, caller, |c, url| c.post(url).json(r))
}

/// Sends the call `r` of the session `caller` to the server `s`. Returns the text
/// of the step that the call gets, and what the call changed about each unit. Waits
/// and fails as `send_http_request` does. A refusal and a defect are in the
/// `error_response` of the error. After a `RequestFailed` without an answer the
/// server may have done the work, and the same call can be sent again (ADR-26).
pub fn request_step(
    s: &DiscoveredServer,
    r: &StepRequest,
    caller: &CallingSession,
) -> Result<StepResponse, ClientError> {
    send_http_request(s, STEP_ROUTE, Some(caller), |c, url| c.post(url).json(r))
}

/// Asks the server `s` for when the unit that `q` names started and for the
/// branches of its work items. Waits and fails as `send_http_request` does.
/// The request names no session, because every session gets the same answer.
pub fn request_work_unit_branches(
    s: &DiscoveredServer,
    q: &WorkUnitRequestQuery,
) -> Result<WorkUnitBranchesResponse, ClientError> {
    send_http_request(s, WORK_UNIT_BRANCHES_ROUTE, None, |c, url| {
        c.get(url).query(q)
    })
}

/// Asks the server `s` whether the session `caller` holds the unit that `q`
/// names. Waits and fails as `send_http_request` does. A session that does not
/// hold it gets an error whose reason names the holder.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "`katai check prepare` is not there yet")
)]
pub fn request_work_unit_holder_check(
    s: &DiscoveredServer,
    q: &WorkUnitRequestQuery,
    caller: &CallingSession,
) -> Result<(), ClientError> {
    send_http_request(s, WORK_UNIT_HOLDER_CHECK_ROUTE, Some(caller), |c, url| {
        c.get(url).query(q)
    })
}

/// Reports to the server `s` what happened to a work item. Waits and fails as
/// `send_http_request` does. After a `RequestFailed` without an answer the event
/// may be in the log.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "`katai check prepare` is not there yet")
)]
pub fn report_work_item_activity(
    s: &DiscoveredServer,
    r: &WorkItemActivityRequest,
    caller: &CallingSession,
) -> Result<(), ClientError> {
    send_http_request(s, WORK_ITEM_ACTIVITY_ROUTE, Some(caller), |c, url| {
        c.post(url).json(r)
    })
}
