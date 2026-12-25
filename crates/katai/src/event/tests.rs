//! The tests of the events, the generators of events, and `copy_fixture`,
//! which copies a curated log. The tests of the log, the state, the running
//! logs, the server and the workflow use some of them, and the tests of the
//! step engine use the drawn text of a recorded value.

use super::repository::drawn_repository_seen;
pub(crate) use super::run::{
    drawn_run_ended, drawn_run_started, drawn_step_invoked, drawn_value_text,
};
use super::work_item::drawn_work_item;
pub(crate) use super::work_item::{
    WorkItem, drawn_brief_status, drawn_lessons_status, drawn_work_item_status, drawn_work_items,
};
pub(crate) use super::work_unit::drawn_work_unit_started;
use super::*;
use crate::folders::MainCheckoutPath;
use crate::slug::Slug;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;

/// How many files a drawn event of a unit names at most. The bound is
/// small, so that a case that writes the files to the disk stays fast.
pub(crate) const MAX_FILES: usize = 3;
/// How many events `every_kind_of_the_list_is_drawn` draws. `drawn_event`
/// picks one of the two logs evenly and then one of its kinds. A unit's
/// log has four kinds, so one draw gives a kind of it with a chance of one
/// in eight, and 256 draws miss it with a chance of (7/8)^256, which is
/// below 10^-14.
const DRAWS_FOR_EVERY_KIND: usize = 256;
/// The largest gap between two drawn times, in milliseconds, which is one
/// day. A gap of one millisecond already orders two ids, and a gap of at
/// most a day keeps the later time inside the year 9999.
const MAX_GAP_MS: i64 = 86_400_000;
/// The first second of the year 9999, which a drawn time stays below. The
/// 48 bits of an id's time reach further, and `jiff` holds no time after
/// the year 9999.
const YEAR_9999_S: i64 = 253_370_764_800;

/// One of the two logs, for a test that draws which one it reads.
#[derive(Clone, Debug)]
pub(crate) enum AnyLog {
    Root(RootLog),
    WorkUnit(WorkUnitLog),
}

/// Reads a line of whichever log `log` is.
fn read_line(bytes: &[u8], log: &AnyLog) -> Result<RecordedEvent, LineError> {
    match log {
        AnyLog::Root(l) => RecordedEvent::from_line(bytes, l),
        AnyLog::WorkUnit(l) => RecordedEvent::from_line(bytes, l),
    }
}

/// The form of a drawn path of a folder: one to four names in lower case.
/// It has no digit, so a test gets a path that no draw gives by writing one
/// with a digit.
pub(crate) const FOLDER_PATH_PATTERN: &str = "/[a-z]{1,8}(/[a-z]{1,8}){0,3}";

/// The form of the drawn name of a repository's folder, as `feed-518cce`.
pub(crate) const REPOSITORY_FOLDER_PATTERN: &str = "[a-z]{1,8}-[0-9a-f]{6}";

/// Returns the main checkout's path `text`. It reads the text as JSON,
/// because `MainCheckoutPath::from_resolved` takes a path of
/// `resolve_folder`, which needs a folder that exists.
pub(crate) fn checkout_path_of(text: &str) -> MainCheckoutPath {
    serde_json::from_value(Value::String(text.to_owned())).unwrap()
}

/// Draws a main checkout's path.
pub(crate) fn a_checkout_path() -> impl Strategy<Value = MainCheckoutPath> {
    FOLDER_PATH_PATTERN.prop_map(|s| checkout_path_of(&s))
}

/// Draws a resolved path by reading a drawn text as JSON, because
/// `resolve_folder` needs a folder that exists.
pub(crate) fn a_resolved_path() -> impl Strategy<Value = ResolvedPath> {
    FOLDER_PATH_PATTERN.prop_map(|s| serde_json::from_value(Value::String(s)).unwrap())
}

/// Draws a time from 1970 to the end of the year 9998.
pub(crate) fn a_time() -> impl Strategy<Value = Timestamp> {
    (0..YEAR_9999_S, 0..1_000_000_000i32).prop_map(|(s, n)| Timestamp::new(s, n).unwrap())
}

pub(crate) fn an_event_id() -> impl Strategy<Value = EventId> {
    a_time().prop_map(EventId::at)
}

/// Draws a unit's key. The repository's name has the form that the
/// folders code gives a repository's folder, as `feed-518cce`.
pub(crate) fn a_work_unit_key() -> impl Strategy<Value = WorkUnitKey> {
    (REPOSITORY_FOLDER_PATTERN, any::<u32>())
        .prop_map(|(repository, number)| WorkUnitKey { repository, number })
}

/// Names the unit `number` of a repository whose folder is named
/// `feed-518cce`, which the curated logs of `fixtures/logs/` name. The
/// name has the form of a repository's folder, and no test depends on its
/// hex characters.
pub(crate) fn work_unit_of_feed(number: u32) -> WorkUnitKey {
    WorkUnitKey {
        repository: "feed-518cce".to_owned(),
        number,
    }
}

/// Copies the curated log `name` of `fixtures/logs/` to `path`, whose
/// folder exists, and returns its bytes.
pub(crate) fn copy_fixture(name: &str, path: &Path) -> Vec<u8> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("logs")
        .join(name);
    let bytes = std::fs::read(fixture).unwrap();
    std::fs::write(path, &bytes).unwrap();
    bytes
}

fn an_effort() -> impl Strategy<Value = Effort> {
    prop::sample::select(Effort::ALL)
}

pub(crate) fn an_agent() -> impl Strategy<Value = AgentSession> {
    (
        "[a-z-]{1,12}",
        "[a-z0-9-]{1,36}",
        prop::option::of("[0-9.]{1,8}"),
        prop::option::of("[a-z0-9-]{1,16}"),
        prop::option::of(an_effort()),
    )
        .prop_map(|(name, session, version, model, effort)| AgentSession {
            name,
            session,
            version,
            model,
            effort,
        })
}

pub(crate) fn a_cause() -> impl Strategy<Value = Cause> {
    (an_event_id(), an_event_id()).prop_map(|(causation, correlation)| Cause {
        causation,
        correlation,
    })
}

/// Draws what a line holds under `meta`, with `work_unit` as its unit.
fn a_meta(work_unit: Option<WorkUnitKey>) -> impl Strategy<Value = Meta> {
    (
        prop::option::of(an_agent()),
        prop::option::of(a_resolved_path()),
        prop::option::of(a_cause()),
        "[0-9.]{1,8}",
    )
        .prop_map(move |(agent, folder, cause, katai_version)| Meta {
            work_unit: work_unit.clone(),
            agent,
            folder,
            cause,
            katai_version,
        })
}

