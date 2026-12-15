//! The tests of the client. Each runs on temporary homes with real
//! servers, real sockets on the loopback address and real files.

use super::*;
use crate::folders::{GivenPaths, katai_folders, read_overrides, server_record_place};
use crate::server::start;
use crate::server::tests::{BIND_ANY_PORT, Serving, a_home, serve_in_background};
use proptest::prelude::*;
use std::any::Any;
use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;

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

/// Starts a server on the home of `f` and serves it, and returns it with
/// the address that it bound.
fn serve_on(f: &KataiFolders) -> (Serving, SocketAddr) {
    let s = start(f).unwrap();
    let bound = recorded_address(f);
    (serve_in_background(s), bound)
}

/// What a row expects of `reach_server`: the address where it reaches a
/// server of its data folder, or the case of the error with the values
/// that its line names.
#[derive(Debug, PartialEq)]
enum Outcome {
    Reached(SocketAddr),
    NoServer(SocketAddr),
    OtherDataFolder(SocketAddr, String),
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
        Err(_) => None,
    }
}

/// Returns the values that the line of the outcome `o` names.
fn named_in_line(o: &Outcome) -> Vec<String> {
    match o {
        Outcome::Reached(_) => Vec::new(),
        Outcome::NoServer(asked) => vec![asked.to_string()],
        Outcome::OtherDataFolder(asked, other) => vec![asked.to_string(), other.clone()],
    }
}

/// Returns the rows of the table, each with its name and its preparation.
fn rows() -> Vec<(&'static str, Prepare)> {
    let mut rows: Vec<(&'static str, Prepare)> = vec![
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
        ("no server ever ran", |_| {
            let asked: SocketAddr = "127.0.0.1:0".parse().unwrap();
            Prepared {
                after: Some(Box::new(|f| assert!(!f.data_folder().exists()))),
                ..Prepared::expecting(Outcome::NoServer(asked))
            }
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
        ("the settings name a listener that never answers", |f| {
            let silent = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = silent.local_addr().unwrap();
            bind_to(f, address);
            Prepared {
                kept: vec![Box::new(silent)],
                ..Prepared::expecting(Outcome::NoServer(address))
            }
        }),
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
        Prepared {
            folders: Some(katai_folders(&read_overrides(given).unwrap(), None).unwrap()),
            servers: vec![serving],
            kept: vec![Box::new(links)],
            ..Prepared::expecting(Outcome::Reached(bound))
        }
    }));
    rows
}

#[test]
fn a_command_reaches_the_server_of_its_data_folder_or_says_why_not() {
    // Each row prepares a home of its own, runs the command on it and
    // compares the outcome with the one that the row expects.
    for (name, prepare) in rows() {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let p = prepare(&f);
        let got = reach_server(p.folders.as_ref().unwrap_or(&f), TEST_TIMEOUT);
        assert_eq!(outcome_of(&got), Some(p.expected), "{name}");
        match &got {
            Ok(r) => {
                assert_eq!(
                    PathBuf::from(&r.answer.data_folder),
                    *f.data_folder(),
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
        // A row that panics drops its servers, which also ends their runs.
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
