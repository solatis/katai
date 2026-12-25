//! The tests of the server. A test that starts one runs on a temporary home
//! with real files and a real socket on the loopback address. The properties
//! of how the server's run ends, of the list of the allowed hosts and of the
//! parse of a `Host` run on values. The tests of the client use `a_home` and
//! `serve_in_background` too.

use super::*;
use crate::event::tests::{copy_fixture, work_unit_of_feed};
use crate::folders::{
    RawPathOverrides, katai_paths, read_overrides, root_log_path, work_unit_log_path,
};
use crate::settings::parse_user_settings;
use crate::settings::tests::{drawn_host_name, drawn_hosts, drawn_socket_addr};
use proptest::prelude::*;
use std::any::Any;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// The settings of a test's home: the loopback address with port 0, so
/// that the system picks a free port.
pub(crate) const BIND_ANY_PORT: &str = "server:\n  bind: 127.0.0.1:0\n";

/// Makes a home in a temporary folder whose settings file holds
/// `settings`, and returns the folder and katai's paths below it, as
/// `main` finds them for `--home`.
pub(crate) fn a_home(settings: &str) -> (TempDir, KataiPaths) {
    let tmp = TempDir::new().unwrap();
    let given = RawPathOverrides {
        home: Some(tmp.path().to_path_buf()),
        user_settings_file: None,
    };
    let f = katai_paths(&read_overrides(given).unwrap(), None).unwrap();
    fs::write(f.user_settings_file(), settings).unwrap();
    (tmp, f)
}

/// A server of the tests that serves on a runtime of its own until `stop`
/// is called.
pub(crate) struct Serving {
    // The fields drop in their order. Where a panic drops a `Serving`, the
    // sender drops first, which ends the stop future and so the run. The
    // runtime drops last and waits for its blocking tasks, which can then
    // finish, so the test does not hang.
    send_stop: std::sync::mpsc::Sender<io::Result<()>>,
    served: tokio::task::JoinHandle<RunOutcome>,
    runtime: Runtime,
}

/// Serves the started server `s` on a runtime of its own, and returns the
/// handle that stops it.
pub(crate) fn serve_in_background(s: Started) -> Serving {
    let runtime = Runtime::new().unwrap();
    let (send_stop, stop_sent) = std::sync::mpsc::channel::<io::Result<()>>();
    // The stop waits for the test's message on a thread of its own, so
    // that it holds no worker of the runtime.
    let stop = async move {
        tokio::task::spawn_blocking(move || {
            // A sender that dropped without a message counts as a stop
            // without error, which ends the run of a `Serving` that a
            // panic dropped.
            stop_sent.recv().unwrap_or(Ok(()))
        })
        .await
        .unwrap()
    };
    let served = runtime.spawn(run(s, stop));
    Serving {
        send_stop,
        served,
        runtime,
    }
}

impl Serving {
    /// Stops the server with the outcome `o` that the stop future gives,
    /// and returns what `run` returned.
    pub(crate) fn stop(self, o: io::Result<()>) -> RunOutcome {
        let Self {
            send_stop,
            served,
            runtime,
        } = self;
        send_stop.send(o).unwrap();
        runtime.block_on(served).unwrap()
    }

    /// Stops the server as Ctrl-C does, and checks that the run ended with
    /// no warning and no error, so that no warning of a run is dropped.
    pub(crate) fn stop_cleanly(self) {
        let ended = self.stop(Ok(()));
        assert!(ended.warnings.is_empty(), "{:?}", ended.warnings);
        ended.result.unwrap();
    }
}