/// Draws the path of a file in up to two folders, as `ab/c.md`.
pub(crate) fn a_file_path() -> impl Strategy<Value = FilePath> {
    prop::collection::vec("[a-z0-9]{1,6}", 1..=3)
        .prop_map(|parts| FilePath::try_from(format!("{}.md", parts.join("/"))).unwrap())
}

fn a_file_ref() -> impl Strategy<Value = FileRef> {
    (
        a_file_path(),
        any::<u64>(),
        prop::collection::vec(any::<u8>(), 0..8),
    )
        .prop_map(|(path, size, bytes)| FileRef {
            path,
            size,
            sha256: Sha256Hex::of(&bytes),
        })
}

/// Draws an event of the root log. The choice has one line
/// per kind of that log, so a new kind is one more line.
pub(crate) fn drawn_root_event() -> impl Strategy<Value = Event> {
    prop_oneof![drawn_repository_seen().prop_map(Event::from)]
}

/// Draws an event of a unit's log, with one line per kind as well.
pub(crate) fn drawn_work_unit_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        drawn_work_unit_started().prop_map(Event::from),
        drawn_run_started().prop_map(Event::from),
        drawn_step_invoked().prop_map(Event::from),
        drawn_run_ended().prop_map(Event::from),
    ]
}

pub(crate) fn drawn_event() -> impl Strategy<Value = Event> {
    prop_oneof![drawn_root_event(), drawn_work_unit_event()]
}

/// Draws a recorded event of the log `log`, whose kind `event` draws. Only
/// an event of a unit's log names files.
pub(crate) fn a_recorded<L: Log, E: Strategy<Value = Event>>(
    log: &L,
    event: E,
) -> impl Strategy<Value = RecordedEvent> + use<L, E> {
    let most_files = match L::WHICH {
        WhichLog::Root => 0,
        WhichLog::WorkUnit => MAX_FILES,
    };
    (
        a_time(),
        a_meta(log.work_unit().cloned()),
        prop::collection::vec(a_file_ref(), 0..=most_files),
        event,
    )
        .prop_map(|(at, meta, files, event)| RecordedEvent {
            id: EventId::at(at),
            at,
            meta,
            files,
            event,
        })
}

/// Draws a log, the root log or the log of a drawn unit, and
/// one recorded event of it.
fn a_log_and_one_recorded() -> impl Strategy<Value = (AnyLog, RecordedEvent)> {
    prop_oneof![
        a_recorded(&RootLog, drawn_root_event()).prop_map(|r| (AnyLog::Root(RootLog), r)),
        a_work_unit_key().prop_flat_map(|u| {
            let log = WorkUnitLog(u);
            a_recorded(&log, drawn_work_unit_event())
                .prop_map(move |r| (AnyLog::WorkUnit(log.clone()), r))
        }),
    ]
}

proptest! {
    #[test]
    fn a_recorded_event_reads_back_from_its_line((log, r) in a_log_and_one_recorded()) {
        let line = r.to_line().unwrap();
        prop_assert_eq!(line.iter().position(|b| *b == b'\n'), Some(line.len() - 1));
        prop_assert_eq!(read_line(&line, &log).unwrap(), r);
    }
}

/// Reads the id of an event from its text.
fn id(text: &str) -> EventId {
    EventId::try_from(Uuid::parse_str(text).unwrap()).unwrap()
}

/// Reads the id of a run from its text, as the read of a line does.
fn run_id(text: &str) -> RunId {
    serde_json::from_value(Value::String(text.to_owned())).unwrap()
}

const FIRST_ID: &str = "0193a1e0-7b1c-7000-8000-000000000001";
const SECOND_ID: &str = "0193a1e0-7b1d-7000-8000-000000000002";
const THIRD_ID: &str = "0193a1e0-7b1e-7000-8000-000000000003";

/// Builds a `WorkUnitStarted` event of unit 41 of `feed-518cce` with the id `i`
/// and the cause `cause`.
fn a_work_unit_started(i: &str, cause: Option<Cause>) -> RecordedEvent {
    RecordedEvent {
        id: id(i),
        at: "2026-12-08T10:41:07Z".parse().unwrap(),
        meta: Meta {
            work_unit: Some(WorkUnitKey {
                repository: "feed-518cce".to_owned(),
                number: 41,
            }),
            agent: None,
            folder: None,
            cause,
            katai_version: "0.0.0".to_owned(),
        },
        files: Vec::new(),
        event: Event::WorkUnitStarted(WorkUnitStarted {}),
    }
}

#[test]
fn a_cause_names_the_earlier_event_and_the_first_of_its_chain() {
    let rows = [
        (
            "after an event without a cause",
            a_work_unit_started(SECOND_ID, None),
            Cause {
                causation: id(SECOND_ID),
                correlation: id(SECOND_ID),
            },
        ),
        (
            "after an event with a cause",
            a_work_unit_started(
                THIRD_ID,
                Some(Cause {
                    causation: id(SECOND_ID),
                    correlation: id(FIRST_ID),
                }),
            ),
            Cause {
                causation: id(THIRD_ID),
                correlation: id(FIRST_ID),
            },
        ),
    ];
    for (name, earlier, expected) in rows {
        assert_eq!(Cause::after(&earlier), expected, "{name}");
    }
}

/// How many kinds the list of events has. A kind that the generators draw
/// and that is added without a higher count fails the test, because its
/// index lies outside the row.
const KINDS: usize = 5;

/// Gives each kind its index in a row of `KINDS` flags. The match has no
/// catch-all, so a new kind does not compile until it has an index.
fn kind_index(e: &Event) -> usize {
    match e {
        Event::RepositorySeen(_) => 0,
        Event::WorkUnitStarted(_) => 1,
        Event::RunStarted(_) => 2,
        Event::StepInvoked(_) => 3,
        Event::RunEnded(_) => 4,
    }
}

#[test]
fn every_kind_of_the_list_is_drawn() {
    // The runner's seed is fixed, so the test draws the same events at
    // every run.
    let mut runner = TestRunner::deterministic();
    let mut drawn = [false; KINDS];
    for _ in 0..DRAWS_FOR_EVERY_KIND {
        let e = drawn_event().new_tree(&mut runner).unwrap().current();
        drawn[kind_index(&e)] = true;
    }
    assert_eq!(drawn, [true; KINDS]);
}

/// The case of a `LineError`, without what it carries.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LineErrorKind {
    NotAnEvent,
    WrongWorkUnit,
    UnknownKind,
    KindInWrongLog,
    NewerVersion,
    VersionBelowFirst,
    FilesInRootLog,
    NotTheKindsData,
}

