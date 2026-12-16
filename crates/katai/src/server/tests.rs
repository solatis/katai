//! The tests of the server. Each runs on a temporary home with real files
//! and a real socket on the loopback address.

use super::*;
use crate::event::tests::{copy_fixture, thread_of_feed};
use crate::folders::{GivenPaths, katai_folders, read_overrides, root_log_place, thread_log_place};
use std::any::Any;
use std::fs;
use std::io::Write as _;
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
        ended.outcome.unwrap();
    }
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

    // 3. refuse a start while it serves
    let serving = serve_in_background(first);
    assert!(matches!(start(&f), Err(StartError::AlreadyRunning { .. })));

    // 4. stop with an error
    let refused = io::Error::from(io::ErrorKind::Unsupported);
    let ended = serving.stop(Err(refused));
    assert!(ended.warnings.is_empty(), "{:?}", ended.warnings);
    assert!(
        matches!(&ended.outcome, Err(RunError::Stop(e)) if e.kind() == io::ErrorKind::Unsupported),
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

#[test]
fn the_greeting_refuses_a_body_without_the_version() {
    let (_tmp, f) = a_home(BIND_ANY_PORT);
    let s = start(&f).unwrap();
    let bound = s.listener.local_addr().unwrap();
    let serving = serve_in_background(s);
    let answer = reqwest::blocking::Client::builder()
        // A proxy that the environment of the test machine names must not
        // carry the request to the loopback address.
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("http://{bound}{API_V1_PREFIX}{HELLO_ROUTE}"))
        .json(&serde_json::json!({}))
        .send()
        .unwrap();
    // axum refuses a JSON body without a field of its type with 422, which
    // tells the refusal apart from the 404 of a route that is not there.
    assert_eq!(answer.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
    serving.stop_cleanly();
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

/// The place of the log that the warnings of `warnings_of_every_kind` name.
const WARNED_LOG: &str = "/data/repos/feed-518cce/threads/00001/events.jsonl";

/// Returns the warnings of a task, one of each kind, and the words
/// that the start's warnings give the first three, in their order. The
/// fourth, of a cut that failed at the stop, has no warning of the start.
fn warnings_of_every_kind() -> (TaskWarnings, Vec<String>) {
    use crate::event::EventId;
    use crate::event::FilePath;
    use crate::log::{Cut, MissingFile};
    let place = PathBuf::from(WARNED_LOG);
    // `LogError` has no `Clone`, so each warning and each expected text
    // gets an error of its own.
    let refused = || LogError::NotOpened {
        place: place.clone(),
        source: io::Error::other("refused"),
    };
    let cut = CutLog {
        place: place.clone(),
        cut: Cut {
            offset: 10,
            length: 3,
        },
    };
    let missing = MissingFileOf {
        place: place.clone(),
        file: MissingFile {
            event_id: EventId::at("2026-12-08T10:41:07Z".parse().unwrap()),
            path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        },
    };
    let t = thread_of_feed(1);
    let words = vec![
        cut_warning(&cut),
        missing_warning(&missing),
        damaged_warning(&t, &refused()),
    ];
    let warnings = TaskWarnings(vec![
        LogWarning::TruncatedAtLoad(cut),
        LogWarning::MissingAtLoad(missing),
        LogWarning::DamagedAtLoad {
            thread: t,
            error: refused(),
        },
        LogWarning::TruncateFailed {
            place: place.clone(),
            synced: 42,
            error: refused(),
        },
    ]);
    (warnings, words)
}

/// What the end of a run says of its outcome, without what it carries.
#[derive(Debug, PartialEq)]
enum Outcome {
    Stopped,
    StopFailed,
    /// The texts of the panics in order, and whether the stop failed too.
    Panicked(Vec<String>, bool),
}

/// Says what the outcome `o` of the end of a run is.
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
        end_count in 0usize..3,
    ) {
        let (task_warnings, words): (Vec<_>, Vec<_>) = (0..end_count).map(|_| warnings_of_every_kind()).unzip();
        let stopped = if stop_failed {
            Err(RunError::Stop(io::Error::other("the stop failed")))
        } else {
            Ok(())
        };
        let panics = texts.iter().cloned().map(Panicked).collect();
        let ended = outcome_of(task_warnings, panics, stopped);

        // Each task gives its four warnings in order: the first three in the
        // start's words, and the fourth names the log and the synced offset.
        proptest::prop_assert_eq!(ended.warnings.len(), 4 * end_count);
        for (given, words) in ended.warnings.chunks(4).zip(&words) {
            proptest::prop_assert_eq!(&given[..3], words.as_slice());
            proptest::prop_assert!(given[3].contains(WARNED_LOG) && given[3].contains("42"), "{}", given[3]);
        }
        // Where a task panicked, the outcome is `Task`, which also holds a
        // failed stop. Where none panicked, the outcome is the stop's own.
        let expected = match (texts.is_empty(), stop_failed) {
            (true, false) => Outcome::Stopped,
            (true, true) => Outcome::StopFailed,
            (false, failed) => Outcome::Panicked(texts, failed),
        };
        proptest::prop_assert_eq!(outcome_kind(ended.outcome), expected);
    }
}
