//! The tests of the log. Each runs on real files in a temporary folder.

use super::*;
use crate::event::tests::{
    AnyLog, MAX_FILES, a_cause, a_recorded, a_resolved_path, a_time, a_work_unit_key, an_agent,
    copy_fixture, drawn_event, drawn_root_event, drawn_work_unit_event, work_unit_of_feed,
};
use crate::event::{Event, WorkUnitStarted};
use crate::folders::{
    WorkUnitKey, claim_work_unit_folder, root_log_path, work_unit_folder, work_unit_log_path,
    work_units_folder,
};
use proptest::prelude::*;
use proptest::sample::Index;
use std::ops::Range;
use tempfile::TempDir;

/// The count of events of a drawn log stays below this. This bound and
/// the two below it are small, so that a case on real files stays fast.
const MAX_EVENTS: usize = 6;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
const CASES_ON_DISK: u32 = 48;
/// The count of events that the property of the append records stays
/// below this.
const MAX_APPENDS: usize = 6;
/// How many bytes a drawn file has at most.
const MAX_FILE_BYTES: usize = 16;

/// Draws a log, the root log or the log of a drawn unit, and
/// a list of recorded events of that log.
fn a_log_and_its_recorded(
    count: Range<usize>,
) -> impl Strategy<Value = (AnyLog, Vec<RecordedEvent>)> {
    let of_a_work_unit = count.clone();
    prop_oneof![
        prop::collection::vec(a_recorded(&RootLog, drawn_root_event()), count)
            .prop_map(|r| (AnyLog::Root(RootLog), r)),
        a_work_unit_key().prop_flat_map(move |u| {
            let log = WorkUnitLog(u);
            prop::collection::vec(
                a_recorded(&log, drawn_work_unit_event()),
                of_a_work_unit.clone(),
            )
            .prop_map(move |r| (AnyLog::WorkUnit(log.clone()), r))
        }),
    ]
}

/// Resolves the path of whichever log `log` is, below `data_folder`.
fn resolve_log_path(data_folder: &Path, log: &AnyLog) -> PathBuf {
    match log {
        AnyLog::Root(_) => root_log_path(data_folder),
        AnyLog::WorkUnit(l) => work_unit_log_path(data_folder, &l.0),
    }
}

/// Reads the log `log` at `path` from its first line, and then opens it
/// for writes at the offset that the read reached, as a start does.
fn read_and_open<L: Log>(
    path: &Path,
    log: L,
) -> Result<(ReadLines, OpenLog<L>, Option<Truncation>), LogError> {
    let read = read_after(path, &log, 0, 0)?;
    let (open, truncation) = open_log(path, log, read.offset)?;
    Ok((read, open, truncation))
}

/// Reads and opens whichever log `log` is, and returns what the read found
/// and the truncation.
fn open_any(data_folder: &Path, log: &AnyLog) -> Result<(ReadLines, Option<Truncation>), LogError> {
    let path = resolve_log_path(data_folder, log);
    match log {
        AnyLog::Root(l) => read_and_open(&path, l.clone()).map(|(r, _, t)| (r, t)),
        AnyLog::WorkUnit(l) => read_and_open(&path, l.clone()).map(|(r, _, t)| (r, t)),
    }
}

