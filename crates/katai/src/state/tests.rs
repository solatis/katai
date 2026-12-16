//! The tests of the state. A test of the fold of a log runs on values. A
//! test of a start, which is a call of `load_logs`, runs on real files in a
//! temporary data folder.

use super::*;
use crate::event::tests::{
    a_recorded, a_thread_key, drawn_root_event, drawn_thread_event, thread_of_feed,
};
use crate::event::{FilePath, FileRef, Meta, Sha256Hex, ThreadStarted};
use crate::folders::thread_folder;
use crate::log::Origin;
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::time::SystemTime;
use tempfile::TempDir;

/// How many repositories a drawn state has at most. This bound and the
/// two below it are small, so that a case on real files stays fast.
const MAX_REPOSITORIES: usize = 4;
/// How many times a drawn repository is seen at most. The last time
/// counts.
const MAX_SEEN: usize = 3;
/// How many threads a drawn state has at most.
pub(crate) const MAX_THREADS: usize = 6;
/// How many positions the drawn order of the events has at most. An order
/// with fewer positions than events is used again from its start.
pub(crate) const MAX_PICKS: usize = 32;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
pub(crate) const CASES_ON_DISK: u32 = 32;
/// A drawn thread number stays below this, which leaves room for the next
/// number.
const MAX_THREAD_NUMBER: u32 = 1_000_000;
/// The start of a line that a crash interrupted.
pub(crate) const HALF_A_LINE: &[u8] = b"{\"id\":\"01a2553e-29b8";

