//! The tests of the state. A test of the fold of a log runs on values. A
//! test of a start, which is a call of `load_logs`, runs on real files in a
//! temporary data folder. The tests of `src/running.rs` use the generators
//! and the helpers on the disk too, and those of `src/artifacts.rs` use
//! `without_permissions`.

use super::*;
use crate::event::tests::{
    FOLDER_PATH_PATTERN, a_recorded, a_resolved_path, a_work_unit_key, checkout_path_of,
    drawn_brief_status, drawn_lessons_status, drawn_root_event, drawn_run_ended,
    drawn_step_invoked, drawn_work_item_status, drawn_work_unit_started, work_unit_of_feed,
};
use crate::event::{FilePath, FileRef, Meta, RunEnded, RunStarted, Sha256Hex, WorkUnitStarted};
use crate::folders::work_unit_folder;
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
/// How many times a drawn repository is seen at most. The first time
/// counts.
const MAX_SEEN: usize = 3;
/// How many units a drawn state has at most.
pub(crate) const MAX_WORK_UNITS: usize = 6;
/// How many positions the drawn order of the events has at most. An order
/// with fewer positions than events is used again from its start.
pub(crate) const MAX_PICKS: usize = 32;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
pub(crate) const CASES_ON_DISK: u32 = 32;
/// A drawn unit number stays below this, which leaves room for the next
/// number.
const MAX_WORK_UNIT_NUMBER: u32 = 1_000_000;
/// The start of a line that a crash interrupted.
pub(crate) const HALF_A_LINE: &[u8] = b"{\"id\":\"01a2553e-29b8";

/// Draws the main checkout's path `path`, which has no letter outside
/// ASCII, with the case of each letter drawn.
pub(crate) fn a_spelling_of(path: String) -> impl Strategy<Value = MainCheckoutPath> {
    prop::collection::vec(any::<bool>(), path.len()).prop_map(move |upper| {
        let spelled: String = path
            .chars()
            .zip(upper)
            .map(|(c, u)| if u { c.to_ascii_uppercase() } else { c })
            .collect();
        checkout_path_of(&spelled)
    })
}

/// Draws a repository seen at `path` in a drawn case, as a recorded event
/// of the root log. The name of the repository's folder is drawn too, so
/// the events of one path differ in it.
fn a_repository_seen_at(path: String) -> impl Strategy<Value = RecordedEvent> {
    let recorded = a_recorded(&RootLog, drawn_root_event());
    (recorded, a_spelling_of(path)).prop_map(|(mut r, checkout)| {
        // `drawn_root_event` draws a path of its own, and the events of one
        // stream have to name one main checkout.
        match &mut r.event {
            Event::RepositorySeen(seen) => seen.checkout = checkout,
            Event::WorkUnitStarted(_)
            | Event::RunStarted(_)
            | Event::StepInvoked(_)
            | Event::RunEnded(_) => unreachable!("a root event is no event of a unit's log"),
        }
        r
    })
}

/// Draws a few different paths of main checkouts, in lower case.
pub(crate) fn drawn_paths(
    count: impl Into<prop::collection::SizeRange>,
) -> impl Strategy<Value = BTreeSet<String>> {
    prop::collection::btree_set(FOLDER_PATH_PATTERN, count)
}

/// Draws the events of a few repositories, one stream per main checkout in
/// the order of its events.
pub(crate) fn drawn_repository_streams() -> impl Strategy<Value = Vec<Vec<RecordedEvent>>> {
    drawn_paths(0..=MAX_REPOSITORIES).prop_flat_map(|paths| {
        paths
            .into_iter()
            .map(|p| prop::collection::vec(a_repository_seen_at(p), 1..=MAX_SEEN))
            .collect::<Vec<_>>()
    })
}

/// Draws a `WorkUnitStarted` event of the unit `u` that names no file, so that a
/// start finds no file missing.
fn a_work_unit_started_of(u: WorkUnitKey) -> impl Strategy<Value = RecordedEvent> {
    let started = drawn_work_unit_started().prop_map(Event::from);
    a_recorded(&WorkUnitLog(u), started).prop_map(|mut r| {
        r.files.clear();
        r
    })
}

