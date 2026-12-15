//! The tests of the server. Each runs on a temporary home with real files
//! and a real socket on the loopback address.

use super::*;
use crate::event::tests::{copy_fixture, thread_of_feed};
use crate::folders::{GivenPaths, katai_folders, read_overrides, root_log_place, thread_log_place};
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
/// `settings`, and returns the folder and katai's folders below it, as
/// `main` finds them for `--home`.
pub(crate) fn a_home(settings: &str) -> (TempDir, KataiFolders) {
    let tmp = TempDir::new().unwrap();
    let given = GivenPaths {
        home: Some(tmp.path().to_path_buf()),
        settings_file: None,
    };
    let f = katai_folders(&read_overrides(given).unwrap(), None).unwrap();
    fs::write(f.settings_file(), settings).unwrap();
    (tmp, f)
}

/// A server of the tests that serves on a runtime of its own until `stop`
/// is called.
pub(crate) struct Serving {
    // The fields drop in their order, so the sender goes before the
    // runtime. A `Serving` that a panic drops then ends its stop future,
    // and the runtime, which waits for its blocking tasks when it drops,
    // does not wait forever.
    send_stop: mpsc::Sender<io::Result<()>>,
    served: tokio::task::JoinHandle<Result<(), RunError>>,
    runtime: Runtime,
}

/// Serves the started server `s` on a runtime of its own, and returns the
/// handle that stops it.
pub(crate) fn serve_in_background(s: Started) -> Serving {
    let runtime = Runtime::new().unwrap();
    let (send_stop, stop_sent) = mpsc::channel::<io::Result<()>>();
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
    pub(crate) fn stop(self, o: io::Result<()>) -> Result<(), RunError> {
        let Self {
            send_stop,
            served,
            runtime,
        } = self;
        send_stop.send(o).unwrap();
        runtime.block_on(served).unwrap()
    }
}

/// Sends a plain HTTP request to `address`, and returns the first line of
/// the answer.
fn status_line(address: SocketAddr) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: katai\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer.lines().next().unwrap_or_default().to_owned()
}

#[test]
fn start_holds_the_data_folder_until_the_server_stops() {
    // One home goes through four starts, and the outcome of the second and
    // the third depends on the first still running.
    //
    // 1. We start a server and read its record, which names the address
    //    that the listener bound. The settings name port 0, so an address
    //    with port 0 shows that the record or the printed address took the
    //    settings and not the listener.
    // 2. We put half a line at the end of the root log, as a crash would,
    //    and start a second server on the same home. It fails with
    //    `AlreadyRunning` while the first one holds the lock, and leaves
    //    the half line, because it reads no log without the lock.
    // 3. We run the first server and send it a plain HTTP request for `/`,
    //    which gets 404, because the router has no route there. A start
    //    while it serves fails with `AlreadyRunning` too.
    // 4. We stop it through a stop future that resolves to an error, as a
    //    signal handler that cannot be set up does, and the run returns
    //    that error.
    // 5. We add `public_url` to the settings, and a last start on the same
    //    home succeeds and gives that URL as its address.

    // 1. start and read the record
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let first = start(&f).unwrap();
    let bound = first.listener.local_addr().unwrap();
    assert_ne!(bound.port(), 0);
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(server_record_place(f.data_folder())).unwrap()).unwrap();
    assert_eq!(record["process_id"], process::id());
    assert_eq!(record["address"], bound.to_string());
    assert_eq!(record["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(first.printed_address, format!("http://{bound}"));
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);

    // 2. refuse a second start
    // The first start made the root log, which holds no event, so after
    // the append it holds only the half line.
    let root_log = root_log_place(f.data_folder());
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

    // 3. ask the running server
    let rt = Runtime::new().unwrap();
    let (send_stop, stop_sent) = mpsc::channel::<io::Result<()>>();
    // The stop waits for the test's message on a thread of its own, so
    // that it holds no worker of the runtime.
    let stop = async move {
        tokio::task::spawn_blocking(move || stop_sent.recv().unwrap())
            .await
            .unwrap()
    };
    let served = rt.spawn(run(first, stop));
    assert!(status_line(bound).starts_with("HTTP/1.1 404"));
    assert!(matches!(start(&f), Err(StartError::AlreadyRunning { .. })));

    // 4. stop with an error
    let refused = io::Error::from(io::ErrorKind::Unsupported);
    send_stop.send(Err(refused)).unwrap();
    let ended = rt.block_on(served).unwrap();
    assert!(
        matches!(&ended, Err(RunError::Stop(e)) if e.kind() == io::ErrorKind::Unsupported),
        "{ended:?}"
    );

    // 5. start again with a public URL
    let url = "https://katai.example/";
    fs::write(
        f.settings_file(),
        format!("{BIND_ANY_PORT}  public_url: {url}\n"),
    )
    .unwrap();
    let last = start(&f).unwrap();
    assert_eq!(last.printed_address, url);
}

/// Makes the folder of `place` and copies the curated log `name` there.
fn put_fixture(name: &str, place: &Path) {
    fs::create_dir_all(folder_of(place)).unwrap();
    copy_fixture(name, place);
}