/// Draws a repository seen of the repository `name`, as a recorded event of
/// the root log.
fn a_repository_seen_of(name: String) -> impl Strategy<Value = RecordedEvent> {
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
pub(crate) fn drawn_repository_streams() -> impl Strategy<Value = Vec<Vec<RecordedEvent>>> {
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
fn a_thread_started_of(t: ThreadKey) -> impl Strategy<Value = RecordedEvent> {
    a_recorded(&ThreadLog(t), drawn_thread_event()).prop_map(|mut r| {
        r.files.clear();
        r
    })
}

/// Draws the events of a few threads, one stream per thread: a thread
/// started, and for some threads more of them after it, up to
/// `most_started` in all.
pub(crate) fn drawn_thread_streams(
    most_started: usize,
) -> impl Strategy<Value = Vec<Vec<RecordedEvent>>> {
    prop::collection::btree_set(a_thread_key(), 0..=MAX_THREADS).prop_flat_map(move |keys| {
        keys.into_iter()
            .map(|k| prop::collection::vec(a_thread_started_of(k), 1..=most_started))
            .collect::<Vec<_>>()
    })
}

/// Merges the streams into one list. The picks say which stream gives the
/// next event, so the order of the events inside each stream stays.
pub(crate) fn interleaved(streams: Vec<Vec<RecordedEvent>>, picks: &[Index]) -> Vec<RecordedEvent> {
    let mut streams: Vec<VecDeque<RecordedEvent>> =
        streams.into_iter().map(VecDeque::from).collect();
    let mut picks = picks.iter().cycle();
    let mut merged = Vec::new();
    while !streams.is_empty() {
        // A list without a pick takes the first stream each time.
        let i = picks.next().map_or(0, |p| p.index(streams.len()));
        merged.extend(streams[i].pop_front());
        if streams[i].is_empty() {
            streams.swap_remove(i);
        }
    }
    merged
}

/// Returns the repositories that the root log's state holds after the
/// streams of events: the last event of each stream counts.
pub(crate) fn repositories_of(streams: &[Vec<RecordedEvent>]) -> Repositories {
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

/// Returns the threads that the streams of events start, each with the id
/// of the first event of its stream.
pub(crate) fn threads_of(streams: &[Vec<RecordedEvent>]) -> BTreeMap<ThreadKey, Option<EventId>> {
    streams
        .iter()
        .filter_map(|stream| {
            let first = stream.first()?;
            Some((first.meta.thread.clone()?, Some(first.id)))
        })
        .collect()
}

/// Returns, for each thread of the loaded logs `l`, the id of the event
/// that started it, or `None` for a damaged thread, whose error has no
/// equality. A start keeps a loaded thread only where an event started
/// it, so `None` names a damaged thread alone.
pub(crate) fn started_ids(l: &LoadedLogs) -> BTreeMap<ThreadKey, Option<EventId>> {
    l.threads
        .iter()
        .map(|(key, t)| match t {
            ThreadStatus::Ok(log) => (key.clone(), log.state.as_ref().map(|t| t.started)),
            ThreadStatus::Damaged(_) => (key.clone(), None),
        })
        .collect()
}

proptest! {
    #[test]
    fn each_log_folds_its_events_and_answers_its_queries(
        repositories in drawn_repository_streams(),
        threads in drawn_thread_streams(2),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test knows each log's state from the streams that it drew.
        // The root log's events come in a drawn order, and each thread's
        // events fold into a state of their own. It runs on values, so it
        // draws proptest's full count of cases, where the drawn test of the
        // running logs runs only `CASES_ON_DISK` cases on the disk.
        let expected_repositories = repositories_of(&repositories);
        let expected_threads = threads_of(&threads);

        let root = interleaved(repositories, &picks)
            .iter()
            .fold(Repositories::new(), RootLog::apply);
        for (name, r) in &expected_repositories {
            let answer = RootLog::answer(&root, &RootQuery::Repository(name.clone()));
            prop_assert_eq!(answer.as_ref(), Some(r));
        }
        // A drawn name ends in six hex digits, so no repository has this
        // one.
        let unknown = RootLog::answer(&root, &RootQuery::Repository("unknown".to_owned()));
        prop_assert_eq!(unknown, None);

        for stream in &threads {
            let t = stream[0].meta.thread.clone().unwrap();
            let state = stream.iter().fold(None, ThreadLog::apply);
            let answer = ThreadLog::answer(&state, &ThreadQuery::Started);
            // A stream may hold two threads started, and `threads_of` takes
            // the first one's id, so the check also shows that the second
            // leaves the id as it was.
            prop_assert_eq!(answer.map(|t| t.started), expected_threads[&t]);
        }
    }
}

/// Writes the lines of `events` and then `end` into the log at `path`,
/// and makes the folder of the log first.
pub(crate) fn write_log(path: &Path, events: &[RecordedEvent], end: &[u8]) {
    let lines: Vec<Vec<u8>> = events.iter().map(|r| r.to_line().unwrap()).collect();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, [lines.concat().as_slice(), end].concat()).unwrap();
}

/// Reads every file and folder below `folder`: the bytes of each file, and
/// the time of the last change of each.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (Option<Vec<u8>>, SystemTime)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let changed = fs::metadata(&path).unwrap().modified().unwrap();
        if path.is_dir() {
            found.extend(snapshot(&path));
            found.insert(path, (None, changed));
        } else {
            let bytes = fs::read(&path).unwrap();
            found.insert(path, (Some(bytes), changed));
        }
    }
    found
}