fn classify_line_error(e: &LineError) -> LineErrorKind {
    match e {
        LineError::NotAnEvent { .. } => LineErrorKind::NotAnEvent,
        LineError::WrongWorkUnit { .. } => LineErrorKind::WrongWorkUnit,
        LineError::UnknownKind { .. } => LineErrorKind::UnknownKind,
        LineError::KindInWrongLog { .. } => LineErrorKind::KindInWrongLog,
        LineError::NewerVersion { .. } => LineErrorKind::NewerVersion,
        LineError::VersionBelowFirst { .. } => LineErrorKind::VersionBelowFirst,
        LineError::FilesInRootLog => LineErrorKind::FilesInRootLog,
        LineError::NotTheKindsData { .. } => LineErrorKind::NotTheKindsData,
    }
}

/// A repository seen, as a line of the root log.
const ROOT_LINE: &str = r#"{"id":"0193a1e0-7b1c-7000-8000-000000000001","at":"2026-12-08T10:41:07Z","kind":"repository_seen","v":1,"meta":{"katai_version":"0.0.0"},"data":{"repository":"feed-518cce","checkout":"/Users/a/feed"}}"#;

/// A `WorkUnitStarted` event with every part that a line can have, as a line of the
/// log of unit 41 of `feed-518cce`.
const WORK_UNIT_LINE: &str = r#"{"id":"0193a1e0-7b1c-7000-8000-000000000001","at":"2026-12-08T10:41:07Z","kind":"work_unit_started","v":1,"meta":{"work_unit":{"repository":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"32a20500","effort":"medium"},"cause":{"causation":"0193a1e0-7b1d-7000-8000-000000000002","correlation":"0193a1e0-7b1e-7000-8000-000000000003"},"katai_version":"0.0.0"},"files":[{"path":"messages/a.md","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}],"data":{}}"#;

/// Replaces `from`, which `line` holds, by `to`.
fn changed(line: &str, from: &str, to: &str) -> String {
    assert!(line.contains(from), "the line holds no `{from}`");
    line.replace(from, to)
}

fn root() -> AnyLog {
    AnyLog::Root(RootLog)
}

/// Returns the log of the unit `number` of `feed-518cce`.
fn work_unit(number: u32) -> AnyLog {
    AnyLog::WorkUnit(WorkUnitLog(WorkUnitKey {
        repository: "feed-518cce".to_owned(),
        number,
    }))
}

