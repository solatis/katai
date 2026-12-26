//! The tests of the client. Each runs on temporary homes with real
//! servers, real sockets on the loopback address and real files.

use super::*;
use crate::server::start;
use crate::server::tests::{BIND_ANY_PORT, Serving, a_home, serve_in_background};
use proptest::prelude::*;
use std::any::Any;
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread;

/// How long a command of the tests waits for each response: long enough
/// for a server of the tests, and short, because a row with a listener that
/// never responds waits all of it.
const TEST_TIMEOUT: Duration = Duration::from_millis(500);

/// Writes settings into the home of `f` that bind `address`.
fn write_bind_setting(f: &KataiPaths, address: SocketAddr) {
    fs::write(
        f.user_settings_file(),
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
fn serve_on(f: &KataiPaths) -> (Serving, SocketAddr) {
    let s = start(f).unwrap();
    let bound = recorded_address(f);
    (serve_in_background(s), bound)
}

/// Returns the address that the settings of the home of `f` bind. For a
/// home of `BIND_ANY_PORT` it is `127.0.0.1:0`, which the command asks as
/// it is, and where no connection succeeds.
fn settings_address(f: &KataiPaths) -> SocketAddr {
    read_settings_file(f.user_settings_file(), parse_user_settings)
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
    RecordUnreadable(PathBuf),
    ServerSilent(SocketAddr, PathBuf),
    /// The address, and the server's version where the record names that
    /// address.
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
/// lives, because the thread returns its stream.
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

/// Returns the outcome that `discover_server` gave as a value of `Outcome`.
fn outcome_of(r: &Result<DiscoveredServer, ClientError>) -> Option<Outcome> {
    match r {
        Ok(r) => Some(Outcome::Discovered(r.address)),
        Err(ClientError::NoServer { asked }) => Some(Outcome::NoServer(*asked)),
        Err(ClientError::WrongDataFolder {
            asked,
            other_data_folder,
        }) => Some(Outcome::WrongDataFolder(*asked, other_data_folder.clone())),
        Err(ClientError::RecordUnreadable { path, .. }) => {
            Some(Outcome::RecordUnreadable(path.clone()))
        }
        Err(ClientError::ServerSilent { data_folder, asked }) => {
            Some(Outcome::ServerSilent(*asked, data_folder.clone()))
        }
        Err(ClientError::UnsupportedApiVersion {
            asked,
            server_version,
        }) => Some(Outcome::UnsupportedApiVersion(
            *asked,
            server_version.clone(),
        )),
        // `Settings`, `Folders` and `NoClient` are failures of a step that
        // no row prepares, and `discover_server` gives no case of the
        // request after the greeting. A row that gets one of them fails.
        Err(_) => None,
    }
}

/// Returns the values that the line of the outcome `o` names.
fn named_in_line(o: &Outcome) -> Vec<String> {
    match o {
        Outcome::Discovered(_) => Vec::new(),
        Outcome::NoServer(asked) => vec![asked.to_string()],
        Outcome::WrongDataFolder(asked, other) => vec![asked.to_string(), other.clone()],
        Outcome::RecordUnreadable(path) => vec![path.display().to_string()],
        Outcome::ServerSilent(asked, data_folder) => {
            vec![asked.to_string(), data_folder.display().to_string()]
        }
        // The line names the address, both katai versions where it knows
        // them, and `API_PREFIX`, the prefix that this command speaks.
        Outcome::UnsupportedApiVersion(asked, server_version) => [
            Some(asked.to_string()),
            server_version.clone(),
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
    use crate::folders::{RawPathOverrides, katai_paths, read_overrides};
    let links = tempfile::TempDir::new().unwrap();
    let link = links.path().join("home");
    std::os::unix::fs::symlink(f.user_settings_file().parent().unwrap(), &link).unwrap();
    let given = RawPathOverrides {
        home: Some(link),
        user_settings_file: None,
    };
    // `None` stands for the system's folders, which a given home does not
    // need.
    let through_link = katai_paths(&read_overrides(given).unwrap(), None).unwrap();
    (links, through_link)
}

/// Returns the rows where a home is given through a link. A link to a
/// folder needs rights of its own on Windows, so the rows run elsewhere.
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
                    ..Prepared::expecting(Outcome::ServerSilent(bound, f.data_folder().clone()))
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
                ..Prepared::expecting(Outcome::RecordUnreadable(path))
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
                    ..Prepared::expecting(Outcome::ServerSilent(address, f.data_folder().clone()))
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
            ..Prepared::expecting(Outcome::ServerSilent(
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
        // here, and its servers end their runs when the panic drops them.
        for s in p.servers {
            s.stop_cleanly();
        }
        // The kept values, such as a held lock or the temporary folder of a
        // link that a server serves through, stay until its servers stop.
        drop(p.kept);
    }
}

/// Returns a server at `address` as `discover_server` returns it after the
/// greeting. Its data folder is made up, because `request_status` uses the
/// address alone.
fn discovered_at(address: SocketAddr) -> DiscoveredServer {
    DiscoveredServer {
        address,
        response: HelloResponse {
            data_folder: "/data".to_owned(),
            version: KATAI_VERSION.to_owned(),
        },
    }
}

/// Draws no session, or one of a drawn agent whose id is a text without a
/// control character and without a space at either end. HTTP drops a space
/// at an end of a header's value.
fn drawn_calling_session() -> impl Strategy<Value = Option<AgentSession>> {
    let id = r"[^\p{Cc} ]([^\p{Cc}]{0,20}[^\p{Cc} ])?";
    prop::option::of(
        ("[a-z-]{1,12}", id).prop_map(|(name, session)| AgentSession::new(name, session)),
    )
}

/// How many sessions the step of the status draws. It is lower than the
/// default of proptest, because each opens a connection.
const STATUS_CASES: u32 = 64;

#[test]
fn the_status_gives_back_the_session_that_called() {
    // One server serves every case, because a status changes nothing. The test
    // uses the command's own time limit. The short `TEST_TIMEOUT` is for the
    // rows whose listener never answers, and this server always does.
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let (serving, bound) = serve_on(&f);
    let server = discovered_at(bound);
    proptest!(ProptestConfig::with_cases(STATUS_CASES), |(caller in drawn_calling_session())| {
        let s = request_status(&server, caller.as_ref(), REQUEST_TIMEOUT).unwrap();
        prop_assert_eq!(s.agent, caller);
    });
    serving.stop_cleanly();
}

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
        let caller = AgentSession::new("codex".to_owned(), id);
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
    caller: Option<AgentSession>,
    is_expected: fn(&RequestError) -> bool,
    named: Vec<String>,
}

#[test]
fn the_status_gives_back_the_session_that_called_and_a_request_that_fails_says_why_in_one_line() {
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let (serving, bound) = serve_on(&f);

    // The status gives back each drawn session, and none where no session
    // calls. One server serves every case, because a status changes nothing.
    // Each case passes `REQUEST_TIMEOUT`, the command's own time limit. This
    // server always answers, so no case waits all of it. The short
    // `TEST_TIMEOUT` is for the rows below whose listener never answers.
    proptest!(ProptestConfig::with_cases(STATUS_CASES), |(caller in drawn_calling_session())| {
        let s = request_status(&discovered_at(bound), caller.as_ref(), REQUEST_TIMEOUT).unwrap();
        prop_assert_eq!(s.agent, caller);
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
                    RequestError::Refused {
                        status: StatusCode::INTERNAL_SERVER_ERROR,
                        reason: None,
                    }
                )
            },
            named: vec![broken.to_string(), "500".to_owned()],
        },
        FailingRow {
            name: "a real server that refuses an empty id",
            address: bound,
            caller: Some(AgentSession::new("codex".to_owned(), String::new())),
            is_expected: |e| {
                matches!(
                    e,
                    RequestError::Refused {
                        status: StatusCode::BAD_REQUEST,
                        reason: Some(_),
                    }
                )
            },
            named: vec![SESSION_HEADER.to_owned()],
        },
    ];
    for r in rows {
        let name = r.name;
        let e =
            request_status(&discovered_at(r.address), r.caller.as_ref(), TEST_TIMEOUT).unwrap_err();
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
                RequestError::Refused { reason, .. } => {
                    assert!(reason.as_ref().is_none_or(|r| *r == line), "{name}: {line}");
                }
                RequestError::NoValidResponse(e) => {
                    assert!(
                        line.ends_with(&last_source(e).to_string()),
                        "{name}: {line}"
                    );
                }
            }
        }
    }
    serving.stop_cleanly();
}

proptest! {
    #[test]
    fn a_command_asks_loopback_where_an_address_binds_every_address(
        port in any::<u16>(),
        a in any::<IpAddr>(),
    ) {
        let at = |ip: IpAddr| SocketAddr::new(ip, port);
        prop_assert_eq!(
            address_to_ask(at(Ipv4Addr::UNSPECIFIED.into())),
            at(Ipv4Addr::LOCALHOST.into())
        );
        prop_assert_eq!(
            address_to_ask(at(Ipv6Addr::UNSPECIFIED.into())),
            at(Ipv6Addr::LOCALHOST.into())
        );
        // A drawn address is almost never unspecified, and the two checks
        // above cover the one that is.
        if !a.is_unspecified() {
            prop_assert_eq!(address_to_ask(at(a)), at(a));
        }
    }
}
