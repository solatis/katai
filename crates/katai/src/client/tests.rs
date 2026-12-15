//! The tests of the client. Each runs on temporary homes with real
//! servers, real sockets on the loopback address and real files.

use super::*;
use crate::folders::{GivenPaths, katai_folders, read_overrides};
use crate::server::start;
use crate::server::tests::{BIND_ANY_PORT, Serving, a_home, serve_in_background};
use proptest::prelude::*;
use std::any::Any;
use std::fs;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

/// How long a command of the tests waits for each answer: long enough for
/// a server of the tests, and short, because a row with a listener that
/// never answers waits all of it.
const TEST_TIMEOUT: Duration = Duration::from_millis(500);

/// Writes settings into the home of `f` that bind `address`.
fn bind_to(f: &KataiFolders, address: SocketAddr) {
    fs::write(f.settings_file(), format!("server:\n  bind: {address}\n")).unwrap();
}

/// Returns the address that the record of the server in the data folder of
/// `f` names.
fn recorded_address(f: &KataiFolders) -> SocketAddr {
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(server_record_place(f.data_folder())).unwrap()).unwrap();
    record["address"].as_str().unwrap().parse().unwrap()
}

/// Writes a record into the data folder of `f` that names `address` and
/// `version`, as a server writes it.
fn write_record(f: &KataiFolders, address: SocketAddr, version: &str) {
    fs::create_dir_all(f.data_folder()).unwrap();
    let record = serde_json::json!({
        "process_id": std::process::id(),
        "address": address.to_string(),
        "version": version,
    });
    fs::write(
        server_record_place(f.data_folder()),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
}

/// Takes the lock of the data folder of `f`, as a server does, and returns
/// it to be kept while the command runs.
fn hold_lock(f: &KataiFolders) -> Box<dyn Any> {
    let held = lock_without_wait(&server_record_place(f.data_folder())).unwrap();
    Box::new(held.unwrap())
}

/// Starts a server on the home of `f` and serves it, and returns it with
/// the address that it bound.
fn serve_on(f: &KataiFolders) -> (Serving, SocketAddr) {
    let s = start(f).unwrap();
    let bound = recorded_address(f);
    (serve_in_background(s), bound)
}

/// Returns the address that the settings of the home of `f` bind. For a
/// home of `BIND_ANY_PORT` it is `127.0.0.1:0`, which the command asks as
/// it is, and where no connection succeeds.
fn settings_address(f: &KataiFolders) -> SocketAddr {
    read_settings(f.settings_file()).unwrap().bind_or_default()
}

/// What a row expects of `reach_server`: the address where it reaches a
/// server of its data folder, or the case of the error with the values
/// that the error's one-line message names.
#[derive(Debug, PartialEq)]
enum Outcome {
    Reached(SocketAddr),
    NoServer(SocketAddr),
    OtherDataFolder(SocketAddr, String),
    RecordUnreadable(PathBuf),
    ServerSilent(SocketAddr, PathBuf),
    /// The address, and the server's version where the record names that
    /// address.
    OtherApiVersion(SocketAddr, Option<String>),
}

/// Starts a listener of the test that answers one request with 404, as a
/// server older than the command does, and returns its address and the
/// thread that answers.
fn not_found_listener() -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let answers = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut request = BufReader::new(&stream);
        // The request is read whole before the answer, because a socket
        // that closes with unread bytes resets the connection, and the
        // command would then see no answer.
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
        (&stream)
            .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .unwrap();
    });
    (address, answers)
}

/// A check that a row runs on its home after the command returned.
type After = Box<dyn FnOnce(&KataiFolders)>;