#[test]
fn start_holds_the_data_folder_until_the_server_stops() {
    // One home goes through four starts, and the outcome of the second and
    // the third depends on the first still running.
    //
    // 1. We start a server and read its record, which names the address
    //    that the listener bound. The settings name port 0, so an address
    //    with port 0 shows that the record or the advertised URL took the
    //    settings and not the listener.
    // 2. We put half a line at the end of the root log, as a crash would,
    //    and start a second server on the same home. It fails with
    //    `AlreadyRunning` while the first one holds the lock, and leaves
    //    the half line, because it reads no log without the lock.
    // 3. We serve the first server, and a start while it serves fails with
    //    `AlreadyRunning` too.
    // 4. We stop it with an outcome that is an error, as
    //    `tokio::signal::ctrl_c` returns where it cannot set up its handler,
    //    and the run returns that error.
    // 5. We add `public_url` to the settings, and a last start on the same
    //    home succeeds and gives that URL as its address.

    // 1. start and read the record
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let first = start(&f).unwrap();
    let bound = first.listener.local_addr().unwrap();
    assert_ne!(bound.port(), 0);
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(server_record_path(f.data_folder())).unwrap()).unwrap();
    assert_eq!(record["process_id"], process::id());
    assert_eq!(record["address"], bound.to_string());
    assert_eq!(record["version"], env!("CARGO_PKG_VERSION"));
    // The name of the lock file is the whole name of the record and a suffix.
    assert!(f.data_folder().join("server.json.lock").is_file());
    assert_eq!(first.advertised_url, format!("http://{bound}"));
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);

    // 2. refuse a second start
    // The first start made the root log, which holds no event, so after
    // the append it holds only the half line.
    let root_log = root_log_path(f.data_folder());
    let half_a_line = b"{\"id\":\"01a2553e-29b8";
    fs::OpenOptions::new()
        .append(true)
        .open(&root_log)
        .unwrap()
        .write_all(half_a_line)
        .unwrap();
    assert!(matches!(
        start(&f),
        Err(StartError::AlreadyRunning { data_folder }) if &data_folder == f.data_folder()
    ));
    assert_eq!(fs::read(&root_log).unwrap(), half_a_line);

    // 3. refuse a start while it serves
    let serving = serve_in_background(first);
    assert!(matches!(start(&f), Err(StartError::AlreadyRunning { .. })));

    // 4. stop with an error
    let refused = io::Error::from(io::ErrorKind::Unsupported);
    let ended = serving.stop(Err(refused));
    assert!(ended.warnings.is_empty(), "{:?}", ended.warnings);
    assert!(
        matches!(&ended.result, Err(RunError::Stop(e)) if e.kind() == io::ErrorKind::Unsupported),
        "{ended:?}"
    );

    // 5. start again with a public URL
    let url = "https://katai.example/";
    fs::write(
        f.user_settings_file(),
        format!("{BIND_ANY_PORT}  public_url: {url}\n"),
    )
    .unwrap();
    let last = start(&f).unwrap();
    assert_eq!(last.advertised_url, url);
}

/// Returns an HTTP client for requests to a server of the test.
fn client_without_proxy() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        // A proxy that the environment of the test machine names must not
        // carry the request to the loopback address.
        .no_proxy()
        .build()
        .unwrap()
}

