//! The tests of the state. A test of the fold of a log runs on values. A
//! test of a start, which is a call of `load_logs`, runs on real files in a
//! temporary data folder.

use super::*;
use crate::event::tests::{
    a_recorded, a_unit_key, drawn_root_event, drawn_unit_event, unit_of_feed,
};
use crate::event::{FilePath, FileRef, Meta, Sha256Hex, UnitStarted};
use crate::folders::unit_folder;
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
/// How many units a drawn state has at most.
pub(crate) const MAX_UNITS: usize = 6;
/// How many positions the drawn order of the events has at most. An order
/// with fewer positions than events is used again from its start.
pub(crate) const MAX_PICKS: usize = 32;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
pub(crate) const CASES_ON_DISK: u32 = 32;
/// A drawn unit number stays below this, which leaves room for the next
/// number.
const MAX_UNIT_NUMBER: u32 = 1_000_000;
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
            Event::UnitStarted(_) => unreachable!("a root event is no unit started"),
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

/// Draws a unit started of the unit `u` that names no file, so that a
/// start finds no file missing.
fn a_unit_started_of(u: UnitKey) -> impl Strategy<Value = RecordedEvent> {
    a_recorded(&UnitLog(u), drawn_unit_event()).prop_map(|mut r| {
        r.files.clear();
        r
    })
}

/// Draws the events of a few units, one stream per unit: a unit
/// started, and for some units more of them after it, up to
/// `most_started` in all.
pub(crate) fn drawn_unit_streams(
    most_started: usize,
) -> impl Strategy<Value = Vec<Vec<RecordedEvent>>> {
    prop::collection::btree_set(a_unit_key(), 0..=MAX_UNITS).prop_flat_map(move |keys| {
        keys.into_iter()
            .map(|k| prop::collection::vec(a_unit_started_of(k), 1..=most_started))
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
            Event::UnitStarted(_) => None,
        })
        .collect()
}

/// Returns the units that the streams of events start, each with the id
/// of the first event of its stream.
pub(crate) fn units_of(streams: &[Vec<RecordedEvent>]) -> BTreeMap<UnitKey, Option<EventId>> {
    streams
        .iter()
        .filter_map(|stream| {
            let first = stream.first()?;
            Some((first.meta.unit.clone()?, Some(first.id)))
        })
        .collect()
}

/// Returns, for each unit of the loaded logs `l`, the id of the event
/// that started it, or `None` for a damaged unit, whose error has no
/// equality. A start keeps a loaded unit only where an event started
/// it, so `None` names a damaged unit alone.
pub(crate) fn started_ids(l: &LoadedLogs) -> BTreeMap<UnitKey, Option<EventId>> {
    l.units
        .iter()
        .map(|(key, t)| match t {
            UnitStatus::Ok(log) => (key.clone(), log.state.as_ref().map(|t| t.started)),
            UnitStatus::Damaged(_) => (key.clone(), None),
        })
        .collect()
}