/// Draws the events of a few units, one stream per unit: a `WorkUnitStarted`
/// event, and for some units more such events after it, up to
/// `most_started` in all.
pub(crate) fn drawn_work_unit_streams(
    most_started: usize,
) -> impl Strategy<Value = Vec<Vec<RecordedEvent>>> {
    prop::collection::btree_set(a_work_unit_key(), 0..=MAX_WORK_UNITS).prop_flat_map(move |keys| {
        keys.into_iter()
            .map(|k| prop::collection::vec(a_work_unit_started_of(k), 1..=most_started))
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

/// Returns `s` sorted by path. The drawn order of the events decides the
/// order of a state's list, so two lists are compared sorted.
pub(crate) fn sorted_by_path(mut s: Repositories) -> Repositories {
    s.sort_by(|a, b| a.checkout.as_path().cmp(b.checkout.as_path()));
    s
}

/// Returns the repository that the first event of `stream`, the events of
/// one main checkout, names.
pub(crate) fn first_seen(stream: &[RecordedEvent]) -> Repository {
    match &stream[0].event {
        Event::RepositorySeen(r) => Repository {
            folder_name: r.repository.clone(),
            checkout: r.checkout.clone(),
        },
        Event::WorkUnitStarted(_)
        | Event::RunStarted(_)
        | Event::StepInvoked(_)
        | Event::RunEnded(_) => unreachable!("a stream of a checkout holds only repositories seen"),
    }
}

/// Returns the repositories that the root log's state holds after the
/// streams of events, sorted by path: the first event of each stream counts.
pub(crate) fn repositories_of(streams: &[Vec<RecordedEvent>]) -> Repositories {
    sorted_by_path(streams.iter().map(|s| first_seen(s)).collect())
}

/// Returns the units that the streams of events start, each with the id
/// of the first event of its stream.
pub(crate) fn work_units_of(
    streams: &[Vec<RecordedEvent>],
) -> BTreeMap<WorkUnitKey, Option<EventId>> {
    streams
        .iter()
        .filter_map(|stream| {
            let first = stream.first()?;
            Some((first.meta.work_unit.clone()?, Some(first.id)))
        })
        .collect()
}

/// Returns, for each unit of the loaded logs `l`, the id of the event
/// that started it, or `None` for a damaged unit, whose error has no
/// equality. A start keeps a loaded unit only where an event started
/// it, so `None` names a damaged unit alone.
pub(crate) fn started_ids(l: &LoadedLogs) -> BTreeMap<WorkUnitKey, Option<EventId>> {
    l.work_units
        .iter()
        .map(|(u, loaded)| {
            let state = loaded.as_ref().ok().and_then(|log| log.state.as_ref());
            (u.clone(), state.map(|s| s.start_event_id))
        })
        .collect()
}

proptest! {
    #[test]
    fn each_log_folds_its_events_and_answers_its_queries(
        repositories in drawn_repository_streams(),
        work_units in drawn_work_unit_streams(2),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test knows each log's state from the streams that it drew.
        // The root log's events come in a drawn order, and each unit's
        // events fold into a state of their own. It runs on values, so it
        // draws proptest's full count of cases, where the drawn test of the
        // running logs runs only `CASES_ON_DISK` cases on the disk.
        let expected_repositories = repositories_of(&repositories);
        let expected_work_units = work_units_of(&work_units);

        let root = interleaved(repositories, &picks)
            .iter()
            .fold(Repositories::new(), RootLog::apply);
        for r in &expected_repositories {
            // The case of each stored path is drawn, so nearly every query
            // spells its path in another case than the state does.
            let path = r.checkout.as_path().to_str().unwrap().to_uppercase();
            let query = RootQuery::RepositoryAt(checkout_path_of(&path));
            let answer = RootLog::answer(&root, &query);
            prop_assert_eq!(answer.as_ref(), Some(r));
        }
        // A drawn path has no digit, so no repository has this one.
        let unknown = RootQuery::RepositoryAt(checkout_path_of("/0"));
        prop_assert_eq!(RootLog::answer(&root, &unknown), None);
        prop_assert_eq!(sorted_by_path(root), expected_repositories);

        for stream in &work_units {
            let u = stream[0].meta.work_unit.clone().unwrap();
            let state = stream.iter().fold(None, WorkUnitLog::apply);
            let answer = WorkUnitLog::answer(&state, &WorkUnitQuery::Started);
            // A stream may hold two `WorkUnitStarted` events, and `work_units_of` takes
            // the first one's id, so the check also shows that the second
            // leaves the id as it was.
            prop_assert_eq!(answer.map(|s| s.start_event_id), expected_work_units[&u]);
        }
    }
}

/// How many runs a drawn unit has at most. This bound and the one below
/// it are small, so that a case on real files stays fast.
const MAX_RUNS: usize = 4;
/// How many steps a drawn run has at most before its end, and as many
/// after it.
const MAX_STEPS: usize = 3;
/// The names of the stages of the drawn runs. Two names make runs of one
/// stage likely.
pub(crate) const RUN_STAGES: [&str; 2] = ["plan", "build"];

/// A drawn run without its id, which is the id of the recorded event of
/// its start. `steps_after_end` is empty for a run that does not end.
#[derive(Clone, Debug)]
pub(crate) struct DrawnRun {
    pub started: RunStarted,
    steps: Vec<StepInvoked>,
    ended: bool,
    steps_after_end: Vec<StepInvoked>,
}

impl DrawnRun {
    /// Returns step `s` as a step of this run, whose id is `id`.
    fn step_of(&self, id: RunId, s: &StepInvoked) -> StepInvoked {
        StepInvoked {
            run: id,
            stage: self.started.stage.clone(),
            ..s.clone()
        }
    }

    /// Returns the events that follow the start of the run, whose id is
    /// `id`, in their order: its steps, its end where it ends, and the
    /// steps after its end.
    pub(crate) fn events_after_start(&self, id: RunId) -> Vec<Event> {
        let steps = |all: &[StepInvoked]| {
            all.iter()
                .map(|s| Event::from(self.step_of(id, s)))
                .collect::<Vec<_>>()
        };
        let end = self.ended.then(|| {
            Event::from(RunEnded {
                run: id,
                stage: self.started.stage.clone(),
            })
        });
        [
            steps(&self.steps),
            end.into_iter().collect(),
            steps(&self.steps_after_end),
        ]
        .concat()
    }

    /// Returns the run that the state holds once every event of this run
    /// is applied, where `id` is the run's id. The last drawn step is the
    /// step that the run is at, also where it comes after the run's end.
    pub(crate) fn run(&self, id: RunId) -> Run {
        let last = self.steps_after_end.last().or(self.steps.last());
        Run {
            id,
            stage: self.started.stage.clone(),
            checkout: self.started.checkout.clone(),
            current_step: last.map(|s| self.step_of(id, s)),
            ended: self.ended,
        }
    }
}

/// Draws a few runs of the two stage names, each with its steps, whether
/// it ends and, where it ends, a few steps after its end.
pub(crate) fn drawn_runs() -> impl Strategy<Value = Vec<DrawnRun>> {
    let steps = || prop::collection::vec(drawn_step_invoked(), 0..=MAX_STEPS);
    let run = (
        proptest::sample::select(&RUN_STAGES[..]),
        a_resolved_path(),
        steps(),
        any::<bool>(),
        steps(),
    )
        .prop_map(|(stage, checkout, steps, ended, after)| DrawnRun {
            started: RunStarted {
                stage: stage.to_owned(),
                checkout,
            },
            steps,
            ended,
            steps_after_end: if ended { after } else { Vec::new() },
        });
    prop::collection::vec(run, 0..=MAX_RUNS)
}

/// Draws a few events of steps and ends, each of which names a run by a
/// drawn id, so that no event of a log started that run.
fn drawn_events_of_no_run() -> impl Strategy<Value = Vec<Event>> {
    prop::collection::vec(
        prop_oneof![
            drawn_step_invoked().prop_map(Event::from),
            drawn_run_ended().prop_map(Event::from),
        ],
        // A few such events are enough, and the bound of a run's steps
        // serves as "a few".
        0..=MAX_STEPS,
    )
}

/// Returns `e` as a recorded event of the unit `u`. Its id is new, because
/// `a_work_unit_started` makes an id at each call.
fn recorded_of(u: &WorkUnitKey, e: Event) -> RecordedEvent {
    RecordedEvent {
        event: e,
        ..a_work_unit_started(u, Vec::new())
    }
}

proptest! {
    #[test]
    fn work_unit_log_folds_its_runs_and_finds_the_unfinished_ones(
        runs in drawn_runs(),
        strays in drawn_events_of_no_run(),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test folds one unit's log of drawn runs and checks the runs
        // of the state, the answer on the unfinished run of a stage, and the
        // run that the unit's summary shows.
        //
        // 1. We mix the events of the drawn runs with events that name a
        //    run which no event started. Those must change nothing, so the
        //    expected runs are built from the drawn runs alone. Each event
        //    that names no started run also names a copy of an artifact,
        //    and no event of a drawn run does.
        // 2. We fold the unit's start and the mix. The state holds no
        //    artifact after any event. At the end it holds the expected
        //    runs in the order of their starts.
        // 3. We apply a second start of the unit, which changes nothing.
        // 4. We ask for the unfinished run of each stage and for the unit's
        //    summary, and check both against the expected runs.
        // 5. We fold the mix without the unit's start, which gives no
        //    unit.
        let u = work_unit_of_feed(1);

        // 1. mix the events
        // Each run is one stream, which begins with the run's start, and
        // the events of no run are one more. The mix keeps the order
        // inside a stream.
        let mut expected_by_id = BTreeMap::new();
        // A file two or more names below `versions/` counts as a copy of the
        // artifact that its folder is named after, here `a.md`. The name of
        // the copy, which katai makes from an id, can be any.
        let copy = FileRef {
            path: FilePath::try_from("versions/a.md/b.md".to_owned()).unwrap(),
            size: 0,
            sha256: Sha256Hex::of(b""),
        };
        let stray_of = |e| RecordedEvent { files: vec![copy.clone()], ..recorded_of(&u, e) };
        let mut streams = vec![strays.into_iter().map(stray_of).collect::<Vec<_>>()];
        for r in &runs {
            let started = recorded_of(&u, r.started.clone().into());
            let id = RunId::started_by(&started).expect("the event starts a run");
            expected_by_id.insert(started.id, r.run(id));
            let after = r.events_after_start(id);
            streams.push(
                std::iter::once(started)
                    .chain(after.into_iter().map(|e| recorded_of(&u, e)))
                    .collect(),
            );
        }
        let mixed = interleaved(streams, &picks);
        // The test knows each run from what it drew, and the order of the
        // runs from the order of their starts in the mixed list.
        let expected: Vec<Run> = mixed
            .iter()
            .filter_map(|e| expected_by_id.get(&e.id).cloned())
            .collect();

        // 2. fold the log
        let start = a_work_unit_started(&u, Vec::new());
        // The artifacts are checked after each event, because a later step
        // of a drawn run would clear what a stray event had left.
        let mut unit = WorkUnitLog::apply(None, &start).expect("the first event starts the unit");
        for e in &mixed {
            unit = WorkUnitLog::apply(Some(unit), e).expect("no event ends the unit");
            prop_assert!(unit.artifact_manifest.is_empty());
        }
        prop_assert_eq!(&unit.runs, &expected);

        // 3. start the unit again
        let again = WorkUnitLog::apply(Some(unit.clone()), &a_work_unit_started(&u, Vec::new()));
        prop_assert_eq!(again.as_ref(), Some(&unit));

        // 4. ask for the unfinished runs
        // The test does not search for the expected run, because that
        // search would be the code under test again. It checks what holds
        // of each answer.
        for stage in RUN_STAGES {
            let unended_of_stage = |r: &Run| r.stage == stage && !r.ended;
            match unit.unfinished_run(stage) {
                // A run that is given is an unended run of the stage, and no
                // run of the stage that started after it is unended.
                Some(given) => {
                    prop_assert!(unended_of_stage(given), "{given:?}");
                    let at = expected.iter().position(|r| r.id == given.id);
                    let at = at.expect("the given run is one of the unit's runs");
                    prop_assert!(!expected[at + 1..].iter().any(unended_of_stage));
                }
                None => prop_assert!(!expected.iter().any(unended_of_stage)),
            }
        }
        match unit.summary().unfinished_run {
            // The stage and the step are those of an unended run, and each
            // run that started after it ended.
            Some(shown) => {
                let is_shown = |r: &Run| {
                    let step = r.current_step.as_ref().map(|s| &s.step);
                    !r.ended && r.stage == shown.stage && step == shown.current_step.as_ref()
                };
                let is_last_unended = |at: usize| expected[at + 1..].iter().all(|r| r.ended);
                let mut runs = expected.iter().enumerate();
                prop_assert!(runs.any(|(at, r)| is_shown(r) && is_last_unended(at)), "{shown:?}");
            }
            None => prop_assert!(expected.iter().all(|r| r.ended)),
        }

        // 5. fold the mix without the unit's start
        prop_assert_eq!(mixed.iter().fold(None, WorkUnitLog::apply), None);
    }
}

/// How many steps a drawn history has at most. This bound and the next one
/// are picked and not measured.
const MAX_HISTORY_STEPS: usize = 12;
/// How many values a drawn row of spans has at most.
const MAX_SPANS: usize = 4;
/// How many steps lie at most from the start of a span to the start of the
/// next one. With this bound, every span of a row that starts at the first
/// step starts within the longest history.
const MAX_SPAN_STEPS: usize = MAX_HISTORY_STEPS / MAX_SPANS;
/// The position of the first step of a history.
const FIRST_STEP: usize = 0;
/// The slugs of the drawn work items, one each.
const WORK_ITEM_SLUGS: [&str; 4] = ["a", "b", "c", "d"];

/// The values that something has over the steps of a history. Each comes
/// with the position of the first step that it holds at, and holds until
/// the next one. Two neighbours differ.
type Spans<T> = Vec<(usize, T)>;

/// Draws a row of spans whose first value holds from one of the steps 0 to
/// `latest_start` on.
fn drawn_spans<T: Clone + fmt::Debug + PartialEq>(
    value: impl Strategy<Value = T>,
    latest_start: usize,
) -> impl Strategy<Value = Spans<T>> {
    (
        0..=latest_start,
        prop::collection::vec((value, 1..=MAX_SPAN_STEPS), 1..=MAX_SPANS),
    )
        .prop_map(|(first, mut drawn)| {
            drawn.dedup_by(|later, earlier| later.0 == earlier.0);
            // Each drawn value comes with a number of steps. The scan turns
            // these numbers into the step that each span starts at.
            drawn
                .into_iter()
                .scan(first, |next, (value, steps)| {
                    let start = *next;
                    *next += steps;
                    Some((start, value))
                })
                .collect()
        })
}

/// Returns the value that `spans` has at `step`, or `None` before the
/// first.
fn value_at<T>(spans: &Spans<T>, step: usize) -> Option<&T> {
    spans
        .iter()
        .rev()
        .find(|(start, _)| *start <= step)
        .map(|(_, value)| value)
}

/// How a step's list shows a work item.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Listing {
    LeftOut,
    WithoutStatus,
    With(WorkItemStatus),
}

/// A drawn work item: how each step lists it, and the ticket that it has at
/// each step, where it has one.
#[derive(Clone, Debug)]
struct DrawnWorkItem {
    listings: Spans<Listing>,
    tickets: Spans<Option<String>>,
}

/// What a drawn history has for one step beside the unit's work items and
/// statuses.
#[derive(Clone, Debug)]
struct DrawnStep {
    /// Whether the step carries the list also where nothing about the work
    /// items changed.
    repeats_list: bool,
    /// Whether the step carries the statuses of the brief and of the
    /// lessons also where they did not change.
    repeats_statuses: bool,
    /// Whether the step belongs to the second run, where that run has
    /// started. The step may also come after the end of that run.
    in_second_run: bool,
    /// A step of a run that the unit does not have, which comes before this
    /// one and may carry a list and statuses. The state has to ignore it.
    stray: Option<StepInvoked>,
}

/// The history of a unit, from which a test builds the events. It says
/// what holds at each step, so that a test knows the expected state
/// without the fold.
#[derive(Clone, Debug)]
struct DrawnHistory {
    brief: Spans<BriefStatus>,
    lessons: Spans<LessonsStatus>,
    /// The work items, each with the slug at its position in
    /// `WORK_ITEM_SLUGS`.
    work_items: Vec<DrawnWorkItem>,
    /// The landing order, as positions in `WORK_ITEM_SLUGS`.
    order: Spans<Vec<usize>>,
    steps: Vec<DrawnStep>,
    /// The step that the second run starts before, picked from all steps,
    /// and the step that it ends after, picked from that step and the later
    /// ones.
    second_run: (Index, Index),
}

/// Returns the slug at position `i` of `WORK_ITEM_SLUGS`.
fn work_item_slug(i: usize) -> Slug {
    Slug::try_from(WORK_ITEM_SLUGS[i].to_owned()).unwrap()
}

impl DrawnHistory {
    /// Returns the drawn work items that the list of `step` names, in its
    /// order, each with its position in `WORK_ITEM_SLUGS`, its ticket and
    /// its status.
    fn list_at(&self, step: usize) -> Vec<(usize, WorkItem)> {
        let order = value_at(&self.order, step).expect("the first order holds from step 0");
        order
            .iter()
            .filter_map(|i| {
                // The order names every slug, and the history may have
                // fewer work items.
                let w = self.work_items.get(*i)?;
                let listing = value_at(&w.listings, step);
                let ticket = value_at(&w.tickets, step);
                let status = match listing.expect("the first listing holds from step 0") {
                    Listing::LeftOut => return None,
                    Listing::WithoutStatus => None,
                    Listing::With(s) => Some(*s),
                };
                let item = WorkItem {
                    slug: work_item_slug(*i),
                    ticket: ticket.expect("the first ticket holds from step 0").clone(),
                    status,
                };
                Some((*i, item))
            })
            .collect()
    }

    /// Returns the event of `step` as a step of the run `run`. It carries
    /// what the step changed about the unit, and also what it left as it
    /// was where the drawn step repeats that.
    fn step_at(&self, step: usize, run: RunId) -> StepInvoked {
        let drawn = &self.steps[step];
        let list = |n| {
            self.list_at(n)
                .into_iter()
                .map(|(_, w)| w)
                .collect::<Vec<_>>()
        };
        // Before the first step the unit has no work item.
        let before = step.checked_sub(1).map_or_else(Vec::new, list);
        let list = list(step);
        let list_is_given = drawn.repeats_list || list != before;
        StepInvoked {
            run,
            stage: RUN_STAGES[0].to_owned(),
            step: "show".to_owned(),
            run_values: BTreeMap::new(),
            step_values: BTreeMap::new(),
            with_frame: false,
            work_items: list_is_given.then(|| WorkItems::try_from(list).unwrap()),
            brief_status: status_given_at(&self.brief, step, drawn.repeats_statuses),
            lessons_status: status_given_at(&self.lessons, step, drawn.repeats_statuses),
        }
    }

    /// Returns the events of the history in the log of the unit `u`, and
    /// the time of the event of each step.
    fn events(&self, u: &WorkUnitKey) -> (Vec<RecordedEvent>, Vec<Timestamp>) {
        let start: Timestamp = "2026-12-08T10:41:07Z".parse().unwrap();
        let mut events: Vec<RecordedEvent> = Vec::new();
        // The event at position n happens n seconds after the first, so a
        // time names its event.
        let mut record = |e: Event| {
            let seconds = i64::try_from(events.len()).unwrap();
            let r = RecordedEvent {
                at: start + jiff::SignedDuration::from_secs(seconds),
                ..recorded_of(u, e)
            };
            events.push(r.clone());
            r
        };
        // Both runs are of one stage, so only the id in a step's event tells
        // them apart.
        let run_started = || {
            Event::from(RunStarted {
                stage: RUN_STAGES[0].to_owned(),
                // The path is read from JSON, because `resolve_folder` needs
                // a folder that exists.
                checkout: serde_json::from_value("/a".into()).unwrap(),
            })
        };

        record(WorkUnitStarted {}.into());
        let first_run = RunId::started_by(&record(run_started())).unwrap();
        let mut second_run = None;
        // The first run starts before every step and does not end. The second
        // one starts and ends around the steps that `second_run` picks, so
        // steps of two runs, and steps of an ended run, change the same unit.
        let opens_at = self.second_run.0.index(self.steps.len());
        let ends_at = opens_at + self.second_run.1.index(self.steps.len() - opens_at);
        let mut times = Vec::new();
        for (n, drawn) in self.steps.iter().enumerate() {
            if n == opens_at {
                second_run = RunId::started_by(&record(run_started()));
            }
            if let Some(stray) = &drawn.stray {
                record(stray.clone().into());
            }
            let run = second_run
                .filter(|_| drawn.in_second_run)
                .unwrap_or(first_run);
            times.push(record(self.step_at(n, run).into()).at);
            if n == ends_at {
                record(
                    RunEnded {
                        run: second_run.expect("the second run ends at or after its start"),
                        stage: RUN_STAGES[0].to_owned(),
                    }
                    .into(),
                );
            }
        }
        (events, times)
    }
}

/// Returns the status of `spans` that the event of `step` carries: one that
/// starts there, and with `repeats` also one that already held.
fn status_given_at<S: Copy>(spans: &Spans<S>, step: usize, repeats: bool) -> Option<S> {
    let starts = spans.iter().any(|(start, _)| *start == step);
    value_at(spans, step).copied().filter(|_| starts || repeats)
}

/// Returns the status of each span with the time of the step that the span
/// starts at. `times` holds the time of each step, and a span that starts
/// after the last step is left out.
fn timed_statuses<S: Copy>(spans: &Spans<S>, times: &[Timestamp]) -> Vec<TimedStatus<S>> {
    spans
        .iter()
        .filter_map(|(start, status)| {
            times.get(*start).map(|since| TimedStatus {
                status: *status,
                since: *since,
            })
        })
        .collect()
}

/// Draws a history of one or more steps. The brief and the lessons may get
/// their first status late or, where it starts after the last step, never.
/// From the first step on, each work item has a listing and the unit has an
/// order.
fn drawn_history() -> impl Strategy<Value = DrawnHistory> {
    // Most spans have a status, so that a work item often goes through
    // several in a row.
    let listing = prop_oneof![
        1 => Just(Listing::LeftOut),
        1 => Just(Listing::WithoutStatus),
        4 => drawn_work_item_status().prop_map(Listing::With),
    ];
    let work_item = (
        drawn_spans(listing, FIRST_STEP),
        drawn_spans(prop::option::of("#[0-9]{1,4}"), FIRST_STEP),
    )
        .prop_map(|(listings, tickets)| DrawnWorkItem { listings, tickets });
    let order = Just((0..WORK_ITEM_SLUGS.len()).collect::<Vec<_>>()).prop_shuffle();
    let step = (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::option::of(drawn_step_invoked()),
    )
        .prop_map(
            |(repeats_list, repeats_statuses, in_second_run, stray)| DrawnStep {
                repeats_list,
                repeats_statuses,
                in_second_run,
                stray,
            },
        );
    (
        drawn_spans(drawn_brief_status(), MAX_HISTORY_STEPS),
        drawn_spans(drawn_lessons_status(), MAX_HISTORY_STEPS),
        prop::collection::vec(work_item, 0..=WORK_ITEM_SLUGS.len()),
        drawn_spans(order, FIRST_STEP),
        prop::collection::vec(step, 1..=MAX_HISTORY_STEPS),
        any::<(Index, Index)>(),
    )
        .prop_map(
            |(brief, lessons, work_items, order, steps, second_run)| DrawnHistory {
                brief,
                lessons,
                work_items,
                order,
                steps,
                second_run,
            },
        )
}

proptest! {
    #[test]
    fn a_unit_holds_its_latest_work_items_and_every_status_with_its_time(h in drawn_history()) {
        let (events, times) = h.events(&work_unit_of_feed(1));
        let unit = events
            .iter()
            .fold(None, WorkUnitLog::apply)
            .expect("the first event starts the unit");

        prop_assert_eq!(unit.brief_statuses, timed_statuses(&h.brief, &times));
        prop_assert_eq!(unit.lessons_statuses, timed_statuses(&h.lessons, &times));
        let expected: Vec<WorkItemState> = h
            .list_at(times.len() - 1)
            .into_iter()
            .map(|(i, w)| {
                // A step that lists the work item without a status, or
                // leaves it out, ends what the state knows of its earlier
                // statuses, so only the spans after the last such one count.
                let mut statuses: Vec<_> = timed_statuses(&h.work_items[i].listings, &times)
                    .into_iter()
                    .rev()
                    .map_while(|t| match t.status {
                        Listing::With(status) => Some(TimedStatus { status, since: t.since }),
                        Listing::LeftOut | Listing::WithoutStatus => None,
                    })
                    .collect();
                statuses.reverse();
                WorkItemState { slug: w.slug, ticket: w.ticket, statuses }
            })
            .collect();
        prop_assert_eq!(unit.work_items, expected);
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
        // One `work_unit_started` per unit, because the test of the fold pins
        // what a second one does.
        work_units in drawn_work_unit_streams(1),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
        unfinished in prop::collection::vec(any::<bool>(), 1..=MAX_WORK_UNITS + 1),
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
        for stream in &work_units {
            let u = stream[0].meta.work_unit.clone().unwrap();
            write(work_unit_log_path(&data, &u), stream);
        }

        // 2. start and compare
        let (first, first_report) = load_logs(&data).unwrap();
        prop_assert_eq!(sorted_by_path(first.root_log.state.clone()), repositories_of(&repositories));
        prop_assert_eq!(started_ids(&first), work_units_of(&work_units));
        prop_assert_eq!(truncated_paths(&first_report), with_unfinished_end);
        // `a_work_unit_started_of` draws events that name no file, so no file
        // is missing, and each drawn unit's log starts its unit, so
        // every folder holds one.
        prop_assert!(
            first_report.missing.is_empty() && first_report.folders_without_work_unit.is_empty()
        );

        // 3. start again
        let after_first = snapshot(&data);
        let (second, second_report) = load_logs(&data).unwrap();
        prop_assert_eq!(&second.root_log.state, &first.root_log.state);
        prop_assert_eq!(started_ids(&second), started_ids(&first));
        prop_assert!(second_report.truncations.is_empty());
        prop_assert_eq!(snapshot(&data), after_first);
    }
}

/// Builds a `WorkUnitStarted` event of the unit `u` that names `files`.
pub(crate) fn a_work_unit_started(u: &WorkUnitKey, files: Vec<FileRef>) -> RecordedEvent {
    let at = "2026-12-08T10:41:07Z".parse().unwrap();
    RecordedEvent {
        id: EventId::at(at),
        at,
        meta: Meta {
            work_unit: Some(u.clone()),
            agent: None,
            folder: None,
            cause: None,
            katai_version: "0.0.0".to_owned(),
        },
        files,
        event: Event::WorkUnitStarted(WorkUnitStarted {}),
    }
}

/// Returns the line of a `WorkUnitStarted` event of `u` with `from` replaced by
/// `to`, as a line that another katai or a person wrote.
pub(crate) fn a_changed_line(u: &WorkUnitKey, from: &str, to: &str) -> Vec<u8> {
    let line = String::from_utf8(a_work_unit_started(u, Vec::new()).to_line().unwrap()).unwrap();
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
enum WorkUnitOutcome {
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
    without_work_unit: bool,
}

/// One row of the table of a start: its name, the unit, what its folder
/// holds, what the state holds of it, and what the first start reports.
type WorkUnitRow = (&'static str, WorkUnitKey, Holds, WorkUnitOutcome, Reports);

/// Returns the rows of the table of a start, one unit each.
fn work_unit_rows() -> Vec<WorkUnitRow> {
    let line = |k: &WorkUnitKey| a_work_unit_started(k, Vec::new()).to_line().unwrap();
    let nothing = Reports::default;
    let gone = FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    // `u(n)` is the key of unit n of `feed-518cce`.
    let u = work_unit_of_feed;
    vec![
        (
            "a good log",
            u(1),
            Holds::Log(line(&u(1))),
            WorkUnitOutcome::Ok,
            nothing(),
        ),
        // A log with a line that cannot be read is left as it was found,
        // its unfinished end included, so the start reports no truncation.
        (
            "an unknown kind",
            u(2),
            Holds::Log(
                [
                    line(&u(2)),
                    a_changed_line(&u(2), "work_unit_started", "no_such_kind"),
                    HALF_A_LINE.to_vec(),
                ]
                .concat(),
            ),
            WorkUnitOutcome::DamagedAtLine(2),
            nothing(),
        ),
        (
            "a file that is gone",
            u(3),
            Holds::Log(a_work_unit_started(&u(3), vec![gone]).to_line().unwrap()),
            WorkUnitOutcome::Ok,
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
            u(4),
            Holds::Log(a_changed_line(&u(4), r#""v":1"#, r#""v":0"#)),
            WorkUnitOutcome::DamagedAtLine(1),
            nothing(),
        ),
        (
            "an unfinished end",
            u(5),
            Holds::Log([line(&u(5)), HALF_A_LINE.to_vec()].concat()),
            WorkUnitOutcome::Ok,
            Reports {
                truncated: true,
                ..nothing()
            },
        ),
        (
            "no log",
            u(6),
            Holds::Nothing,
            WorkUnitOutcome::Absent,
            Reports {
                without_work_unit: true,
                ..nothing()
            },
        ),
        (
            "only an unfinished end",
            u(7),
            Holds::Log(HALF_A_LINE.to_vec()),
            WorkUnitOutcome::Absent,
            Reports {
                truncated: true,
                without_work_unit: true,
                ..nothing()
            },
        ),
        (
            "a log that cannot be opened",
            u(8),
            Holds::FolderForALog,
            WorkUnitOutcome::Damaged,
            nothing(),
        ),
    ]
}

/// Classifies what the loaded logs `l` of a start hold of the unit `u`.
fn classify_work_unit(l: &LoadedLogs, u: &WorkUnitKey) -> WorkUnitOutcome {
    match l.work_units.get(u) {
        Some(Ok(_)) => WorkUnitOutcome::Ok,
        Some(Err(e)) => match e.as_ref() {
            LogError::UnreadableLine { line, .. } => WorkUnitOutcome::DamagedAtLine(*line),
            _ => WorkUnitOutcome::Damaged,
        },
        None => WorkUnitOutcome::Absent,
    }
}

/// Says what the report `r` of a start says of the unit `u`, whose log
/// lies at `path`.
fn reports(r: &StartReport, u: &WorkUnitKey, path: &Path) -> Reports {
    Reports {
        truncated: r.truncations.iter().any(|c| c.path == path),
        missing: r.missing.iter().any(|m| m.log_path == path),
        without_work_unit: r.folders_without_work_unit.contains(u),
    }
}

#[test]
fn a_start_gives_each_work_unit_folder_its_state_and_a_second_start_agrees_on_disk() {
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
    let rows = work_unit_rows();
    for (_, u, holds, _, _) in &rows {
        let path = work_unit_log_path(data, u);
        fs::create_dir_all(work_unit_folder(data, u)).unwrap();
        match holds {
            Holds::Log(bytes) => fs::write(&path, bytes).unwrap(),
            Holds::Nothing => {}
            Holds::FolderForALog => fs::create_dir(&path).unwrap(),
        }
    }

    // 2. start and compare
    let (first, first_report) = load_logs(data).unwrap();
    for (name, u, _, expected, reported) in &rows {
        let path = work_unit_log_path(data, u);
        assert_eq!(&classify_work_unit(&first, u), expected, "{name}");
        assert_eq!(&reports(&first_report, u, &path), reported, "{name}");
    }

    // 3. start again
    let (second, second_report) = load_logs(data).unwrap();
    assert!(second_report.truncations.is_empty());
    for (name, u, holds, expected, reported) in &rows {
        let path = work_unit_log_path(data, u);
        assert_eq!(&classify_work_unit(&second, u), expected, "{name}");
        // The second start reports what the row says of the first, but
        // for the truncation.
        let again = Reports {
            truncated: false,
            missing: reported.missing,
            without_work_unit: reported.without_work_unit,
        };
        assert_eq!(reports(&second_report, u, &path), again, "{name}");
        match (holds, expected) {
            (Holds::Log(bytes), WorkUnitOutcome::DamagedAtLine(_)) => {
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
    NewerVersion(WorkUnitKey),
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
            "unit 1 holds a `WorkUnitStarted` event in version 2",
            |data, _| {
                let u = work_unit_of_feed(1);
                fs::create_dir_all(work_unit_folder(data, &u)).unwrap();
                let line = a_changed_line(&u, r#""v":1"#, r#""v":2"#);
                fs::write(work_unit_log_path(data, &u), line).unwrap();
            },
            StateErrorCase::NewerVersion(work_unit_of_feed(1)),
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
            Err(StateError::NewerVersion { work_unit, .. }) => {
                StateErrorCase::NewerVersion(work_unit)
            }
            Err(StateError::Folders(_)) => StateErrorCase::Folders,
            Ok((l, _)) => panic!("{name}: the start gave {:?}", l.root_log.state),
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
    assert!(l.root_log.state.is_empty() && l.work_units.is_empty() && r.truncations.is_empty());
    assert!(r.missing.is_empty() && r.folders_without_work_unit.is_empty());
}

/// Returns the keys of the units `numbers` of `repository`.
fn keys_of(repository: &str, numbers: impl IntoIterator<Item = u32>) -> Vec<WorkUnitKey> {
    numbers
        .into_iter()
        .map(|number| WorkUnitKey {
            repository: repository.to_owned(),
            number,
        })
        .collect()
}

/// Draws the highest unit number of a repository and some numbers below
/// it.
fn drawn_number_and_numbers_below() -> impl Strategy<Value = (u32, BTreeSet<u32>)> {
    // The highest number is 2 at least, so that a number below it exists.
    (2..MAX_WORK_UNIT_NUMBER).prop_flat_map(|highest| {
        (
            Just(highest),
            prop::collection::btree_set(1..highest, 0..=MAX_WORK_UNITS),
        )
    })
}

proptest! {
    #[test]
    fn next_work_unit_number_follows_the_highest_known_work_unit(
        (highest, lower) in drawn_number_and_numbers_below(),
        others in prop::collection::btree_set(1..MAX_WORK_UNIT_NUMBER, 0..=MAX_WORK_UNITS),
    ) {
        let mut known = keys_of("feed-518cce", lower.into_iter().chain([highest]));
        // The units of another repository change nothing.
        known.extend(keys_of("shop-0a1b2c", others));
        prop_assert_eq!(next_work_unit_number(&known, "feed-518cce"), highest + 1);
    }
}

#[test]
fn next_work_unit_number_at_its_boundaries() {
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
        assert_eq!(
            next_work_unit_number(&known, "feed-518cce"),
            expected,
            "{name}"
        );
    }
}

#[test]
fn claim_work_unit_takes_the_number_after_the_highest_known_in_work_units_on_disk() {
    let tmp = TempDir::new().unwrap();
    // Units 1 and 2 are known, and the disk holds no folder of them, so
    // a claim that started at 1 would return unit 1.
    let known = keys_of("feed-518cce", [1, 2]);
    // The disk holds the folder of unit 3, which a claim made before a
    // crash, and that folder keeps its number.
    fs::create_dir_all(work_unit_folder(tmp.path(), &work_unit_of_feed(3))).unwrap();
    let u = claim_work_unit(tmp.path(), &known, "feed-518cce").unwrap();
    assert_eq!(u, work_unit_of_feed(4));
    assert!(work_unit_folder(tmp.path(), &u).is_dir());
    // The path is written out, so that it pins the stored folder `work_units/`,
    // which `work_unit_folder` would agree with whatever its name.
    assert!(
        tmp.path()
            .join("repos/feed-518cce/work_units/0004")
            .is_dir()
    );
}

/// A folder or a file whose rights are taken until this value is dropped,
/// so that the temporary folder can be removed also after a failed check.
#[cfg(unix)]
struct PermissionsGuard<'a> {
    path: &'a Path,
    /// The permissions that `path` had before they were taken.
    earlier: fs::Permissions,
}

#[cfg(unix)]
impl Drop for PermissionsGuard<'_> {
    fn drop(&mut self) {
        // Where the permissions cannot be given back, the temporary folder
        // stays on the disk, and no check depends on its removal.
        let _ = fs::set_permissions(self.path, self.earlier.clone());
    }
}

/// Takes every permission from the folder or the file at `path`, runs
/// `check`, and gives the permissions back. It runs no check for a user
/// whom the permissions do not stop, as root in a container.
#[cfg(unix)]
pub(crate) fn without_permissions(path: &Path, check: impl FnOnce()) {
    use std::os::unix::fs::PermissionsExt;
    let earlier = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    let _guard = PermissionsGuard { path, earlier };
    // Unix opens a folder for reading as it opens a file.
    if fs::File::open(path).is_err() {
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
    let (u1, u2) = (work_unit_of_feed(1), work_unit_of_feed(2));
    for u in [&u1, &u2] {
        write_log(
            &work_unit_log_path(data, u),
            &[a_work_unit_started(u, Vec::new())],
            b"",
        );
    }
    let work_units = work_unit_folder(data, &u1).parent().unwrap().to_path_buf();

    // A unit's folder: that unit is damaged, and the other is loaded.
    without_permissions(&work_unit_folder(data, &u1), || {
        let (l, _) = load_logs(data).unwrap();
        assert_eq!(classify_work_unit(&l, &u1), WorkUnitOutcome::Damaged);
        assert_eq!(classify_work_unit(&l, &u2), WorkUnitOutcome::Ok);
    });
    // The folder of a repository's units, and the folder of all
    // repositories: the units behind it cannot be listed.
    for folder in [work_units, data.join("repos")] {
        without_permissions(&folder, || {
            assert!(matches!(load_logs(data), Err(StateError::Folders(_))));
        });
    }
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_truncated_damages_its_work_unit_and_reports_its_missing_files_on_disk() {
    use std::os::unix::fs::PermissionsExt;
    // The log of unit 1 holds one whole line, which names a file that is
    // gone, and half a line after it. The log may only be read, so the
    // truncation of the half line fails after the read.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let u = work_unit_of_feed(1);
    let path = work_unit_log_path(data, &u);
    let gone = FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    write_log(&path, &[a_work_unit_started(&u, vec![gone])], HALF_A_LINE);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    // A user whom the rights do not stop, as root in a container, can
    // truncate the log, and the test has nothing to show.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let (l, r) = load_logs(data).unwrap();
    assert_eq!(classify_work_unit(&l, &u), WorkUnitOutcome::Damaged);
    // A start reports only a truncation that succeeded, so the failed one
    // shows as the damage alone.
    let expected = Reports {
        missing: true,
        ..Reports::default()
    };
    assert_eq!(reports(&r, &u, &path), expected);
}