#[test]
fn the_greeting_refuses_a_body_without_the_version() {
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let s = start(&f).unwrap();
    let bound = s.listener.local_addr().unwrap();
    let serving = serve_in_background(s);
    let response = client_without_proxy()
        .post(format!("http://{bound}{API_V1_PREFIX}{HELLO_ROUTE}"))
        .json(&serde_json::json!({}))
        .send()
        .unwrap();
    // axum refuses a JSON body without a field of its type with 422, which
    // tells the refusal apart from the 404 of a route that is not there.
    assert_eq!(response.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
    serving.stop_cleanly();
}

/// Makes the folder of `path` and copies the curated log `name` there.
fn put_fixture(name: &str, path: &Path) {
    fs::create_dir_all(folder_of(path)).unwrap();
    copy_fixture(name, path);
}

#[test]
fn start_gives_one_warning_per_finding_of_the_logs() {
    // One data folder holds one finding of each kind. The table of the
    // kinds of findings is in the test of the state
    // `a_start_gives_each_work_unit_folder_its_state_and_a_second_start_agrees_on_disk`,
    // so this test checks only that each finding gives one line that names
    // its path, and never the wording of the line.
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let data = f.data_folder();
    // The root log was truncated in the middle of its last line.
    put_fixture("truncated-mid-line.jsonl", &root_log_path(data));
    // The lines of `missing-file.jsonl` name unit 41, and a log whose
    // lines name another unit than its folder cannot be read, so it goes
    // into the folder of unit 41. It names `messages/gone.md`, which is
    // not there.
    let (gone, without_log, unreadable) = (
        work_unit_of_feed(41),
        work_unit_of_feed(42),
        work_unit_of_feed(43),
    );
    put_fixture("missing-file.jsonl", &work_unit_log_path(data, &gone));
    // Unit 42's folder holds no log, as a claim and then a crash leave
    // it, which the start reports as a folder that holds no unit.
    fs::create_dir_all(work_unit_folder(data, &without_log)).unwrap();
    // The lines of `unreadable-line.jsonl` belong to the root log, so
    // unit 43 cannot read them whatever its number.
    put_fixture(
        "unreadable-line.jsonl",
        &work_unit_log_path(data, &unreadable),
    );

    let s = start(&f).unwrap();
    let paths = [
        root_log_path(data),
        work_unit_folder(data, &gone)
            .join("messages")
            .join("gone.md"),
        work_unit_folder(data, &without_log),
        work_unit_log_path(data, &unreadable),
    ];
    assert_eq!(s.warnings.len(), paths.len(), "{:?}", s.warnings);
    for p in paths {
        let naming = s
            .warnings
            .iter()
            .filter(|w| w.contains(&p.display().to_string()))
            .count();
        assert_eq!(naming, 1, "{}: {:?}", p.display(), s.warnings);
    }
}

/// The case that a start fails with, without what it carries.
#[derive(Debug, PartialEq)]
enum StartErrorKind {
    Settings,
    Folders,
    AlreadyRunning,
    State,
    Bind,
}

fn classify_start_error(e: &StartError) -> StartErrorKind {
    match e {
        StartError::Settings(_) => StartErrorKind::Settings,
        StartError::Folders(_) => StartErrorKind::Folders,
        StartError::AlreadyRunning { .. } => StartErrorKind::AlreadyRunning,
        StartError::State(_) => StartErrorKind::State,
        StartError::Bind { .. } => StartErrorKind::Bind,
    }
}

/// Puts into a home what a row of the table of failed starts says lies
/// there, and returns what has to live while the start runs, such as a
/// lock or a listener of the test.
type Prepare = fn(&KataiPaths) -> Option<Box<dyn Any>>;

/// Repairs what `Prepare` put into a home, after what it returned is
/// dropped.
type Repair = fn(&KataiPaths);

/// A settings file with a key that the settings do not know.
const MISSPELLED_KEY: &str = "server:\n  bnd: 127.0.0.1:0\n";

#[test]
fn start_fails_with_its_cause_and_leaves_no_record() {
    // Each row prepares a home of its own, starts and compares the
    // failure. It then repairs the home and starts again. That start
    // succeeds, which shows that the failed start gave its lock back.
    let rows: [(&str, Prepare, StartErrorKind, Repair); 5] = [
        (
            "a misspelled key",
            |f| {
                fs::write(f.user_settings_file(), MISSPELLED_KEY).unwrap();
                None
            },
            StartErrorKind::Settings,
            |f| fs::write(f.user_settings_file(), BIND_ANY_PORT).unwrap(),
        ),
        // The settings are read before the lock is taken, so a parse error in
        // them shows also while another server runs.
        (
            "a misspelled key while the lock is held",
            |f| {
                fs::write(f.user_settings_file(), MISSPELLED_KEY).unwrap();
                // No other process holds the lock of this new home, so the
                // test takes it.
                let held = try_lock(&server_record_path(f.data_folder())).unwrap();
                Some(Box::new(held.unwrap()))
            },
            StartErrorKind::Settings,
            |f| fs::write(f.user_settings_file(), BIND_ANY_PORT).unwrap(),
        ),
        // The second line of `unreadable-line.jsonl` is no event.
        (
            "a root log with a line that cannot be read",
            |f| {
                put_fixture("unreadable-line.jsonl", &root_log_path(f.data_folder()));
                None
            },
            StartErrorKind::State,
            |f| fs::remove_file(root_log_path(f.data_folder())).unwrap(),
        ),
        (
            "a port that a listener of the test holds",
            |f| {
                let busy = TcpListener::bind("127.0.0.1:0").unwrap();
                let address = busy.local_addr().unwrap();
                fs::write(
                    f.user_settings_file(),
                    format!("server:\n  bind: {address}\n"),
                )
                .unwrap();
                Some(Box::new(busy))
            },
            StartErrorKind::Bind,
            |f| fs::write(f.user_settings_file(), BIND_ANY_PORT).unwrap(),
        ),
        // The record is written by a rename onto its path, which fails
        // onto a folder.
        (
            "a folder named server.json",
            |f| {
                fs::create_dir_all(server_record_path(f.data_folder())).unwrap();
                None
            },
            StartErrorKind::Folders,
            |f| fs::remove_dir(server_record_path(f.data_folder())).unwrap(),
        ),
    ];
    for (name, prepare, expected, repair) in rows {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let record = server_record_path(f.data_folder());
        let held = prepare(&f);
        let e = start(&f)
            .err()
            .unwrap_or_else(|| panic!("{name}: the start succeeded"));
        assert_eq!(classify_start_error(&e), expected, "{name}: {e}");
        assert!(!record.is_file(), "{name}");
        drop(held);
        repair(&f);
        assert!(start(&f).is_ok(), "{name}");
    }
}

/// The path of the log that the warning of `a_truncate_failed` names. The
/// warning only prints the path, so no file lies there.
const WARNED_LOG: &str = "/data/repos/feed-518cce/work_units/0001/events.jsonl";

/// Returns the warning that a writer leaves where it could not open the log
/// at `WARNED_LOG` again at the stop, at the synced offset 42.
fn a_truncate_failed() -> TruncateFailed {
    let path = PathBuf::from(WARNED_LOG);
    TruncateFailed {
        error: LogError::NotOpened {
            path: path.clone(),
            source: io::Error::other("refused"),
        },
        path,
        synced_offset: 42,
    }
}

/// What the end of a run says of its outcome, without what it carries.
#[derive(Debug, PartialEq)]
enum Outcome {
    Stopped,
    StopFailed,
    /// The texts of the panics in order, and whether the stop failed too.
    Panicked(Vec<String>, bool),
}

/// Says which outcome the result `o` of a run is.
fn outcome_kind(o: Result<(), RunError>) -> Outcome {
    match o {
        Ok(()) => Outcome::Stopped,
        Err(RunError::Stop(_)) => Outcome::StopFailed,
        Err(RunError::Task { first, rest, stop }) => Outcome::Panicked(
            std::iter::once(first).chain(rest).map(|p| p.0).collect(),
            matches!(stop.as_deref(), Some(RunError::Stop(_))),
        ),
        Err(e) => panic!("the end of the run has no such outcome: {e:?}"),
    }
}

proptest::proptest! {
    #[test]
    fn the_end_of_a_run_keeps_every_warning_panic_and_failed_stop(
        texts in proptest::collection::vec("[a-z]{1,8}", 0..4),
        stop_failed in proptest::bool::ANY,
        // How many tasks end with a warning.
        end_count in 0usize..3,
    ) {
        let task_warnings: Vec<_> = (0..end_count).map(|_| a_truncate_failed()).collect();
        let stopped = if stop_failed {
            Err(RunError::Stop(io::Error::other("the stop failed")))
        } else {
            Ok(())
        };
        let panics = texts.iter().cloned().map(Panicked).collect();
        let ended = outcome_of(&task_warnings, panics, stopped);

        // Each task gives one warning, which names the log and the synced
        // offset.
        proptest::prop_assert_eq!(ended.warnings.len(), end_count);
        for given in &ended.warnings {
            proptest::prop_assert!(given.contains(WARNED_LOG) && given.contains("42"), "{given}");
        }
        // Where a task panicked, the outcome is `Task`, which also holds a
        // failed stop. Where none panicked, the outcome is the stop's own.
        let expected = match (texts.is_empty(), stop_failed) {
            (true, false) => Outcome::Stopped,
            (true, true) => Outcome::StopFailed,
            (false, failed) => Outcome::Panicked(texts, failed),
        };
        proptest::prop_assert_eq!(outcome_kind(ended.result), expected);
    }
}

/// The settings of home A, one of the two homes that
/// `katai_answers_only_at_its_allowed_hosts` sends its rows to: a public URL
/// behind a proxy for TLS, and one name of `hosts`.
const HOME_A: &str = "server:\n  bind: 127.0.0.1:0\n  public_url: https://katai.example.com\n  hosts:\n    - katai.lan\n";
/// The settings of home B of the table of the allowed hosts: a public URL on
/// the default port of `http`.
const HOME_B: &str = "server:\n  bind: 127.0.0.1:0\n  public_url: http://katai.example.net\n";

/// The home that a row of the table of the allowed hosts runs on.
#[derive(Clone, Copy, Debug)]
enum Home {
    A,
    B,
}

/// A header of a row of the table of the allowed hosts: its text, where
/// `<port>` stands for the port that the server bound, or a value that is
/// no text, whose bytes `header_bytes` gives.
#[derive(Clone, Copy, Debug)]
enum HeaderOf {
    Text(&'static str),
    NotText,
}

/// One row of the table of the allowed hosts. A row without a `Host` sends
/// HTTP/1.0, which may leave the header out.
struct AllowedHostRow {
    name: &'static str,
    home: Home,
    method: &'static str,
    /// The path that the row asks, or `None` for the route of the greeting,
    /// `HELLO_ROUTE`.
    path: Option<&'static str>,
    host: Option<HeaderOf>,
    origin: Option<HeaderOf>,
    passes: bool,
}

/// Returns a row on home A that sends `method` to the greeting under
/// `host`, without an `Origin`.
fn host_row(
    name: &'static str,
    method: &'static str,
    host: &'static str,
    passes: bool,
) -> AllowedHostRow {
    AllowedHostRow {
        name,
        home: Home::A,
        method,
        path: None,
        host: Some(HeaderOf::Text(host)),
        origin: None,
        passes,
    }
}

/// The rows of the table of the allowed hosts that differ only in their home,
/// their method, their `Host` and their outcome: the home, the name, the
/// method, the `Host`, and whether the row passes.
const HOST_ROWS: [(Home, &str, &str, &str, bool); 17] = [
    // A proxy on port 80 passes the host of `public_url` on without a port.
    (
        Home::B,
        "B, the host of public_url without a port",
        "POST",
        "katai.example.net",
        true,
    ),
    (
        Home::B,
        "B, the host of public_url on port 80",
        "POST",
        "katai.example.net:80",
        true,
    ),
    (
        Home::B,
        "B, the host of public_url on a port it does not name",
        "POST",
        "katai.example.net:443",
        false,
    ),
    (
        Home::A,
        "127.0.0.1 on the bound port",
        "POST",
        "127.0.0.1:<port>",
        true,
    ),
    (
        Home::A,
        "localhost on the bound port",
        "POST",
        "localhost:<port>",
        true,
    ),
    // Every loopback name counts on the bound port, whatever address the
    // server bound.
    (
        Home::A,
        "the IPv6 loopback name in brackets",
        "POST",
        "[::1]:<port>",
        true,
    ),
    (
        Home::A,
        "a name of hosts in upper case",
        "POST",
        "KATAI.LAN:<port>",
        true,
    ),
    // A TLS proxy for `public_url` passes its host on without a port.
    (
        Home::A,
        "the host of public_url without a port",
        "POST",
        "katai.example.com",
        true,
    ),
    (
        Home::A,
        "the host of public_url on port 443",
        "POST",
        "katai.example.com:443",
        true,
    ),
    (
        Home::A,
        "a name on another port",
        "POST",
        "localhost:1",
        false,
    ),
    // A name of `hosts` counts only on the bound port, so a proxy that sends
    // it without a port is refused.
    (
        Home::A,
        "a name of hosts without a port",
        "POST",
        "katai.lan",
        false,
    ),
    (
        Home::A,
        "the host of public_url on another port",
        "POST",
        "katai.example.com:8443",
        false,
    ),
    (
        Home::A,
        "an unknown name",
        "POST",
        "evil.example:<port>",
        false,
    ),
    // The host after the `@` counts.
    (
        Home::A,
        "a name before an @",
        "POST",
        "localhost@evil.example:<port>",
        false,
    ),
    // A page that rebinds its name to katai's address reads nothing.
    (
        Home::A,
        "GET under an unknown name",
        "GET",
        "evil.example:<port>",
        false,
    ),
    (
        Home::A,
        "HEAD under an unknown name",
        "HEAD",
        "evil.example:<port>",
        false,
    ),
    (
        Home::A,
        "OPTIONS under an unknown name",
        "OPTIONS",
        "evil.example:<port>",
        false,
    ),
];

/// The rows of the table of the allowed hosts that check the `Origin`: the
/// home, the name, the method, the `Host`, the `Origin`, and whether the row
/// passes.
const ORIGIN_ROWS: [(Home, &str, &str, &str, &str, bool); 17] = [
    (
        Home::B,
        "B, an Origin of public_url",
        "POST",
        "katai.example.net",
        "http://katai.example.net",
        true,
    ),
    (
        Home::B,
        "B, an Origin of public_url on the default port of https",
        "POST",
        "katai.example.net",
        "https://katai.example.net",
        false,
    ),
    (
        Home::A,
        "an Origin of another site",
        "POST",
        "127.0.0.1:<port>",
        "http://evil.example",
        false,
    ),
    (
        Home::A,
        "PUT from another site",
        "PUT",
        "127.0.0.1:<port>",
        "http://evil.example",
        false,
    ),
    (
        Home::A,
        "DELETE from another site",
        "DELETE",
        "127.0.0.1:<port>",
        "http://evil.example",
        false,
    ),
    (
        Home::A,
        "PATCH from another site",
        "PATCH",
        "127.0.0.1:<port>",
        "http://evil.example",
        false,
    ),
    (
        Home::A,
        "the Origin null",
        "POST",
        "127.0.0.1:<port>",
        "null",
        false,
    ),
    // katai's own page sends the address that the server printed as its
    // `Origin`.
    (
        Home::A,
        "an Origin of the bound address",
        "POST",
        "127.0.0.1:<port>",
        "http://127.0.0.1:<port>",
        true,
    ),
    (
        Home::A,
        "an Origin of another address of katai than the Host",
        "POST",
        "127.0.0.1:<port>",
        "http://localhost:<port>",
        true,
    ),
    (
        Home::A,
        "an Origin of a name of hosts",
        "POST",
        "127.0.0.1:<port>",
        "http://katai.lan:<port>",
        true,
    ),
    // A page of another program on the same host is refused.
    (
        Home::A,
        "an Origin of the same host on another port",
        "POST",
        "127.0.0.1:<port>",
        "http://127.0.0.1:1",
        false,
    ),
    // A proxy that replaces the `Host` passes the browser's `Origin` on.
    (
        Home::A,
        "an Origin of public_url behind a proxy",
        "POST",
        "127.0.0.1:<port>",
        "https://katai.example.com",
        true,
    ),
    (
        Home::A,
        "an Origin of the host of public_url on another port",
        "POST",
        "127.0.0.1:<port>",
        "https://katai.example.com:8443",
        false,
    ),
    // A request with a safe method passes without a check of its
    // `Origin`, and the route answers it.
    (
        Home::A,
        "GET from another site",
        "GET",
        "127.0.0.1:<port>",
        "http://evil.example",
        true,
    ),
    (
        Home::A,
        "HEAD from another site",
        "HEAD",
        "127.0.0.1:<port>",
        "http://evil.example",
        true,
    ),
    (
        Home::A,
        "OPTIONS from another site",
        "OPTIONS",
        "127.0.0.1:<port>",
        "http://evil.example",
        true,
    ),
    (
        Home::A,
        "POST without an Origin",
        "POST",
        "127.0.0.1:<port>",
        "",
        true,
    ),
];

/// Returns the rows of the table of the allowed hosts.
fn allowed_host_rows() -> Vec<AllowedHostRow> {
    let plain = HOST_ROWS
        .iter()
        .map(|&(home, name, method, host, passes)| AllowedHostRow {
            home,
            ..host_row(name, method, host, passes)
        });
    // An empty `Origin` in the table stands for none.
    let with_origin =
        ORIGIN_ROWS.iter().map(
            |&(home, name, method, host, origin, passes)| AllowedHostRow {
                home,
                origin: (!origin.is_empty()).then_some(HeaderOf::Text(origin)),
                ..host_row(name, method, host, passes)
            },
        );
    plain
        .chain(with_origin)
        .chain([
            AllowedHostRow {
                origin: Some(HeaderOf::NotText),
                ..host_row(
                    "an Origin that is no text",
                    "POST",
                    "127.0.0.1:<port>",
                    false,
                )
            },
            // The check runs before the router's fallback, so a host that
            // is not allowed gets 403 and no 404.
            AllowedHostRow {
                path: Some("/no/such/route"),
                ..host_row(
                    "an unknown name on a route that does not exist",
                    "GET",
                    "evil.example:<port>",
                    false,
                )
            },
            AllowedHostRow {
                host: None,
                ..host_row("no Host", "POST", "", false)
            },
            AllowedHostRow {
                host: Some(HeaderOf::NotText),
                ..host_row("a Host that is no text", "POST", "", false)
            },
        ])
        .collect()
}

/// Returns the bytes of the header `h` for a server on `port`.
fn header_bytes(h: HeaderOf, port: u16) -> Vec<u8> {
    match h {
        HeaderOf::Text(t) => t.replace("<port>", &port.to_string()).into_bytes(),
        HeaderOf::NotText => b"katai\x80lan".to_vec(),
    }
}

/// Returns the raw HTTP request of the row `r` for a server on `port`. A
/// request with an unsafe method carries the body of a greeting.
fn raw_request(r: &AllowedHostRow, port: u16) -> Vec<u8> {
    let version = if r.host.is_some() {
        "HTTP/1.1"
    } else {
        "HTTP/1.0"
    };
    let method = Method::from_bytes(r.method.as_bytes()).unwrap();
    // A request with an unsafe method carries the body of a greeting, so
    // that a row that passes gets the greeting's own answer and no refusal
    // of its body.
    let body: &[u8] = if is_unsafe_method(&method) {
        br#"{"version":"0.0.0"}"#
    } else {
        b""
    };
    let path = r
        .path
        .map_or_else(|| format!("{API_V1_PREFIX}{HELLO_ROUTE}"), str::to_owned);
    let mut bytes = format!("{} {path} {version}\r\n", r.method).into_bytes();
    for (name, value) in [("Host", r.host), ("Origin", r.origin)] {
        if let Some(v) = value {
            bytes.extend(format!("{name}: ").as_bytes());
            bytes.extend(header_bytes(v, port));
            bytes.extend(b"\r\n");
        }
    }
    // The server closes the connection after its answer, so `send_raw` can
    // read to the end.
    bytes.extend(
        format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
    );
    bytes.extend(body);
    bytes
}

/// Sends the raw request `bytes` to `address` and returns the status and
/// the body of the answer.
fn send_raw(address: SocketAddr, bytes: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(address).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    s.write_all(bytes).unwrap();
    let mut answer = Vec::new();
    s.read_to_end(&mut answer).unwrap();
    let text = String::from_utf8_lossy(&answer).into_owned();
    // The status line reads as `HTTP/1.1 403 Forbidden`, so its second word
    // is the status.
    let status = text.split(' ').nth(1).unwrap().parse().unwrap();
    let body = text
        .split_once("\r\n\r\n")
        .map_or("", |(_, b)| b)
        .to_owned();
    (status, body)
}

#[test]
fn katai_answers_only_at_its_allowed_hosts() {
    // Each row sends one raw request, so that it can set any `Host` and
    // `Origin` or leave them out, to a server of home A or home B.
    let homes = [HOME_A, HOME_B].map(|settings| {
        let (tmp, f) = a_home(settings);
        let s = start(&f).unwrap();
        let bound = s.listener.local_addr().unwrap();
        (tmp, bound, serve_in_background(s))
    });
    for r in allowed_host_rows() {
        let (_, bound, _) = &homes[match r.home {
            Home::A => 0,
            Home::B => 1,
        }];
        let (status, body) = send_raw(*bound, &raw_request(&r, bound.port()));
        let name = r.name;
        // A row passes where the route answers, whatever its status.
        assert_eq!(status != 403, r.passes, "{name}: {status} {body}");
        // The line of the refusal is what the user reads, and ADR-15 holds
        // it to one line that names both settings.
        // An answer to HEAD carries no body.
        if !r.passes && r.method != "HEAD" {
            assert_eq!(body.lines().count(), 1, "{name}: {body}");
            assert!(
                body.contains("server.hosts") && body.contains("server.public_url"),
                "{name}: {body}"
            );
        }
    }
    for (_, _, serving) in homes {
        serving.stop_cleanly();
    }
}

#[test]
fn a_request_names_its_agent_by_both_headers() {
    // Each row sends one raw request for the status with the bytes of its
    // headers. The rows write the names of the headers out, so a changed name
    // fails the test. A row expects the agent of the answer, or the header
    // that the reason of the refusal is about.
    type Expected = Result<serde_json::Value, &'static str>;
    let rows: [(&str, &[u8], Expected); 8] = [
        (
            "both headers",
            b"Katai-Agent: claude-code\r\nKatai-Session: 32a20500\r\n",
            Ok(serde_json::json!({"name": "claude-code", "session": "32a20500"})),
        ),
        ("neither header", b"", Ok(serde_json::Value::Null)),
        (
            "the agent alone",
            b"katai-agent: codex\r\n",
            Err(SESSION_HEADER),
        ),
        (
            "the session alone",
            b"katai-session: 1\r\n",
            Err(AGENT_HEADER),
        ),
        (
            "an empty agent",
            b"katai-agent: \r\nkatai-session: 1\r\n",
            Err(AGENT_HEADER),
        ),
        (
            "an empty session",
            b"katai-agent: codex\r\nkatai-session: \r\n",
            Err(SESSION_HEADER),
        ),
        (
            "an agent that is not UTF-8",
            b"katai-agent: \x80\r\nkatai-session: 1\r\n",
            Err(AGENT_HEADER),
        ),
        (
            "a session that is not UTF-8",
            b"katai-agent: codex\r\nkatai-session: \x80\r\n",
            Err(SESSION_HEADER),
        ),
    ];
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let s = start(&f).unwrap();
    let bound = s.listener.local_addr().unwrap();
    let serving = serve_in_background(s);
    for (name, headers, expected) in rows {
        let request = [
            format!("GET {API_V1_PREFIX}{STATUS_ROUTE} HTTP/1.1\r\nHost: {bound}\r\n").as_bytes(),
            headers,
            // The server closes the connection after its answer, so
            // `send_raw` can read to the end.
            b"Connection: close\r\n\r\n",
        ]
        .concat();
        let (status, body) = send_raw(bound, &request);
        let answer: serde_json::Value = serde_json::from_str(&body).unwrap();
        match expected {
            Ok(agent) => {
                assert_eq!(status, 200, "{name}: {body}");
                assert_eq!(answer, serde_json::json!({ "agent": agent }), "{name}");
            }
            Err(header) => {
                assert_eq!(status, 400, "{name}: {body}");
                let reason = answer["reason"].as_str().unwrap();
                assert_eq!(reason.lines().count(), 1, "{name}: {reason}");
                // The reason names the header that is wrong and not the other.
                let named = [AGENT_HEADER, SESSION_HEADER].map(|h| reason.contains(h));
                assert_eq!(
                    named,
                    [header == AGENT_HEADER, header == SESSION_HEADER],
                    "{name}: {reason}"
                );
            }
        }
    }
    serving.stop_cleanly();
}

#[test]
fn refused_settings_request_changes_nothing_on_disk() {
    // Each row sends one request for a checkout in a temporary folder, and
    // expects the status, words of the reason, an unchanged settings file and
    // no new checkout. The lock file beside the settings file may appear. The
    // test writes the route and the fields of the request out, so a changed
    // name fails it.
    //
    // A row has its name, the agent's name in the request, the folder of the
    // checkout, the assignments, the text of the settings file, the status and
    // the words.
    type Row = (
        &'static str,
        Option<&'static str>,
        &'static str,
        serde_json::Value,
        &'static str,
        u16,
        &'static [&'static str],
    );
    let squash = || serde_json::json!([["merge_style", "squash"]]);
    let rows: [Row; 4] = [
        (
            "an agent without its session",
            Some("codex"),
            "checkout",
            squash(),
            "merge_style: skill\n",
            400,
            &[SESSION_HEADER],
        ),
        (
            "a wrong value beside a right one",
            None,
            "checkout",
            serde_json::json!([["merge_style", "squash"], ["ci_provider", "jenkins"]]),
            "merge_style: skill\n",
            400,
            &["ci_provider", "jenkins"],
        ),
        (
            "a main checkout that is missing",
            None,
            // The reason stays one line although the path has two.
            "gone\nfolder",
            squash(),
            "merge_style: skill\n",
            400,
            &["gone"],
        ),
        (
            "a settings file with an unknown key",
            None,
            "checkout",
            squash(),
            "merge_style: skill\nport: 1\n",
            500,
            &["config.yaml", "line 2", "port"],
        ),
    ];
    let (_home, f) = a_home(BIND_ANY_PORT);
    let s = start(&f).unwrap();
    let bound = s.listener.local_addr().unwrap();
    let serving = serve_in_background(s);
    let client = client_without_proxy();
    for (name, agent, folder, assignments, before, status, words) in rows {
        let tmp = TempDir::new().unwrap();
        let katai_folder = tmp.path().join("checkout").join(".katai");
        fs::create_dir_all(&katai_folder).unwrap();
        let settings_file = katai_folder.join("config.yaml");
        fs::write(&settings_file, before).unwrap();

        let mut request = client
            .post(format!(
                "http://{bound}{API_V1_PREFIX}/agent/repository/settings"
            ))
            .json(&serde_json::json!({
                "main_checkout": tmp.path().join(folder),
                "assignments": assignments,
            }));
        if let Some(a) = agent {
            request = request.header(AGENT_HEADER, a);
        }
        let response = request.send().unwrap();

        assert_eq!(response.status().as_u16(), status, "{name}");
        let reason = response.json::<ErrorResponse>().unwrap().reason;
        assert_eq!(reason.lines().count(), 1, "{name}: {reason}");
        for word in words {
            assert!(reason.contains(word), "{name}: `{word}` in {reason}");
        }
        assert_eq!(
            fs::read_to_string(&settings_file).unwrap(),
            before,
            "{name}"
        );
        let entries = fs::read_dir(tmp.path()).unwrap().count();
        assert_eq!(entries, 1, "{name}: only the checkout is there");
    }
    serving.stop_cleanly();
}

/// Writes a public URL of `host`, with `https` or `http` and the port
/// where there is one.
fn public_url_of(host: &str, https: bool, port: Option<u16>) -> String {
    let scheme = if https { "https" } else { "http" };
    let port = port.map_or_else(String::new, |p| format!(":{p}"));
    format!("{scheme}://{host}{port}/")
}

/// Returns the name of `ip` as a `Host` carries it, `{ip}` for IPv4 and
/// `[{ip}]` for IPv6.
fn ip_text(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(a) => a.to_string(),
        IpAddr::V6(a) => format!("[{a}]"),
    }
}

