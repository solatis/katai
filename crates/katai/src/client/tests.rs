//! The tests of the client. Each runs on temporary homes with real
//! servers, real sockets on the loopback address and real files.

use super::*;
use crate::adapter::CodingAgent;
use crate::event::tests::{drawn_work_item_activity_recorded, resolved_path_of};
use crate::event::{
    AgentSession, Event, EventKind, RecordedEvent, RunStarted, StepInvoked, WorkItem,
    WorkItemActivity, WorkItemActivityRecorded, WorkItemStatus, WorkItems, WorkUnitArchived,
    WorkUnitFinished, WorkUnitLog,
};
use crate::event_store::EventStore;
use crate::event_store::messages::join_all_tasks;
use crate::event_store::tests::started;
use crate::files::{
    WorkUnitKey, repository_folder_name, resolve_folder, root_log_path, work_unit_folder,
    work_unit_log_path,
};
use crate::log::tests::origin_at_a_fixed_time;
use crate::read_model::tests::{CASES_ON_DISK, a_changed_line, write_log};
use crate::repository_state::build_repository_state;
use crate::server::tests::{BIND_ANY_PORT, Serving, a_home, serve_in_background};
use crate::server::{
    WORK_ITEM_ACTIVITY_ROUTE, WORK_UNIT_HOLDER_CHECK_ROUTE, WorkItemActivityRequest, start,
};
use crate::slug::{Slug, drawn_slug};
use crate::stage_calls::tests::{WORK_ITEM_A_OPTIONS, a_start, append_changed_step, files_below};
use crate::stage_calls::{StageCall, call_stage, start_work_unit_in_repository};
use crate::stage_settings::{ScopedSettingAssignment, SettingScope};
use crate::steps::StageDefinition as _;
use crate::steps::test_stage::{TestStage, TestStep};
use crate::typed_key::TextSerializable as _;
use crate::work_unit_change::{WorkUnitChange, WorkUnitChanges, format_work_unit_changes};
use crate::{format_step_response, format_work_unit_list, status_lines};
use jiff::Timestamp;
use proptest::prelude::*;
use serde_json::json;
use std::any::Any;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// How long a command of the tests waits for each response: long enough
/// for a server of the tests, and short, because a row with a listener that
/// never responds waits all of it.
const TEST_TIMEOUT: Duration = Duration::from_millis(500);

/// Writes settings into the home of `f` that bind `address`.
fn write_bind_setting(f: &KataiPaths, address: SocketAddr) {
    fs::write(
        f.owner_settings_file(),
        format!("server:\n  bind: {address}\n"),
    )
    .unwrap();
}

/// Returns the address that the record of the server in the data folder of
/// `f` names.
fn recorded_address(f: &KataiPaths) -> SocketAddr {
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(server_record_path(f.data_folder())).unwrap()).unwrap();
    record["address"].as_str().unwrap().parse().unwrap()
}

/// Writes a record into the data folder of `f` that names `address` and
/// `version`, as a server writes it.
fn write_record(f: &KataiPaths, address: SocketAddr, version: &str) {
    fs::create_dir_all(f.data_folder()).unwrap();
    let record = serde_json::json!({
        "process_id": std::process::id(),
        "address": address.to_string(),
        "version": version,
    });
    fs::write(
        server_record_path(f.data_folder()),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
}

/// Takes the lock of the data folder of `f`, as a server does, and returns
/// it to be kept while the command runs.
fn hold_lock(f: &KataiPaths) -> Box<dyn Any> {
    let held = try_lock(&server_record_path(f.data_folder())).unwrap();
    Box::new(held.unwrap())
}

/// Starts a server on the home of `f` and serves it, and returns it with
/// the address that it bound.
pub(crate) fn serve_on(f: &KataiPaths) -> (Serving, SocketAddr) {
    let s = start(f).unwrap();
    let bound = recorded_address(f);
    (serve_in_background(s), bound)
}

/// Returns the address that the settings of the home of `f` bind. For a
/// home of `BIND_ANY_PORT` it is `127.0.0.1:0`, which the command asks as
/// it is, and where no connection succeeds.
fn settings_address(f: &KataiPaths) -> SocketAddr {
    read_settings_file(f.owner_settings_file(), parse_owner_settings)
        .unwrap()
        .bind_or_default()
}

/// What a row expects of `discover_server`: the address where it discovers
/// a server of its data folder, or the case of the error with the values
/// that the error's one-line message names.
#[derive(Debug, PartialEq)]
enum Outcome {
    Discovered(SocketAddr),
    NoServer(SocketAddr),
    WrongDataFolder(SocketAddr, String),
    InvalidServerRecord(PathBuf),
    LockHeldWithoutServer(SocketAddr, PathBuf),
    /// The address, and the server's katai version where the record names
    /// that address.
    UnsupportedApiVersion(SocketAddr, Option<String>),
}

/// Returns the whole HTTP response with the status `status`, as
/// `404 Not Found`, and the body `body`.
fn raw_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Returns the response with which a server older than the command answers a
/// route that it does not know.
fn not_found() -> String {
    raw_response("404 Not Found", "")
}

/// Returns the response of a server that failed and gives no reason.
fn server_error() -> String {
    raw_response("500 Internal Server Error", "")
}

/// Starts a listener of the test that answers one request with the bytes of
/// `response`, and returns its address and the thread that answers. A real
/// server gives none of the answers of these tests on demand, such as one
/// that never ends. The connection stays open while the thread's handle
/// lives.
fn answering_listener(response: String) -> (SocketAddr, thread::JoinHandle<TcpStream>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let answers = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut request = BufReader::new(&stream);
        // The request is read whole before the response, as katai's server
        // reads the body of a greeting before it answers.
        let mut body_length = 0;
        loop {
            let mut line = String::new();
            request.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                body_length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; body_length];
        request.read_exact(&mut body).unwrap();
        (&stream).write_all(response.as_bytes()).unwrap();
        stream
    });
    (address, answers)
}

/// A check that a row runs on its home after the command returned.
type After = Box<dyn FnOnce(&KataiPaths)>;

/// What a row prepared: the outcome it expects, the folders that the
/// command runs on where they are not the row's home, the servers that it
/// started, what else has to live while the command runs, and its check
/// after the command.
struct Prepared {
    expected: Outcome,
    folders: Option<KataiPaths>,
    servers: Vec<Serving>,
    kept: Vec<Box<dyn Any>>,
    after: Option<After>,
}

impl Prepared {
    fn expecting(expected: Outcome) -> Self {
        Prepared {
            expected,
            folders: None,
            servers: Vec::new(),
            kept: Vec::new(),
            after: None,
        }
    }
}

/// Puts into a home what a row says lies there, and returns what the row
/// prepared.
type Prepare = fn(&KataiPaths) -> Prepared;

/// Returns the outcome that `discover_server` gave as a value of `Outcome`,
/// or `None` for an error that no row expects.
fn outcome_of(r: &Result<DiscoveredServer, ClientError>) -> Option<Outcome> {
    match r {
        Ok(r) => Some(Outcome::Discovered(r.address)),
        Err(ClientError::NoServer { address }) => Some(Outcome::NoServer(*address)),
        Err(ClientError::WrongDataFolder {
            address,
            other_data_folder,
        }) => Some(Outcome::WrongDataFolder(
            *address,
            other_data_folder.clone(),
        )),
        Err(ClientError::InvalidServerRecord { path, .. }) => {
            Some(Outcome::InvalidServerRecord(path.clone()))
        }
        Err(ClientError::LockHeldWithoutServer {
            data_folder,
            address,
        }) => Some(Outcome::LockHeldWithoutServer(
            *address,
            data_folder.clone(),
        )),
        Err(ClientError::UnsupportedApiVersion {
            address,
            server_katai_version,
        }) => Some(Outcome::UnsupportedApiVersion(
            *address,
            server_katai_version.clone(),
        )),
        // `SettingsFile`, `File` and `HttpClientNotBuilt` are failures of
        // a step that no row prepares, and `discover_server` gives no case of
        // the request after the greeting. A row that gets one of them fails.
        Err(_) => None,
    }
}

