//! The tests of the log. Each runs on real files in a temporary folder,
//! and a curated log of `fixtures/logs/` is copied there before it is
//! opened, because the open of a log may cut the file.

use super::*;
use crate::event::tests::{AnyLog, a_recorded, a_thread_key, drawn_root_event, drawn_thread_event};
use crate::folders::{claim_thread_folder, threads_folder};
use proptest::prelude::*;
use proptest::sample::Index;
use std::fs;
use std::ops::Range;
use tempfile::TempDir;

/// How many events a drawn log holds at most.
const MAX_EVENTS: usize = 6;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
const CASES_ON_DISK: u32 = 48;

/// Draws a log, the one without a thread or the log of a drawn thread, and
/// a list of recorded events of that log.
fn a_log_and_its_recorded(count: Range<usize>) -> impl Strategy<Value = (AnyLog, Vec<Recorded>)> {
    let of_a_thread = count.clone();
    prop_oneof![
        prop::collection::vec(a_recorded(&RootLog, drawn_root_event()), count)
            .prop_map(|r| (AnyLog::Root(RootLog), r)),
        a_thread_key().prop_flat_map(move |t| {
            let log = ThreadLog(t);
            prop::collection::vec(a_recorded(&log, drawn_thread_event()), of_a_thread.clone())
                .prop_map(move |r| (AnyLog::Thread(log.clone()), r))
        }),
    ]
}

/// Returns the place of whichever log `log` is, below `data_folder`.
fn place_of(data_folder: &Path, log: &AnyLog) -> PathBuf {
    match log {
        AnyLog::Root(_) => root_log_place(data_folder),
        AnyLog::Thread(l) => thread_log_place(data_folder, &l.0),
    }
}

/// Opens whichever log `log` is, and returns its events and its cut.
fn open_any(data_folder: &Path, log: &AnyLog) -> Result<(Vec<Recorded>, Option<Cut>), LogError> {
    match log {
        AnyLog::Root(_) => open_root_log(data_folder).map(|o| (o.recorded, o.cut)),
        AnyLog::Thread(l) => open_thread_log(data_folder, &l.0).map(|o| (o.recorded, o.cut)),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_log_cut_at_any_byte_gives_the_events_of_its_whole_lines_on_disk(
        (log, recorded) in a_log_and_its_recorded(0..MAX_EVENTS),
        cut in any::<Index>(),
    ) {
        // The test writes the lines of the drawn events up to a drawn byte
        // into the log's file, as a crash in the middle of a write leaves
        // it, and opens the log twice.
        let lines: Vec<Vec<u8>> = recorded.iter().map(|r| r.to_line().unwrap()).collect();
        let bytes = lines.concat();
        // The place is any byte from 0 to the length, both included, so an
        // empty log and an uncut log are drawn too.
        let place_of_cut = cut.index(bytes.len() + 1);
        // A line is whole where it ends at or before the place. The test
        // adds up the lengths of the lines that it wrote, and searches no
        // line feed.
        let mut end = 0;
        let whole_lines = lines
            .iter()
            .take_while(|l| {
                end += l.len();
                end <= place_of_cut
            })
            .count();
        let whole_bytes: usize = lines[..whole_lines].iter().map(Vec::len).sum();
        let expected_cut = (place_of_cut > whole_bytes).then(|| Cut {
            offset: whole_bytes as u64,
            length: (place_of_cut - whole_bytes) as u64,
        });

        let tmp = TempDir::new().unwrap();
        let place = place_of(tmp.path(), &log);
        fs::create_dir_all(folder_of(&place)).unwrap();
        fs::write(&place, &bytes[..place_of_cut]).unwrap();

        let (events, cut) = open_any(tmp.path(), &log).unwrap();
        prop_assert_eq!(&events[..], &recorded[..whole_lines]);
        prop_assert_eq!(cut, expected_cut);
        prop_assert_eq!(fs::read(&place).unwrap(), &bytes[..whole_bytes]);

        let (events_again, cut_again) = open_any(tmp.path(), &log).unwrap();
        prop_assert_eq!(events_again, events);
        prop_assert_eq!(cut_again, None);
    }
}

#[test]
fn a_thread_log_without_its_folder_is_not_opened_on_disk() {
    let tmp = TempDir::new().unwrap();
    let t = ThreadKey {
        repository: "feed-518cce".to_owned(),
        number: 41,
    };
    assert!(matches!(
        open_thread_log(tmp.path(), &t),
        Err(LogError::NotOpened { .. })
    ));
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}

/// Copies the curated log `name` to `place`, and returns its bytes.
fn copy_fixture(name: &str, place: &Path) -> Vec<u8> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("logs")
        .join(name);
    let bytes = fs::read(fixture).unwrap();
    fs::write(place, &bytes).unwrap();
    bytes
}