proptest! {
    // A test through the router cannot bind a network address or an
    // unspecified one on every machine of CI, so this test runs on values.
    #[test]
    fn the_allowed_hosts_come_from_the_settings_and_the_bound_address(
        bound in drawn_socket_addr(),
        public_host in proptest::option::of(drawn_host_name()),
        https in any::<bool>(),
        public_port in proptest::option::of(any::<u16>()),
        hosts in drawn_hosts(),
    ) {
        let public_url = public_host
            .as_ref()
            .map_or_else(String::new, |h| format!("  public_url: {}\n", public_url_of(h, https, public_port)));
        // The file may spell a name with capitals or with a dot at its end,
        // and the allowed host is `name`, which has neither.
        let host_lines: String = hosts.iter().flat_map(|h| ["    - ".to_owned(), h.spelled(), "\n".to_owned()]).collect();
        let hosts_key = if hosts.is_empty() { String::new() } else { format!("  hosts:\n{host_lines}") };
        // The bound address is quoted, because YAML reads an IPv6 address in
        // brackets, such as `[::]:5282`, as a list.
        let text = format!("server:\n  bind: \"{bound}\"\n{public_url}{hosts_key}");
        let s = parse_user_settings(&text).unwrap();
        let allowed = allowed_hosts(&s, bound);

        // The names on the bound port go through `parse_host_name`, the one
        // home of a name's form, so that an IPv4-mapped address such as
        // `[::ffff:1.2.3.4]` compares in the form that the crate writes.
        let names = ["localhost".to_owned(), "127.0.0.1".to_owned(), "[::1]".to_owned(), ip_text(bound.ip())]
            .into_iter()
            .chain(hosts.iter().map(|h| h.name.clone()));
        let on_bound_port = names.map(|n| AllowedHost { host: parse_host_name(&n).unwrap(), port: bound.port() });
        // The port of the public URL is the drawn one, or the default port
        // of the drawn scheme.
        let public = public_host.map(|h| AllowedHost {
            host: parse_host_name(&h).unwrap(),
            port: public_port.unwrap_or(if https { 443 } else { 80 }),
        });
        let expected: Vec<AllowedHost> = on_bound_port.chain(public).collect();
        for a in &allowed.0 {
            prop_assert!(expected.contains(a), "{a:?} is not expected");
        }
        for e in &expected {
            prop_assert!(allowed.0.contains(e), "{e:?} is missing");
        }
    }
}

proptest! {
    // A test through the router would need one request per drawn name and
    // port, so this test runs on values.
    #[test]
    fn a_host_header_names_its_host_in_any_case_and_its_port(
        name in prop_oneof![drawn_host_name(), any::<IpAddr>().prop_map(ip_text)],
        port in any::<Option<u16>>(),
    ) {
        let text = match port {
            Some(p) => format!("{}:{p}", name.to_uppercase()),
            None => name.to_uppercase(),
        };
        prop_assert_eq!(parse_host_header(&text), Some((parse_host_name(&name).unwrap(), port)));
    }
}
