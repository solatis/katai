//! The tests of the events, the generators of events, and `copy_fixture`,
//! which copies a curated log.

use super::repository::drawn_repository_seen;
pub(crate) use super::run::{
    drawn_run_ended, drawn_run_started, drawn_step_invoked, drawn_value_text,
};
use super::work_item::{CheckFindingCounts, drawn_work_item};
pub(crate) use super::work_item::{
    WorkItem, drawn_brief_status, drawn_lessons_status, drawn_status_corrected,
    drawn_work_item_activity_recorded, drawn_work_item_status, drawn_work_items,
};
pub(crate) use super::work_unit::drawn_work_unit_started;
use super::work_unit::{
    drawn_work_unit_acquired, drawn_work_unit_archived, drawn_work_unit_finished,
    drawn_work_unit_released, drawn_work_unit_restored,
};
use super::*;
use crate::commit_id::CommitId;
use crate::files::MainWorktreePath;
use crate::repository_state::{
    BranchName, ChecksState, LookupSource, PullRequest, PullRequestLookupResult, PullRequestState,
    RepositoryState,
};
use crate::slug::Slug;
use crate::typed_key::TextSerializable;
use proptest::prelude::*;
use std::collections::BTreeMap;

/// How many files a drawn event of a unit names at most. The bound is
/// small, so that a case that writes the files to the disk stays fast.
pub(crate) const MAX_FILES: usize = 3;
/// The gap between the time of a drawn event and the time of the later id
/// that the test makes stays below this, in milliseconds, which is one day.
/// A gap of one millisecond already orders two ids, and a gap below a day
/// keeps the later time inside the year 9999.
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
/// So two drawn paths that differ still differ where their case is ignored,
/// as katai compares paths.
pub(crate) const FOLDER_PATH_PATTERN: &str = "/[a-z]{1,8}(/[a-z]{1,8}){0,3}";

/// The form of the drawn name of a repository's folder, as `feed-518cce`.
pub(crate) const REPOSITORY_FOLDER_PATTERN: &str = "[a-z]{1,8}-[0-9a-f]{6}";

/// Returns the main worktree's path `text`. It reads the text as JSON,
/// because `MainWorktreePath::from_resolved` takes a path of
/// `resolve_folder`, which needs a folder that exists.
pub(crate) fn worktree_path_of(text: &str) -> MainWorktreePath {
    serde_json::from_value(Value::String(text.to_owned())).unwrap()
}

pub(crate) fn a_worktree_path() -> impl Strategy<Value = MainWorktreePath> {
    FOLDER_PATH_PATTERN.prop_map(|s| worktree_path_of(&s))
}

/// Returns the resolved path `text`. It is read as JSON, because
/// `resolve_folder` needs a folder that exists.
pub(crate) fn resolved_path_of(text: &str) -> ResolvedPath {
    serde_json::from_value(text.into()).unwrap()
}

pub(crate) fn a_resolved_path() -> impl Strategy<Value = ResolvedPath> {
    FOLDER_PATH_PATTERN.prop_map(|s| resolved_path_of(&s))
}

/// Draws a time from 1970 to the end of the year 9998.
pub(crate) fn a_time() -> impl Strategy<Value = Timestamp> {
    (0..YEAR_9999_S, 0..1_000_000_000i32).prop_map(|(s, n)| Timestamp::new(s, n).unwrap())
}

pub(crate) fn an_event_id() -> impl Strategy<Value = EventId> {
    a_time().prop_map(EventId::at)
}

/// Draws a unit's key. The repository's folder name has the form that the
/// function `repository_folder_name` gives it, as `feed-518cce`.
pub(crate) fn a_work_unit_key() -> impl Strategy<Value = WorkUnitKey> {
    (REPOSITORY_FOLDER_PATTERN, any::<u32>()).prop_map(|(repository_folder_name, number)| {
        WorkUnitKey {
            repository_folder_name,
            number,
        }
    })
}

/// Names the unit `number` of a repository whose folder is named
/// `feed-518cce`, which the curated logs of `fixtures/logs/` name.
pub(crate) fn work_unit_of_feed(number: u32) -> WorkUnitKey {
    WorkUnitKey {
        repository_folder_name: "feed-518cce".to_owned(),
        number,
    }
}

/// Returns the path of the curated log `name` of `fixtures/logs/`.
pub(crate) fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("logs")
        .join(name)
}

/// Copies the curated log `name` of `fixtures/logs/` to `path`, whose
/// folder exists, and returns its bytes.
pub(crate) fn copy_fixture(name: &str, path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(fixture_path(name)).unwrap();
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
        .prop_map(move |(agent, working_folder, cause, katai_version)| Meta {
            work_unit: work_unit.clone(),
            agent,
            working_folder,
            cause,
            katai_version,
        })
}

/// Draws the path of a file in up to two folders, as `ab/c.md`.
pub(crate) fn an_event_file_path() -> impl Strategy<Value = EventFilePath> {
    prop::collection::vec("[a-z0-9]{1,6}", 1..=3)
        .prop_map(|parts| EventFilePath::try_from(format!("{}.md", parts.join("/"))).unwrap())
}