/// Returns the paths of the logs that a start truncated, from its report
/// `r`.
fn truncated_paths(r: &StartReport) -> BTreeSet<PathBuf> {
    r.truncations.iter().map(|t| t.path.clone()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_start_builds_the_state_of_the_logs_and_a_second_start_writes_nothing_on_disk(
        repositories in drawn_repository_streams(),
        // One thread started per thread, because the test of the fold pins
        // what a second one does.
        threads in drawn_thread_streams(1),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
        unfinished in prop::collection::vec(any::<bool>(), 1..=MAX_THREADS + 1),
    ) {
        // The test writes the drawn events into the logs of a data folder,
        // some logs with an unfinished end, and starts twice.
        //
        // 1. It writes the root log, with the events of the
        //    repositories in a drawn order, and the log of each thread.
        // 2. It starts and compares the state with what it drew.
        // 3. It starts again. The first start truncated each unfinished
        //    end, so the second one finds nothing to truncate and changes
        //    no file.

        // 1. write the logs
        let tmp = TempDir::new().unwrap();
        // The data folder is not there yet, and the write of the first
        // log makes it.
        let data = tmp.path().join("data");
        // The first flag is the one of the root log, and the
        // flags are used again from their start where they run out.
        let mut unfinished = unfinished.iter().cycle().map(|u| if *u { HALF_A_LINE } else { b"" });
        let mut with_unfinished_end = BTreeSet::new();
        let mut write = |path: PathBuf, events: &[RecordedEvent]| {
            // The list of flags holds one at least, so it always gives a
            // next one.
            let end = unfinished.next().unwrap_or_default();
            write_log(&path, events, end);
            if !end.is_empty() {
                with_unfinished_end.insert(path);
            }
        };
        write(root_log_path(&data), &interleaved(repositories.clone(), &picks));
        for stream in &threads {
            let t = stream[0].meta.thread.clone().unwrap();
            write(thread_log_path(&data, &t), stream);
        }

        // 2. start and compare
        let (first, first_report) = load_logs(&data).unwrap();
        prop_assert_eq!(&first.root.state, &repositories_of(&repositories));
        prop_assert_eq!(started_ids(&first), threads_of(&threads));
        prop_assert_eq!(truncated_paths(&first_report), with_unfinished_end);
        // `a_thread_started_of` draws events that name no file, so no file
        // is missing, and each drawn thread's log starts its thread, so
        // every folder holds one.
        prop_assert!(
            first_report.missing.is_empty() && first_report.folders_without_thread.is_empty()
        );

        // 3. start again
        let after_first = snapshot(&data);
        let (second, second_report) = load_logs(&data).unwrap();
        prop_assert_eq!(&second.root.state, &first.root.state);
        prop_assert_eq!(started_ids(&second), started_ids(&first));
        prop_assert!(second_report.truncations.is_empty());
        prop_assert_eq!(snapshot(&data), after_first);
    }
}

/// Builds a thread started of the thread `t` that names `files`.
pub(crate) fn a_thread_started(t: &ThreadKey, files: Vec<FileRef>) -> RecordedEvent {
    let at = "2026-12-08T10:41:07Z".parse().unwrap();
    RecordedEvent {
        id: EventId::at(at),
        at,
        meta: Meta {
            thread: Some(t.clone()),
            agent: None,
            folder: None,
            cause: None,
            katai_version: "0.0.0".to_owned(),
        },
        files,
        event: Event::ThreadStarted(ThreadStarted {}),
    }
}

/// Returns the line of a thread started of `t` with `from` replaced by
/// `to`, as a line that another katai or a person wrote.
pub(crate) fn a_changed_line(t: &ThreadKey, from: &str, to: &str) -> Vec<u8> {
    let line = String::from_utf8(a_thread_started(t, Vec::new()).to_line().unwrap()).unwrap();
    assert!(line.contains(from), "the line holds no `{from}`");
    line.replace(from, to).into_bytes()
}

/// Returns what the caller of an append knew of the recorded event `r`:
/// all of it but its id, its thread, its files and katai's version, which
/// the log adds.
pub(crate) fn origin_of(r: &RecordedEvent) -> Origin {
    Origin {
        at: r.at,
        agent: r.meta.agent.clone(),
        folder: r.meta.folder.clone(),
        cause: r.meta.cause,
    }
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

/// What a start came to for one thread: the state holds it, holds it
/// damaged, or does not hold it.
#[derive(Debug, PartialEq)]
enum ThreadOutcome {
    Ok,
    /// Damaged by the line with this number that cannot be read.
    DamagedAtLine(usize),
    /// Damaged by another error, such as a log that cannot be read or
    /// opened.
    Damaged,
    /// Not in the state.
    Absent,
}

/// What a start reports of a thread.
#[derive(Debug, Default, PartialEq)]
struct Reports {
    truncated: bool,
    missing: bool,
    without_thread: bool,
}

/// One row of the table of a start: its name, the thread, what its folder
/// holds, what the state holds of it, and what the first start reports.
type ThreadRow = (&'static str, ThreadKey, Holds, ThreadOutcome, Reports);

/// Returns the rows of the table of a start, one thread each.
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
            ThreadOutcome::Ok,
            nothing(),
        ),
        // A log with a line that cannot be read is left as it was found,
        // its unfinished end included, so the start reports no truncation.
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
            ThreadOutcome::DamagedAtLine(2),
            nothing(),
        ),
        (
            "a file that is gone",
            t(3),
            Holds::Log(a_thread_started(&t(3), vec![gone]).to_line().unwrap()),
            ThreadOutcome::Ok,
            Reports {
                missing: true,
                ..nothing()
            },
        ),
        // No katai writes version 0, which comes before every kind's first
        // version. Such a line damages its thread, and only a newer version
        // stops the start.
        (
            "a version below the first",
            t(4),
            Holds::Log(a_changed_line(&t(4), r#""v":1"#, r#""v":0"#)),
            ThreadOutcome::DamagedAtLine(1),
            nothing(),
        ),
        (
            "an unfinished end",
            t(5),
            Holds::Log([line(&t(5)), HALF_A_LINE.to_vec()].concat()),
            ThreadOutcome::Ok,
            Reports {
                truncated: true,
                ..nothing()
            },
        ),
        (
            "no log",
            t(6),
            Holds::Nothing,
            ThreadOutcome::Absent,
            Reports {
                without_thread: true,
                ..nothing()
            },
        ),
        (
            "only an unfinished end",
            t(7),
            Holds::Log(HALF_A_LINE.to_vec()),
            ThreadOutcome::Absent,
            Reports {
                truncated: true,
                without_thread: true,
                ..nothing()
            },
        ),
        (
            "a log that cannot be opened",
            t(8),
            Holds::FolderForALog,
            ThreadOutcome::Damaged,
            nothing(),
        ),
    ]
}

/// Classifies what the loaded logs `l` of a start hold of the thread `t`.
fn classify_thread(l: &LoadedLogs, t: &ThreadKey) -> ThreadOutcome {
    match l.threads.get(t) {
        Some(ThreadStatus::Ok(_)) => ThreadOutcome::Ok,
        Some(ThreadStatus::Damaged(LogError::UnreadableLine { line, .. })) => {
            ThreadOutcome::DamagedAtLine(*line)
        }
        Some(ThreadStatus::Damaged(_)) => ThreadOutcome::Damaged,
        None => ThreadOutcome::Absent,
    }
}

/// Says what the report `r` of a start says of the thread `t`, whose log
/// lies at `path`.
fn reports(r: &StartReport, t: &ThreadKey, path: &Path) -> Reports {
    Reports {
        truncated: r.truncations.iter().any(|c| c.path == path),
        missing: r.missing.iter().any(|m| m.log_path == path),
        without_thread: r.folders_without_thread.contains(t),
    }
}

#[test]
fn a_start_gives_each_thread_folder_its_state_and_a_second_start_agrees_on_disk() {
    // One data folder holds the threads of one repository, one per row.
    //
    // 1. The test makes each thread's folder with what its row says.
    // 2. It starts and compares each thread with its row.
    // 3. It starts again. The second start truncates nothing, because the
    //    first one truncated each end of a readable log, and the log of a
    //    damaged thread still holds the bytes that it held. It finds each
    //    thread as the first did.

    // 1. make the folders
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rows = thread_rows();
    for (_, t, holds, _, _) in &rows {
        let path = thread_log_path(data, t);
        fs::create_dir_all(thread_folder(data, t)).unwrap();
        match holds {
            Holds::Log(bytes) => fs::write(&path, bytes).unwrap(),
            Holds::Nothing => {}
            Holds::FolderForALog => fs::create_dir(&path).unwrap(),
        }
    }

    // 2. start and compare
    let (first, first_report) = load_logs(data).unwrap();
    for (name, t, _, expected, reported) in &rows {
        let path = thread_log_path(data, t);
        assert_eq!(&classify_thread(&first, t), expected, "{name}");
        assert_eq!(&reports(&first_report, t, &path), reported, "{name}");
    }

    // 3. start again
    let (second, second_report) = load_logs(data).unwrap();
    assert!(second_report.truncations.is_empty());
    for (name, t, holds, expected, reported) in &rows {
        let path = thread_log_path(data, t);
        assert_eq!(&classify_thread(&second, t), expected, "{name}");
        // The second start reports what the row says of the first, but
        // for the truncation.
        let again = Reports {
            truncated: false,
            missing: reported.missing,
            without_thread: reported.without_thread,
        };
        assert_eq!(reports(&second_report, t, &path), again, "{name}");
        match (holds, expected) {
            (Holds::Log(bytes), ThreadOutcome::DamagedAtLine(_)) => {
                assert_eq!(&fs::read(&path).unwrap(), bytes, "{name}");
            }
            // A start makes no log in a folder that has none.
            (Holds::Nothing, _) => assert!(!path.exists(), "{name}"),
            _ => {}
        }
    }
}

/// The case that a start fails with, without what it carries.
#[derive(Debug, PartialEq)]
enum StateErrorCase {
    /// The root log, at this line where a line stopped it.
    RootLog(Option<usize>),
    /// A newer version in the log of this thread.
    NewerVersion(ThreadKey),
    /// The folders of the threads could not be listed.
    Folders,
}

/// Puts into a data folder what a row of the table of failed starts says
/// lies there. Its second argument is the path of
/// `unreadable-line.jsonl` in `fixtures/logs/`, a log whose second line
/// is `not json`.
type Prepare = fn(&Path, &Path);

#[test]
fn a_start_fails_on_each_of_what_stops_it_on_disk() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("logs")
        .join("unreadable-line.jsonl");
    let rows: [(&str, Prepare, StateErrorCase); 4] = [
        (
            "the root log holds a line that cannot be read",
            |data, fixture| {
                fs::copy(fixture, root_log_path(data)).unwrap();
            },
            StateErrorCase::RootLog(Some(2)),
        ),
        (
            "the root log is a folder",
            |data, _| fs::create_dir(root_log_path(data)).unwrap(),
            StateErrorCase::RootLog(None),
        ),
        (
            "thread 1 holds a thread started in version 2",
            |data, _| {
                let t = thread_of_feed(1);
                fs::create_dir_all(thread_folder(data, &t)).unwrap();
                let line = a_changed_line(&t, r#""v":1"#, r#""v":2"#);
                fs::write(thread_log_path(data, &t), line).unwrap();
            },
            StateErrorCase::NewerVersion(thread_of_feed(1)),
        ),
        // `repos` is where the folders of the repositories lie, so a file
        // of that name cannot be listed.
        (
            "`repos` is a file",
            |data, _| fs::write(data.join("repos"), b"").unwrap(),
            StateErrorCase::Folders,
        ),
    ];
    for (name, prepare, expected) in rows {
        let tmp = TempDir::new().unwrap();
        prepare(tmp.path(), &fixture);
        let stopped = match load_logs(tmp.path()) {
            Err(StateError::RootLog {
                source: LogError::UnreadableLine { line, .. },
            }) => StateErrorCase::RootLog(Some(line)),
            Err(StateError::RootLog { .. }) => StateErrorCase::RootLog(None),
            Err(StateError::NewerVersion { thread, .. }) => StateErrorCase::NewerVersion(thread),
            Err(StateError::Folders(_)) => StateErrorCase::Folders,
            Ok((l, _)) => panic!("{name}: the start gave {:?}", l.root.state),
        };
        assert_eq!(stopped, expected, "{name}");
    }
}

#[test]
fn a_first_start_makes_the_root_log_on_disk() {
    let tmp = TempDir::new().unwrap();
    // The data folder is not there, as at the first start of a user.
    let data = tmp.path().join("data");
    let (l, r) = load_logs(&data).unwrap();
    assert_eq!(fs::read(root_log_path(&data)).unwrap(), b"");
    assert!(l.root.state.is_empty() && l.threads.is_empty() && r.truncations.is_empty());
    assert!(r.missing.is_empty() && r.folders_without_thread.is_empty());
}

/// Returns the keys of the threads `numbers` of `repository`.
fn keys_of(repository: &str, numbers: impl IntoIterator<Item = u32>) -> Vec<ThreadKey> {
    numbers
        .into_iter()
        .map(|number| ThreadKey {
            repository: repository.to_owned(),
            number,
        })
        .collect()
}

/// Draws the highest thread number of a repository and some numbers below
/// it.
fn drawn_number_and_numbers_below() -> impl Strategy<Value = (u32, BTreeSet<u32>)> {
    // The highest number is 2 at least, so that a number below it exists.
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
        let mut known = keys_of("feed-518cce", lower.into_iter().chain([highest]));
        // The threads of another repository change nothing.
        known.extend(keys_of("shop-0a1b2c", others));
        prop_assert_eq!(next_thread_number(&known, "feed-518cce"), highest + 1);
    }
}