/// Returns the values that the line of the outcome `o` names.
fn named_in_line(o: &Outcome) -> Vec<String> {
    match o {
        Outcome::Discovered(_) => Vec::new(),
        Outcome::NoServer(address) => vec![address.to_string()],
        Outcome::WrongDataFolder(address, other) => vec![address.to_string(), other.clone()],
        Outcome::InvalidServerRecord(path) => vec![path.display().to_string()],
        Outcome::LockHeldWithoutServer(address, data_folder) => {
            vec![address.to_string(), data_folder.display().to_string()]
        }
        // The line names the address, both katai versions where it knows
        // them, and `API_PREFIX`, the prefix that this command speaks.
        Outcome::UnsupportedApiVersion(address, server_katai_version) => [
            Some(address.to_string()),
            server_katai_version.clone(),
            Some(KATAI_VERSION.to_owned()),
            Some(API_PREFIX.to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect(),
    }
}

/// A row of the table: its name and its preparation.
type Row = (&'static str, Prepare);

/// Returns the rows where the command finds what it reports at the
/// address of the settings.
fn rows_at_the_settings() -> Vec<Row> {
    vec![
        ("the settings name the running server", |f| {
            let (serving, bound) = serve_on(f);
            write_bind_setting(f, bound);
            Prepared {
                servers: vec![serving],
                ..Prepared::expecting(Outcome::Discovered(bound))
            }
        }),
        (
            "the settings bind every address at the server's port",
            |f| {
                let (serving, bound) = serve_on(f);
                write_bind_setting(
                    f,
                    SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), bound.port()),
                );
                Prepared {
                    servers: vec![serving],
                    ..Prepared::expecting(Outcome::Discovered(bound))
                }
            },
        ),
        // The command leaves a home where no server ever ran as it found
        // it.
        ("no server ever ran", |f| Prepared {
            after: Some(Box::new(|f| assert!(!f.data_folder().exists()))),
            ..Prepared::expecting(Outcome::NoServer(settings_address(f)))
        }),
        ("the settings name the server of another home", |f| {
            let (other_tmp, other) = a_home(BIND_ANY_PORT);
            let (serving, bound) = serve_on(&other);
            write_bind_setting(f, bound);
            let other_data_folder = other.data_folder().to_string_lossy().into_owned();
            Prepared {
                servers: vec![serving],
                kept: vec![Box::new(other_tmp)],
                ..Prepared::expecting(Outcome::WrongDataFolder(bound, other_data_folder))
            }
        }),
        // No lock file is there, so the command does not test the lock, and
        // nothing answers.
        ("the settings name a listener that never answers", |f| {
            let silent = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = silent.local_addr().unwrap();
            write_bind_setting(f, address);
            Prepared {
                kept: vec![Box::new(silent)],
                ..Prepared::expecting(Outcome::NoServer(address))
            }
        }),
        // No record names the address, so the line names only the
        // command's version.
        (
            "the settings name a server that does not serve this API version",
            |f| {
                let (address, answers) = answering_listener(not_found());
                write_bind_setting(f, address);
                Prepared {
                    kept: vec![Box::new(answers)],
                    ..Prepared::expecting(Outcome::UnsupportedApiVersion(address, None))
                }
            },
        ),
        // A 404 with a reason says the same of the greeting as one without.
        (
            "the settings name a server that answers 404 with a reason",
            |f| {
                let (address, answers) =
                    answering_listener(raw_response("404 Not Found", r#"{"reason":"no route"}"#));
                write_bind_setting(f, address);
                Prepared {
                    kept: vec![Box::new(answers)],
                    ..Prepared::expecting(Outcome::UnsupportedApiVersion(address, None))
                }
            },
        ),
        // Only a 404 says that a server lacks the greeting. Another error
        // status means that no katai server answers there (ADR-29).
        ("the settings name a listener that answers 500", |f| {
            let (address, answers) = answering_listener(server_error());
            write_bind_setting(f, address);
            Prepared {
                kept: vec![Box::new(answers)],
                ..Prepared::expecting(Outcome::NoServer(address))
            }
        }),
    ]
}

/// Makes a link to the home of `f` in a temporary folder, and returns that
/// folder and katai's paths found through the link.
#[cfg(unix)]
fn folders_through_link(f: &KataiPaths) -> (tempfile::TempDir, KataiPaths) {
    use crate::files::{RawPathOverrides, katai_paths, path_overrides_from_options_and_variables};
    let links = tempfile::TempDir::new().unwrap();
    let link = links.path().join("home");
    std::os::unix::fs::symlink(f.owner_settings_file().parent().unwrap(), &link).unwrap();
    let given = RawPathOverrides {
        home: Some(link),
        owner_settings_file: None,
    };
    // `None` stands for the account's base folders, which a given home does not
    // need.
    let through_link = katai_paths(
        &path_overrides_from_options_and_variables(given).unwrap(),
        None,
    )
    .unwrap();
    (links, through_link)
}

/// Returns the rows where a home is given through a link.
#[cfg(unix)]
fn rows_through_links() -> Vec<Row> {
    vec![
        ("the home is given through a link", |f| {
            let (serving, bound) = serve_on(f);
            write_bind_setting(f, bound);
            let (links, through_link) = folders_through_link(f);
            Prepared {
                folders: Some(through_link),
                servers: vec![serving],
                kept: vec![Box::new(links)],
                ..Prepared::expecting(Outcome::Discovered(bound))
            }
        }),
        // The server's response names its data folder through the link,
        // and the command recognizes that folder as its own only after it
        // resolves the response's path.
        ("the server's home is given through a link", |f| {
            let (links, through_link) = folders_through_link(f);
            let (serving, bound) = serve_on(&through_link);
            write_bind_setting(f, bound);
            Prepared {
                servers: vec![serving],
                kept: vec![Box::new(links)],
                ..Prepared::expecting(Outcome::Discovered(bound))
            }
        }),
    ]
}

/// Returns no rows, because a link to a folder needs rights of its own on
/// Windows.
#[cfg(not(unix))]
fn rows_through_links() -> Vec<Row> {
    Vec::new()
}

/// Returns the rows where more than one case applies, and the order of the
/// cases decides what the command reports.
fn rows_of_the_order_of_the_cases() -> Vec<Row> {
    vec![
        // A held lock comes before a server of another data folder at the
        // settings' address.
        (
            "the lock is held without a record and the server of another home answers",
            |f| {
                let held = hold_lock(f);
                let (other_tmp, other) = a_home(BIND_ANY_PORT);
                let (serving, bound) = serve_on(&other);
                write_bind_setting(f, bound);
                Prepared {
                    servers: vec![serving],
                    kept: vec![held, Box::new(other_tmp)],
                    ..Prepared::expecting(Outcome::LockHeldWithoutServer(
                        bound,
                        f.data_folder().clone(),
                    ))
                }
            },
        ),
        // An address that does not serve this API version comes before a
        // held lock.
        (
            "the lock is held without a record and the settings name a listener answering 404",
            |f| {
                let held = hold_lock(f);
                let (address, answers) = answering_listener(not_found());
                write_bind_setting(f, address);
                Prepared {
                    kept: vec![held, Box::new(answers)],
                    ..Prepared::expecting(Outcome::UnsupportedApiVersion(address, None))
                }
            },
        ),
    ]
}

/// Returns the rows where the lock of the data folder and the record decide
/// what the command reports.
fn rows_of_the_lock_and_the_record() -> Vec<Row> {
    vec![
        (
            "the settings name port 0 and a server holds the lock",
            |f| {
                let (serving, bound) = serve_on(f);
                Prepared {
                    servers: vec![serving],
                    ..Prepared::expecting(Outcome::Discovered(bound))
                }
            },
        ),
        ("the record names every address at the server's port", |f| {
            // The home's settings bind `127.0.0.1:0`, so `bound` is the
            // loopback address at the server's port.
            let (serving, bound) = serve_on(f);
            let every = SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), bound.port());
            write_record(f, every, KATAI_VERSION);
            Prepared {
                servers: vec![serving],
                ..Prepared::expecting(Outcome::Discovered(bound))
            }
        }),
        // A record stays after its server stops. The stopped server gave
        // the lock back, so the command finds no server.
        ("the record names a server that stopped", |f| {
            let (serving, _) = serve_on(f);
            // The server stops as it does after Ctrl-C.
            serving.stop_cleanly();
            Prepared {
                // The command gave back the lock that it took for its test.
                after: Some(Box::new(|f| {
                    let lock = try_lock(&server_record_path(f.data_folder()));
                    assert!(lock.unwrap().is_some());
                })),
                ..Prepared::expecting(Outcome::NoServer(settings_address(f)))
            }
        }),
        ("the record is no record", |f| {
            let held = hold_lock(f);
            let path = server_record_path(f.data_folder());
            fs::write(&path, "no record").unwrap();
            Prepared {
                kept: vec![held],
                ..Prepared::expecting(Outcome::InvalidServerRecord(path))
            }
        }),
        (
            "the lock is held and the record names a listener that never answers",
            |f| {
                let held = hold_lock(f);
                let silent = TcpListener::bind("127.0.0.1:0").unwrap();
                let address = silent.local_addr().unwrap();
                write_record(f, address, KATAI_VERSION);
                Prepared {
                    kept: vec![held, Box::new(silent)],
                    ..Prepared::expecting(Outcome::LockHeldWithoutServer(
                        address,
                        f.data_folder().clone(),
                    ))
                }
            },
        ),
        // The record of an older server names its version, which the line
        // names beside the command's.
        (
            "the lock is held and the record names a listener answering 404",
            |f| {
                let held = hold_lock(f);
                let (address, answers) = answering_listener(not_found());
                write_record(f, address, "0.0.1");
                Prepared {
                    kept: vec![held, Box::new(answers)],
                    ..Prepared::expecting(Outcome::UnsupportedApiVersion(
                        address,
                        Some("0.0.1".to_owned()),
                    ))
                }
            },
        ),
        // A server in its first start holds the lock while it reads its
        // logs, and has written no record yet.
        ("the lock is held and there is no record", |f| Prepared {
            kept: vec![hold_lock(f)],
            ..Prepared::expecting(Outcome::LockHeldWithoutServer(
                settings_address(f),
                f.data_folder().clone(),
            ))
        }),
        (
            "the record names a listener that never answers and the lock is free",
            |f| {
                // The lock is taken and given back, so that its file exists
                // and the command tests it.
                drop(hold_lock(f));
                let silent = TcpListener::bind("127.0.0.1:0").unwrap();
                write_record(f, silent.local_addr().unwrap(), KATAI_VERSION);
                // The listener has accepted no connection after the
                // command, which shows that a free lock keeps the command
                // from asking the record's address.
                let after = move |_: &KataiPaths| {
                    silent.set_nonblocking(true).unwrap();
                    let accepted = silent.accept();
                    assert!(
                        matches!(&accepted, Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
                        "{accepted:?}"
                    );
                };
                Prepared {
                    after: Some(Box::new(after)),
                    ..Prepared::expecting(Outcome::NoServer(settings_address(f)))
                }
            },
        ),
    ]
}

#[test]
fn a_command_reaches_the_server_of_its_data_folder_or_says_why_not() {
    // Each row prepares a home of its own, runs the command on it and
    // compares the outcome with the one that the row expects.
    let rows = rows_at_the_settings()
        .into_iter()
        .chain(rows_of_the_lock_and_the_record())
        .chain(rows_of_the_order_of_the_cases())
        .chain(rows_through_links());
    for (name, prepare) in rows {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let p = prepare(&f);
        let got = discover_server(p.folders.as_ref().unwrap_or(&f), TEST_TIMEOUT);
        assert_eq!(outcome_of(&got), Some(p.expected), "{name}");
        match &got {
            Ok(r) => {
                // A server whose home is given through a link names its
                // data folder through the link, so the two are compared in
                // their canonical forms.
                assert_eq!(
                    dunce::canonicalize(&r.response.data_folder).unwrap(),
                    dunce::canonicalize(f.data_folder()).unwrap(),
                    "{name}"
                );
                assert_eq!(r.response.version, KATAI_VERSION, "{name}");
            }
            // The line is checked for the values that its case names, and
            // not for its other words.
            Err(e) => {
                let line = e.to_string();
                for v in named_in_line(&outcome_of(&got).unwrap()) {
                    assert!(line.contains(&v), "{name}: {line} does not name {v}");
                }
            }
        }
        if let Some(after) = p.after {
            after(&f);
        }
        // Each row stops its servers here. A row that panics never gets
        // here, and its servers stop serving when the panic drops them.
        for s in p.servers {
            s.stop_cleanly();
        }
        // The kept values, such as a held lock or the temporary folder of a
        // link that a server serves through, stay until its servers stop.
        drop(p.kept);
    }
}

/// Returns a server at `address` as `discover_server` returns it after the
/// greeting, with an HTTP client that waits `t` for each response. Its data
/// folder is made up, because a request uses the address and the client
/// alone.
fn discovered_at(address: SocketAddr, t: Duration) -> DiscoveredServer {
    DiscoveredServer {
        address,
        response: HelloResponse {
            data_folder: "/data".to_owned(),
            version: KATAI_VERSION.to_owned(),
        },
        client: http_client(t).unwrap(),
    }
}

/// Draws no session, or one of a drawn agent whose id is a text without a
/// control character and without a space at either end. HTTP drops a space
/// at an end of a header's value.
fn drawn_calling_session() -> impl Strategy<Value = Option<CallingSession>> {
    let id = r"[^\p{Cc} ]([^\p{Cc}]{0,20}[^\p{Cc} ])?";
    prop::option::of(
        (prop::sample::select(CodingAgent::ALL), id)
            .prop_map(|(agent, id)| CallingSession { agent, id }),
    )
}

/// Returns the session that the server reads from the headers of `c`.
fn agent_session_of(c: &CallingSession) -> AgentSession {
    AgentSession::new(c.agent.word().to_owned(), c.id.clone())
}

/// Returns the session `id` of Claude Code.
fn claude_code_session(id: &str) -> CallingSession {
    CallingSession {
        agent: CodingAgent::ClaudeCode,
        id: id.to_owned(),
    }
}

/// How many sessions the step of the status draws. It is lower than the
/// default of proptest, because each opens a connection.
const STATUS_CASES: u32 = 64;

/// Draws a text with one control character of ASCII at a drawn place. The
/// character is never a tab, because a header can carry a tab.
fn drawn_id_with_a_control_character() -> impl Strategy<Value = String> {
    r"[^\p{Cc}]{0,8}[\x00-\x08\x0a-\x1f\x7f][^\p{Cc}]{0,8}"
}

proptest! {
    #[test]
    fn an_id_that_no_header_takes_is_refused_in_one_line(
        id in drawn_id_with_a_control_character(),
    ) {
        let caller = CallingSession {
            agent: CodingAgent::Codex,
            id,
        };
        let e = session_headers(&caller).unwrap_err();
        prop_assert!(matches!(&e, ClientError::InvalidSessionId(a) if *a == caller), "{:?}", e);
        let line = e.to_string();
        prop_assert!(!line.chars().any(char::is_control), "{:?}", line);
    }
}

/// A row of the table of failed requests: the address that the command
/// asks, the session that calls, whether the error is the one that the row
/// expects, and what its line holds.
struct FailingRow {
    name: &'static str,
    address: SocketAddr,
    caller: Option<CallingSession>,
    is_expected: fn(&RequestError) -> bool,
    named: Vec<String>,
}

#[test]
fn the_status_gives_back_the_session_that_called_and_a_request_that_fails_says_why_in_one_line() {
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let (serving, bound) = serve_on(&f);

    // The status gives back each drawn session, and none where no session
    // calls. One server serves every case, because a status changes nothing.
    // Each case waits `REQUEST_TIMEOUT`, the command's own time limit. This
    // server always answers, so no case waits all of it. The short
    // `TEST_TIMEOUT` is for the rows below whose listener never answers.
    proptest!(ProptestConfig::with_cases(STATUS_CASES), |(caller in drawn_calling_session())| {
        let s = request_status(&discovered_at(bound, REQUEST_TIMEOUT), None, caller.as_ref())
            .unwrap();
        prop_assert_eq!(s.agent, caller.as_ref().map(agent_session_of));
    });

    // Each row asks an address where the request fails, and gets the row's
    // error with one line that names the row's values.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_address = silent.local_addr().unwrap();
    // The handles keep the connections open, so the body of `endless` never
    // comes and never ends either.
    let (endless, _endless_answers) =
        answering_listener("HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\n".to_owned());
    let (unreadable, _unreadable_answers) = answering_listener(raw_response("200 OK", "no JSON"));
    let (broken, _broken_answers) = answering_listener(server_error());
    let rows = [
        // No whole response comes within the time limit.
        FailingRow {
            name: "a listener that never answers",
            address: silent_address,
            caller: None,
            is_expected: |e| matches!(e, RequestError::NoValidResponse(e) if e.is_timeout()),
            named: vec![silent_address.to_string()],
        },
        FailingRow {
            name: "a head and then no body",
            address: endless,
            caller: None,
            is_expected: |e| matches!(e, RequestError::NoValidResponse(e) if e.is_timeout()),
            named: vec![endless.to_string()],
        },
        // A whole response whose body is no answer.
        FailingRow {
            name: "a body that is no JSON",
            address: unreadable,
            caller: None,
            is_expected: |e| matches!(e, RequestError::NoValidResponse(e) if e.is_decode()),
            named: vec![unreadable.to_string()],
        },
        // An error status, without a reason and with the server's own.
        FailingRow {
            name: "an error status without a reason",
            address: broken,
            caller: None,
            is_expected: |e| {
                matches!(
                    e,
                    RequestError::ErrorStatus {
                        status: StatusCode::INTERNAL_SERVER_ERROR,
                        response: None,
                    }
                )
            },
            named: vec![broken.to_string(), "500".to_owned()],
        },
        FailingRow {
            name: "a real server that refuses an empty id",
            address: bound,
            caller: Some(CallingSession {
                agent: CodingAgent::Codex,
                id: String::new(),
            }),
            is_expected: |e| {
                matches!(
                    e,
                    RequestError::ErrorStatus {
                        status: StatusCode::BAD_REQUEST,
                        response: Some(ErrorResponse::Reason(_)),
                    }
                )
            },
            named: vec![SESSION_HEADER.to_owned()],
        },
    ];
    for r in rows {
        let name = r.name;
        let e = request_status(
            &discovered_at(r.address, TEST_TIMEOUT),
            None,
            r.caller.as_ref(),
        )
        .unwrap_err();
        assert!(
            matches!(&e, ClientError::RequestFailed { error, .. } if (r.is_expected)(error)),
            "{name}: {e:?}"
        );
        let line = e.to_string();
        assert_eq!(line.lines().count(), 1, "{name}: {line}");
        for v in r.named {
            assert!(line.contains(&v), "{name}: {line} does not name {v}");
        }
        // The reason that a server gives is the whole line. The line of a
        // response that is not valid ends with the text of its cause, which
        // is the library's own and so is not written out here.
        if let ClientError::RequestFailed { error, .. } = &e {
            match error {
                RequestError::ErrorStatus { response, .. } => {
                    let text = response.as_ref().map(ToString::to_string);
                    assert!(text.is_none_or(|t| t == line), "{name}: {line}");
                }
                RequestError::NoValidResponse(e) => {
                    assert!(line.ends_with(&root_cause(e).to_string()), "{name}: {line}");
                }
            }
        }
    }
    serving.stop_cleanly();
}

/// Returns the request of a `start` of the test stage from the worktree at `c`,
/// in the unit `number`. It has every setting that the stage `setup` would ask
/// the owner for, so the start does not lead there.
fn start_request(c: &Path, number: Option<u32>) -> StepRequest {
    // The request has no field for the session, and its folders are set below, so
    // the names `feed` and `s1` do not reach it.
    let start = a_start("feed", "s1", number, WORK_ITEM_A_OPTIONS);
    StepRequest {
        stage: TestStage::NAME.to_owned(),
        target: start.target,
        work_unit_number: start.work_unit_number,
        options: start.options,
        repo_state: start.repo_state,
        settings: start.settings.to_assignments(),
        capabilities: start.capabilities,
        subagent_wait_method: start.subagent_wait_method,
        main_worktree: c.to_path_buf(),
        working_folder: c.to_path_buf(),
        worktree: c.to_path_buf(),
        repository_display_name: start.repository_display_name,
    }
}

/// Returns the bytes of the root log in the data folder `data`, and of each file
/// of its repositories by the file's path. The lock file of the server is not
/// among them, because Windows lets no other handle read it.
pub(crate) fn recorded_files(data: &Path) -> (Vec<u8>, BTreeMap<PathBuf, Vec<u8>>) {
    let root_log = fs::read(root_log_path(data)).unwrap();
    (root_log, files_below(&data.join("repos")))
}

/// Returns what `katai step` prints above the text of the step for the answer `r`.
fn printed_above_the_step(r: &StepResponse) -> String {
    let printed = format_step_response(r);
    printed.strip_suffix(&r.text).unwrap().to_owned()
}

#[test]
fn the_changes_of_a_call_and_the_sentence_of_a_defect_reach_the_command() {
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let (serving, bound) = serve_on(&f);
    let server = discovered_at(bound, REQUEST_TIMEOUT);
    let worktree = TempDir::new().unwrap();
    let caller = claude_code_session("s1");
    let send = |r: &StepRequest| request_step(&server, r, &caller);

    // The first start makes unit 1, and a list of what it changed stands above the
    // step. It names the worktree by a longer path, and the start after the defect
    // finds the unit by the plain one.
    let longer = worktree.path().join("sub").join("..");
    fs::create_dir(worktree.path().join("sub")).unwrap();
    let title = TestStage::step_definition(TestStep::List).title;
    let answer = send(&start_request(&longer, None)).unwrap();
    assert!(answer.text.contains(title), "{answer:?}");
    let main_worktree = MainWorktreePath::from_resolved(resolve_folder(worktree.path()).unwrap());
    let unit = WorkUnitKey {
        repository_folder_name: repository_folder_name(&main_worktree),
        number: 1,
    };
    let changes = WorkUnitChanges {
        work_unit: unit.clone(),
        changes: vec![
            WorkUnitChange::WorkUnitStarted,
            WorkUnitChange::RunStarted {
                stage: TestStage::NAME.to_owned(),
            },
            WorkUnitChange::WorkUnitAcquired,
        ],
    };
    let above = printed_above_the_step(&answer);
    for line in format_work_unit_changes(&changes) {
        assert!(above.contains(&format!("- {line}\n")), "{line} in {above}");
    }
    assert_eq!(answer.work_unit_changes, [changes]);
    let before = recorded_files(f.data_folder());

    // Without its settings the start leads to the stage `setup` of the tests,
    // `PlainStage`. Where the default branch is named `unlisted`, that stage
    // starts at its step of this name, which its list of steps lacks. That is a
    // defect.
    let defective = StepRequest {
        repo_state: Some(build_repository_state("unlisted")),
        settings: Vec::new(),
        ..start_request(worktree.path(), Some(1))
    };
    let e = send(&defective).unwrap_err();
    assert!(
        matches!(e.error_response(), Some(ErrorResponse::Defect(s)) if s.contains("`unlisted`")),
        "{e:?}"
    );
    assert_eq!(recorded_files(f.data_folder()), before);

    // The same server answers the next call. It changes nothing but the step of the
    // run, so the step stands alone.
    let answer = send(&start_request(worktree.path(), Some(1))).unwrap();
    assert!(answer.text.contains(title), "{answer:?}");
    assert_eq!(printed_above_the_step(&answer), "");

    // A start that makes unit 2 also names what it did to unit 1, which has no
    // brief and so is archived.
    let answer = send(&start_request(worktree.path(), None)).unwrap();
    let above = printed_above_the_step(&answer);
    for change in [
        "archived (was in flight)",
        "this session no longer works on it",
    ] {
        assert!(above.contains(&format!("- {unit}: {change}\n")), "{above}");
    }
    serving.stop_cleanly();
}

#[test]
fn an_answer_without_changes_is_read_as_the_step_alone() {
    // A server from before `work_unit_changes` answers with the text alone.
    let (address, answers) = answering_listener(raw_response("200 OK", r#"{"text":"a step\n"}"#));
    let caller = claude_code_session("s1");
    let answer = request_step(
        &discovered_at(address, REQUEST_TIMEOUT),
        &start_request(Path::new("/src/feed"), None),
        &caller,
    )
    .unwrap();
    assert_eq!(format_step_response(&answer), "a step\n");
    answers.join().unwrap();
}

#[test]
fn a_wrong_request_for_a_step_writes_nothing() {
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let (serving, bound) = serve_on(&f);
    let server = discovered_at(bound, REQUEST_TIMEOUT);
    let worktree = TempDir::new().unwrap();
    let c = worktree.path();
    let caller = claude_code_session("s1");
    request_step(&server, &start_request(c, None), &caller).unwrap();
    let before = recorded_files(f.data_folder());

    // Each row is a request with one mistake, the session that sends it, and a
    // word that the reason names.
    let wrong_setting = ScopedSettingAssignment {
        scope: SettingScope::Repository,
        setting: "merge_style".to_owned(),
        text: "octopus".to_owned(),
    };
    let right = || start_request(c, None);
    let rows = [
        ("no session", right(), None, "session"),
        (
            "an unknown stage",
            StepRequest {
                stage: "nothing".to_owned(),
                ..right()
            },
            Some(&caller),
            "`nothing`",
        ),
        (
            "a wrong setting",
            StepRequest {
                settings: vec![wrong_setting],
                ..right()
            },
            Some(&caller),
            "`octopus`",
        ),
        (
            "a main worktree that is gone",
            StepRequest {
                main_worktree: c.join("gone-main"),
                ..right()
            },
            Some(&caller),
            "gone-main",
        ),
        (
            "a working folder that is gone",
            StepRequest {
                working_folder: c.join("gone-folder"),
                ..right()
            },
            Some(&caller),
            "gone-folder",
        ),
        (
            "a worktree that is gone",
            StepRequest {
                worktree: c.join("gone-worktree"),
                ..right()
            },
            Some(&caller),
            "gone-worktree",
        ),
    ];
    for (name, r, caller, word) in rows {
        // `request_step` always names a session, so the rows go through the
        // function below it.
        let e = send_http_request::<StepResponse>(&server, STEP_ROUTE, caller, |c, url| {
            c.post(url).json(&r)
        })
        .unwrap_err();
        let Some(ErrorResponse::Reason(reason)) = e.error_response() else {
            panic!("{name}: {e:?}")
        };
        assert_eq!(reason.lines().count(), 1, "{name}: {reason}");
        assert!(reason.contains(word), "{name}: {reason}");
        assert_eq!(recorded_files(f.data_folder()), before, "{name}");
    }
    serving.stop_cleanly();
}

/// A work item in the test of the units.
#[derive(Clone, Debug)]
struct DrawnWorkItem {
    work_item: WorkItem,
    /// What happens to it outside a step, in this order.
    activities: Vec<WorkItemActivity>,
    /// What the status prints for it: its line, and the line of the last of
    /// `activities` where it has one.
    lines: String,
}

/// What the test of the units makes of one unit.
#[derive(Clone, Debug)]
enum DrawnWorkUnit {
    /// A run of the test stage at its first step, with work items in landing
    /// order.
    AtStep(Vec<DrawnWorkItem>),
    BeforeFirstStep,
    /// A unit in which no stage has started, as where a session only posted a
    /// message.
    NoRun,
    Archived,
    Finished,
    /// The log has a line that no katai reads.
    Damaged,
}

/// Draws one thing that happens to a work item outside a step, with what the
/// status prints of it. A push comes with the `CheckFindingCounts` of the work item
/// and without them.
fn drawn_activity() -> impl Strategy<Value = (WorkItemActivity, &'static str)> {
    let commit = "9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00";
    let counts = |open: u32| json!({"total": 21, "open": open});
    prop::sample::select(vec![
        (json!({"started": {"commit": commit}}), "started at 9e01d4a"),
        (
            json!({"checks_prepared": {"commit": commit, "findings": counts(5)}}),
            "checks prepared at 9e01d4a, 5 of 21 findings open",
        ),
        (
            json!({"check_answer_submitted": {"commit": commit, "check": "cold-read", "findings": counts(4)}}),
            "answer to cold-read submitted at 9e01d4a, 4 of 21 findings open",
        ),
        (
            json!({"pushed": {"commit": commit, "findings": counts(0)}}),
            "pushed at 9e01d4a, 0 of 21 findings open",
        ),
        (json!({"pushed": {"commit": commit}}), "pushed at 9e01d4a"),
    ])
    .prop_map(|(a, text)| (serde_json::from_value(a).unwrap(), text))
}

/// Draws work items with different slugs in any order, each with or without a
/// ticket and a status, and with up to three things that happen to it outside a
/// step. A ticket can hold a line feed.
fn drawn_work_items() -> impl Strategy<Value = Vec<DrawnWorkItem>> {
    let status = prop::sample::select(vec![
        (None, "no status"),
        (Some(WorkItemStatus::Draft), "draft"),
        (Some(WorkItemStatus::Approved), "approved"),
        (Some(WorkItemStatus::Reviewed), "reviewed"),
        (Some(WorkItemStatus::Merged), "merged"),
    ]);
    let ticket = prop::option::of("#[0-9]{1,3}(\n[a-z]{1,3})?");
    let activities = prop::collection::vec(drawn_activity(), 0..=3);
    prop::collection::btree_map(drawn_slug(), (ticket, status, activities), 0..4)
        .prop_map(|drawn| {
            drawn
                .into_iter()
                .map(|(slug, (ticket, (status, word), activities))| {
                    let line = match &ticket {
                        None => format!("  {slug}: {word}\n"),
                        Some(t) => format!("  {slug} {}: {word}\n", t.replace('\n', r"\n")),
                    };
                    let last = activities.last();
                    let last = last.map_or_else(String::new, |(_, text)| format!("    {text}\n"));
                    DrawnWorkItem {
                        work_item: WorkItem {
                            slug,
                            ticket,
                            status,
                        },
                        activities: activities.into_iter().map(|(a, _)| a).collect(),
                        lines: line + &last,
                    }
                })
                .collect::<Vec<_>>()
        })
        // The map is sorted by the slugs, and the landing order need not be.
        .prop_shuffle()
}

fn drawn_work_unit() -> impl Strategy<Value = DrawnWorkUnit> {
    prop_oneof![
        // Only this state has work items, which differ from draw to draw, so it is
        // drawn more often than the others.
        3 => drawn_work_items().prop_map(DrawnWorkUnit::AtStep),
        1 => Just(DrawnWorkUnit::BeforeFirstStep),
        1 => Just(DrawnWorkUnit::NoRun),
        1 => Just(DrawnWorkUnit::Archived),
        1 => Just(DrawnWorkUnit::Finished),
        1 => Just(DrawnWorkUnit::Damaged),
    ]
}

/// Starts a unit in the repository whose main worktree is `c`, and returns its
/// key.
async fn start_unit(store: &EventStore, c: &MainWorktreePath) -> WorkUnitKey {
    let (u, _) = start_work_unit_in_repository(store, c, &origin_at_a_fixed_time())
        .await
        .unwrap();
    u
}

/// Starts a unit as `start_unit` does, and appends the event `k` to its log.
async fn start_unit_with(
    store: &EventStore,
    c: &MainWorktreePath,
    k: impl EventKind<Log = WorkUnitLog> + Send + 'static,
) {
    let u = start_unit(store, c).await;
    store
        .append_to_work_unit_log(&u, k, origin_at_a_fixed_time(), Vec::new())
        .await
        .unwrap();
}

/// Makes the unit `u`, whose number is the next one of the repository with the
/// main worktree `c`. It starts at `at`, by the session `session` of Claude Code,
/// with a run of the test stage, which is at its first step and has the work
/// items `work_items`. A session that starts a second unit leaves its first one,
/// and katai then archives that one where it has no brief. So each unit of a test
/// needs a session of its own.
pub(crate) async fn make_unit_at_step(
    store: &Arc<EventStore>,
    c: &MainWorktreePath,
    u: &WorkUnitKey,
    session: &str,
    at: Timestamp,
    work_items: Vec<WorkItem>,
) {
    // The test stage refuses a start without a work item, so the start has one,
    // `a`. A start without the number of a unit makes a new unit. `a_start` makes a main worktree out of `feed`, and `c` replaces it.
    let start = StageCall {
        main_worktree: c.clone(),
        at,
        ..a_start("feed", session, None, WORK_ITEM_A_OPTIONS)
    };
    call_stage::<TestStage>(store, start).await.unwrap();
    // The work items of a unit are those of its latest step.
    append_changed_step(store, u, |s| StepInvoked {
        work_items: Some(WorkItems::try_from(work_items).unwrap()),
        ..s
    })
    .await;
}

/// Makes the unit `drawn` with the key `u`, whose number is the next one of the
/// repository with the main worktree `c`. A damaged unit is only started here,
/// because its log gets the wrong line once the event store is closed.
async fn make_drawn_unit(
    store: &Arc<EventStore>,
    c: &MainWorktreePath,
    u: &WorkUnitKey,
    drawn: &DrawnWorkUnit,
) {
    match drawn {
        DrawnWorkUnit::AtStep(drawn) => {
            let work_items = drawn.iter().map(|d| d.work_item.clone()).collect();
            let at = origin_at_a_fixed_time().at;
            // Two repositories of one test both have a unit 1.
            let session = format!("{}-{}", u.repository_folder_name, u.number);
            make_unit_at_step(store, c, u, &session, at, work_items).await;
            for d in drawn {
                for activity in d.activities.clone() {
                    let work_item = d.work_item.slug.clone();
                    let e = WorkItemActivityRecorded {
                        work_item,
                        activity,
                    };
                    store
                        .append_to_work_unit_log(u, e, origin_at_a_fixed_time(), Vec::new())
                        .await
                        .unwrap();
                }
            }
        }
        DrawnWorkUnit::BeforeFirstStep => {
            let run_started = RunStarted {
                stage: TestStage::NAME.to_owned(),
                worktree: resolved_path_of("/src/a-worktree"),
                deferred_start: None,
            };
            start_unit_with(store, c, run_started).await;
        }
        DrawnWorkUnit::NoRun | DrawnWorkUnit::Damaged => {
            start_unit(store, c).await;
        }
        DrawnWorkUnit::Archived => start_unit_with(store, c, WorkUnitArchived {}).await,
        DrawnWorkUnit::Finished => start_unit_with(store, c, WorkUnitFinished {}).await,
    }
}

/// Makes the units `drawn`, numbered from 1, in the repository whose main
/// worktree is `c`, on an event store of the data folder `data` that is closed
/// again at the end.
fn make_drawn_units(data: &Path, c: &MainWorktreePath, drawn: &[DrawnWorkUnit]) {
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, data);
    let key = |number| WorkUnitKey {
        repository_folder_name: repository_folder_name(c),
        number,
    };
    for (number, d) in (1..).zip(drawn) {
        rt.block_on(make_drawn_unit(&store, c, &key(number), d));
    }
    rt.block_on(join_all_tasks(store.close()));
    for (number, d) in (1..).zip(drawn) {
        if matches!(d, DrawnWorkUnit::Damaged) {
            let u = key(number);
            // The log then holds one line alone, of a kind that no katai knows.
            let line = a_changed_line(&u, "work_unit_started", "no_such_kind");
            write_log(&work_unit_log_path(data, &u), &[], &line);
        }
    }
}

/// Returns the lines that a command prints of the unit `d` with the number
/// `number`. `test` is the name of the test stage, and `list` that of its first
/// step. The line of a damaged unit is there without its error.
fn expected_unit_lines(number: u32, d: &DrawnWorkUnit) -> String {
    match d {
        DrawnWorkUnit::AtStep(work_items) => {
            let lines: String = work_items.iter().map(|d| d.lines.as_str()).collect();
            format!("unit {number}: test at list\n{lines}")
        }
        DrawnWorkUnit::BeforeFirstStep => {
            format!("unit {number}: test, before its first step\n")
        }
        DrawnWorkUnit::NoRun => format!("unit {number}: no run\n"),
        DrawnWorkUnit::Archived => format!("unit {number} (archived): no run\n"),
        DrawnWorkUnit::Finished => format!("unit {number} (finished): no run\n"),
        DrawnWorkUnit::Damaged => format!("unit {number}: damaged\n"),
    }
}

/// Returns the lines of those of the units `drawn`, numbered from 1, that
/// `is_printed` picks.
fn expected_lines_of(drawn: &[DrawnWorkUnit], is_printed: fn(&DrawnWorkUnit) -> bool) -> String {
    (1..)
        .zip(drawn)
        .filter(|(_, d)| is_printed(d))
        .map(|(number, d)| expected_unit_lines(number, d))
        .collect()
}

/// Returns whether `d` is a unit in flight.
fn is_in_flight(d: &DrawnWorkUnit) -> bool {
    matches!(
        d,
        DrawnWorkUnit::AtStep(_) | DrawnWorkUnit::BeforeFirstStep | DrawnWorkUnit::NoRun
    )
}

/// Returns the lines that the status prints of the units `drawn`, numbered from
/// 1: those of the units in flight and then the line that counts the others.
fn expected_status_lines(drawn: &[DrawnWorkUnit]) -> String {
    let in_flight = expected_lines_of(drawn, is_in_flight);
    let count =
        |is_counted: fn(&DrawnWorkUnit) -> bool| drawn.iter().filter(|d| is_counted(d)).count();
    let archived = count(|d| matches!(d, DrawnWorkUnit::Archived));
    let finished = count(|d| matches!(d, DrawnWorkUnit::Finished));
    let damaged = match count(|d| matches!(d, DrawnWorkUnit::Damaged)) {
        0 => String::new(),
        n => format!(", {n} damaged"),
    };
    format!("{in_flight}other units: {archived} archived, {finished} finished{damaged}\n")
}

/// Returns the lines that the list prints of the units `drawn` of one
/// repository, numbered from 1, with the archived and the finished ones where
/// `ended` is true.
fn expected_list_lines(drawn: &[DrawnWorkUnit], ended: bool) -> String {
    let (lines, no_unit) = if ended {
        (expected_lines_of(drawn, |_| true), "no unit\n")
    } else {
        // A damaged unit may be in flight, so the list has it.
        let is_listed = |d: &DrawnWorkUnit| is_in_flight(d) || matches!(d, DrawnWorkUnit::Damaged);
        (expected_lines_of(drawn, is_listed), "no unit in flight\n")
    };
    if lines.is_empty() {
        no_unit.to_owned()
    } else {
        lines
    }
}

/// Returns `printed`, what the list printed, with the error cut off from the
/// line of each damaged unit. Fails where such an error does not name the first
/// line of the log, which is the wrong one.
fn check_and_strip_errors(printed: &str) -> Result<String, TestCaseError> {
    let mut lines = String::new();
    for line in printed.lines() {
        // A slug, a ticket and a path of these tests hold no such text.
        let kept = match line.split_once(": damaged, ") {
            Some((unit, error)) => {
                prop_assert!(error.contains("line 1:"), "{}", line);
                format!("{unit}: damaged")
            }
            None => line.to_owned(),
        };
        lines += &(kept + "\n");
    }
    Ok(lines)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn the_status_and_the_list_print_the_units_of_a_repository(
        drawn in prop::collection::vec(drawn_work_unit(), 0..6),
        other in prop::option::of(prop::collection::vec(drawn_work_unit(), 1..4)),
    ) {
        // A server runs on one repository with the units `drawn`, and in some cases
        // on a second one with the units `other`. Each output is compared with lines
        // that the test makes from the drawn units.

        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let (worktree, other_worktree) = (TempDir::new().unwrap(), TempDir::new().unwrap());
        // The command sends the resolved path of the main worktree.
        let path_of = |t: &TempDir| {
            MainWorktreePath::from_resolved(resolve_folder(t.path()).unwrap())
        };
        let (c, other_c) = (path_of(&worktree), path_of(&other_worktree));
        // The server hands its event store to nobody. It reads every log at its
        // start, so the units are made before that.
        make_drawn_units(f.data_folder(), &c, &drawn);
        if let Some(other) = &other {
            make_drawn_units(f.data_folder(), &other_c, other);
        }
        let (serving, bound) = serve_on(&f);
        let server = discovered_at(bound, REQUEST_TIMEOUT);

        // katai records a repository with its first unit, so a repository without
        // a unit is not in the list of all repositories.
        let mut recorded: Vec<(&MainWorktreePath, &[DrawnWorkUnit])> = Vec::new();
        if !drawn.is_empty() {
            recorded.push((&c, &drawn));
        }
        if let Some(other) = &other {
            recorded.push((&other_c, other));
        }
        recorded.sort_by_key(|(c, _)| c.as_path());
        // The list is printed for the first repository and for all of them, each
        // without and with the ended units.
        for ended in [false, true] {
            let list_of = |c: Option<&MainWorktreePath>| {
                let q = WorkUnitListQuery { main_worktree: c.cloned(), includes_ended: ended };
                let r = request_work_unit_list(&server, &q).unwrap();
                check_and_strip_errors(&format_work_unit_list(&r, ended, c.is_none()))
            };
            prop_assert_eq!(list_of(Some(&c))?, expected_list_lines(&drawn, ended));
            let of_all: String = recorded
                .iter()
                .map(|(c, units)| {
                    c.as_path().display().to_string() + "\n" + &expected_list_lines(units, ended)
                })
                .collect();
            let of_all = if recorded.is_empty() {
                expected_list_lines(&[], ended)
            } else {
                of_all
            };
            prop_assert_eq!(list_of(None)?, of_all);
        }

        // A request without a main worktree gives the lines on the server and the
        // session alone, and the lines of the units follow them.
        let status_of = |c: Option<&MainWorktreePath>| {
            let s = request_status(&server, c, None).unwrap();
            status_lines(&server, &s)
        };
        prop_assert_eq!(status_of(Some(&c)), status_of(None) + &expected_status_lines(&drawn));
        serving.stop_cleanly();
    }
}

/// Writes the plan of `work_item` into the artifacts of the unit `u`. Its header
/// has no line for the branch where `branch` is `None`, which makes it wrong.
pub(crate) fn write_plan(data: &Path, u: &WorkUnitKey, work_item: &str, branch: Option<&str>) {
    let artifacts = work_unit_folder(data, u).join("artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let branch_line = branch.map_or_else(String::new, |b| format!("Branch: {b}\n"));
    let text = format!("{branch_line}Base: main\nPR title: a title\n\n# Outcome\n");
    fs::write(artifacts.join(format!("{work_item}-plan.md")), text).unwrap();
}

/// The plan of a work item on the disk.
#[derive(Clone, Debug)]
enum DrawnPlan {
    Missing,
    /// The header names this branch.
    WithBranch(String),
    /// The header has no line for the branch.
    WithoutBranch,
}

fn drawn_plan() -> impl Strategy<Value = DrawnPlan> {
    prop_oneof![
        1 => Just(DrawnPlan::Missing),
        3 => "[a-z]{1,8}(/[a-z]{1,8})?".prop_map(DrawnPlan::WithBranch),
        1 => Just(DrawnPlan::WithoutBranch),
    ]
}

/// Draws a time between 2001 and 2033, to the microsecond.
fn drawn_time() -> impl Strategy<Value = Timestamp> {
    (1_000_000_000_000_000i64..2_000_000_000_000_000)
        .prop_map(|t| Timestamp::from_microsecond(t).unwrap())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn the_branches_of_a_unit_are_those_of_its_plans(
        plans in prop::collection::btree_map(drawn_slug(), drawn_plan(), 0..=4),
        at in drawn_time(),
    ) {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let data = f.data_folder();
        let worktree = TempDir::new().unwrap();
        let c = MainWorktreePath::from_resolved(resolve_folder(worktree.path()).unwrap());
        let u = WorkUnitKey { repository_folder_name: repository_folder_name(&c), number: 1 };
        // The server reads every log at its start, so the unit is made before that.
        {
            let rt = Runtime::new().unwrap();
            let (store, _panic_notices) = started(&rt, data);
            let work_items = plans
                .keys()
                .map(|slug| WorkItem { slug: slug.clone(), ticket: None, status: None })
                .collect();
            rt.block_on(make_unit_at_step(&store, &c, &u, "s1", at, work_items));
            rt.block_on(join_all_tasks(store.close()));
        }
        for (slug, plan) in &plans {
            match plan {
                DrawnPlan::Missing => {}
                DrawnPlan::WithBranch(b) => write_plan(data, &u, slug.as_str(), Some(b)),
                DrawnPlan::WithoutBranch => write_plan(data, &u, slug.as_str(), None),
            }
        }
        let (serving, bound) = serve_on(&f);
        let branches_of = |work_unit_number| {
            let q = WorkUnitRequestQuery { main_worktree: c.clone(), work_unit_number };
            request_work_unit_branches(&discovered_at(bound, REQUEST_TIMEOUT), &q)
        };
        // Returns the reason of a failed request, which has one line.
        let reason_of = |e: ClientError| match e.error_response() {
            Some(ErrorResponse::Reason(r)) if r.lines().count() == 1 => r.clone(),
            other => panic!("{other:?} is no reason of one line"),
        };

        let wrong = plans.iter().find(|(_, p)| matches!(p, DrawnPlan::WithoutBranch));
        match (branches_of(1), wrong) {
            (Ok(answer), None) => {
                let expected: BTreeMap<String, String> = plans
                    .iter()
                    .filter_map(|(slug, p)| match p {
                        DrawnPlan::WithBranch(b) => Some((slug.to_string(), b.clone())),
                        DrawnPlan::Missing | DrawnPlan::WithoutBranch => None,
                    })
                    .collect();
                let given: BTreeMap<String, String> = answer
                    .branches
                    .iter()
                    .map(|(slug, b)| (slug.to_string(), b.to_text()))
                    .collect();
                prop_assert_eq!(given, expected);
                // The server takes the time from the id of the unit's first event,
                // which holds it to the millisecond.
                let to_the_millisecond =
                    Timestamp::from_millisecond(at.as_millisecond()).unwrap();
                prop_assert_eq!(answer.started_at, to_the_millisecond);
            }
            // The first wrong plan ends the request.
            (Err(e), Some((slug, _))) => {
                let reason = reason_of(e);
                prop_assert!(reason.contains(&format!("{slug}-plan.md")), "{}", reason);
            }
            (answer, wrong) => prop_assert!(false, "{answer:?} with the wrong plan {wrong:?}"),
        }
        reason_of(branches_of(2).unwrap_err());
        serving.stop_cleanly();
    }
}

/// The ids of the sessions in the test of the reports. The first of them starts
/// unit 1, on which the sessions report.
const REPORTING_SESSIONS: [&str; 3] = ["s1", "s2", "s3"];

/// What a session does in the test of the reports on unit 1.
#[derive(Clone, Debug)]
enum SessionAction {
    /// It starts the test stage in unit 1, and so takes the unit.
    Start,
    /// It starts the test stage in a new unit, and so lets go of unit 1 where it
    /// holds it.
    StartElsewhere,
    Report(WorkItemActivityRecorded),
}

/// Draws an action with the session that takes it. Most are reports, on one of
/// the two work items of the unit, `a` and `b`, or on `unknown`.
fn drawn_session_action() -> impl Strategy<Value = (&'static str, SessionAction)> {
    let report = (
        prop::sample::select(vec!["a", "b", "unknown"]),
        drawn_work_item_activity_recorded(),
    )
        .prop_map(|(slug, e)| {
            SessionAction::Report(WorkItemActivityRecorded {
                work_item: Slug::try_from(slug.to_owned()).unwrap(),
                ..e
            })
        });
    let action = prop_oneof![
        2 => Just(SessionAction::Start),
        1 => Just(SessionAction::StartElsewhere),
        5 => report,
    ];
    (prop::sample::select(&REPORTING_SESSIONS[..]), action)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn only_the_session_that_holds_a_unit_reports_on_its_work_items(
        actions in prop::collection::vec(drawn_session_action(), 1..=6),
    ) {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let data = f.data_folder();
        let worktree = TempDir::new().unwrap();
        let folder = resolve_folder(worktree.path()).unwrap();
        let c = MainWorktreePath::from_resolved(folder.clone());
        let u = WorkUnitKey { repository_folder_name: repository_folder_name(&c), number: 1 };
        // The server reads every log at its start, so the unit is made before that.
        {
            let rt = Runtime::new().unwrap();
            let (store, _panic_notices) = started(&rt, data);
            let work_items = ["a", "b"]
                .map(|slug| WorkItem {
                    slug: Slug::try_from(slug.to_owned()).unwrap(),
                    ticket: None,
                    status: None,
                })
                .to_vec();
            let at = origin_at_a_fixed_time().at;
            rt.block_on(make_unit_at_step(&store, &c, &u, "s1", at, work_items));
            rt.block_on(join_all_tasks(store.close()));
        }
        let (serving, bound) = serve_on(&f);
        let server = discovered_at(bound, REQUEST_TIMEOUT);
        // `make_unit_at_step` made the unit in a session of `claude-code` too.
        let session = claude_code_session;
        // Checks that `answer` is the error `status`, whose reason has one line.
        let check_refusal = |answer: Result<(), ClientError>, status: StatusCode| {
            let e = answer.unwrap_err();
            prop_assert!(
                matches!(&e, ClientError::RequestFailed {
                    error: RequestError::ErrorStatus {
                        status: s,
                        response: Some(ErrorResponse::Reason(r)),
                    },
                    ..
                } if *s == status && r.lines().count() == 1),
                "{:?} is not {}", e, status
            );
            Ok(())
        };

        let mut holder = Some(REPORTING_SESSIONS[0]);
        for (id, action) in actions {
            let caller = session(id);
            match action {
                SessionAction::Start => {
                    // The start names the work item `a` for its run alone. The
                    // unit keeps both, because `list` changes no work item.
                    let r = start_request(worktree.path(), Some(1));
                    request_step(&server, &r, &caller).unwrap();
                    holder = Some(id);
                }
                SessionAction::StartElsewhere => {
                    let r = start_request(worktree.path(), None);
                    request_step(&server, &r, &caller).unwrap();
                    holder = holder.filter(|h| *h != id);
                }
                SessionAction::Report(event) => {
                    let log = work_unit_log_path(data, &u);
                    let log_before = fs::read(&log).unwrap();
                    let files_before = recorded_files(data);
                    let r = WorkItemActivityRequest {
                        main_worktree: c.clone(),
                        work_unit_number: 1,
                        working_folder: worktree.path().to_path_buf(),
                        event: event.clone(),
                    };
                    let answer = send_http_request::<()>(
                        &server,
                        WORK_ITEM_ACTIVITY_ROUTE,
                        Some(&caller),
                        |c, url| c.post(url).json(&r),
                    );
                    let is_known = event.work_item.as_str() != "unknown";
                    if holder == Some(id) && is_known {
                        answer.unwrap();
                        // The log gets one line, which holds the report and its
                        // session.
                        let log_after = fs::read(&log).unwrap();
                        let line = log_after.strip_prefix(&log_before[..]).unwrap();
                        let recorded =
                            RecordedEvent::from_line(line, &WorkUnitLog(u.clone())).unwrap();
                        prop_assert_eq!(recorded.event, Event::from(event));
                        prop_assert_eq!(recorded.meta.agent, Some(agent_session_of(&caller)));
                        prop_assert_eq!(recorded.meta.working_folder.as_ref(), Some(&folder));
                    } else {
                        // A session that does not hold the unit is told so, also
                        // where the work item is unknown too.
                        let status = if holder == Some(id) {
                            StatusCode::BAD_REQUEST
                        } else {
                            StatusCode::CONFLICT
                        };
                        check_refusal(answer, status)?;
                        prop_assert_eq!(recorded_files(data), files_before);
                    }
                }
            }

            // Whatever the action was, the server says of each session whether it
            // holds the unit.
            for asking in REPORTING_SESSIONS {
                let q = WorkUnitRequestQuery { main_worktree: c.clone(), work_unit_number: 1 };
                let answer = send_http_request::<()>(
                    &server,
                    WORK_UNIT_HOLDER_CHECK_ROUTE,
                    Some(&session(asking)),
                    |c, url| c.get(url).query(&q),
                );
                if holder == Some(asking) {
                    answer.unwrap();
                } else {
                    check_refusal(answer, StatusCode::CONFLICT)?;
                }
            }
        }
        serving.stop_cleanly();
    }
}

proptest! {
    #[test]
    fn a_command_asks_loopback_where_an_address_binds_every_address(
        port in any::<u16>(),
        a in any::<IpAddr>(),
    ) {
        let at = |ip: IpAddr| SocketAddr::new(ip, port);
        prop_assert_eq!(
            connect_address(at(Ipv4Addr::UNSPECIFIED.into())),
            at(Ipv4Addr::LOCALHOST.into())
        );
        prop_assert_eq!(
            connect_address(at(Ipv6Addr::UNSPECIFIED.into())),
            at(Ipv6Addr::LOCALHOST.into())
        );
        // A drawn address is almost never unspecified, and the two checks
        // above cover the one that is.
        if !a.is_unspecified() {
            prop_assert_eq!(connect_address(at(a)), at(a));
        }
    }
}