#[test]
fn start_gives_one_warning_per_finding_of_the_logs() {
    // One data folder holds one finding of each kind. The table of the
    // kinds of findings is in the test of the state
    // `a_start_gives_each_thread_folder_its_state_and_a_second_start_agrees_on_disk`,
    // so this test checks only that each finding gives one line that names
    // its place, and never the wording of the line.
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let data = f.data_folder();
    // The root log was cut in the middle of its last line.
    put_fixture("cut-mid-line.jsonl", &root_log_place(data));
    // The lines of `missing-file.jsonl` name thread 41, and a log whose
    // lines name another thread than its folder cannot be read, so it goes
    // into the folder of thread 41. It names `messages/gone.md`, which is
    // not there.
    let (gone, without_log, unreadable) =
        (thread_of_feed(41), thread_of_feed(42), thread_of_feed(43));
    put_fixture("missing-file.jsonl", &thread_log_place(data, &gone));
    fs::create_dir_all(thread_folder(data, &without_log)).unwrap();
    // The lines of `unreadable-line.jsonl` belong to the root log, so
    // thread 43 cannot read them whatever its number.
    put_fixture(
        "unreadable-line.jsonl",
        &thread_log_place(data, &unreadable),
    );

    let s = start(&f).unwrap();
    let places = [
        root_log_place(data),
        thread_folder(data, &gone).join("messages").join("gone.md"),
        thread_folder(data, &without_log),
        thread_log_place(data, &unreadable),
    ];
    assert_eq!(s.warnings.len(), places.len(), "{:?}", s.warnings);
    for p in places {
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
enum Failed {
    Settings,
    Folders,
    AlreadyRunning,
    State,
    Bind,
}

fn failed(e: &StartError) -> Failed {
    match e {
        StartError::Settings(_) => Failed::Settings,
        StartError::Folders(_) => Failed::Folders,
        StartError::AlreadyRunning { .. } => Failed::AlreadyRunning,
        StartError::State(_) => Failed::State,
        StartError::Bind { .. } => Failed::Bind,
    }
}

/// Puts into a home what a row of the table of failed starts says lies
/// there, and returns what has to live while the start runs, such as a
/// lock or a listener of the test.
type Prepare = fn(&KataiFolders) -> Option<Box<dyn Any>>;

/// Repairs what `Prepare` put into a home, after what it returned is
/// dropped.
type Repair = fn(&KataiFolders);

/// A settings file with a key that the settings do not know.
const MISSPELLED_KEY: &str = "server:\n  bnd: 127.0.0.1:0\n";

#[test]
fn start_fails_with_its_cause_and_leaves_no_record() {
    // Each row prepares a home of its own, starts and compares the
    // failure. It then repairs the home and starts again. That start
    // succeeds, which shows that the failed start gave its lock back.
    let rows: [(&str, Prepare, Failed, Repair); 5] = [
        (
            "a misspelled key",
            |f| {
                fs::write(f.settings_file(), MISSPELLED_KEY).unwrap();
                None
            },
            Failed::Settings,
            |f| fs::write(f.settings_file(), BIND_ANY_PORT).unwrap(),
        ),
        // The settings are read before the lock is taken, so a mistake in
        // them shows also while another server runs.
        (
            "a misspelled key while the lock is held",
            |f| {
                fs::write(f.settings_file(), MISSPELLED_KEY).unwrap();
                let held = lock_without_wait(&server_record_place(f.data_folder())).unwrap();
                Some(Box::new(held.unwrap()))
            },
            Failed::Settings,
            |f| fs::write(f.settings_file(), BIND_ANY_PORT).unwrap(),
        ),
        // The second line of `unreadable-line.jsonl` is no event.
        (
            "a root log with a line that cannot be read",
            |f| {
                put_fixture("unreadable-line.jsonl", &root_log_place(f.data_folder()));
                None
            },
            Failed::State,
            |f| fs::remove_file(root_log_place(f.data_folder())).unwrap(),
        ),
        (
            "a port that a listener of the test holds",
            |f| {
                let busy = TcpListener::bind("127.0.0.1:0").unwrap();
                let address = busy.local_addr().unwrap();
                fs::write(f.settings_file(), format!("server:\n  bind: {address}\n")).unwrap();
                Some(Box::new(busy))
            },
            Failed::Bind,
            |f| fs::write(f.settings_file(), BIND_ANY_PORT).unwrap(),
        ),
        // The record is written by a rename onto its place, which fails
        // onto a folder.
        (
            "a folder named server.json",
            |f| {
                fs::create_dir_all(server_record_place(f.data_folder())).unwrap();
                None
            },
            Failed::Folders,
            |f| fs::remove_dir(server_record_place(f.data_folder())).unwrap(),
        ),
    ];
    for (name, prepare, expected, repair) in rows {
        let (_tmp, f) = a_home(BIND_ANY_PORT);
        let record = server_record_place(f.data_folder());
        let held = prepare(&f);
        let e = start(&f)
            .err()
            .unwrap_or_else(|| panic!("{name}: the start succeeded"));
        assert_eq!(failed(&e), expected, "{name}: {e}");
        assert!(!record.is_file(), "{name}");
        drop(held);
        repair(&f);
        assert!(start(&f).is_ok(), "{name}");
    }
}