#[test]
fn next_thread_number_at_its_boundaries() {
    let rows = [
        ("no thread", Vec::new(), 1),
        ("a thread 4", keys_of("feed-518cce", [4]), 5),
        // No number follows the highest one, so the next number stays at
        // it, and the claim of its folder then fails.
        (
            "the highest number there is",
            keys_of("feed-518cce", [u32::MAX]),
            u32::MAX,
        ),
    ];
    for (name, known, expected) in rows {
        assert_eq!(
            next_thread_number(&known, "feed-518cce"),
            expected,
            "{name}"
        );
    }
}

#[test]
fn claim_thread_takes_the_number_after_the_highest_known_on_disk() {
    let tmp = TempDir::new().unwrap();
    // Threads 1 and 2 are known, and the disk holds no folder of them, so
    // a claim that started at 1 would return thread 1.
    let known = keys_of("feed-518cce", [1, 2]);
    // The disk holds the folder of thread 3, which a claim made before a
    // crash, and that folder keeps its number.
    fs::create_dir_all(thread_folder(tmp.path(), &thread_of_feed(3))).unwrap();
    let t = claim_thread(tmp.path(), &known, "feed-518cce").unwrap();
    assert_eq!(t, thread_of_feed(4));
    assert!(thread_folder(tmp.path(), &t).is_dir());
}