proptest! {
    #[test]
    fn each_log_folds_its_events_and_answers_its_queries(
        repositories in drawn_repository_streams(),
        units in drawn_unit_streams(2),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test knows each log's state from the streams that it drew.
        // The root log's events come in a drawn order, and each unit's
        // events fold into a state of their own. It runs on values, so it
        // draws proptest's full count of cases, where the drawn test of the
        // running logs runs only `CASES_ON_DISK` cases on the disk.
        let expected_repositories = repositories_of(&repositories);
        let expected_units = units_of(&units);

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

        for stream in &units {
            let u = stream[0].meta.unit.clone().unwrap();
            let state = stream.iter().fold(None, UnitLog::apply);
            let answer = UnitLog::answer(&state, &UnitQuery::Started);
            // A stream may hold two units started, and `units_of` takes
            // the first one's id, so the check also shows that the second
            // leaves the id as it was.
            prop_assert_eq!(answer.map(|t| t.started), expected_units[&u]);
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
        // One `unit_started` per unit, because the test of the fold pins
        // what a second one does.
        units in drawn_unit_streams(1),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
        unfinished in prop::collection::vec(any::<bool>(), 1..=MAX_UNITS + 1),
    ) {
        // The test writes the drawn events into the logs of a data folder,
        // some logs with an unfinished end, and starts twice.
        //
        // 1. It writes the root log, with the events of the
        //    repositories in a drawn order, and the log of each unit.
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
        for stream in &units {
            let u = stream[0].meta.unit.clone().unwrap();
            write(unit_log_path(&data, &u), stream);
        }

        // 2. start and compare
        let (first, first_report) = load_logs(&data).unwrap();
        prop_assert_eq!(&first.root.state, &repositories_of(&repositories));
        prop_assert_eq!(started_ids(&first), units_of(&units));
        prop_assert_eq!(truncated_paths(&first_report), with_unfinished_end);
        // `a_unit_started_of` draws events that name no file, so no file
        // is missing, and each drawn unit's log starts its unit, so
        // every folder holds one.
        prop_assert!(
            first_report.missing.is_empty() && first_report.folders_without_unit.is_empty()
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

/// Builds a unit started of the unit `u` that names `files`.
pub(crate) fn a_unit_started(u: &UnitKey, files: Vec<FileRef>) -> RecordedEvent {
    let at = "2026-12-08T10:41:07Z".parse().unwrap();
    RecordedEvent {
        id: EventId::at(at),
        at,
        meta: Meta {
            unit: Some(u.clone()),
            agent: None,
            folder: None,
            cause: None,
            katai_version: "0.0.0".to_owned(),
        },
        files,
        event: Event::UnitStarted(UnitStarted {}),
    }
}

/// Returns the line of a unit started of `u` with `from` replaced by
/// `to`, as a line that another katai or a person wrote.
pub(crate) fn a_changed_line(u: &UnitKey, from: &str, to: &str) -> Vec<u8> {
    let line = String::from_utf8(a_unit_started(u, Vec::new()).to_line().unwrap()).unwrap();
    assert!(line.contains(from), "the line holds no `{from}`");
    line.replace(from, to).into_bytes()
}

/// Returns what the caller of an append knew of the recorded event `r`:
/// all of it but its id, its unit, its files and katai's version, which
/// the log adds.
pub(crate) fn origin_of(r: &RecordedEvent) -> Origin {
    Origin {
        at: r.at,
        agent: r.meta.agent.clone(),
        folder: r.meta.folder.clone(),
        cause: r.meta.cause,
    }
}

/// What the folder of a unit holds in a row of the table of a start.
enum Holds {
    /// A log with these bytes.
    Log(Vec<u8>),
    /// No log.
    Nothing,
    /// A folder where the log should be.
    FolderForALog,
}

/// What a start came to for one unit: the state holds it, holds it
/// damaged, or does not hold it.
#[derive(Debug, PartialEq)]
enum UnitOutcome {
    Ok,
    /// Damaged by the line with this number that cannot be read.
    DamagedAtLine(usize),
    /// Damaged by another error, such as a log that cannot be read or
    /// opened.
    Damaged,
    /// Not in the state.
    Absent,
}

/// What a start reports of a unit.
#[derive(Debug, Default, PartialEq)]
struct Reports {
    truncated: bool,
    missing: bool,
    without_unit: bool,
}

/// One row of the table of a start: its name, the unit, what its folder
/// holds, what the state holds of it, and what the first start reports.
type UnitRow = (&'static str, UnitKey, Holds, UnitOutcome, Reports);

/// Returns the rows of the table of a start, one unit each.
fn unit_rows() -> Vec<UnitRow> {
    let line = |u: &UnitKey| a_unit_started(u, Vec::new()).to_line().unwrap();
    let nothing = Reports::default;
    let gone = FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    // `t(n)` is the key of unit n of `feed-518cce`, short so that each row
    // of the table fits on its lines.
    let t = unit_of_feed;
    vec![
        (
            "a good log",
            t(1),
            Holds::Log(line(&t(1))),
            UnitOutcome::Ok,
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
                    a_changed_line(&t(2), "unit_started", "no_such_kind"),
                    HALF_A_LINE.to_vec(),
                ]
                .concat(),
            ),
            UnitOutcome::DamagedAtLine(2),
            nothing(),
        ),
        (
            "a file that is gone",
            t(3),
            Holds::Log(a_unit_started(&t(3), vec![gone]).to_line().unwrap()),
            UnitOutcome::Ok,
            Reports {
                missing: true,
                ..nothing()
            },
        ),
        // No katai writes version 0, which comes before every kind's first
        // version. Such a line damages its unit, and only a newer version
        // stops the start.
        (
            "a version below the first",
            t(4),
            Holds::Log(a_changed_line(&t(4), r#""v":1"#, r#""v":0"#)),
            UnitOutcome::DamagedAtLine(1),
            nothing(),
        ),
        (
            "an unfinished end",
            t(5),
            Holds::Log([line(&t(5)), HALF_A_LINE.to_vec()].concat()),
            UnitOutcome::Ok,
            Reports {
                truncated: true,
                ..nothing()
            },
        ),
        (
            "no log",
            t(6),
            Holds::Nothing,
            UnitOutcome::Absent,
            Reports {
                without_unit: true,
                ..nothing()
            },
        ),
        (
            "only an unfinished end",
            t(7),
            Holds::Log(HALF_A_LINE.to_vec()),
            UnitOutcome::Absent,
            Reports {
                truncated: true,
                without_unit: true,
                ..nothing()
            },
        ),
        (
            "a log that cannot be opened",
            t(8),
            Holds::FolderForALog,
            UnitOutcome::Damaged,
            nothing(),
        ),
    ]
}

/// Classifies what the loaded logs `l` of a start hold of the unit `u`.
fn classify_unit(l: &LoadedLogs, u: &UnitKey) -> UnitOutcome {
    match l.units.get(u) {
        Some(UnitStatus::Ok(_)) => UnitOutcome::Ok,
        Some(UnitStatus::Damaged(LogError::UnreadableLine { line, .. })) => {
            UnitOutcome::DamagedAtLine(*line)
        }
        Some(UnitStatus::Damaged(_)) => UnitOutcome::Damaged,
        None => UnitOutcome::Absent,
    }
}

/// Says what the report `r` of a start says of the unit `u`, whose log
/// lies at `path`.
fn reports(r: &StartReport, u: &UnitKey, path: &Path) -> Reports {
    Reports {
        truncated: r.truncations.iter().any(|c| c.path == path),
        missing: r.missing.iter().any(|m| m.log_path == path),
        without_unit: r.folders_without_unit.contains(u),
    }
}

#[test]
fn a_start_gives_each_unit_folder_its_state_and_a_second_start_agrees_on_disk() {
    // One data folder holds the units of one repository, one per row.
    //
    // 1. The test makes each unit's folder with what its row says.
    // 2. It starts and compares each unit with its row.
    // 3. It starts again. The second start truncates nothing, because the
    //    first one truncated each end of a readable log, and the log of a
    //    damaged unit still holds the bytes that it held. It finds each
    //    unit as the first did.

    // 1. make the folders
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rows = unit_rows();
    for (_, u, holds, _, _) in &rows {
        let path = unit_log_path(data, u);
        fs::create_dir_all(unit_folder(data, u)).unwrap();
        match holds {
            Holds::Log(bytes) => fs::write(&path, bytes).unwrap(),
            Holds::Nothing => {}
            Holds::FolderForALog => fs::create_dir(&path).unwrap(),
        }
    }

    // 2. start and compare
    let (first, first_report) = load_logs(data).unwrap();
    for (name, u, _, expected, reported) in &rows {
        let path = unit_log_path(data, u);
        assert_eq!(&classify_unit(&first, u), expected, "{name}");
        assert_eq!(&reports(&first_report, u, &path), reported, "{name}");
    }

    // 3. start again
    let (second, second_report) = load_logs(data).unwrap();
    assert!(second_report.truncations.is_empty());
    for (name, u, holds, expected, reported) in &rows {
        let path = unit_log_path(data, u);
        assert_eq!(&classify_unit(&second, u), expected, "{name}");
        // The second start reports what the row says of the first, but
        // for the truncation.
        let again = Reports {
            truncated: false,
            missing: reported.missing,
            without_unit: reported.without_unit,
        };
        assert_eq!(reports(&second_report, u, &path), again, "{name}");
        match (holds, expected) {
            (Holds::Log(bytes), UnitOutcome::DamagedAtLine(_)) => {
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
    /// A newer version in the log of this unit.
    NewerVersion(UnitKey),
    /// The folders of the units could not be listed.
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
            "unit 1 holds a unit started in version 2",
            |data, _| {
                let u = unit_of_feed(1);
                fs::create_dir_all(unit_folder(data, &u)).unwrap();
                let line = a_changed_line(&u, r#""v":1"#, r#""v":2"#);
                fs::write(unit_log_path(data, &u), line).unwrap();
            },
            StateErrorCase::NewerVersion(unit_of_feed(1)),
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
            Err(StateError::NewerVersion { unit, .. }) => StateErrorCase::NewerVersion(unit),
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
    assert!(l.root.state.is_empty() && l.units.is_empty() && r.truncations.is_empty());
    assert!(r.missing.is_empty() && r.folders_without_unit.is_empty());
}

/// Returns the keys of the units `numbers` of `repository`.
fn keys_of(repository: &str, numbers: impl IntoIterator<Item = u32>) -> Vec<UnitKey> {
    numbers
        .into_iter()
        .map(|number| UnitKey {
            repository: repository.to_owned(),
            number,
        })
        .collect()
}

/// Draws the highest unit number of a repository and some numbers below
/// it.
fn drawn_number_and_numbers_below() -> impl Strategy<Value = (u32, BTreeSet<u32>)> {
    // The highest number is 2 at least, so that a number below it exists.
    (2..MAX_UNIT_NUMBER).prop_flat_map(|highest| {
        (
            Just(highest),
            prop::collection::btree_set(1..highest, 0..=MAX_UNITS),
        )
    })
}

proptest! {
    #[test]
    fn next_unit_number_follows_the_highest_known_unit(
        (highest, lower) in drawn_number_and_numbers_below(),
        others in prop::collection::btree_set(1..MAX_UNIT_NUMBER, 0..=MAX_UNITS),
    ) {
        let mut known = keys_of("feed-518cce", lower.into_iter().chain([highest]));
        // The units of another repository change nothing.
        known.extend(keys_of("shop-0a1b2c", others));
        prop_assert_eq!(next_unit_number(&known, "feed-518cce"), highest + 1);
    }
}

#[test]
fn next_unit_number_at_its_boundaries() {
    let rows = [
        ("no unit", Vec::new(), 1),
        ("a unit 4", keys_of("feed-518cce", [4]), 5),
        // No number follows the highest one, so the next number stays at
        // it, and the claim of its folder then fails.
        (
            "the highest number there is",
            keys_of("feed-518cce", [u32::MAX]),
            u32::MAX,
        ),
    ];
    for (name, known, expected) in rows {
        assert_eq!(next_unit_number(&known, "feed-518cce"), expected, "{name}");
    }
}

#[test]
fn claim_unit_takes_the_number_after_the_highest_known_in_units_on_disk() {
    let tmp = TempDir::new().unwrap();
    // Units 1 and 2 are known, and the disk holds no folder of them, so
    // a claim that started at 1 would return unit 1.
    let known = keys_of("feed-518cce", [1, 2]);
    // The disk holds the folder of unit 3, which a claim made before a
    // crash, and that folder keeps its number.
    fs::create_dir_all(unit_folder(tmp.path(), &unit_of_feed(3))).unwrap();
    let u = claim_unit(tmp.path(), &known, "feed-518cce").unwrap();
    assert_eq!(u, unit_of_feed(4));
    assert!(unit_folder(tmp.path(), &u).is_dir());
    // The path is written out, so that it pins the stored folder `units/`,
    // which `unit_folder` would agree with whatever its name.
    assert!(tmp.path().join("repos/feed-518cce/units/0004").is_dir());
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
    // The data folder holds two started units. Each check takes the
    // rights from one folder, and the start runs without them.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let (u1, u2) = (unit_of_feed(1), unit_of_feed(2));
    for u in [&u1, &u2] {
        write_log(
            &unit_log_path(data, u),
            &[a_unit_started(u, Vec::new())],
            b"",
        );
    }
    let units = unit_folder(data, &u1).parent().unwrap().to_path_buf();

    // A unit's folder: that unit is damaged, and the other is loaded.
    without_permissions(&unit_folder(data, &u1), || {
        let (l, _) = load_logs(data).unwrap();
        assert_eq!(classify_unit(&l, &u1), UnitOutcome::Damaged);
        assert_eq!(classify_unit(&l, &u2), UnitOutcome::Ok);
    });
    // The folder of a repository's units, and the folder of all
    // repositories: the units behind it cannot be listed.
    for folder in [units, data.join("repos")] {
        without_permissions(&folder, || {
            assert!(matches!(load_logs(data), Err(StateError::Folders(_))));
        });
    }
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_truncated_damages_its_unit_and_reports_its_missing_files_on_disk() {
    use std::os::unix::fs::PermissionsExt;
    // The log of unit 1 holds one whole line, which names a file that is
    // gone, and half a line after it. The log may only be read, so the
    // truncation of the half line fails after the read.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let u = unit_of_feed(1);
    let path = unit_log_path(data, &u);
    let gone = FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    write_log(&path, &[a_unit_started(&u, vec![gone])], HALF_A_LINE);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    // A user whom the rights do not stop, as root in a container, can
    // truncate the log, and the test has nothing to show.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let (l, r) = load_logs(data).unwrap();
    assert_eq!(classify_unit(&l, &u), UnitOutcome::Damaged);
    // A start reports only a truncation that succeeded, so the failed one
    // shows as the damage alone.
    let expected = Reports {
        missing: true,
        ..Reports::default()
    };
    assert_eq!(reports(&r, &u, &path), expected);
}
