//! The tests of the state. A test of `apply` runs on values, and a test of
//! a start runs on real files in a temporary data folder.

use super::*;
use crate::event::tests::{a_recorded, a_thread_key, drawn_root_event, drawn_thread_event};
use crate::event::{FilePath, FileRef, Meta, Sha256Hex, ThreadStarted};
use crate::folders::{root_log_place, thread_folder};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io;
use std::time::SystemTime;
use tempfile::TempDir;

/// How many repositories a drawn state has at most. This bound and the
/// three below it are small, so that a case on real files stays fast.
const MAX_REPOSITORIES: usize = 4;
/// How many events of a repository seen a drawn repository has at most, of
/// which the last one counts.
const MAX_SEEN: usize = 3;
/// How many threads a drawn state has at most.
const MAX_THREADS: usize = 6;
/// How many places the drawn order of the events has at most. An order
/// with fewer places than events is used again from its start.
const MAX_PICKS: usize = 32;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
const CASES_ON_DISK: u32 = 32;
/// A drawn thread number stays below this, which leaves room for the next
/// number.
const MAX_THREAD_NUMBER: u32 = 1_000_000;
/// The start of a line that a crash cut off.
const HALF_A_LINE: &[u8] = b"{\"id\":\"01a2553e-29b8";

/// Draws a repository seen of the repository `name`, as a recorded event of
/// the log without a thread.
fn a_repository_seen_of(name: String) -> impl Strategy<Value = Recorded> {
    a_recorded(&RootLog, drawn_root_event()).prop_map(move |mut r| {
        // `drawn_root_event` draws the repository's name too, and the
        // events of one stream have to name one repository.
        match &mut r.event {
            Event::RepositorySeen(seen) => seen.repository.clone_from(&name),
            Event::ThreadStarted(_) => unreachable!("a root event is no thread started"),
        }
        r
    })
}

/// Draws the events of a few repositories, one stream per repository in
/// the order of its events.
fn drawn_repository_streams() -> impl Strategy<Value = Vec<Vec<Recorded>>> {
    prop::collection::btree_set("[a-z]{1,6}-[0-9a-f]{6}", 0..=MAX_REPOSITORIES).prop_flat_map(
        |names| {
            names
                .into_iter()
                .map(|n| prop::collection::vec(a_repository_seen_of(n), 1..=MAX_SEEN))
                .collect::<Vec<_>>()
        },
    )
}

/// Draws a thread started of the thread `t` that names no file, so that a
/// start finds no file missing.
fn a_thread_started_of(t: ThreadKey) -> impl Strategy<Value = Recorded> {
    a_recorded(&ThreadLog(t), drawn_thread_event()).prop_map(|mut r| {
        r.files.clear();
        r
    })
}

/// Draws the events of a few threads, one stream per thread: a thread
/// started, and for some threads a second one after it.
fn drawn_thread_streams() -> impl Strategy<Value = Vec<Vec<Recorded>>> {
    prop::collection::btree_set(a_thread_key(), 0..=MAX_THREADS).prop_flat_map(|keys| {
        keys.into_iter()
            .map(|k| prop::collection::vec(a_thread_started_of(k), 1..=2))
            .collect::<Vec<_>>()
    })
}

/// Merges the streams into one list. The picks say which stream gives the
/// next event, so the order of the events inside each stream stays.
fn interleaved(streams: Vec<Vec<Recorded>>, picks: &[Index]) -> Vec<Recorded> {
    let mut streams: Vec<VecDeque<Recorded>> = streams.into_iter().map(VecDeque::from).collect();
    let mut picks = picks.iter().cycle();
    let mut merged = Vec::new();
    while !streams.is_empty() {
        let i = picks.next().map_or(0, |p| p.index(streams.len()));
        merged.extend(streams[i].pop_front());
        if streams[i].is_empty() {
            streams.swap_remove(i);
        }
    }
    merged
}

/// Returns the repositories that the state holds after the streams of
/// events: the last event of each stream counts.
fn repositories_of(streams: &[Vec<Recorded>]) -> BTreeMap<String, Repository> {
    streams
        .iter()
        .filter_map(|stream| match &stream.last()?.event {
            Event::RepositorySeen(r) => Some((
                r.repository.clone(),
                Repository {
                    checkout: r.checkout.clone(),
                    remote: r.remote.clone(),
                },
            )),
            Event::ThreadStarted(_) => None,
        })
        .collect()
}