/// A folder whose rights are taken until this value is dropped, so that
/// the temporary folder can be removed also after a failed check.
#[cfg(unix)]
struct PermissionsGuard<'a>(&'a Path);

#[cfg(unix)]
impl Drop for PermissionsGuard<'_> {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        // The guard gives back 0o755, the mode of a folder that a test
        // made, so that the temporary folder can be removed. A folder whose
        // permissions cannot be given back fails that removal, which says
        // so.
        let _ = fs::set_permissions(self.0, fs::Permissions::from_mode(0o755));
    }
}

/// Takes every permission from `folder`, runs `check`, and gives the
/// permissions back. It runs no check for a user whom the permissions do
/// not stop, as root in a container.
#[cfg(unix)]
pub(crate) fn without_permissions(folder: &Path, check: impl FnOnce()) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o000)).unwrap();
    let _rights = PermissionsGuard(folder);
    if fs::read_dir(folder).is_err() {
        check();
    }
}

#[cfg(unix)]
#[test]
fn a_start_meets_a_folder_without_the_right_to_read_it_on_disk() {
    // The data folder holds two started threads. Each check takes the
    // rights from one folder, and the start runs without them.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let (t1, t2) = (thread_of_feed(1), thread_of_feed(2));
    for t in [&t1, &t2] {
        write_log(
            &thread_log_path(data, t),
            &[a_thread_started(t, Vec::new())],
            b"",
        );
    }
    let threads = thread_folder(data, &t1).parent().unwrap().to_path_buf();

    // A thread's folder: that thread is damaged, and the other is loaded.
    without_permissions(&thread_folder(data, &t1), || {
        let (l, _) = load_logs(data).unwrap();
        assert_eq!(classify_thread(&l, &t1), ThreadOutcome::Damaged);
        assert_eq!(classify_thread(&l, &t2), ThreadOutcome::Ok);
    });
    // The folder of a repository's threads, and the folder of all
    // repositories: the threads behind it cannot be listed.
    for folder in [threads, data.join("repos")] {
        without_permissions(&folder, || {
            assert!(matches!(load_logs(data), Err(StateError::Folders(_))));
        });
    }
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_truncated_damages_its_thread_and_reports_its_missing_files_on_disk() {
    use std::os::unix::fs::PermissionsExt;
    // The log of thread 1 holds one whole line, which names a file that is
    // gone, and half a line after it. The log may only be read, so the
    // truncation of the half line fails after the read.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let t = thread_of_feed(1);
    let path = thread_log_path(data, &t);
    let gone = FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    write_log(&path, &[a_thread_started(&t, vec![gone])], HALF_A_LINE);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    // A user whom the rights do not stop, as root in a container, can
    // truncate the log, and the test has nothing to show.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let (l, r) = load_logs(data).unwrap();
    assert_eq!(classify_thread(&l, &t), ThreadOutcome::Damaged);
    // A start reports only a truncation that succeeded, so the failed one
    // shows as the damage alone.
    let expected = Reports {
        missing: true,
        ..Reports::default()
    };
    assert_eq!(reports(&r, &t, &path), expected);
}