/// Reads whichever log `log` is at `path` after `offset`, where
/// `lines_before` lines lie before it.
fn read_any(
    path: &Path,
    log: &AnyLog,
    offset: u64,
    lines_before: usize,
) -> Result<ReadLines, LogError> {
    match log {
        AnyLog::Root(l) => read_after(path, l, offset, lines_before),
        AnyLog::WorkUnit(l) => read_after(path, l, offset, lines_before),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_log_cut_at_any_byte_is_opened_and_read_on_from_there_on_disk(
        (log, recorded) in a_log_and_its_recorded(0..MAX_EVENTS),
        cut_line in any::<Index>(),
        cut_byte in any::<Index>(),
        unreadable in prop::option::of(any::<Index>()),
    ) {
        // The log's file holds the lines of the drawn events up to a drawn
        // byte, as a crash in the middle of a write leaves it. `whole_lines`
        // lines stand whole in the file, and the first `unfinished` bytes
        // of the next line follow them. `unfinished` is any count from 0 to
        // the line's length less 1, so the file never holds that line's
        // line feed. With 0, and after the last line, the file holds whole
        // lines only. So a log without a line and a log with every line are
        // drawn too.
        let lines: Vec<Vec<u8>> = recorded.iter().map(|r| r.to_line().unwrap()).collect();
        let bytes = lines.concat();
        let whole_lines = cut_line.index(lines.len() + 1);
        let whole_bytes: usize = lines[..whole_lines].iter().map(Vec::len).sum();
        let unfinished = lines.get(whole_lines).map_or(0, |l| cut_byte.index(l.len()));
        let tmp = TempDir::new().unwrap();
        let path = resolve_log_path(tmp.path(), &log);
        fs::create_dir_all(folder_of(&path)).unwrap();
        fs::write(&path, &bytes[..whole_bytes + unfinished]).unwrap();

        // The read gives the events of the whole lines and stops after the
        // last of them. The open truncates the unfinished line where the
        // cut left one, and the file then holds the whole lines and no
        // other byte.
        let (read, truncation) = open_any(tmp.path(), &log).unwrap();
        prop_assert_eq!(&read.events[..], &recorded[..whole_lines]);
        prop_assert_eq!((read.line_count, read.offset), (whole_lines, whole_bytes as u64));
        let expected_truncation = (unfinished > 0).then_some(Truncation {
            offset: whole_bytes as u64,
            length: unfinished as u64,
        });
        prop_assert_eq!(truncation, expected_truncation);
        prop_assert_eq!(fs::read(&path).unwrap(), &bytes[..whole_bytes]);

        // A second open finds the log as the first left it, so it reads
        // the same events and truncates nothing.
        let (read_again, truncation_again) = open_any(tmp.path(), &log).unwrap();
        prop_assert_eq!(&read_again.events, &read.events);
        prop_assert_eq!(truncation_again, None);

        // The lines that the file does not hold are appended whole, and
        // where one is drawn, a line that is no event at a drawn index
        // among them. The index is any from 0 to their count, both
        // included, so that line also comes first, or last, or alone.
        let mut appended = lines[whole_lines..].to_vec();
        let bad = unreadable.map(|i| i.index(appended.len() + 1));
        if let Some(b) = bad {
            appended.insert(b, b"not json\n".to_vec());
        }
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&appended.concat()).unwrap();

        // A read from the offset and the line count of the first read, as
        // a projection does after an append, takes only the appended lines.
        let second = read_any(&path, &log, read.offset, read.line_count);
        match bad {
            // It gives the other events, counts every line of the file and
            // stops at the file's end.
            None => {
                let second = second.unwrap();
                prop_assert_eq!(&second.events[..], &recorded[whole_lines..]);
                prop_assert_eq!(second.line_count, recorded.len());
                prop_assert_eq!(second.offset, fs::metadata(&path).unwrap().len());

                // A read from there finds no line, so it gives no event and
                // stays at that offset and that line count.
                let third = read_any(&path, &log, second.offset, second.line_count).unwrap();
                prop_assert_eq!(third.events, []);
                prop_assert_eq!(
                    (third.offset, third.line_count),
                    (second.offset, second.line_count)
                );
            }
            // It names the line that is no event by its line in the file,
            // counted from 1. The whole lines of the first read lie before
            // that line, and then the appended lines before its index.
            Some(b) => prop_assert!(
                matches!(&second, Err(LogError::UnreadableLine { line, .. }) if *line == whole_lines + b + 1),
                "{second:?}"
            ),
        }
    }

    #[test]
    fn a_log_truncated_at_any_byte_gives_the_events_of_its_whole_lines_on_disk(
        (log, recorded) in a_log_and_its_recorded(0..MAX_EVENTS),
        truncate_at in any::<Index>(),
    ) {
        // The test writes the lines of the drawn events up to a drawn byte
        // into the log's file, as a crash in the middle of a write leaves
        // it, and opens the log twice.
        //
        // 1. It works out from the drawn byte which lines are whole and
        //    what the open has to truncate.
        // 2. It writes the bytes up to the drawn byte into the log's file.
        // 3. It opens the log and compares the events, the truncation and
        //    the file.
        // 4. It opens the log again. The second open finds the log as the
        //    first left it, so it reads the same events and truncates
        //    nothing.

        // 1. work out the whole lines and the truncation
        let lines: Vec<Vec<u8>> = recorded.iter().map(|r| r.to_line().unwrap()).collect();
        let bytes = lines.concat();
        // The offset is any byte from 0 to the length, both included, so
        // an empty log and a log that ends with a whole line are drawn too.
        let truncation_offset = truncate_at.index(bytes.len() + 1);
        // A line is whole where it ends at or before the offset. The test
        // adds up the lengths of the lines that it wrote, and searches no
        // line feed.
        let mut end = 0;
        let whole_lines = lines
            .iter()
            .take_while(|l| {
                end += l.len();
                end <= truncation_offset
            })
            .count();
        let whole_bytes: usize = lines[..whole_lines].iter().map(Vec::len).sum();
        let expected_truncation = (truncation_offset > whole_bytes).then(|| Truncation {
            offset: whole_bytes as u64,
            length: (truncation_offset - whole_bytes) as u64,
        });

        // 2. write the truncated file
        let tmp = TempDir::new().unwrap();
        let path = resolve_log_path(tmp.path(), &log);
        fs::create_dir_all(folder_of(&path)).unwrap();
        fs::write(&path, &bytes[..truncation_offset]).unwrap();

        // 3. open and compare
        let (read, truncation) = open_any(tmp.path(), &log).unwrap();
        let events = read.events;
        prop_assert_eq!(&events[..], &recorded[..whole_lines]);
        prop_assert_eq!(truncation, expected_truncation);
        prop_assert_eq!(fs::read(&path).unwrap(), &bytes[..whole_bytes]);

        // 4. open again
        let (read_again, truncation_again) = open_any(tmp.path(), &log).unwrap();
        prop_assert_eq!(read_again.events, events);
        prop_assert_eq!(truncation_again, None);
    }

    #[test]
    fn a_log_read_in_two_parts_gives_the_events_of_one_read_on_disk(
        (log, recorded) in a_log_and_its_recorded(0..MAX_EVENTS),
        split in any::<Index>(),
        unreadable in prop::option::of(any::<Index>()),
    ) {
        // The test reads a log, appends lines to it, and reads it again
        // from where the first read stopped, as a projection does after an
        // append.
        //
        // 1. It writes the lines of the events before a drawn index into
        //    the log's file, and reads the log from its start.
        // 2. It appends the lines of the other events, and where it drew
        //    one, a line that is no event at a drawn index among them.
        // 3. It reads the log from the offset and the line count of the
        //    first read. That read gives the other events, or names the
        //    line that is no event by its line in the file.

        // 1. write the first part and read it
        let lines: Vec<Vec<u8>> = recorded.iter().map(|r| r.to_line().unwrap()).collect();
        // The index is any from 0 to the count, both included, so a first
        // part with no line and a second part with no line are drawn too.
        let at = split.index(lines.len() + 1);
        let tmp = TempDir::new().unwrap();
        let path = resolve_log_path(tmp.path(), &log);
        fs::create_dir_all(folder_of(&path)).unwrap();
        fs::write(&path, lines[..at].concat()).unwrap();
        let first = read_any(&path, &log, 0, 0).unwrap();
        prop_assert_eq!(&first.events[..], &recorded[..at]);
        prop_assert_eq!(first.line_count, at);

        // 2. append the second part
        let mut second_part = lines[at..].to_vec();
        let bad = unreadable.map(|i| i.index(second_part.len() + 1));
        if let Some(b) = bad {
            second_part.insert(b, b"not json\n".to_vec());
        }
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&second_part.concat()).unwrap();

        // 3. read from where the first read stopped
        let second = read_any(&path, &log, first.offset, first.line_count);
        match bad {
            None => {
                let second = second.unwrap();
                prop_assert_eq!(&second.events[..], &recorded[at..]);
                prop_assert_eq!(second.line_count, recorded.len());
                prop_assert_eq!(second.offset, fs::metadata(&path).unwrap().len());
            }
            // The bad line is the line at the drawn index of the second
            // part, which counts from 0, after the lines of the first
            // part.
            Some(b) => prop_assert!(
                matches!(&second, Err(LogError::UnreadableLine { line, .. }) if *line == at + b + 1),
                "{second:?}"
            ),
        }
    }
}