/// Returns the threads that stand after the streams of events, each with
/// the id of the first event of its stream.
fn threads_of(streams: &[Vec<Recorded>]) -> BTreeMap<ThreadKey, Option<EventId>> {
    streams
        .iter()
        .filter_map(|stream| {
            let first = stream.first()?;
            Some((first.meta.thread.clone()?, Some(first.id)))
        })
        .collect()
}

/// Returns of each thread of the state the id of the event that started
/// it, or `None` for a damaged thread, whose error has no equality.
fn started_ids(s: &State) -> BTreeMap<ThreadKey, Option<EventId>> {
    s.threads
        .iter()
        .map(|(key, t)| match t {
            ThreadState::Standing(t) => (key.clone(), Some(t.started)),
            ThreadState::Damaged(_) => (key.clone(), None),
        })
        .collect()
}

proptest! {
    #[test]
    fn apply_holds_what_the_events_say(
        repositories in drawn_repository_streams(),
        threads in drawn_thread_streams(),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test knows the state from the streams that it drew, before
        // it merges them into one list of events.
        let expected_repositories = repositories_of(&repositories);
        let expected_threads = threads_of(&threads);

        let streams = repositories.into_iter().chain(threads).collect();
        let s = interleaved(streams, &picks).iter().fold(State::default(), apply);

        prop_assert_eq!(&s.repositories, &expected_repositories);
        prop_assert_eq!(started_ids(&s), expected_threads);
    }
}

/// Writes the lines of `events` and then `end` into the log at `place`,
/// and makes the folder of the log first.
fn write_log(place: &Path, events: &[Recorded], end: &[u8]) {
    let lines: Vec<Vec<u8>> = events.iter().map(|r| r.to_line().unwrap()).collect();
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    fs::write(place, [lines.concat().as_slice(), end].concat()).unwrap();
}

/// Reads every file and folder below `folder`: the bytes of each file, and
/// the time of the last change of each.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (Option<Vec<u8>>, SystemTime)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let place = entry.unwrap().path();
        let changed = fs::metadata(&place).unwrap().modified().unwrap();
        if place.is_dir() {
            found.extend(snapshot(&place));
            found.insert(place, (None, changed));
        } else {
            let bytes = fs::read(&place).unwrap();
            found.insert(place, (Some(bytes), changed));
        }
    }
    found
}