fn a_file_ref() -> impl Strategy<Value = FileRef> {
    (
        an_event_file_path(),
        any::<u64>(),
        prop::collection::vec(any::<u8>(), 0..8),
    )
        .prop_map(|(path, size, bytes)| FileRef {
            path,
            size,
            sha256: Sha256Hex::of(&bytes),
        })
}

/// Draws an event of the root log.
pub(crate) fn drawn_root_event() -> impl Strategy<Value = Event> {
    prop_oneof![drawn_repository_seen().prop_map(Event::from)]
}

pub(crate) fn drawn_lifecycle_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        drawn_work_unit_archived().prop_map(Event::from),
        drawn_work_unit_restored().prop_map(Event::from),
        drawn_work_unit_finished().prop_map(Event::from),
    ]
}

/// Draws an event of a unit's log.
pub(crate) fn drawn_work_unit_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        drawn_work_unit_started().prop_map(Event::from),
        drawn_work_unit_acquired().prop_map(Event::from),
        drawn_work_unit_released().prop_map(Event::from),
        drawn_lifecycle_event(),
        drawn_run_started().prop_map(Event::from),
        // A box puts a strategy on the heap, and `prop_oneof!` keeps every other
        // one inside its own value. The strategies with the most parts have a
        // box, because a test that draws an event overflows its stack without it.
        drawn_step_invoked().prop_map(Event::from).boxed(),
        drawn_run_ended().prop_map(Event::from),
        drawn_work_item_activity_recorded()
            .prop_map(Event::from)
            .boxed(),
        drawn_status_corrected().prop_map(Event::from).boxed(),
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
    let most_files = match L::TYPE {
        LogType::Root => 0,
        LogType::WorkUnit => MAX_FILES,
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
        let line = r.to_line();
        prop_assert_eq!(line.iter().position(|b| *b == b'\n'), Some(line.len() - 1));
        prop_assert_eq!(read_line(&line, &log).unwrap(), r);
    }
}

/// Reads the id of an event from its text.
fn id(text: &str) -> EventId {
    EventId::try_from(Uuid::parse_str(text).unwrap()).unwrap()
}

const FIRST_ID: &str = "0193a1e0-7b1c-7000-8000-000000000001";
const SECOND_ID: &str = "0193a1e0-7b1d-7000-8000-000000000002";
const THIRD_ID: &str = "0193a1e0-7b1e-7000-8000-000000000003";

proptest! {
    #[test]
    fn a_cause_names_the_earlier_event_and_the_first_of_its_chain_and_an_id_made_later_sorts_later(
        // Each event of the chain comes with a gap in milliseconds. The test
        // makes one more id that long after the event's time. From the third
        // event on, the event before the earlier one and the first event of
        // the chain are two events.
        chain in prop::collection::vec(
            (
                a_recorded(&WorkUnitLog(work_unit_of_feed(1)), drawn_work_unit_event()),
                // The smallest gap is one millisecond, and half of the other
                // gaps are below one second. An id that held its time in
                // coarser steps by mistake would fail only for such a gap,
                // and `1..MAX_GAP_MS` alone draws a gap below one second in
                // about one draw of 86400.
                prop_oneof![Just(1i64), 1..1_000i64, 1..MAX_GAP_MS],
            ),
            3..=5,
        ),
    ) {
        let first = chain[0].0.id;
        let mut cause = None;
        for (mut r, gap) in chain {
            // The cause of the event that follows names this event and the
            // first event of the chain. The events have drawn times of their
            // own, so the first event of a chain does not always have the
            // smallest id, and a cause that took the smallest id of the
            // chain fails here.
            r.meta.cause = cause;
            let after = Cause::after(&r);
            prop_assert_eq!(after, Cause { causation: r.id, correlation: first });
            cause = Some(after);

            // `a_recorded` made the id of this event at the event's time. An
            // id that is made a gap after that time sorts after it.
            let later = r.at + jiff::SignedDuration::from_millis(gap);
            prop_assert!(r.id < EventId::at(later));
        }
    }
}

proptest! {
    #[test]
    fn an_id_with_a_time_after_the_last_timestamp_gives_that_timestamp(
        // The first 48 bits of the id are the milliseconds of its time.
        milliseconds in (Timestamp::MAX.as_millisecond() + 1)..(1 << 48),
    ) {
        let digits = format!("{milliseconds:012x}");
        let (high, low) = digits.split_at(8);
        let edited = id(&format!("{high}-{low}-7000-8000-000000000001"));
        prop_assert_eq!(edited.time(), Timestamp::MAX);
    }
}

/// The case of a `LineError`, without what it carries.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LineErrorKind {
    MalformedLine,
    WrongWorkUnit,
    UnknownKind,
    KindInWrongLog,
    NewerVersion,
    FilesInRootLog,
    InvalidData,
}