/// What a row prepared: the outcome it expects, the folders that the
/// command runs on where they are not the row's home, the servers that it
/// started, what else has to live while the command runs, and its check
/// after the command.
struct Prepared {
    expected: Outcome,
    folders: Option<KataiFolders>,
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
type Prepare = fn(&KataiFolders) -> Prepared;

/// Returns the outcome that `reach_server` gave as a value of `Outcome`.
fn outcome_of(r: &Result<Reached, ClientError>) -> Option<Outcome> {
    match r {
        Ok(r) => Some(Outcome::Reached(r.address)),
        Err(ClientError::NoServer { asked }) => Some(Outcome::NoServer(*asked)),
        Err(ClientError::OtherDataFolder {
            asked,
            other_data_folder,
        }) => Some(Outcome::OtherDataFolder(*asked, other_data_folder.clone())),
        Err(ClientError::RecordUnreadable { place, .. }) => {
            Some(Outcome::RecordUnreadable(place.clone()))
        }
        Err(ClientError::ServerSilent { data_folder, asked }) => {
            Some(Outcome::ServerSilent(*asked, data_folder.clone()))
        }
        Err(ClientError::OtherApiVersion {
            asked,
            server_version,
        }) => Some(Outcome::OtherApiVersion(*asked, server_version.clone())),
        // `Settings`, `Folders` and `NoClient` are failures of a step that
        // no row prepares, and a row that gets one fails.
        Err(_) => None,
    }
}

/// Returns the values that the line of the outcome `o` names.
fn named_in_line(o: &Outcome) -> Vec<String> {
    match o {
        Outcome::Reached(_) => Vec::new(),
        Outcome::NoServer(asked) => vec![asked.to_string()],
        Outcome::OtherDataFolder(asked, other) => vec![asked.to_string(), other.clone()],
        Outcome::RecordUnreadable(place) => vec![place.display().to_string()],
        Outcome::ServerSilent(asked, data_folder) => {
            vec![asked.to_string(), data_folder.display().to_string()]
        }
        // The line names the address, both katai versions where it knows
        // them, and `API_PREFIX`, the prefix that this command speaks.
        Outcome::OtherApiVersion(asked, server_version) => [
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
    let mut rows: Vec<Row> = vec![
        ("the settings name the running server", |f| {
            let (serving, bound) = serve_on(f);
            bind_to(f, bound);
            Prepared {
                servers: vec![serving],
                ..Prepared::expecting(Outcome::Reached(bound))
            }
        }),
        (
            "the settings bind every address at the server's port",
            |f| {
                let (serving, bound) = serve_on(f);
                bind_to(
                    f,
                    SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), bound.port()),
                );
                Prepared {
                    servers: vec![serving],
                    ..Prepared::expecting(Outcome::Reached(bound))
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
            bind_to(f, bound);
            let other_data_folder = other.data_folder().to_string_lossy().into_owned();
            Prepared {
                servers: vec![serving],
                kept: vec![Box::new(other_tmp)],
                ..Prepared::expecting(Outcome::OtherDataFolder(bound, other_data_folder))
            }
        }),
        // No lock file is there, so the command does not test the lock, and
        // nothing answers.
        ("the settings name a listener that never answers", |f| {
            let silent = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = silent.local_addr().unwrap();
            bind_to(f, address);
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
                let (address, answers) = not_found_listener();
                bind_to(f, address);
                Prepared {
                    kept: vec![Box::new(answers)],
                    ..Prepared::expecting(Outcome::OtherApiVersion(address, None))
                }
            },
        ),
    ];
    // A link to a folder needs rights of its own on Windows.
    #[cfg(unix)]
    rows.push(("the home is given through a link", |f| {
        let (serving, bound) = serve_on(f);
        bind_to(f, bound);
        let links = tempfile::TempDir::new().unwrap();
        let link = links.path().join("home");
        std::os::unix::fs::symlink(f.settings_file().parent().unwrap(), &link).unwrap();
        let given = GivenPaths {
            home: Some(link),
            settings_file: None,
        };
        // `None` stands for the system's folders, which a given home does
        // not need.
        Prepared {
            folders: Some(katai_folders(&read_overrides(given).unwrap(), None).unwrap()),
            servers: vec![serving],
            kept: vec![Box::new(links)],
            ..Prepared::expecting(Outcome::Reached(bound))
        }
    }));
    // The server's answer names its data folder through the link, and the
    // command recognizes that folder as its own only after it resolves the
    // answer's path.
    #[cfg(unix)]
    rows.push(("the server's home is given through a link", |f| {
        let links = tempfile::TempDir::new().unwrap();
        let link = links.path().join("home");
        std::os::unix::fs::symlink(f.settings_file().parent().unwrap(), &link).unwrap();
        let given = GivenPaths {
            home: Some(link),
            settings_file: None,
        };
        let through_link = katai_folders(&read_overrides(given).unwrap(), None).unwrap();
        let (serving, bound) = serve_on(&through_link);
        bind_to(f, bound);
        Prepared {
            servers: vec![serving],
            kept: vec![Box::new(links)],
            ..Prepared::expecting(Outcome::Reached(bound))
        }
    }));
    rows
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
                bind_to(f, bound);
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
                let (address, answers) = not_found_listener();
                bind_to(f, address);
                Prepared {
                    kept: vec![held, Box::new(answers)],
                    ..Prepared::expecting(Outcome::OtherApiVersion(address, None))
                }
            },
        ),
        // The listener answers the greeting of the settings and then closes,
        // as an old server that stops before the greeting of the record's
        // address.
        (
            "the settings and the record name a listener answering 404 once",
            |f| {
                let held = hold_lock(f);
                let (address, answers) = not_found_listener();
                bind_to(f, address);
                write_record(f, address, "0.0.1");
                Prepared {
                    kept: vec![held, Box::new(answers)],
                    ..Prepared::expecting(Outcome::OtherApiVersion(
                        address,
                        Some("0.0.1".to_owned()),
                    ))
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
                    ..Prepared::expecting(Outcome::Reached(bound))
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
                ..Prepared::expecting(Outcome::Reached(bound))
            }
        }),
        // A record stays after its server stops. The stopped server gave
        // the lock back, so the command finds no server.
        ("the record names a server that stopped", |f| {
            let (serving, _) = serve_on(f);
            // The server stops as it does after Ctrl-C.
            serving.stop(Ok(())).unwrap();
            Prepared {
                // The command gave back the lock that it took for its test.
                after: Some(Box::new(|f| {
                    let lock = lock_without_wait(&server_record_place(f.data_folder()));
                    assert!(lock.unwrap().is_some());
                })),
                ..Prepared::expecting(Outcome::NoServer(settings_address(f)))
            }
        }),
        ("the record is no record", |f| {
            let held = hold_lock(f);
            let place = server_record_place(f.data_folder());
            fs::write(&place, "no record").unwrap();
            Prepared {
                kept: vec![held],
                ..Prepared::expecting(Outcome::RecordUnreadable(place))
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
                let (address, answers) = not_found_listener();
                write_record(f, address, "0.0.1");
                Prepared {
                    kept: vec![held, Box::new(answers)],
                    ..Prepared::expecting(Outcome::OtherApiVersion(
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
                let after = move |_: &KataiFolders| {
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
        .chain(rows_of_the_order_of_the_cases());
    for (name, prepare) in rows {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let p = prepare(&f);
        let got = reach_server(p.folders.as_ref().unwrap_or(&f), TEST_TIMEOUT);
        assert_eq!(outcome_of(&got), Some(p.expected), "{name}");
        match &got {
            Ok(r) => {
                // A server whose home is given through a link names its
                // data folder through the link, so the two are compared in
                // their canonical forms.
                assert_eq!(
                    dunce::canonicalize(&r.answer.data_folder).unwrap(),
                    dunce::canonicalize(f.data_folder()).unwrap(),
                    "{name}"
                );
                assert_eq!(r.answer.version, KATAI_VERSION, "{name}");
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
            s.stop(Ok(())).unwrap();
        }
        drop(p.kept);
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