/// Returns the places of the logs that a start cut.
fn cut_places(l: &LoadedState) -> BTreeSet<PathBuf> {
    l.cuts.iter().map(|c| c.place.clone()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_start_builds_the_state_of_the_logs_and_a_second_start_writes_nothing_on_disk(
        repositories in drawn_repository_streams(),
        threads in drawn_thread_streams(),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
        unfinished in prop::collection::vec(any::<bool>(), 1..=MAX_THREADS + 1),
    ) {
        // The test writes the drawn events into the logs of a data folder,
        // some logs with an unfinished end, and starts twice.
        //
        // 1. It writes the log without a thread, with the events of the
        //    repositories in a drawn order, and the log of each thread.
        // 2. It starts and compares the state with what it drew.
        // 3. It starts again and expects the same state, no cut and no
        //    file that changed.

        // 1. write the logs
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join("data");
        // The first flag is the one of the log without a thread, and the
        // flags are used again from their start where they run out.
        let mut unfinished = unfinished.iter().cycle().map(|u| if *u { HALF_A_LINE } else { b"" });
        let mut with_unfinished_end = BTreeSet::new();
        let mut write = |place: PathBuf, events: &[Recorded]| {
            let end = unfinished.next().unwrap_or_default();
            write_log(&place, events, end);
            if !end.is_empty() {
                with_unfinished_end.insert(place);
            }
        };
        write(root_log_place(&data), &interleaved(repositories.clone(), &picks));
        for stream in &threads {
            let t = stream[0].meta.thread.clone().unwrap();
            write(thread_log_place(&data, &t), stream);
        }

        // 2. start and compare
        let first = load_state(&data).unwrap();
        prop_assert_eq!(&first.state.repositories, &repositories_of(&repositories));
        prop_assert_eq!(started_ids(&first.state), threads_of(&threads));
        prop_assert!(first.thread_logs.keys().eq(first.state.threads.keys()));
        prop_assert_eq!(cut_places(&first), with_unfinished_end);
        prop_assert!(first.missing.is_empty() && first.folders_without_thread.is_empty());

        // 3. start again
        let after_first = snapshot(&data);
        let second = load_state(&data).unwrap();
        prop_assert_eq!(&second.state.repositories, &first.state.repositories);
        prop_assert_eq!(started_ids(&second.state), started_ids(&first.state));
        prop_assert!(second.cuts.is_empty());
        prop_assert_eq!(snapshot(&data), after_first);
    }
}

/// Names the thread `number` of a repository whose folder is named
/// `feed-518cce`.
fn thread_of_feed(number: u32) -> ThreadKey {
    ThreadKey {
        repository: "feed-518cce".to_owned(),
        number,
    }
}

/// Builds a thread started of the thread `t` that names `files`.
fn a_thread_started(t: &ThreadKey, files: Vec<FileRef>) -> Recorded {
    let at = "2026-12-08T10:41:07Z".parse().unwrap();
    Recorded {
        id: EventId::at(at),
        at,
        meta: Meta {
            thread: Some(t.clone()),
            agent: None,
            folder: None,
            cause: None,
            katai: "0.0.0".to_owned(),
        },
        files,
        event: Event::ThreadStarted(ThreadStarted {}),
    }
}

/// Writes the line of a thread started of `t` with `from` replaced by
/// `to`, as a line that another katai or a person wrote.
fn a_changed_line(t: &ThreadKey, from: &str, to: &str) -> Vec<u8> {
    let line = String::from_utf8(a_thread_started(t, Vec::new()).to_line().unwrap()).unwrap();
    assert!(line.contains(from), "the line holds no `{from}`");
    line.replace(from, to).into_bytes()
}

/// What the folder of a thread holds in a row of the table of a start.
enum Holds {
    /// A log with these bytes.
    Log(Vec<u8>),
    /// No log.
    Nothing,
    /// A folder where the log should be.
    FolderForALog,
}

/// What the state holds of a thread after a start.
#[derive(Debug, PartialEq)]
enum Stands {
    Standing,
    /// Damaged by the line with this number that cannot be read.
    DamagedAtLine(usize),
    /// Damaged by a log that cannot be opened.
    Damaged,
    /// Not in the state.
    Absent,
}

/// What a start reports of a thread.
#[derive(Debug, Default, PartialEq)]
struct Reports {
    cut: bool,
    missing: bool,
    without_thread: bool,
}

/// One row of the table of a start: its name, the thread, what its folder
/// holds, what the state holds of it, and what the first start reports.
type ThreadRow = (&'static str, ThreadKey, Holds, Stands, Reports);

fn thread_rows() -> Vec<ThreadRow> {
    let line = |t: &ThreadKey| a_thread_started(t, Vec::new()).to_line().unwrap();
    let nothing = Reports::default;
    let gone = FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    let t = thread_of_feed;
    vec![
        (
            "a good log",
            t(1),
            Holds::Log(line(&t(1))),
            Stands::Standing,
            nothing(),
        ),
        (
            "an unknown kind",
            t(2),
            Holds::Log(
                [
                    line(&t(2)),
                    a_changed_line(&t(2), "thread_started", "no_such_kind"),
                    HALF_A_LINE.to_vec(),
                ]
                .concat(),
            ),
            Stands::DamagedAtLine(2),
            nothing(),
        ),
        (
            "a file that is gone",
            t(3),
            Holds::Log(a_thread_started(&t(3), vec![gone]).to_line().unwrap()),
            Stands::Standing,
            Reports {
                missing: true,
                ..nothing()
            },
        ),
        (
            "an older version",
            t(4),
            Holds::Log(a_changed_line(&t(4), r#""v":1"#, r#""v":0"#)),
            Stands::DamagedAtLine(1),
            nothing(),
        ),
        (
            "an unfinished end",
            t(5),
            Holds::Log([line(&t(5)), HALF_A_LINE.to_vec()].concat()),
            Stands::Standing,
            Reports {
                cut: true,
                ..nothing()
            },
        ),
        (
            "no log",
            t(6),
            Holds::Nothing,
            Stands::Absent,
            Reports {
                without_thread: true,
                ..nothing()
            },
        ),
        (
            "only an unfinished end",
            t(7),
            Holds::Log(HALF_A_LINE.to_vec()),
            Stands::Absent,
            Reports {
                cut: true,
                without_thread: true,
                ..nothing()
            },
        ),
        (
            "a log that cannot be opened",
            t(8),
            Holds::FolderForALog,
            Stands::Damaged,
            nothing(),
        ),
    ]
}

/// Says what the state of a start holds of the thread `t`.
fn stands(l: &LoadedState, t: &ThreadKey) -> Stands {
    match l.state.threads.get(t) {
        Some(ThreadState::Standing(_)) => Stands::Standing,
        Some(ThreadState::Damaged(LogError::UnreadableLine { line, .. })) => {
            Stands::DamagedAtLine(*line)
        }
        Some(ThreadState::Damaged(_)) => Stands::Damaged,
        None => Stands::Absent,
    }
}

/// Says what a start reports of the thread `t`, whose log lies at `place`.
fn reports(l: &LoadedState, t: &ThreadKey, place: &Path) -> Reports {
    Reports {
        cut: l.cuts.iter().any(|c| c.place == place),
        missing: l.missing.iter().any(|m| m.place == place),
        without_thread: l.folders_without_thread.contains(t),
    }
}

#[test]
fn a_start_gives_each_thread_folder_its_state_and_a_second_start_agrees_on_disk() {
    // One data folder holds the threads of one repository, one per row.
    //
    // 1. The test makes each thread's folder with what its row says.
    // 2. It starts and compares each thread with its row.
    // 3. It starts again. The second start cuts nothing, because the first
    //    one cut, and finds each thread as the first did. The log of a
    //    damaged thread holds the bytes that it held.

    // 1. make the folders
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rows = thread_rows();
    for (_, t, holds, _, _) in &rows {
        let place = thread_log_place(data, t);
        fs::create_dir_all(thread_folder(data, t)).unwrap();
        match holds {
            Holds::Log(bytes) => fs::write(&place, bytes).unwrap(),
            Holds::Nothing => {}
            Holds::FolderForALog => fs::create_dir(&place).unwrap(),
        }
    }

    // 2. start and compare
    let first = load_state(data).unwrap();
    for (name, t, _, expected, reported) in &rows {
        let place = thread_log_place(data, t);
        assert_eq!(&stands(&first, t), expected, "{name}");
        assert_eq!(&reports(&first, t, &place), reported, "{name}");
        assert_eq!(
            first.thread_logs.contains_key(t),
            *expected == Stands::Standing,
            "{name}"
        );
    }

    // 3. start again
    let second = load_state(data).unwrap();
    assert!(second.cuts.is_empty());
    for (name, t, holds, expected, reported) in &rows {
        let place = thread_log_place(data, t);
        assert_eq!(&stands(&second, t), expected, "{name}");
        let again = Reports {
            cut: false,
            ..reports(&first, t, &place)
        };
        assert_eq!(reports(&second, t, &place), again, "{name}");
        assert_eq!(reported.without_thread, again.without_thread, "{name}");
        match (holds, expected) {
            (Holds::Log(bytes), Stands::DamagedAtLine(_)) => {
                assert_eq!(&fs::read(&place).unwrap(), bytes, "{name}");
            }
            // A start makes no log in a folder that has none.
            (Holds::Nothing, _) => assert!(!place.exists(), "{name}"),
            _ => {}
        }
    }
}

/// The case that a start fails with, without what it carries.
#[derive(Debug, PartialEq)]
enum Stopped {
    /// The log without a thread, at this line where a line stopped it.
    RootLog(Option<usize>),
    /// A newer version in the log of this thread.
    NewerVersion(ThreadKey),
    Folders,
}

/// Puts into a data folder what a row of the table of failed starts says
/// lies there. Its second argument is the curated log with a line that
/// cannot be read.
type Prepare = fn(&Path, &Path);

#[test]
fn a_start_fails_on_each_of_what_stops_it_on_disk() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("logs")
        .join("unreadable-line.jsonl");
    let rows: [(&str, Prepare, Stopped); 4] = [
        (
            "the log without a thread holds a line that cannot be read",
            |data, fixture| {
                fs::copy(fixture, root_log_place(data)).unwrap();
            },
            Stopped::RootLog(Some(2)),
        ),
        (
            "the log without a thread is a folder",
            |data, _| fs::create_dir(root_log_place(data)).unwrap(),
            Stopped::RootLog(None),
        ),
        (
            "thread 1 holds a thread started in version 2",
            |data, _| {
                let t = thread_of_feed(1);
                fs::create_dir_all(thread_folder(data, &t)).unwrap();
                let line = a_changed_line(&t, r#""v":1"#, r#""v":2"#);
                fs::write(thread_log_place(data, &t), line).unwrap();
            },
            Stopped::NewerVersion(thread_of_feed(1)),
        ),
        (
            "`repos` is a file",
            |data, _| fs::write(data.join("repos"), b"").unwrap(),
            Stopped::Folders,
        ),
    ];
    for (name, prepare, expected) in rows {
        let tmp = TempDir::new().unwrap();
        prepare(tmp.path(), &fixture);
        let stopped = match load_state(tmp.path()) {
            Err(StateError::RootLog {
                source: LogError::UnreadableLine { line, .. },
            }) => Stopped::RootLog(Some(line)),
            Err(StateError::RootLog { .. }) => Stopped::RootLog(None),
            Err(StateError::NewerVersion { thread, .. }) => Stopped::NewerVersion(thread),
            Err(StateError::Folders(_)) => Stopped::Folders,
            Ok(l) => panic!("{name}: the start gave {:?}", l.state),
        };
        assert_eq!(stopped, expected, "{name}");
    }
}

#[test]
fn a_first_start_makes_the_log_without_a_thread_on_disk() {
    let tmp = TempDir::new().unwrap();
    let data = tmp.path().join("data");
    let l = load_state(&data).unwrap();
    assert_eq!(fs::read(root_log_place(&data)).unwrap(), b"");
    assert!(l.state.repositories.is_empty() && l.state.threads.is_empty());
    assert!(l.thread_logs.is_empty() && l.cuts.is_empty());
    assert!(l.missing.is_empty() && l.folders_without_thread.is_empty());
}

/// Builds the error of a log whose first line names the version `version`
/// of a thread started.
fn a_line_of_version(place: &Path, version: u32) -> LogError {
    let source = if version > 1 {
        LineError::NewerVersion {
            kind: "thread_started",
            version,
        }
    } else {
        LineError::OlderVersion {
            kind: "thread_started",
            version,
        }
    };
    LogError::UnreadableLine {
        place: place.to_path_buf(),
        line: 1,
        source,
    }
}

#[test]
fn with_thread_takes_each_result_of_a_read_on_disk() {
    let t = thread_of_feed(1);
    let place = PathBuf::from("events.jsonl");
    let not_looked_at = LogError::NotOpened {
        place: place.clone(),
        source: io::Error::other("refused"),
    };
    let rows = [
        ("no log", ThreadLogRead::NoLog, Some((Stands::Absent, true))),
        (
            "a line of a newer version",
            ThreadLogRead::Failed(a_line_of_version(&place, 2)),
            None,
        ),
        (
            "a line of an older version",
            ThreadLogRead::Failed(a_line_of_version(&place, 0)),
            Some((Stands::DamagedAtLine(1), false)),
        ),
        (
            "a log that could not be looked at",
            ThreadLogRead::Failed(not_looked_at),
            Some((Stands::Damaged, false)),
        ),
    ];
    for (name, read, expected) in rows {
        // `with_thread` reads no disk. Only the start of an empty data
        // folder gives the value that it takes, which holds an open log.
        let tmp = TempDir::new().unwrap();
        let empty = load_state(tmp.path()).unwrap();
        match (with_thread(empty, t.clone(), read), expected) {
            (Ok(l), Some((stands_as, reported))) => {
                assert_eq!(stands(&l, &t), stands_as, "{name}");
                assert_eq!(l.folders_without_thread.contains(&t), reported, "{name}");
                assert!(l.thread_logs.is_empty(), "{name}");
            }
            (Err(StateError::NewerVersion { thread, .. }), None) => assert_eq!(thread, t, "{name}"),
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }
}

/// Returns `s` with the threads `numbers` of `repository` standing in it.
fn with_standing(mut s: State, repository: &str, numbers: impl IntoIterator<Item = u32>) -> State {
    let started = EventId::at("2026-12-08T10:41:07Z".parse().unwrap());
    for number in numbers {
        let t = ThreadKey {
            repository: repository.to_owned(),
            number,
        };
        s.threads
            .insert(t, ThreadState::Standing(Thread { started }));
    }
    s
}

/// Draws the highest thread number of a repository and some numbers below
/// it.
fn drawn_number_and_numbers_below() -> impl Strategy<Value = (u32, BTreeSet<u32>)> {
    (2..MAX_THREAD_NUMBER).prop_flat_map(|highest| {
        (
            Just(highest),
            prop::collection::btree_set(1..highest, 0..=MAX_THREADS),
        )
    })
}

proptest! {
    #[test]
    fn next_thread_number_follows_the_highest_known_thread(
        (highest, lower) in drawn_number_and_numbers_below(),
        others in prop::collection::btree_set(1..MAX_THREAD_NUMBER, 0..=MAX_THREADS),
    ) {
        let s = with_standing(State::default(), "feed-518cce", lower.into_iter().chain([highest]));
        // The threads of another repository change nothing.
        let s = with_standing(s, "shop-0a1b2c", others);
        prop_assert_eq!(next_thread_number(&s, "feed-518cce"), highest + 1);
    }
}

#[test]
fn next_thread_number_at_its_boundaries() {
    let damaged = |number| {
        let mut s = State::default();
        let e = LogError::NotOpened {
            place: PathBuf::from("events.jsonl"),
            source: io::Error::other("refused"),
        };
        s.threads
            .insert(thread_of_feed(number), ThreadState::Damaged(e));
        s
    };
    let rows = [
        ("no thread", State::default(), 1),
        ("a damaged thread 4 counts", damaged(4), 5),
        (
            "the highest number there is",
            with_standing(State::default(), "feed-518cce", [u32::MAX]),
            u32::MAX,
        ),
    ];
    for (name, s, expected) in rows {
        assert_eq!(next_thread_number(&s, "feed-518cce"), expected, "{name}");
    }
}

#[test]
fn claim_thread_takes_the_number_after_the_highest_known_on_disk() {
    let tmp = TempDir::new().unwrap();
    // The state knows threads 1 and 2, and the disk holds no folder of
    // them, so a claim that started at 1 would return thread 1. The disk
    // holds the folder of thread 3, which a claim made before a crash,
    // and that folder keeps its number.
    let s = with_standing(State::default(), "feed-518cce", [1, 2]);
    fs::create_dir_all(thread_folder(tmp.path(), &thread_of_feed(3))).unwrap();
    let t = claim_thread(tmp.path(), &s, "feed-518cce").unwrap();
    assert_eq!(t, thread_of_feed(4));
    assert!(thread_folder(tmp.path(), &t).is_dir());
}

/// A folder whose rights are taken until this value is dropped, so that
/// the temporary folder can be removed also after a failed check.
#[cfg(unix)]
struct WithoutRights<'a>(&'a Path);

#[cfg(unix)]
impl Drop for WithoutRights<'_> {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        // A folder whose rights cannot be given back fails the removal of
        // the temporary folder, which says so.
        let _ = fs::set_permissions(self.0, fs::Permissions::from_mode(0o755));
    }
}

/// Takes every right from `folder`, runs `check`, and gives the rights
/// back. It runs no check for a user whom the rights do not stop, as
/// root in a container.
#[cfg(unix)]
fn without_rights(folder: &Path, check: impl FnOnce()) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o000)).unwrap();
    let _rights = WithoutRights(folder);
    if fs::read_dir(folder).is_err() {
        check();
    }
}

#[cfg(unix)]
#[test]
fn a_start_meets_a_folder_without_the_right_to_read_it_on_disk() {
    // The data folder holds two threads that stand. Each row takes the
    // rights from one folder, and the start runs without them.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let (t1, t2) = (thread_of_feed(1), thread_of_feed(2));
    for t in [&t1, &t2] {
        write_log(
            &thread_log_place(data, t),
            &[a_thread_started(t, Vec::new())],
            b"",
        );
    }
    let threads = thread_folder(data, &t1).parent().unwrap().to_path_buf();

    // A thread's folder: that thread is damaged, and the other stands.
    without_rights(&thread_folder(data, &t1), || {
        let l = load_state(data).unwrap();
        assert_eq!(stands(&l, &t1), Stands::Damaged);
        assert_eq!(stands(&l, &t2), Stands::Standing);
    });
    // The folder of a repository's threads, and the folder of all
    // repositories: the threads behind it cannot be listed.
    for folder in [threads, data.join("repos")] {
        without_rights(&folder, || {
            assert!(matches!(load_state(data), Err(StateError::Folders(_))));
        });
    }
}