fn classify_line_error(e: &LineError) -> LineErrorKind {
    match e {
        LineError::MalformedLine { .. } => LineErrorKind::MalformedLine,
        LineError::WrongWorkUnit { .. } => LineErrorKind::WrongWorkUnit,
        LineError::UnknownKind { .. } => LineErrorKind::UnknownKind,
        LineError::KindInWrongLog { .. } => LineErrorKind::KindInWrongLog,
        LineError::NewerVersion { .. } => LineErrorKind::NewerVersion,
        LineError::FilesInRootLog => LineErrorKind::FilesInRootLog,
        LineError::InvalidData { .. } => LineErrorKind::InvalidData,
    }
}

/// The fields that a line may leave out. A line of a unit's log without
/// `work_unit` is a line of the wrong log.
const OPTIONAL_FIELDS: [&str; 22] = [
    "agent",
    "brief_status",
    "cause",
    "commands_to_itself",
    "default_branch",
    "deferred_start",
    "effort",
    "files",
    "lessons_status",
    "lifecycle_change",
    "merge_commit",
    "merged_at",
    "model",
    "pull_requests",
    "repo_state",
    "review_change",
    "status",
    "ticket",
    "version",
    "work_items",
    "work_unit",
    "working_folder",
];

/// The objects of a line whose field names come from a stage, so that no
/// field of them is unknown.
const VALUE_MAPS: [&str; 3] = ["options", "run_values", "step_values"];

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
    // No word of a line that katai knows is letters with one digit after
    // them.
    let unknown_word = "[a-z]{1,8}[0-9]";
    // Every printable ASCII character but `-`, `0-9` and `a-z`. Half of the
    // draws give a capital letter or `_`, which a slug would take first by
    // mistake.
    let slug_character = prop_oneof!["[A-Z_]", "[ -,./:-`{-~]"];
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