#[test]
fn a_work_unit_log_without_its_folder_is_not_opened_on_disk() {
    let tmp = TempDir::new().unwrap();
    let u = work_unit_of_feed(41);
    assert!(matches!(
        open_log(&work_unit_log_path(tmp.path(), &u), WorkUnitLog(u), 0),
        Err(LogError::NotOpened { .. })
    ));
    // The open makes no folder for a unit that nobody claimed.
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}

/// Makes the folder of unit 41 of `feed-518cce` in a temporary data
/// folder, as the claim of the unit's number does.
fn a_claimed_work_unit() -> (TempDir, WorkUnitKey) {
    let tmp = TempDir::new().unwrap();
    let u = work_unit_of_feed(41);
    claim_work_unit_folder(&work_units_folder(tmp.path(), &u.repository), u.number).unwrap();
    (tmp, u)
}

#[test]
fn read_after_names_a_file_that_is_gone_on_disk() {
    let (tmp, u) = a_claimed_work_unit();
    let path = work_unit_log_path(tmp.path(), &u);
    copy_fixture("missing-file.jsonl", &path);
    let r = read_after(&path, &WorkUnitLog(u), 0, 0).unwrap();
    assert_eq!(r.events.len(), 1);
    assert_eq!(
        r.missing,
        [MissingFile {
            event_id: r.events[0].id,
            path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        }]
    );
}