/// A row of the table of lines that cannot be read: its name, the log that
/// the line is read in, the line, and the case that the read fails with.
type UnreadableLine = (&'static str, AnyLog, String, LineErrorKind);

fn lines_whose_form_is_wrong() -> Vec<UnreadableLine> {
    vec![
        (
            "no json",
            root(),
            "not json".to_owned(),
            LineErrorKind::NotAnEvent,
        ),
        (
            "no id",
            root(),
            changed(
                ROOT_LINE,
                r#""id":"0193a1e0-7b1c-7000-8000-000000000001","#,
                "",
            ),
            LineErrorKind::NotAnEvent,
        ),
        (
            "no meta",
            root(),
            changed(ROOT_LINE, r#""meta":{"katai_version":"0.0.0"},"#, ""),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a field at the top of a line that no line has",
            root(),
            changed(ROOT_LINE, r#""v":1,"#, r#""v":1,"seq":4811,"#),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a field of meta that it does not have",
            root(),
            changed(
                ROOT_LINE,
                r#""katai_version":"0.0.0""#,
                r#""katai_version":"0.0.0","host":"a""#,
            ),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a field of agent that it does not have",
            work_unit(41),
            changed(
                WORK_UNIT_LINE,
                r#""effort":"medium""#,
                r#""effort":"medium","pid":7"#,
            ),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a cause with one of its two ids",
            work_unit(41),
            changed(
                WORK_UNIT_LINE,
                r#","correlation":"0193a1e0-7b1e-7000-8000-000000000003""#,
                "",
            ),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a field of the unit that it does not have",
            work_unit(41),
            changed(
                WORK_UNIT_LINE,
                r#""number":41"#,
                r#""number":41,"title":"a""#,
            ),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a field of a file that it does not have",
            work_unit(41),
            changed(WORK_UNIT_LINE, r#""size":3"#, r#""size":3,"mode":420"#),
            LineErrorKind::NotAnEvent,
        ),
    ]
}

fn lines_with_a_wrong_value() -> Vec<UnreadableLine> {
    vec![
        (
            "an id that is no UUID version 7",
            root(),
            changed(ROOT_LINE, "7b1c-7000", "7b1c-4000"),
            LineErrorKind::NotAnEvent,
        ),
        (
            "an effort outside the scale",
            work_unit(41),
            changed(
                WORK_UNIT_LINE,
                r#""effort":"medium""#,
                r#""effort":"extreme""#,
            ),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a file's path with ..",
            work_unit(41),
            changed(WORK_UNIT_LINE, "messages/a.md", "../a.md"),
            LineErrorKind::NotAnEvent,
        ),
        (
            "a digest in upper case",
            work_unit(41),
            changed(WORK_UNIT_LINE, "ba7816bf", "BA7816BF"),
            LineErrorKind::NotAnEvent,
        ),
    ]
}

fn lines_of_another_log() -> Vec<UnreadableLine> {
    vec![
        (
            "a line of unit 41 in the log of unit 42",
            work_unit(42),
            WORK_UNIT_LINE.to_owned(),
            LineErrorKind::WrongWorkUnit,
        ),
        (
            "a line that names a unit in the root log",
            root(),
            changed(
                ROOT_LINE,
                r#""meta":{"#,
                r#""meta":{"work_unit":{"repository":"feed-518cce","number":41},"#,
            ),
            LineErrorKind::WrongWorkUnit,
        ),
        (
            "a line that names no unit in a unit's log",
            work_unit(41),
            changed(
                WORK_UNIT_LINE,
                r#""work_unit":{"repository":"feed-518cce","number":41},"#,
                "",
            ),
            LineErrorKind::WrongWorkUnit,
        ),
        (
            "files in a line of the root log",
            root(),
            changed(
                ROOT_LINE,
                r#""data":{"#,
                r#""files":[{"path":"messages/a.md","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}],"data":{"#,
            ),
            LineErrorKind::FilesInRootLog,
        ),
        // The data changes with the kind, so that the kind's log is the
        // only thing that is wrong with the line.
        (
            "a `WorkUnitStarted` event in the root log",
            root(),
            changed(
                ROOT_LINE,
                r#""kind":"repository_seen","v":1,"meta":{"katai_version":"0.0.0"},"data":{"repository":"feed-518cce","checkout":"/Users/a/feed"}"#,
                r#""kind":"work_unit_started","v":1,"meta":{"katai_version":"0.0.0"},"data":{}"#,
            ),
            LineErrorKind::KindInWrongLog,
        ),
        (
            "a run started in the root log",
            root(),
            changed(
                ROOT_LINE,
                r#""kind":"repository_seen","v":1,"meta":{"katai_version":"0.0.0"},"data":{"repository":"feed-518cce","checkout":"/Users/a/feed"}"#,
                r#""kind":"run_started","v":1,"meta":{"katai_version":"0.0.0"},"data":{"stage":"build","checkout":"/Users/a/feed"}"#,
            ),
            LineErrorKind::KindInWrongLog,
        ),
        (
            "a repository seen in a unit's log",
            work_unit(41),
            changed(
                WORK_UNIT_LINE,
                r#""kind":"work_unit_started""#,
                r#""kind":"repository_seen""#,
            ),
            LineErrorKind::KindInWrongLog,
        ),
    ]
}

/// Returns a line of the log of unit 41 with the kind `kind` of a run, whose
/// data holds `fields`. Panics where the line does not read, so that what
/// a row changes in it is the only thing that is wrong with the line.
fn a_run_line(kind: &str, fields: &str) -> String {
    let with_kind = changed(
        WORK_UNIT_LINE,
        r#""kind":"work_unit_started""#,
        &format!(r#""kind":"{kind}""#),
    );
    let line = changed(
        &with_kind,
        r#""data":{}"#,
        &format!(r#""data":{{{fields}}}"#),
    );
    read_line(line.as_bytes(), &work_unit(41)).unwrap();
    line
}

/// Returns the line that `a_run_line` gives, whose data holds one more
/// field, `reason`, which no kind of a run has.
fn a_run_line_with_an_unknown_field(kind: &str, fields: &str) -> String {
    changed(
        &a_run_line(kind, fields),
        fields,
        &format!(r#"{fields},"reason":"x""#),
    )
}

fn lines_whose_kind_does_not_read() -> Vec<UnreadableLine> {
    vec![
        (
            "a kind outside the list",
            root(),
            changed(ROOT_LINE, "repository_seen", "no_such_kind"),
            LineErrorKind::UnknownKind,
        ),
        (
            "version 2 of a kind at version 1",
            root(),
            changed(ROOT_LINE, r#""v":1"#, r#""v":2"#),
            LineErrorKind::NewerVersion,
        ),
        (
            "version 0 of a kind at version 1",
            root(),
            changed(ROOT_LINE, r#""v":1"#, r#""v":0"#),
            LineErrorKind::VersionBelowFirst,
        ),
        (
            "a field the kind does not have",
            work_unit(41),
            changed(WORK_UNIT_LINE, r#""data":{}"#, r#""data":{"number":41}"#),
            LineErrorKind::NotTheKindsData,
        ),
        (
            "a field that a run started does not have",
            work_unit(41),
            a_run_line_with_an_unknown_field(
                "run_started",
                r#""stage":"build","checkout":"/Users/a/feed""#,
            ),
            LineErrorKind::NotTheKindsData,
        ),
        (
            "a field that a step invoked does not have",
            work_unit(41),
            a_run_line_with_an_unknown_field(
                "step_invoked",
                r#""run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","run_values":{},"step_values":{},"with_frame":true"#,
            ),
            LineErrorKind::NotTheKindsData,
        ),
        (
            "a step invoked with a work item whose slug is `Retry_Backoff`",
            work_unit(41),
            changed(
                &a_run_line(
                    "step_invoked",
                    r#""run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","run_values":{},"step_values":{},"with_frame":true,"work_items":[{"slug":"retry-backoff"}]"#,
                ),
                "retry-backoff",
                "Retry_Backoff",
            ),
            LineErrorKind::NotTheKindsData,
        ),
        (
            "a field that a work item of a step invoked does not have",
            work_unit(41),
            changed(
                &a_run_line(
                    "step_invoked",
                    r#""run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","run_values":{},"step_values":{},"with_frame":true,"work_items":[{"slug":"retry-backoff"}]"#,
                ),
                r#""slug":"retry-backoff""#,
                r#""slug":"retry-backoff","reason":"x""#,
            ),
            LineErrorKind::NotTheKindsData,
        ),
        (
            "a field that a run ended does not have",
            work_unit(41),
            a_run_line_with_an_unknown_field(
                "run_ended",
                r#""run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build""#,
            ),
            LineErrorKind::NotTheKindsData,
        ),
        (
            "a field of the kind missing",
            root(),
            changed(ROOT_LINE, r#","checkout":"/Users/a/feed""#, ""),
            LineErrorKind::NotTheKindsData,
        ),
    ]
}

#[test]
fn from_line_names_why_a_line_cannot_be_read() {
    // Each row but the first is a changed copy of a line that reads, so
    // the two lines have to read as they are.
    read_line(ROOT_LINE.as_bytes(), &root()).unwrap();
    read_line(WORK_UNIT_LINE.as_bytes(), &work_unit(41)).unwrap();
    let rows = [
        lines_whose_form_is_wrong(),
        lines_with_a_wrong_value(),
        lines_of_another_log(),
        lines_whose_kind_does_not_read(),
    ]
    .into_iter()
    .flatten();
    for (name, log, line, expected) in rows {
        let got = read_line(line.as_bytes(), &log);
        assert_eq!(
            got.as_ref().map_err(classify_line_error).err(),
            Some(expected),
            "{name}: {got:?}"
        );
    }
}

proptest! {
    #[test]
    fn a_step_that_lists_a_work_item_twice_does_not_read(
        step in drawn_step_invoked(),
        items in drawn_work_items().prop_filter("the list is empty", |w| !w.as_slice().is_empty()),
        repeated in any::<prop::sample::Index>(),
        second in drawn_work_item(),
        position in any::<prop::sample::Index>(),
    ) {
        // The check of a list on its own shows which slug the refusal
        // names, and the check of a line shows that its read refuses such a
        // list too.
        let slug = repeated.get(items.as_slice()).slug.clone();
        let second = WorkItem { slug: slug.clone(), ..second };
        let at = position.index(items.as_slice().len() + 1);

        let mut listed = items.as_slice().to_vec();
        listed.insert(at, second.clone());
        prop_assert_eq!(WorkItems::try_from(listed).unwrap_err().slug, slug);

        let r = RecordedEvent {
            event: StepInvoked { work_items: Some(items.clone()), ..step }.into(),
            ..a_work_unit_started(FIRST_ID, None)
        };
        let line = r.to_line().unwrap();
        prop_assert!(read_line(&line, &work_unit(41)).is_ok());

        // No `WorkItems` holds one slug twice, so the test puts the second
        // work item into the JSON of the line.
        let mut json: Value = serde_json::from_slice(&line).unwrap();
        let listed = json["data"]["work_items"].as_array_mut().unwrap();
        listed.insert(at, serde_json::to_value(second).unwrap());
        let got = read_line(json.to_string().as_bytes(), &work_unit(41));
        prop_assert_eq!(
            got.as_ref().map_err(classify_line_error).err(),
            Some(LineErrorKind::NotTheKindsData)
        );
    }
}

/// The fields that a line may leave out. A line of a unit's log without
/// `work_unit` is a line of the wrong log.
const OPTIONAL_FIELDS: [&str; 13] = [
    "agent",
    "brief_status",
    "cause",
    "effort",
    "files",
    "folder",
    "lessons_status",
    "model",
    "status",
    "ticket",
    "version",
    "work_items",
    "work_unit",
];

/// The objects of a line whose field names come from a stage, so that no
/// field of them is unknown.
const VALUE_MAPS: [&str; 2] = ["run_values", "step_values"];

/// The texts that a test writes into a line that reads, so that it no longer
/// does.
#[derive(Clone, Debug)]
struct WrongTexts {
    /// A word that is no field, no kind, no effort and no status.
    unknown_word: String,
    /// The version of a UUID that is no id of an event.
    uuid_version: String,
    /// A character that no slug has.
    slug_character: String,
}

fn wrong_texts() -> impl Strategy<Value = WrongTexts> {
    // None of the words of a line that katai knows has a digit.
    let unknown_word = "[a-z]{1,8}[0-9]";
    // Every printable ASCII character but `-`, `0-9` and `a-z`.
    let slug_character = "[ -,./:-`{-~]";
    (unknown_word, "[0-689a-f]", slug_character).prop_map(
        |(unknown_word, uuid_version, slug_character)| WrongTexts {
            unknown_word,
            uuid_version,
            slug_character,
        },
    )
}

/// Returns the JSON pointers of `v`, which lies at `pointer`, and of all
/// objects below it, without those of `VALUE_MAPS`.
fn objects_in(v: &Value, pointer: &str) -> Vec<String> {
    match v {
        Value::Object(fields) => std::iter::once(pointer.to_owned())
            .chain(
                fields
                    .iter()
                    .filter(|(name, _)| !VALUE_MAPS.contains(&name.as_str()))
                    .flat_map(|(name, v)| objects_in(v, &format!("{pointer}/{name}"))),
            )
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .flat_map(|(i, v)| objects_in(v, &format!("{pointer}/{i}")))
            .collect(),
        _ => Vec::new(),
    }
}

/// Returns `line` with `value` as the field `field` of the object at the
/// pointer `object`, or without that field where `value` is `None`.
fn with_field(line: &Value, object: &str, field: &str, value: Option<Value>) -> Value {
    let mut changed = line.clone();
    let fields = changed.pointer_mut(object).unwrap().as_object_mut();
    match value {
        Some(v) => fields.unwrap().insert(field.to_owned(), v),
        None => fields.unwrap().remove(field),
    };
    changed
}

/// Returns a text that the read refuses in the field `field`, which holds
/// `text`, or `None` for a field that this test does not change.
fn wrong_text_of(field: &str, text: &str, wrong: &WrongTexts) -> Option<String> {
    match field {
        // The character at 14 of a UUID's text is its version.
        "id" | "causation" | "correlation" | "run" => Some(format!(
            "{}{}{}",
            &text[..14],
            wrong.uuid_version,
            &text[15..]
        )),
        "effort" | "status" | "brief_status" | "lessons_status" => Some(wrong.unknown_word.clone()),
        "path" => Some(format!("../{text}")),
        "sha256" => Some(format!("A{}", &text[1..])),
        "slug" => Some(format!("{text}{}", wrong.slug_character)),
        _ => None,
    }
}

/// A line with one mistake: the mistake's name, the line, and the case that
/// the read fails with.
type WrongLine = (String, Value, LineErrorKind);

/// Returns the lines that differ from `line` in one field of one object: a
/// field that the object does not have, a field that is missing, or a field
/// with a wrong text.
fn lines_with_a_wrong_field(line: &Value, wrong: &WrongTexts) -> Vec<WrongLine> {
    let mut lines = Vec::new();
    for object in objects_in(line, "") {
        let expected = if object.starts_with("/data") {
            LineErrorKind::NotTheKindsData
        } else {
            LineErrorKind::NotAnEvent
        };
        let unknown = &wrong.unknown_word;
        lines.push((
            format!("the unknown field `{unknown}` in `{object}`"),
            with_field(line, &object, unknown, Some(Value::Null)),
            expected,
        ));
        for (field, value) in line.pointer(&object).unwrap().as_object().unwrap() {
            if !OPTIONAL_FIELDS.contains(&field.as_str()) {
                lines.push((
                    format!("no `{field}` in `{object}`"),
                    with_field(line, &object, field, None),
                    expected,
                ));
            }
            let text = value.as_str().and_then(|t| wrong_text_of(field, t, wrong));
            if let Some(text) = text {
                lines.push((
                    format!("the `{field}` `{text}` in `{object}`"),
                    with_field(line, &object, field, Some(Value::String(text))),
                    expected,
                ));
            }
        }
    }
    lines
}

/// Returns `line` with a kind outside the list, and with a version of its
/// kind that is `above` the newest or below the first.
fn lines_with_a_wrong_kind(line: &Value, unknown_kind: &str, above: u64) -> Vec<WrongLine> {
    // `to_line` writes the newest version.
    let newer = line["v"].as_u64().unwrap() + above;
    [
        (
            "kind",
            Value::from(unknown_kind),
            LineErrorKind::UnknownKind,
        ),
        ("v", Value::from(newer), LineErrorKind::NewerVersion),
        ("v", Value::from(0), LineErrorKind::VersionBelowFirst),
    ]
    .into_iter()
    .map(|(field, value, expected)| {
        (
            format!("the `{field}` {value}"),
            with_field(line, "", field, Some(value)),
            expected,
        )
    })
    .collect()
}

/// Returns each list that has the work items of `r` and, at any place, one
/// more with the slug of one of them and the other fields of `second`. Each
/// list comes with the slug that it names twice.
fn lists_with_a_slug_twice(r: &RecordedEvent, second: &WorkItem) -> Vec<(Slug, Vec<WorkItem>)> {
    let items = match &r.event {
        Event::StepInvoked(StepInvoked {
            work_items: Some(w),
            ..
        }) => w.as_slice(),
        _ => &[],
    };
    items
        .iter()
        .flat_map(|i| (0..=items.len()).map(move |at| (&i.slug, at)))
        .map(|(slug, at)| {
            let mut listed = items.to_vec();
            let slug = slug.clone();
            listed.insert(
                at,
                WorkItem {
                    slug: slug.clone(),
                    ..second.clone()
                },
            );
            (slug, listed)
        })
        .collect()
}

proptest! {
    #[test]
    fn from_line_names_the_mistake_in_a_line(
        (log, r) in a_log_and_one_recorded(),
        wrong in wrong_texts(),
        above in 1..=9u64,
        second in drawn_work_item(),
        cut in any::<prop::sample::Index>(),
    ) {
        let bytes = r.to_line().unwrap();
        let line: Value = serde_json::from_slice(&bytes).unwrap();
        // Every changed line below goes through a `Value`, so the line has
        // to read after that alone.
        prop_assert_eq!(read_line(line.to_string().as_bytes(), &log).unwrap(), r.clone());

        // A drawn case makes every mistake that its line can have, each in a
        // line of its own. With one mistake per case, the ones in a work item
        // would come up too rarely.
        let mut lines = lines_with_a_wrong_field(&line, &wrong);
        lines.extend(lines_with_a_wrong_kind(&line, &wrong.unknown_word, above));
        for (slug, listed) in lists_with_a_slug_twice(&r, &second) {
            let items = serde_json::to_value(&listed).unwrap();
            // The refusal of a list names the slug, and the refusal of a line
            // shows that its read refuses such a list too.
            prop_assert_eq!(&WorkItems::try_from(listed).unwrap_err().slug, &slug);
            lines.push((
                format!("the work item `{slug}` twice"),
                with_field(&line, "/data", "work_items", Some(items)),
                LineErrorKind::NotTheKindsData,
            ));
        }
        for (name, line, expected) in lines {
            let got = read_line(line.to_string().as_bytes(), &log);
            prop_assert_eq!(
                got.as_ref().map_err(classify_line_error).err(),
                Some(expected),
                "{}: {:?}", name, got
            );
        }

        // The last byte is the line feed, which a line can do without.
        let start = &bytes[..cut.index(bytes.len() - 1)];
        let got = read_line(start, &log);
        prop_assert_eq!(
            got.as_ref().map_err(classify_line_error).err(),
            Some(LineErrorKind::NotAnEvent),
            "a cut end: {:?}", got
        );
    }

    #[test]
    fn from_line_refuses_a_line_of_another_log(
        (log, r) in a_log_and_one_recorded(),
        other_unit in a_work_unit_key(),
        to_other_number in 1..=u32::MAX,
        root_event in drawn_root_event(),
        work_unit_event in drawn_work_unit_event(),
        file in a_file_ref(),
    ) {
        let (other_logs, event_of_the_other_log) = match &log {
            AnyLog::Root(_) => (vec![AnyLog::WorkUnit(WorkUnitLog(other_unit))], work_unit_event),
            AnyLog::WorkUnit(WorkUnitLog(u)) => {
                // Each other unit differs in one part of the key alone.
                let other_number = WorkUnitKey {
                    number: u.number.wrapping_add(to_other_number),
                    ..u.clone()
                };
                let other_repository = WorkUnitKey {
                    repository: format!("{}0", u.repository),
                    ..u.clone()
                };
                let other_logs = vec![
                    AnyLog::Root(RootLog),
                    AnyLog::WorkUnit(WorkUnitLog(other_number)),
                    AnyLog::WorkUnit(WorkUnitLog(other_repository)),
                ];
                (other_logs, root_event)
            }
        };
        let mut rows: Vec<_> = other_logs
            .into_iter()
            .map(|other| (other, r.clone(), LineErrorKind::WrongWorkUnit))
            .collect();
        if let AnyLog::Root(_) = &log {
            let with_a_file = RecordedEvent { files: vec![file], ..r.clone() };
            rows.push((log.clone(), with_a_file, LineErrorKind::FilesInRootLog));
        }
        // `meta` names the unit of the log, so the kind is the only thing
        // that is wrong with the line.
        let of_the_other_log = RecordedEvent { event: event_of_the_other_log, ..r };
        rows.push((log, of_the_other_log, LineErrorKind::KindInWrongLog));
        for (log, r, expected) in rows {
            let got = read_line(&r.to_line().unwrap(), &log);
            prop_assert_eq!(
                got.as_ref().map_err(classify_line_error).err(),
                Some(expected),
                "{:?} in {:?}: {:?}", r, log, got
            );
        }
    }
}

/// Draws a few parts of a path, among them the ones that `FilePath`
/// refuses.
fn path_parts() -> impl Strategy<Value = Vec<&'static str>> {
    prop::collection::vec(
        prop::sample::select(vec!["a", "b.md", ".", "..", "", "C:", "a:b"]),
        1..=4,
    )
}

fn a_separator() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["/", "\\"])
}

proptest! {
    #[test]
    fn a_file_path_that_is_taken_stays_below_its_folder(
        parts in path_parts(),
        separator in a_separator(),
    ) {
        let text = parts.join(separator);
        let folder = Path::new("folder");
        // The test knows which texts are refused from the parts that it
        // joined, and not from the text. The list below names each part
        // of `path_parts` that makes a path refused, and the property
        // fails for such a part that the list lacks.
        let refused = (separator == "\\" && parts.len() > 1)
            || parts.iter().any(|p| matches!(*p, "." | ".." | "" | "C:" | "a:b"));
        match FilePath::try_from(text) {
            Ok(p) => {
                prop_assert!(!refused);
                let below = p.below(folder);
                prop_assert!(below.starts_with(folder));
                prop_assert!(below.components().all(|c| c != std::path::Component::ParentDir));
            }
            Err(_) => prop_assert!(refused),
        }
    }
}

#[test]
fn file_path_takes_a_relative_path_and_refuses_the_others() {
    let rows = [
        ("a file in a folder", "messages/a.md", true),
        ("a bare name", "a.md", true),
        ("the empty text", "", false),
        ("a leading slash", "/a.md", false),
        ("a trailing slash", "a/", false),
        ("a doubled slash", "a//b", false),
        ("a leading .", "./a", false),
        ("a leading ..", "../a", false),
        ("a .. in the middle", "a/../b", false),
        ("a backslash", "a\\b", false),
        ("a drive", "C:/a.md", false),
        ("a colon in a name", "a:b", false),
    ];
    for (name, text, taken) in rows {
        assert_eq!(FilePath::try_from(text.to_owned()).is_ok(), taken, "{name}");
    }
}

#[test]
fn sha256_hex_takes_64_lower_case_hex_characters() {
    let rows = [
        (
            "64 characters of 0-9a-f",
            "0123456789abcdef".repeat(4),
            true,
        ),
        ("63 characters", "a".repeat(63), false),
        ("65 characters", "a".repeat(65), false),
        ("an upper-case A", format!("A{}", "a".repeat(63)), false),
        ("a g", format!("g{}", "a".repeat(63)), false),
    ];
    for (name, text, taken) in rows {
        assert_eq!(Sha256Hex::try_from(text).is_ok(), taken, "{name}");
    }
}

proptest! {
    #[test]
    fn an_event_id_made_later_sorts_later(earlier in a_time(), gap in 1..MAX_GAP_MS) {
        let later = earlier + jiff::SignedDuration::from_millis(gap);
        prop_assert!(EventId::at(earlier) < EventId::at(later));
    }

    #[test]
    fn only_the_event_that_starts_a_run_gives_the_runs_id(
        r in a_recorded(&WorkUnitLog(work_unit_of_feed(1)), drawn_work_unit_event()),
    ) {
        let run = RunId::started_by(&r);
        prop_assert_eq!(run.is_some(), matches!(r.event, Event::RunStarted(_)));
        // A line holds a run's id as the id of the event that started the
        // run.
        if let Some(run) = run {
            prop_assert_eq!(
                serde_json::to_value(run).unwrap(),
                serde_json::to_value(r.id).unwrap()
            );
        }
    }
}

#[test]
fn an_event_id_before_1970_has_the_time_of_1970() {
    let before: Timestamp = "1969-12-31T23:59:59Z".parse().unwrap();
    let in_the_id = EventId::at(before).0.get_timestamp().unwrap().to_unix();
    assert_eq!(in_the_id, (0, 0));
}

#[test]
fn a_line_is_written_with_the_names_that_the_record_shows() {
    let r = RecordedEvent {
        id: id(FIRST_ID),
        at: "2026-12-08T10:41:07Z".parse().unwrap(),
        meta: Meta {
            work_unit: Some(WorkUnitKey {
                repository: "feed-518cce".to_owned(),
                number: 41,
            }),
            agent: Some(AgentSession {
                name: "claude-code".to_owned(),
                session: "32a20500".to_owned(),
                version: Some("2.1.345".to_owned()),
                model: Some("a-model".to_owned()),
                effort: Some(Effort::XHigh),
            }),
            // The path is read from JSON, because `resolve_folder` needs a
            // folder that exists.
            folder: Some(
                serde_json::from_value(Value::String("/Users/a/feed".to_owned())).unwrap(),
            ),
            cause: Some(Cause {
                causation: id(SECOND_ID),
                correlation: id(THIRD_ID),
            }),
            katai_version: "0.0.0".to_owned(),
        },
        files: vec![FileRef {
            path: FilePath::try_from("messages/a.md".to_owned()).unwrap(),
            size: 3,
            sha256: Sha256Hex::of(b"abc"),
        }],
        event: Event::WorkUnitStarted(WorkUnitStarted {}),
    };
    // The digest is the published SHA-256 of `abc` (FIPS 180-2, appendix
    // B.1).
    let expected = concat!(
        r#"{"id":"0193a1e0-7b1c-7000-8000-000000000001","at":"2026-12-08T10:41:07Z","#,
        r#""kind":"work_unit_started","v":1,"#,
        r#""meta":{"work_unit":{"repository":"feed-518cce","number":41},"#,
        r#""agent":{"name":"claude-code","session":"32a20500","version":"2.1.345","model":"a-model","effort":"xhigh"},"#,
        r#""folder":"/Users/a/feed","#,
        r#""cause":{"causation":"0193a1e0-7b1d-7000-8000-000000000002","correlation":"0193a1e0-7b1e-7000-8000-000000000003"},"#,
        r#""katai_version":"0.0.0"},"#,
        r#""files":[{"path":"messages/a.md","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}],"#,
        r#""data":{}}"#,
        "\n",
    );
    assert_eq!(String::from_utf8(r.to_line().unwrap()).unwrap(), expected);
}

/// Each effort is read from its word of ADR-5 and written as that word. The
/// words are written out here, because a round trip of drawn values would
/// pass with any other words.
#[test]
fn an_effort_keeps_its_stored_word() {
    let rows = [
        ("none", Effort::None),
        ("minimal", Effort::Minimal),
        ("low", Effort::Low),
        ("medium", Effort::Medium),
        ("high", Effort::High),
        ("xhigh", Effort::XHigh),
        ("max", Effort::Max),
    ];
    for (word, effort) in rows {
        let line = changed(
            WORK_UNIT_LINE,
            r#""effort":"medium""#,
            &format!(r#""effort":"{word}""#),
        );

        // `WORK_UNIT_LINE` is a line of the log of unit 41.
        let r = read_line(line.as_bytes(), &work_unit(41)).unwrap();

        let read = r.meta.agent.as_ref().and_then(|a| a.effort);
        assert_eq!(read, Some(effort), "{word}");
        let written = String::from_utf8(r.to_line().unwrap()).unwrap();
        assert_eq!(written, format!("{line}\n"), "{word}");
    }
}

/// A row of the table of written lines: its name, the event, and two parts
/// of its line written out by hand, which are the kind's name with its
/// version and the object under `data`.
type WrittenLine = (&'static str, Event, &'static str, &'static str);

fn lines_of_a_step_invoked() -> Vec<WrittenLine> {
    let texts = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect::<BTreeMap<_, _>>()
    };
    let step = StepInvoked {
        run: run_id(SECOND_ID),
        stage: "build".to_owned(),
        step: "show".to_owned(),
        run_values: texts(&[("work-item", "retry-backoff")]),
        step_values: texts(&[("approved", "retry-backoff")]),
        with_frame: true,
        work_items: None,
        brief_status: None,
        lessons_status: None,
    };
    let work_item = |slug: &str, ticket: Option<&str>, status| WorkItem {
        slug: Slug::try_from(slug.to_owned()).unwrap(),
        ticket: ticket.map(str::to_owned),
        status,
    };
    vec![
        (
            "a step invoked",
            step.clone().into(),
            r#""kind":"step_invoked","v":1,"#,
            concat!(
                r#""data":{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","#,
                r#""run_values":{"work-item":"retry-backoff"},"step_values":{"approved":"retry-backoff"},"#,
                r#""with_frame":true}}"#,
            ),
        ),
        (
            "a step invoked with a work item of each status and one without",
            StepInvoked {
                work_items: Some(
                    WorkItems::try_from(vec![
                        work_item("a", None, Some(WorkItemStatus::Draft)),
                        work_item("b", Some("#116"), Some(WorkItemStatus::Approved)),
                        work_item("c", Some("#117"), Some(WorkItemStatus::Reviewed)),
                        work_item("d", Some("ABC-12"), Some(WorkItemStatus::Merged)),
                        work_item("e", Some("#118"), None),
                    ])
                    .unwrap(),
                ),
                brief_status: Some(BriefStatus::Seeded),
                lessons_status: Some(LessonsStatus::Waiting),
                ..step.clone()
            }
            .into(),
            r#""kind":"step_invoked","v":1,"#,
            concat!(
                r#""data":{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","#,
                r#""run_values":{"work-item":"retry-backoff"},"step_values":{"approved":"retry-backoff"},"#,
                r#""with_frame":true,"work_items":[{"slug":"a","status":"draft"},"#,
                r##"{"slug":"b","ticket":"#116","status":"approved"},"##,
                r##"{"slug":"c","ticket":"#117","status":"reviewed"},"##,
                r##"{"slug":"d","ticket":"ABC-12","status":"merged"},{"slug":"e","ticket":"#118"}],"##,
                r#""brief_status":"seeded","lessons_status":"waiting"}}"#,
            ),
        ),
        (
            "a step invoked with an empty list and the later status of the brief and of the lessons",
            StepInvoked {
                work_items: Some(WorkItems::try_from(Vec::new()).unwrap()),
                brief_status: Some(BriefStatus::Planned),
                lessons_status: Some(LessonsStatus::Recorded),
                ..step
            }
            .into(),
            r#""kind":"step_invoked","v":1,"#,
            concat!(
                r#""data":{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","#,
                r#""run_values":{"work-item":"retry-backoff"},"step_values":{"approved":"retry-backoff"},"#,
                r#""with_frame":true,"work_items":[],"#,
                r#""brief_status":"planned","lessons_status":"recorded"}}"#,
            ),
        ),
    ]
}

#[test]
fn each_kind_of_a_run_is_written_with_the_names_that_the_record_shows() {
    // This test is an example, because a round trip reads a renamed field
    // back as it wrote it, and only a written-out line shows the stored
    // names. The record is ADR-5, which names the kinds and says what each
    // carries.
    let start_and_end: [WrittenLine; 2] = [
        (
            "a run started",
            RunStarted {
                stage: "build".to_owned(),
                // The path is read from JSON, because `resolve_folder`
                // needs a folder that exists.
                checkout: serde_json::from_value(Value::String("/Users/a/feed".to_owned()))
                    .unwrap(),
            }
            .into(),
            r#""kind":"run_started","v":1,"#,
            r#""data":{"stage":"build","checkout":"/Users/a/feed"}}"#,
        ),
        (
            "a run ended",
            RunEnded {
                run: run_id(SECOND_ID),
                stage: "build".to_owned(),
            }
            .into(),
            r#""kind":"run_ended","v":1,"#,
            r#""data":{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build"}}"#,
        ),
    ];
    for (name, event, kind, data) in start_and_end.into_iter().chain(lines_of_a_step_invoked()) {
        let r = RecordedEvent {
            event,
            ..a_work_unit_started(FIRST_ID, None)
        };
        let line = String::from_utf8(r.to_line().unwrap()).unwrap();
        assert!(line.contains(kind), "{name}: {line}");
        assert!(line.ends_with(&format!("{data}\n")), "{name}: {line}");
    }
}

/// Version 1 of `tally`, a kind that exists only in these tests: a count.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct TallyV1 {
    count: u32,
}

impl KindVersion for TallyV1 {
    const VERSION: u32 = 1;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for TallyV1 {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

/// Version 2 of `tally`, which adds a label to the count.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct TallyV2 {
    count: u32,
    label: String,
}

impl KindVersion for TallyV2 {
    const VERSION: u32 = 2;
    type Previous = TallyV1;
}

impl From<TallyV1> for TallyV2 {
    fn from(t: TallyV1) -> Self {
        Self {
            count: t.count,
            label: String::new(),
        }
    }
}

/// The newest version of `tally`, version 3, whose count is a `total` of
/// 64 bits.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Tally {
    total: u64,
    label: String,
}

impl KindVersion for Tally {
    const VERSION: u32 = 3;
    type Previous = TallyV2;
}

impl From<TallyV2> for Tally {
    fn from(t: TallyV2) -> Self {
        Self {
            total: u64::from(t.count),
            label: t.label,
        }
    }
}

/// The name of the kind that exists only in these tests.
const TALLY: &str = "tally";

#[test]
fn a_log_of_three_versions_reads_as_the_newest() {
    // The file is written by hand, as three earlier katais would have
    // written it, so it pins the bytes of each old version. A log that the
    // test wrote itself would pin only what the test's own code writes.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("logs")
        .join("three-versions-of-a-test-kind.jsonl");
    let text = std::fs::read_to_string(path).unwrap();
    // `tally` is no case of the closed list of kinds, so the test reads the
    // form of each line and calls the walk itself, where the read of a line
    // of a real kind would call it.
    let got: Vec<Tally> = text
        .lines()
        .map(|line| {
            let l: LineIn = serde_json::from_str(line).unwrap();
            read_newest::<Tally>(TALLY, l.v, l.data).unwrap()
        })
        .collect();
    // The file holds version 1 with the count 4, version 2 with the count 5
    // and the label `b`, and version 3 with the total 6 and the label `c`.
    // A count of version 1 has no label, so it reads with an empty one.
    let expected = vec![
        Tally {
            total: 4,
            label: String::new(),
        },
        Tally {
            total: 5,
            label: "b".to_owned(),
        },
        Tally {
            total: 6,
            label: "c".to_owned(),
        },
    ];
    assert_eq!(got, expected);
}

/// Returns the object that `json!` built, as the data of a line.
fn data_of(v: &Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

proptest! {
    #[test]
    fn a_drawn_version_reads_as_the_newest_or_is_refused(
        count in any::<u32>(),
        label in "[a-z]{0,8}",
        // Version 4 is the first version above `Tally`'s version 3.
        newer in 4..=u32::MAX,
    ) {
        let total = u64::from(count);
        let v1 = data_of(&serde_json::json!({ "count": count }));
        let v2 = data_of(&serde_json::json!({ "count": count, "label": label }));
        let v3 = data_of(&serde_json::json!({ "total": total, "label": label }));
        // Each expected `Tally` is written from the drawn values, with no
        // call of the `From` conversions between the versions, so a
        // conversion that drops or changes a field fails here.
        let unlabelled = Tally { total, label: String::new() };
        let labelled = || Tally { total, label: label.clone() };
        prop_assert_eq!(read_newest::<Tally>(TALLY, 1, v1).unwrap(), unlabelled);
        prop_assert_eq!(read_newest::<Tally>(TALLY, 2, v2.clone()).unwrap(), labelled());
        prop_assert_eq!(read_newest::<Tally>(TALLY, 3, v3).unwrap(), labelled());
        // Each refusal carries the version that the line named.
        let refused_newer = read_newest::<Tally>(TALLY, newer, v2.clone()).unwrap_err();
        prop_assert!(
            matches!(&refused_newer, LineError::NewerVersion { version, .. } if *version == newer),
            "{:?}",
            refused_newer
        );
        // Version 0 is the only version below the first.
        let refused_below = read_newest::<Tally>(TALLY, 0, v2.clone()).unwrap_err();
        prop_assert!(
            matches!(&refused_below, LineError::VersionBelowFirst { version: 0, .. }),
            "{:?}",
            refused_below
        );
        // The data of version 2 has no `total`, so it is not the data of
        // version 3.
        let refused_data = read_newest::<Tally>(TALLY, 3, v2).unwrap_err();
        prop_assert!(
            matches!(&refused_data, LineError::NotTheKindsData { version: 3, .. }),
            "{:?}",
            refused_data
        );
    }
}