/// Returns the texts that the read refuses in the field `field`, which holds
/// `text`, or none for a field that this test does not change.
fn wrong_texts_of(field: &str, text: &str, wrong: &WrongTexts) -> Vec<String> {
    match field {
        // The character at 14 of a UUID's text is its version.
        "id" | "causation" | "correlation" | "run" => vec![format!(
            "{}{}{}",
            &text[..14],
            wrong.uuid_version,
            &text[15..]
        )],
        "effort" | "status" | "brief_status" | "lessons_status" | "brief" | "lessons"
        | "lifecycle_change" | "change" => vec![wrong.unknown_word.clone()],
        "path" => vec![format!("../{text}")],
        "sha256" => vec![format!("A{}", &text[1..])],
        // One digit is no hex digit in lower case, one is missing, or there is
        // one too many.
        "commit" | "merge_commit" => vec![
            format!("A{}", &text[1..]),
            text[1..].to_owned(),
            format!("0{text}"),
        ],
        "slug" | "work_item" | "check" => vec![format!("{text}{}", wrong.slug_character)],
        _ => Vec::new(),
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
            LineErrorKind::InvalidData
        } else {
            LineErrorKind::MalformedLine
        };
        // In `pull_requests` any slug is a valid name. The line is refused there
        // too, because `null` is no result of a lookup.
        let unknown = &wrong.unknown_word;
        lines.push((
            format!("the unknown field `{unknown}` in `{object}`"),
            with_field(line, &object, unknown, Some(Value::Null)),
            expected,
        ));
        // The names in this object are the slugs of work items and no fields, and
        // a line may leave out any of them.
        let is_keyed_by_slug = object.ends_with("/pull_requests");
        for (field, value) in line.pointer(&object).unwrap().as_object().unwrap() {
            // A push may leave its counts out, and the other activities that
            // have counts may not. A work item may leave its status out, and a
            // correction may not.
            let is_optional = (OPTIONAL_FIELDS.contains(&field.as_str())
                && !object.starts_with("/data/correction"))
                || (field == "findings" && object.ends_with("/pushed"));
            if !is_keyed_by_slug && !is_optional {
                lines.push((
                    format!("no `{field}` in `{object}`"),
                    with_field(line, &object, field, None),
                    expected,
                ));
            }
            let texts = value
                .as_str()
                .map_or_else(Vec::new, |t| wrong_texts_of(field, t, wrong));
            for text in texts {
                lines.push((
                    format!("the `{field}` `{text}` in `{object}`"),
                    with_field(line, &object, field, Some(Value::String(text))),
                    expected,
                ));
            }
            // `total` counts all findings and `open` the open ones among them, so `open`
            // may equal `total` and may not be larger.
            if field == "total" {
                let open = value.as_u64().unwrap() + 1;
                lines.push((
                    format!("{open} open findings in `{object}`"),
                    with_field(line, &object, "open", Some(Value::from(open))),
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
        ("v", Value::from(0), LineErrorKind::InvalidData),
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
        Event::StepInvoked(i) => i.work_items.as_ref().map_or(&[][..], WorkItems::as_slice),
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
        let bytes = r.to_line();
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
                LineErrorKind::InvalidData,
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
            Some(LineErrorKind::MalformedLine),
            "a cut end: {:?}", got
        );

        // A cut line is the start of JSON. This text is no JSON at all.
        let got = read_line(wrong.unknown_word.as_bytes(), &log);
        prop_assert_eq!(
            got.as_ref().map_err(classify_line_error).err(),
            Some(LineErrorKind::MalformedLine),
            "no JSON: {:?}", got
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
                    repository_folder_name: format!("{}0", u.repository_folder_name),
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
        let own: Value = serde_json::from_slice(&r.to_line()).unwrap();
        let of_the_other_log = RecordedEvent { event: event_of_the_other_log, ..r };
        // A line that takes only the name of a kind of the other log keeps
        // its own data, which is not the data of that kind. The kind is
        // refused all the same, because the log is checked before the data is
        // read.
        let other: Value = serde_json::from_slice(&of_the_other_log.to_line()).unwrap();
        let renamed = with_field(&own, "", "kind", Some(other["kind"].clone()));
        let got = read_line(renamed.to_string().as_bytes(), &log);
        prop_assert_eq!(
            got.as_ref().map_err(classify_line_error).err(),
            Some(LineErrorKind::KindInWrongLog),
            "{} in {:?}: {:?}", renamed, log, got
        );
        rows.push((log, of_the_other_log, LineErrorKind::KindInWrongLog));
        for (log, r, expected) in rows {
            let got = read_line(&r.to_line(), &log);
            prop_assert_eq!(
                got.as_ref().map_err(classify_line_error).err(),
                Some(expected),
                "{:?} in {:?}: {:?}", r, log, got
            );
        }
    }
}

/// Draws a few parts of a path, among them the ones that `EventFilePath`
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
    fn an_event_file_path_that_is_taken_stays_below_its_folder(
        parts in path_parts(),
        separator in a_separator(),
    ) {
        let text = parts.join(separator);
        let folder = Path::new("folder");
        // The test knows which texts are refused from the parts that it
        // joined, and not from the text. The list below names each part
        // of `path_parts` that makes a path refused.
        let refused = (separator == "\\" && parts.len() > 1)
            || parts.iter().any(|p| matches!(*p, "." | ".." | "" | "C:" | "a:b"));
        match EventFilePath::try_from(text) {
            Ok(p) => {
                prop_assert!(!refused);
                let below = p.resolve_against(folder);
                prop_assert!(below.starts_with(folder));
                prop_assert!(below.components().all(|c| c != std::path::Component::ParentDir));
            }
            Err(_) => prop_assert!(refused),
        }
    }
}

#[test]
fn event_file_path_takes_a_relative_path_and_refuses_the_others() {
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
        assert_eq!(
            EventFilePath::try_from(text.to_owned()).is_ok(),
            taken,
            "{name}"
        );
    }
}

/// Draws a printable ASCII character outside `0-9a-f`. Half of the draws are
/// a neighbour of one of the two ranges or an upper-case `A`.
fn no_hex_character() -> impl Strategy<Value = String> {
    prop_oneof!["[/:`gA]", "[ -/:-`g-~]"]
}

proptest! {
    #[test]
    fn sha256_hex_takes_64_lower_case_hex_characters(
        bytes in prop::collection::vec(any::<u8>(), 0..64),
        at in 0..64usize,
        hex_character in "[0-9a-f]",
        no_hex_character in no_hex_character(),
    ) {
        let digest = Sha256Hex::of(&bytes);
        let text = String::from(digest.clone());
        prop_assert_eq!(text.len(), 64);
        prop_assert_eq!(Sha256Hex::try_from(text.clone()).unwrap(), digest);

        let (before, after) = (&text[..at], &text[at + 1..]);
        let refused = [
            format!("{before}{after}"),
            format!("{hex_character}{text}"),
            format!("{before}{no_hex_character}{after}"),
        ];
        for text in refused {
            prop_assert!(Sha256Hex::try_from(text.clone()).is_err(), "{}", text);
        }
    }

}

/// Returns the event that starts a run of `setup` which another stage led to,
/// with the same two parts of its line as `lines_of_a_run`. No event of
/// `lines_of_a_run` has a `deferred_start`, so only this line shows how its
/// fields are named in the log.
fn line_of_a_run_of_setup() -> (Event, &'static str, &'static str) {
    let started = RunStarted {
        stage: "setup".to_owned(),
        worktree: resolved_path_of("/Users/a/feed"),
        deferred_start: Some(DeferredStart {
            stage: "build".to_owned(),
            options: BTreeMap::from([("work-item".to_owned(), "retry-backoff".to_owned())]),
        }),
    };
    (
        Event::RunStarted(started),
        "run_started",
        concat!(
            r#"{"stage":"setup","worktree":"/Users/a/feed","#,
            r#""deferred_start":{"stage":"build","options":{"work-item":"retry-backoff"}}}"#,
        ),
    )
}

fn work_items_of_each_status_and_one_without() -> WorkItems {
    let work_item = |slug: &str, ticket: Option<&str>, status| WorkItem {
        slug: Slug::try_from(slug.to_owned()).unwrap(),
        ticket: ticket.map(str::to_owned),
        status,
    };
    WorkItems::try_from(vec![
        work_item("a", None, Some(WorkItemStatus::Draft)),
        work_item("b", Some("#116"), Some(WorkItemStatus::Approved)),
        work_item("c", Some("#117"), Some(WorkItemStatus::Reviewed)),
        work_item("d", Some("ABC-12"), Some(WorkItemStatus::Merged)),
        work_item("e", Some("#118"), None),
    ])
    .unwrap()
}

/// Returns a repository state that has each state of a pull request, each state
/// of its checks and each source at least once, and a branch without a pull
/// request.
fn state_with_every_word() -> RepositoryState {
    use ChecksState::{Failed, None as NoCheck, Passed, Pending};
    use PullRequestState::{Closed, Merged, Open};
    let main = || BranchName::parse("main").unwrap();
    let from_session = LookupSource::Session {
        read_error: "no login".to_owned(),
    };
    let pull_requests = [
        ("a", Some((Open, NoCheck)), LookupSource::Katai),
        ("b", Some((Closed, Pending)), LookupSource::Katai),
        ("c", Some((Merged, Passed)), LookupSource::Katai),
        ("d", Some((Open, Failed)), from_session),
        ("e", None, LookupSource::Katai),
    ]
    .map(|(slug, words, source)| {
        let pull_request = words.map(|(state, checks)| PullRequest {
            state,
            checks,
            base_branch: main(),
            merged_at: (state == Merged).then_some(Timestamp::UNIX_EPOCH),
            merge_commit: (state == Merged).then(|| CommitId::try_from("0".repeat(40)).unwrap()),
        });
        let looked_up = PullRequestLookupResult {
            pull_request,
            source,
        };
        (Slug::try_from(slug.to_owned()).unwrap(), looked_up)
    });
    RepositoryState {
        read_at: Timestamp::UNIX_EPOCH,
        pull_requests: Some(BTreeMap::from(pull_requests)),
        default_branch: Some(Ok(Some(main()))),
    }
}

fn state_with_a_failed_read() -> RepositoryState {
    RepositoryState {
        read_at: Timestamp::UNIX_EPOCH,
        pull_requests: None,
        default_branch: Some(Err("git failed".to_owned())),
    }
}

fn change_of_review_a(change: ReviewChange) -> WorkItemReviewChange {
    let work_item = Slug::try_from("a".to_owned()).unwrap();
    WorkItemReviewChange { work_item, change }
}

/// Returns events of each kind of a run, each with two parts of its line
/// written out by hand, which are the kind's name and the object under
/// `data`.
fn lines_of_a_run() -> [(Event, &'static str, &'static str); 5] {
    // The run's id is read from JSON, because code takes a run's id only from
    // the event that started the run.
    let worktree = resolved_path_of("/Users/a/feed");
    let run = serde_json::from_value(Value::from(SECOND_ID)).unwrap();
    let stage = "build".to_owned();
    let values = |name: &str| BTreeMap::from([(name.to_owned(), "retry-backoff".to_owned())]);
    let call = RecordedCall {
        target: "show".to_owned(),
        options: values("work-item"),
    };
    let step = StepInvoked {
        run,
        stage: stage.clone(),
        step: "show".to_owned(),
        call: call.clone(),
        commands_to_itself: Vec::new(),
        run_values: values("work-item"),
        step_values: values("approved"),
        repo_state: None,
        with_frame: true,
        work_items: None,
        brief_status: None,
        lessons_status: None,
        review_change: None,
    };
    let with_a_command_and_work_items = StepInvoked {
        commands_to_itself: vec![call],
        repo_state: Some(state_with_every_word()),
        work_items: Some(work_items_of_each_status_and_one_without()),
        brief_status: Some(BriefStatus::Seeded),
        lessons_status: Some(LessonsStatus::Waiting),
        review_change: Some(change_of_review_a(ReviewChange::Shown)),
        ..step.clone()
    };
    let with_an_empty_list_and_a_failed_read = StepInvoked {
        repo_state: Some(state_with_a_failed_read()),
        work_items: Some(WorkItems::try_from(Vec::new()).unwrap()),
        brief_status: Some(BriefStatus::Planned),
        lessons_status: Some(LessonsStatus::Recorded),
        review_change: Some(change_of_review_a(ReviewChange::ChangesRequested)),
        ..step.clone()
    };
    [
        (
            Event::RunStarted(RunStarted {
                stage: stage.clone(),
                worktree,
                deferred_start: None,
            }),
            "run_started",
            r#"{"stage":"build","worktree":"/Users/a/feed"}"#,
        ),
        (
            step.into(),
            "step_invoked",
            concat!(
                r#"{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","#,
                r#""call":{"target":"show","options":{"work-item":"retry-backoff"}},"#,
                r#""run_values":{"work-item":"retry-backoff"},"step_values":{"approved":"retry-backoff"},"#,
                r#""with_frame":true}"#,
            ),
        ),
        (
            with_a_command_and_work_items.into(),
            "step_invoked",
            concat!(
                r#"{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","#,
                r#""call":{"target":"show","options":{"work-item":"retry-backoff"}},"#,
                r#""commands_to_itself":[{"target":"show","options":{"work-item":"retry-backoff"}}],"#,
                r#""run_values":{"work-item":"retry-backoff"},"step_values":{"approved":"retry-backoff"},"#,
                r#""repo_state":{"read_at":"1970-01-01T00:00:00Z","pull_requests":{"#,
                r#""a":{"pull_request":{"state":"open","checks":"none","base_branch":"main"},"source":"katai"},"#,
                r#""b":{"pull_request":{"state":"closed","checks":"pending","base_branch":"main"},"source":"katai"},"#,
                r#""c":{"pull_request":{"state":"merged","checks":"passed","base_branch":"main","#,
                r#""merged_at":"1970-01-01T00:00:00Z","#,
                r#""merge_commit":"0000000000000000000000000000000000000000"},"source":"katai"},"#,
                r#""d":{"pull_request":{"state":"open","checks":"failed","base_branch":"main"},"source":{"session":{"read_error":"no login"}}},"#,
                r#""e":{"pull_request":null,"source":"katai"}},"default_branch":{"Ok":"main"}},"with_frame":true,"#,
                r#""work_items":[{"slug":"a","status":"draft"},"#,
                r##"{"slug":"b","ticket":"#116","status":"approved"},"##,
                r##"{"slug":"c","ticket":"#117","status":"reviewed"},"##,
                r##"{"slug":"d","ticket":"ABC-12","status":"merged"},{"slug":"e","ticket":"#118"}],"##,
                r#""brief_status":"seeded","lessons_status":"waiting","review_change":{"work_item":"a","change":"shown"}}"#,
            ),
        ),
        (
            with_an_empty_list_and_a_failed_read.into(),
            "step_invoked",
            concat!(
                r#"{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build","step":"show","#,
                r#""call":{"target":"show","options":{"work-item":"retry-backoff"}},"#,
                r#""run_values":{"work-item":"retry-backoff"},"step_values":{"approved":"retry-backoff"},"#,
                r#""repo_state":{"read_at":"1970-01-01T00:00:00Z","default_branch":{"Err":"git failed"}},"with_frame":true,"work_items":[],"#,
                r#""brief_status":"planned","lessons_status":"recorded","review_change":{"work_item":"a","change":"changes_requested"}}"#,
            ),
        ),
        (
            Event::RunEnded(RunEnded { run, stage }),
            "run_ended",
            r#"{"run":"0193a1e0-7b1d-7000-8000-000000000002","stage":"build"}"#,
        ),
    ]
}

/// Returns an event of each kind about the holder or the lifecycle of a unit,
/// each with the name of its kind and the object under `data`, both written
/// out by hand.
fn lines_of_a_unit() -> [(Event, &'static str, &'static str); 5] {
    let holder = AgentSessionKey {
        name: "claude-code".to_owned(),
        session: "32a20500".to_owned(),
    };
    [
        (
            Event::WorkUnitAcquired(WorkUnitAcquired {
                holder: holder.clone(),
            }),
            "work_unit_acquired",
            r#"{"holder":{"name":"claude-code","session":"32a20500"}}"#,
        ),
        (
            Event::WorkUnitReleased(WorkUnitReleased { holder }),
            "work_unit_released",
            r#"{"holder":{"name":"claude-code","session":"32a20500"}}"#,
        ),
        (WorkUnitArchived {}.into(), "work_unit_archived", "{}"),
        (WorkUnitRestored {}.into(), "work_unit_restored", "{}"),
        (WorkUnitFinished {}.into(), "work_unit_finished", "{}"),
    ]
}

/// Returns an event for each thing that can happen to a work item outside a
/// step, each with the name of its kind and the object under `data`, both written
/// out by hand. A push is there with counts of findings and without.
fn lines_of_what_happened_to_a_work_item() -> [(Event, &'static str, &'static str); 5] {
    let commit = CommitId::try_from("9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00".to_owned()).unwrap();
    let counts =
        |total: u32, open: u32| CheckFindingCounts::from_open_and_closed(open, total - open);
    let pushed = |findings| WorkItemActivity::Pushed {
        commit: commit.clone(),
        findings,
    };
    [
        (
            WorkItemActivity::Started {
                commit: commit.clone(),
            },
            r#"{"work_item":"retry-backoff","activity":{"started":{"commit":"9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00"}}}"#,
        ),
        (
            WorkItemActivity::ChecksPrepared {
                commit: commit.clone(),
                findings: counts(21, 5),
            },
            concat!(
                r#"{"work_item":"retry-backoff","activity":{"checks_prepared":"#,
                r#"{"commit":"9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00","findings":{"total":21,"open":5}}}}"#,
            ),
        ),
        (
            WorkItemActivity::CheckAnswerSubmitted {
                commit: commit.clone(),
                check: Slug::try_from("cold-read".to_owned()).unwrap(),
                findings: counts(21, 4),
            },
            concat!(
                r#"{"work_item":"retry-backoff","activity":{"check_answer_submitted":"#,
                r#"{"commit":"9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00","check":"cold-read","findings":{"total":21,"open":4}}}}"#,
            ),
        ),
        (
            pushed(Some(counts(21, 0))),
            concat!(
                r#"{"work_item":"retry-backoff","activity":{"pushed":"#,
                r#"{"commit":"9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00","findings":{"total":21,"open":0}}}}"#,
            ),
        ),
        (
            pushed(None),
            r#"{"work_item":"retry-backoff","activity":{"pushed":{"commit":"9e01d4a0c1b2d3e4f5061728394a5b6c7d8e9f00"}}}"#,
        ),
    ]
    .map(|(activity, data)| {
        let work_item = Slug::try_from("retry-backoff".to_owned()).unwrap();
        let recorded = WorkItemActivityRecorded { work_item, activity };
        (recorded.into(), "work_item_activity_recorded", data)
    })
}

/// Returns three corrections: of the brief, of the lessons and of a work item. Each
/// has the name of its kind and the object under `data` beside it, both written out
/// by hand. One of them finishes the unit, one reopens it, and one does neither.
fn lines_of_a_correction() -> [(Event, &'static str, &'static str); 3] {
    let approved = StatusCorrection::WorkItem {
        work_item: Slug::try_from("retry-backoff".to_owned()).unwrap(),
        status: WorkItemStatus::Approved,
    };
    [
        (
            StatusCorrection::Brief(BriefStatus::Planned),
            None,
            r#"{"correction":{"brief":"planned"}}"#,
        ),
        (
            StatusCorrection::Lessons(LessonsStatus::Recorded),
            Some(LifecycleChange::Finished),
            r#"{"correction":{"lessons":"recorded"},"lifecycle_change":"finished"}"#,
        ),
        (
            approved,
            Some(LifecycleChange::Reopened),
            concat!(
                r#"{"correction":{"work_item":{"work_item":"retry-backoff","status":"approved"}},"#,
                r#""lifecycle_change":"reopened"}"#,
            ),
        ),
    ]
    .map(|(correction, lifecycle_change, data)| {
        let corrected = StatusCorrected {
            correction,
            lifecycle_change,
        };
        (corrected.into(), "status_corrected", data)
    })
}

/// Returns events of each kind of a unit's log but the start of the unit, each
/// with the name of its kind and the object under `data`.
fn lines_of_the_other_kinds() -> impl Iterator<Item = (Event, &'static str, &'static str)> {
    lines_of_a_run()
        .into_iter()
        .chain([line_of_a_run_of_setup()])
        .chain(lines_of_a_unit())
        .chain(lines_of_what_happened_to_a_work_item())
        .chain(lines_of_a_correction())
}

#[test]
fn a_line_is_written_with_the_names_that_the_record_shows() {
    // This test is an example, because a round trip reads a renamed field or
    // word back as it wrote it, and only a written-out line shows the stored
    // names. The record is ADR-5, which names the kinds and the efforts and
    // says what each kind carries.
    let agent = AgentSession::new("claude-code".to_owned(), "32a20500".to_owned());
    // This event has a session without a version, a model or an effort, and
    // nothing else that a line can leave out.
    let seen = RecordedEvent {
        id: id(FIRST_ID),
        at: "2026-12-08T10:41:07Z".parse().unwrap(),
        meta: Meta {
            work_unit: None,
            agent: Some(agent.clone()),
            working_folder: None,
            cause: None,
            katai_version: "0.0.0".to_owned(),
        },
        files: Vec::new(),
        event: Event::RepositorySeen(RepositorySeen {
            folder_name: "feed-518cce".to_owned(),
            main_worktree: worktree_path_of("/Users/a/feed"),
        }),
    };
    let seen_line = concat!(
        r#"{"id":"0193a1e0-7b1c-7000-8000-000000000001","at":"2026-12-08T10:41:07Z","#,
        r#""kind":"repository_seen","v":1,"#,
        r#""meta":{"agent":{"name":"claude-code","session":"32a20500"},"katai_version":"0.0.0"},"#,
        r#""data":{"folder_name":"feed-518cce","main_worktree":"/Users/a/feed"}}"#,
        "\n",
    );
    // The owner's reply on the web has no session, and its line has no
    // `agent`.
    let without_a_session = RecordedEvent {
        meta: Meta {
            agent: None,
            ..seen.meta.clone()
        },
        ..seen.clone()
    };
    let line_without_a_session = seen_line.replace(
        r#""agent":{"name":"claude-code","session":"32a20500"},"#,
        "",
    );

    // Each other event has every part that a line can have.
    let with_every_part = |effort, event| RecordedEvent {
        meta: Meta {
            work_unit: Some(work_unit_of_feed(41)),
            agent: Some(AgentSession {
                version: Some("2.1.345".to_owned()),
                model: Some("a-model".to_owned()),
                effort: Some(effort),
                ..agent.clone()
            }),
            working_folder: Some(resolved_path_of("/Users/a/feed")),
            cause: Some(Cause {
                causation: id(SECOND_ID),
                correlation: id(THIRD_ID),
            }),
            ..seen.meta.clone()
        },
        files: vec![FileRef {
            path: EventFilePath::try_from("messages/a.md".to_owned()).unwrap(),
            size: 3,
            sha256: Sha256Hex::of(b"abc"),
        }],
        event,
        ..seen.clone()
    };
    // Each row puts its own text in the place of `KIND`, `EFFORT` and `DATA`.
    // The digest is the published SHA-256 of `abc` (FIPS 180-2, appendix
    // B.1). The event takes its digest from `Sha256Hex::of`, because no other
    // test compares that function with a published value.
    let line_with_every_part = concat!(
        r#"{"id":"0193a1e0-7b1c-7000-8000-000000000001","at":"2026-12-08T10:41:07Z","#,
        r#""kind":"KIND","v":1,"#,
        r#""meta":{"work_unit":{"repository_folder_name":"feed-518cce","number":41},"#,
        r#""agent":{"name":"claude-code","session":"32a20500","version":"2.1.345","model":"a-model","effort":"EFFORT"},"#,
        r#""working_folder":"/Users/a/feed","#,
        r#""cause":{"causation":"0193a1e0-7b1d-7000-8000-000000000002","correlation":"0193a1e0-7b1e-7000-8000-000000000003"},"#,
        r#""katai_version":"0.0.0"},"#,
        r#""files":[{"path":"messages/a.md","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}],"#,
        r#""data":DATA}"#,
        "\n",
    );
    let efforts = [
        (Effort::None, "none"),
        (Effort::Minimal, "minimal"),
        (Effort::Low, "low"),
        (Effort::Medium, "medium"),
        (Effort::High, "high"),
        (Effort::XHigh, "xhigh"),
        (Effort::Max, "max"),
    ]
    .map(|e| (e, (WorkUnitStarted {}.into(), "work_unit_started", "{}")));
    let other_kinds = lines_of_the_other_kinds().map(|l| ((Effort::High, "high"), l));
    let rows = efforts.into_iter().chain(other_kinds);
    let rows = rows.map(|((effort, word), (event, kind, data))| {
        let line = line_with_every_part
            .replace("KIND", kind)
            .replace("EFFORT", word)
            .replace("DATA", data);
        (with_every_part(effort, event), line)
    });
    let with_parts_left_out = [
        (seen.clone(), seen_line.to_owned()),
        (without_a_session, line_without_a_session),
    ];
    for (r, line) in with_parts_left_out.into_iter().chain(rows) {
        assert_eq!(String::from_utf8(r.to_line()).unwrap(), line);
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
    let path = fixture_path("three-versions-of-a-test-kind.jsonl");
    let text = std::fs::read_to_string(path).unwrap();
    // `tally` is no case of the closed list of kinds, so the test reads the
    // form of each line and calls the upcaster itself, where the read of a
    // line of a real kind would call it.
    let got: Vec<Tally> = text
        .lines()
        .map(|line| {
            let l: LineIn = serde_json::from_str(line).unwrap();
            upcast::<Tally>(TALLY, l.v, l.data).unwrap()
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
        prop_assert_eq!(upcast::<Tally>(TALLY, 1, v1.clone()).unwrap(), unlabelled);
        prop_assert_eq!(upcast::<Tally>(TALLY, 2, v2.clone()).unwrap(), labelled());
        prop_assert_eq!(upcast::<Tally>(TALLY, 3, v3).unwrap(), labelled());
        // Each refusal carries the version that the line named.
        let refused_newer = upcast::<Tally>(TALLY, newer, v2.clone()).unwrap_err();
        prop_assert!(
            matches!(&refused_newer, LineError::NewerVersion { version, .. } if *version == newer),
            "{:?}",
            refused_newer
        );
        // Version 0 is the only version below the first. The line holds the
        // data of version 1, so a read that took version 0 for the first
        // version would give a `Tally`.
        let refused_below = upcast::<Tally>(TALLY, 0, v1).unwrap_err();
        prop_assert!(
            matches!(&refused_below, LineError::InvalidData { version: 0, .. }),
            "{:?}",
            refused_below
        );
        // The data of version 2 has no `total`, so it is not the data of
        // version 3.
        let refused_data = upcast::<Tally>(TALLY, 3, v2).unwrap_err();
        prop_assert!(
            matches!(&refused_data, LineError::InvalidData { version: 3, .. }),
            "{:?}",
            refused_data
        );
    }
}