/// What a row of the table of curated logs expects of the read and the
/// open for writes after it.
enum Expected {
    /// The log reads as `events` events. With `truncated`, the open
    /// truncates the log after the last of their lines, and without it the
    /// file stays.
    Events { events: usize, truncated: bool },
    /// The line `line`, counted from 1, cannot be read, because its kind
    /// is not known or for another reason, and the file stays as it was.
    UnreadableLine { line: usize, unknown_kind: bool },
}

#[test]
fn a_read_and_open_takes_each_curated_log_on_disk() {
    let rows = [
        (
            "empty.jsonl",
            Expected::Events {
                events: 0,
                truncated: false,
            },
        ),
        (
            "truncated-mid-line.jsonl",
            Expected::Events {
                events: 2,
                truncated: true,
            },
        ),
        // The server never answered for a line without its line feed, so
        // the open truncates it although its JSON is whole.
        (
            "whole-json-no-line-feed.jsonl",
            Expected::Events {
                events: 2,
                truncated: true,
            },
        ),
        (
            "unreadable-line.jsonl",
            Expected::UnreadableLine {
                line: 2,
                unknown_kind: false,
            },
        ),
        (
            "unknown-kind.jsonl",
            Expected::UnreadableLine {
                line: 2,
                unknown_kind: true,
            },
        ),
    ];
    for (name, expected) in rows {
        let tmp = TempDir::new().unwrap();
        let path = root_log_path(tmp.path());
        let before = copy_fixture(name, &path);
        let opened = read_and_open(&path, RootLog);
        let after = fs::read(&path).unwrap();
        match (opened, expected) {
            (Ok((read, _, truncation)), Expected::Events { events, truncated }) => {
                assert_eq!(read.events.len(), events, "{name}");
                // What stays in the file are the lines of the events: one
                // piece per event when the file is split after each line
                // feed, and no byte after the last line feed. The
                // truncation names the rest of what the file held.
                assert!(before.starts_with(&after), "{name}");
                assert_eq!(
                    after.split_inclusive(|b| *b == b'\n').count(),
                    events,
                    "{name}"
                );
                assert!(after.last().is_none_or(|b| *b == b'\n'), "{name}");
                let rest = Truncation {
                    offset: after.len() as u64,
                    length: (before.len() - after.len()) as u64,
                };
                assert_eq!(truncation.is_some(), truncated, "{name}");
                assert!(truncation.is_none_or(|t| t == rest), "{name}");
            }
            (
                Err(LogError::UnreadableLine {
                    line: got, source, ..
                }),
                Expected::UnreadableLine { line, unknown_kind },
            ) => {
                assert_eq!(got, line, "{name}");
                assert_eq!(
                    matches!(source, LineError::UnknownKind { .. }),
                    unknown_kind,
                    "{name}: {source:?}"
                );
                assert_eq!(after, before, "{name}");
            }
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }
}

/// What the caller of an append knows of an event, as a test draws it: the
/// time, the agent, the folder that the session worked in and the cause.
/// The append takes an `Origin`, which cannot be copied, so the test
/// builds one from the tuple and keeps the tuple to compare.
type DrawnOrigin = (
    Timestamp,
    Option<AgentSession>,
    Option<ResolvedPath>,
    Option<Cause>,
);

fn an_origin() -> impl Strategy<Value = DrawnOrigin> {
    (
        a_time(),
        prop::option::of(an_agent()),
        prop::option::of(a_resolved_path()),
        prop::option::of(a_cause()),
    )
}

fn origin_of(d: &DrawnOrigin) -> Origin {
    let (at, agent, folder, cause) = d.clone();
    Origin {
        at,
        agent,
        folder,
        cause,
    }
}

/// Returns what a line holds under `meta` for an event of the log of
/// `work_unit` whose caller knew `d`.
fn meta_expected(work_unit: Option<&WorkUnitKey>, d: &DrawnOrigin) -> Meta {
    let (_, agent, folder, cause) = d.clone();
    Meta {
        work_unit: work_unit.cloned(),
        agent,
        folder,
        cause,
        // The version comes from Cargo, so the test does not take the
        // expected value from the constant that the log writes.
        katai_version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

/// A file of a drawn event: the folder below the log's folder that it
/// goes into, or none, and its bytes.
#[derive(Clone, Debug)]
struct DrawnFile {
    folder: Option<String>,
    bytes: Vec<u8>,
}

fn event_files() -> impl Strategy<Value = Vec<DrawnFile>> {
    prop::collection::vec(
        (
            prop::option::of("[a-z]{1,4}"),
            prop::collection::vec(any::<u8>(), 0..=MAX_FILE_BYTES),
        )
            .prop_map(|(folder, bytes)| DrawnFile { folder, bytes }),
        0..=MAX_FILES,
    )
}

/// Names the file `file` of the event `event`, as `ab/e2f0.md`. The name
/// holds both numbers, so no two files of a run share a path, and a
/// folder's name has no digit, so no file's path is a folder of another.
fn path_of(event: usize, file: usize, f: &DrawnFile) -> FilePath {
    let name = format!("e{event}f{file}.md");
    let text = match &f.folder {
        Some(folder) => format!("{folder}/{name}"),
        None => name,
    };
    FilePath::try_from(text).unwrap()
}

/// Returns the files of the event `event` as the append takes them, and
/// the path of each with its bytes.
fn given_files(event: usize, files: &[DrawnFile]) -> (Vec<EventFile>, Vec<(FilePath, Vec<u8>)>) {
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let path = path_of(event, i, f);
            let given = EventFile::New {
                path: path.clone(),
                bytes: f.bytes.clone(),
            };
            (given, (path, f.bytes.clone()))
        })
        .unzip()
}

/// What `append_and_check` returns: the log, the recorded event and the
/// files that the disk now holds for it, each with its path and its bytes.
type Appended = (
    OpenLog<WorkUnitLog>,
    RecordedEvent,
    Vec<(FilePath, Vec<u8>)>,
);

/// Appends `k` to `log`, the log of the unit `u`, with the drawn files of
/// the event at index `i`, and checks the log's end, the event's time and
/// `meta` and the files that it names. Returns the log, the recorded event and
/// the files that the disk now holds for it.
fn append_and_check(
    log: OpenLog<WorkUnitLog>,
    k: impl WorkUnitLogKind,
    u: &WorkUnitKey,
    i: usize,
    origin: &DrawnOrigin,
    files: &[DrawnFile],
) -> Result<Appended, TestCaseError> {
    let (given, expected) = given_files(i, files);
    let (log, r) = log.append(k, origin_of(origin), given).unwrap();
    prop_assert_eq!(log.end(), fs::metadata(log.path()).unwrap().len());
    prop_assert_eq!(r.at, origin.0);
    prop_assert_eq!(&r.meta, &meta_expected(Some(u), origin));
    // The digest itself is tested in `event/tests.rs`, on bytes whose
    // SHA-256 is published, by
    // `a_line_is_written_with_the_names_that_the_record_shows`.
    let brought: Vec<_> = expected
        .iter()
        .map(|(p, b)| FileRef {
            path: p.clone(),
            size: b.len() as u64,
            sha256: Sha256Hex::of(b),
        })
        .collect();
    prop_assert_eq!(&r.files, &brought);
    Ok((log, r, expected))
}

/// What `read_and_open` gives for one log.
type ReadAndOpened<L> = (ReadLines, OpenLog<L>, Option<Truncation>);

/// Reads and opens the root log and the log of the unit `u`.
fn open_both(
    data_folder: &Path,
    u: &WorkUnitKey,
) -> (ReadAndOpened<RootLog>, ReadAndOpened<WorkUnitLog>) {
    (
        read_and_open(&root_log_path(data_folder), RootLog).unwrap(),
        read_and_open(&work_unit_log_path(data_folder, u), WorkUnitLog(u.clone())).unwrap(),
    )
}

/// Lists the path of each file and each folder that lies in `folder`.
fn paths_in(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_work_unit_log_without_its_folder_is_not_opened_and_appended_events_and_their_files_are_read_back_on_disk(
        drawn in prop::collection::vec((drawn_event(), an_origin(), event_files()), 0..MAX_APPENDS),
        reopen in any::<Index>(),
    ) {
        // The test records the drawn events in the two logs of a data
        // folder and reads both logs back.
        //
        // 1. It makes the data folder. The log of one unit does not open
        //    while the unit has no folder, and the failed open makes
        //    nothing. The test then opens the root log and claims the
        //    folder of that unit. The log of the next unit does not open
        //    either, although only its own folder is missing by then, and
        //    that open makes nothing. The test opens the log of the claimed
        //    unit.
        // 2. It records each event through the `append` of its own log,
        //    and checks after each that the log's end is the length of its
        //    file. At a drawn index it reads and opens both logs again, as a
        //    restart of the server does, and records the remaining events
        //    in the logs that it then holds.
        // 3. It reads both logs once more and compares what they hold
        //    with what each `append` returned.

        // 1. open the two logs
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join("data");
        let u = work_unit_of_feed(1);
        make_folder(&data).unwrap();
        // Nobody claimed the unit yet, so its folder is not there. The open
        // makes no folder for it, so it fails, and the data folder stays
        // empty.
        let unclaimed = open_log(&work_unit_log_path(&data, &u), WorkUnitLog(u.clone()), 0);
        prop_assert!(matches!(unclaimed, Err(LogError::NotOpened { .. })), "{unclaimed:?}");
        prop_assert_eq!(paths_in(&data), Vec::<PathBuf>::new());
        let mut root = read_and_open(&root_log_path(&data), RootLog).unwrap().1;
        let claimed = claim_work_unit_folder(&work_units_folder(&data, &u.repository), u.number).unwrap();
        // The claim made the unit's folder below `work_units_folder`, and
        // the open looks for the log below `work_unit_folder`. The two
        // functions have to give one path, or the open finds no folder.
        let folder = work_unit_folder(&data, &u);
        prop_assert_eq!(claimed, (u.number, folder.clone()));
        // Nobody claimed the next unit of the repository. `work_units/` is
        // there since the claim, so only that unit's own folder is missing.
        // The open does not make that folder either, so it fails, and
        // `work_units/` holds the folder of the claimed unit and nothing
        // else.
        let next = work_unit_of_feed(u.number + 1);
        let next_unclaimed = open_log(&work_unit_log_path(&data, &next), WorkUnitLog(next), 0);
        prop_assert!(matches!(next_unclaimed, Err(LogError::NotOpened { .. })), "{next_unclaimed:?}");
        prop_assert_eq!(paths_in(&work_units_folder(&data, &u.repository)), [folder.clone()]);
        let mut work_unit = read_and_open(&work_unit_log_path(&data, &u), WorkUnitLog(u.clone())).unwrap().1;

        // 2. record each event
        // An index after the last event means that the logs are not opened
        // again before the end.
        let reopen_at = reopen.index(drawn.len() + 1);
        let (mut in_root, mut in_work_unit, mut on_disk) = (Vec::new(), Vec::new(), Vec::new());
        for (i, (event, origin, files)) in drawn.iter().enumerate() {
            if i == reopen_at {
                let (root_opened, work_unit_opened) = open_both(&data, &u);
                (root, work_unit) = (root_opened.1, work_unit_opened.1);
            }
            // The match has no catch-all, so a new kind does not compile
            // until this test records it through its log.
            let appended = match event.clone() {
                // An event of the root log names no file, so
                // its drawn files go unused.
                Event::RepositorySeen(k) => {
                    let (log, r) = root.append(k, origin_of(origin)).unwrap();
                    root = log;
                    prop_assert_eq!(root.end(), fs::metadata(root.path()).unwrap().len());
                    prop_assert_eq!(&r.meta, &meta_expected(None, origin));
                    prop_assert_eq!(r.at, origin.0);
                    in_root.push(r);
                    continue;
                }
                // The append takes a kind and no `Event`, so each kind of a
                // unit's log is appended as its own type.
                Event::WorkUnitStarted(k) => append_and_check(work_unit, k, &u, i, origin, files),
                Event::RunStarted(k) => append_and_check(work_unit, k, &u, i, origin, files),
                Event::StepInvoked(k) => append_and_check(work_unit, k, &u, i, origin, files),
                Event::RunEnded(k) => append_and_check(work_unit, k, &u, i, origin, files),
            };
            let (log, r, brought) = appended?;
            work_unit = log;
            on_disk.extend(brought);
            in_work_unit.push(r);
        }

        // 3. read both logs back
        let ((root, _, root_truncation), (work_unit, _, work_unit_truncation)) = open_both(&data, &u);
        prop_assert_eq!(root.events, in_root);
        prop_assert_eq!(work_unit.events, in_work_unit);
        prop_assert_eq!((root_truncation, work_unit_truncation), (None, None));
        prop_assert_eq!(
            (root.missing, work_unit.missing),
            (Vec::new(), Vec::new())
        );
        for (path, bytes) in on_disk {
            prop_assert_eq!(fs::read(path.below(&folder)).unwrap(), bytes);
        }
    }
}

/// Makes the folder of unit 41 of `feed-518cce` in a temporary data
/// folder and opens the unit's log, which is not there yet, for writes.
fn a_work_unit_log() -> (TempDir, WorkUnitKey, OpenLog<WorkUnitLog>) {
    let (tmp, u) = a_claimed_work_unit();
    // The log is not there, so it opens at offset 0 and nothing is
    // truncated, and the test keeps only the open log.
    let log = open_log(
        &work_unit_log_path(tmp.path(), &u),
        WorkUnitLog(u.clone()),
        0,
    )
    .unwrap()
    .0;
    (tmp, u, log)
}

fn at_a_fixed_time() -> Origin {
    Origin {
        at: "2026-12-08T10:41:07Z".parse().unwrap(),
        agent: None,
        folder: None,
        cause: None,
    }
}

fn file_path(text: &str) -> FilePath {
    FilePath::try_from(text.to_owned()).unwrap()
}

/// What a unit's folder holds before the append of a row, beside the
/// log: nothing, a plain file at a path, or the file that an earlier
/// event brought to a path. The file holds the bytes `first`.
enum Before {
    Nothing,
    PlainFile(&'static str),
    EarlierEvent(&'static str),
}

/// The case that an append fails with, without what it carries.
#[derive(Debug, PartialEq)]
enum LogErrorKind {
    Folders,
    FileExists,
}

#[test]
fn an_event_whose_file_cannot_be_written_leaves_no_line_on_disk() {
    // Each row appends an event whose file the log refuses, to a unit's
    // log of its own.
    //
    // 1. The test puts into the unit's folder what the row says lies
    //    there before.
    // 2. It appends the row's event and expects the row's refusal.
    // 3. It compares the log and the file that lay there before with what
    //    they were. The refused event left no byte in the log, because
    //    its files come before its line. A file that lay in the folder
    //    before is as it was, because a new file is refused where one
    //    lies.
    let brings = |path: &str| EventFile::New {
        path: file_path(path),
        bytes: b"second".to_vec(),
    };
    let rows = [
        (
            "a folder that cannot be made",
            Before::PlainFile("messages"),
            vec![brings("messages/a.md")],
            LogErrorKind::Folders,
        ),
        (
            "the log itself",
            Before::Nothing,
            vec![brings("events.jsonl")],
            LogErrorKind::FileExists,
        ),
        (
            "the file of an earlier event",
            Before::EarlierEvent("messages/a.md"),
            vec![brings("messages/a.md")],
            LogErrorKind::FileExists,
        ),
        (
            "one path twice in one event",
            Before::Nothing,
            vec![brings("messages/b.md"), brings("messages/b.md")],
            LogErrorKind::FileExists,
        ),
    ];
    for (name, before, files, expected) in rows {
        // 1. put what lies there before
        let (tmp, u, log) = a_work_unit_log();
        let folder = log.folder().to_path_buf();
        let (log, events_before, kept) = match before {
            Before::Nothing => (log, 0, None),
            Before::PlainFile(p) => {
                fs::write(folder.join(p), b"first").unwrap();
                (log, 0, Some(p))
            }
            Before::EarlierEvent(p) => {
                let earlier = EventFile::New {
                    path: file_path(p),
                    bytes: b"first".to_vec(),
                };
                let (log, _) = log
                    .append(WorkUnitStarted {}, at_a_fixed_time(), vec![earlier])
                    .unwrap();
                (log, 1, Some(p))
            }
        };
        let log_before = fs::read(work_unit_log_path(tmp.path(), &u)).unwrap();

        // 2. append and expect the refusal
        let refused = match log.append(WorkUnitStarted {}, at_a_fixed_time(), files) {
            Err(LogError::Folders(_)) => LogErrorKind::Folders,
            Err(LogError::FileExists { .. }) => LogErrorKind::FileExists,
            got => panic!("{name}: got {got:?}"),
        };
        assert_eq!(refused, expected, "{name}");

        // 3. compare the log and the file
        let log_after = fs::read(work_unit_log_path(tmp.path(), &u)).unwrap();
        assert_eq!(log_after, log_before, "{name}");
        let (read, _, truncation) =
            read_and_open(&work_unit_log_path(tmp.path(), &u), WorkUnitLog(u.clone())).unwrap();
        assert_eq!(
            (read.events.len(), truncation),
            (events_before, None),
            "{name}"
        );
        if let Some(p) = kept {
            assert_eq!(fs::read(folder.join(p)).unwrap(), b"first", "{name}");
        }
    }
}

#[test]
fn a_file_that_a_refused_event_wrote_keeps_its_path_on_disk() {
    // A file that was written for an event that was then refused takes
    // its path. A failed append takes the log with it, so each further
    // append opens the log again.
    //
    // 1. An event brings one path twice. Its first file is written before
    //    the second is refused, and no event names it.
    // 2. An event that brings the path again is refused.

    // 1. bring one path twice
    let (tmp, u, log) = a_work_unit_log();
    let brings = || EventFile::New {
        path: file_path("messages/b.md"),
        bytes: b"second".to_vec(),
    };
    let refused = log.append(
        WorkUnitStarted {},
        at_a_fixed_time(),
        vec![brings(), brings()],
    );
    assert!(matches!(refused, Err(LogError::FileExists { .. })));

    // 2. bring the path again
    let log = read_and_open(&work_unit_log_path(tmp.path(), &u), WorkUnitLog(u))
        .unwrap()
        .1;
    let again = log.append(WorkUnitStarted {}, at_a_fixed_time(), vec![brings()]);
    assert!(matches!(again, Err(LogError::FileExists { .. })));
}