#[test]
fn open_thread_log_names_a_file_that_is_gone_on_disk() {
    let tmp = TempDir::new().unwrap();
    let t = ThreadKey {
        repository: "feed-518cce".to_owned(),
        number: 41,
    };
    claim_thread_folder(&threads_folder(tmp.path(), &t.repository), t.number).unwrap();
    copy_fixture("missing-file.jsonl", &thread_log_place(tmp.path(), &t));
    let o = open_thread_log(tmp.path(), &t).unwrap();
    assert_eq!(o.recorded.len(), 1);
    assert_eq!(
        o.missing,
        [MissingFile {
            event_id: o.recorded[0].id,
            path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        }]
    );
}

/// What a row of the table of curated logs expects of the open.
enum Expected {
    /// The log reads as `events` events. With `cut`, the open cuts what
    /// follows the last of their lines, and without it the file stays.
    Events { events: usize, cut: bool },
    /// The line `line` cannot be read, and the file stays as it was.
    UnreadableLine { line: usize },
}

#[test]
fn open_root_log_reads_each_curated_log_on_disk() {
    let rows = [
        (
            "empty.jsonl",
            Expected::Events {
                events: 0,
                cut: false,
            },
        ),
        (
            "cut-mid-line.jsonl",
            Expected::Events {
                events: 2,
                cut: true,
            },
        ),
        (
            "whole-json-no-line-feed.jsonl",
            Expected::Events {
                events: 2,
                cut: true,
            },
        ),
        (
            "unreadable-line.jsonl",
            Expected::UnreadableLine { line: 2 },
        ),
        ("unknown-kind.jsonl", Expected::UnreadableLine { line: 2 }),
    ];
    for (name, expected) in rows {
        let tmp = TempDir::new().unwrap();
        let before = copy_fixture(name, &root_log_place(tmp.path()));
        let opened = open_root_log(tmp.path());
        let after = fs::read(root_log_place(tmp.path())).unwrap();
        match (opened, expected) {
            (Ok(o), Expected::Events { events, cut }) => {
                assert_eq!(o.recorded.len(), events, "{name}");
                // What stays in the file are the lines of the events, so
                // it has one line feed per event and ends with one, and
                // the cut names the rest of what the file held.
                assert!(before.starts_with(&after), "{name}");
                assert_eq!(
                    after.split_inclusive(|b| *b == b'\n').count(),
                    events,
                    "{name}"
                );
                assert!(after.last().is_none_or(|b| *b == b'\n'), "{name}");
                let rest = Cut {
                    offset: after.len() as u64,
                    length: (before.len() - after.len()) as u64,
                };
                assert_eq!(o.cut.is_some(), cut, "{name}");
                assert!(o.cut.is_none_or(|c| c == rest), "{name}");
            }
            (
                Err(LogError::UnreadableLine { line: got, .. }),
                Expected::UnreadableLine { line },
            ) => {
                assert_eq!(got, line, "{name}");
                assert_eq!(after, before, "{name}");
            }
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }
}
