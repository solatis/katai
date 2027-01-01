//! The tests of the read model. A test of the fold of a log runs on values.
//! A test of a start, which is a call of `load_logs`, runs on real files in
//! a temporary data folder.

use super::*;
use crate::event::tests::{
    FOLDER_PATH_PATTERN, a_recorded, a_work_unit_key, drawn_lifecycle_event, drawn_root_event,
    drawn_run_ended, drawn_run_started, drawn_step_invoked, drawn_work_item_activity_recorded,
    drawn_work_item_status, drawn_work_unit_started, fixture_path, resolved_path_of,
    work_unit_of_feed, worktree_path_of,
};
use crate::event::{
    AgentSession, EventFilePath, FileRef, Meta, RunEnded, RunStarted, Sha256Hex, WorkUnitAcquired,
    WorkUnitReleased, WorkUnitStarted,
};
use crate::files::work_unit_folder;
use crate::log::EventOrigin;
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::time::SystemTime;
use tempfile::TempDir;

/// How many repositories a drawn read model has at most. This bound and the
/// two below it are small, so that a case on real files stays fast.
const MAX_REPOSITORIES: usize = 4;
/// How many times a drawn repository is seen at most. The first time
/// counts.
const MAX_SEEN: usize = 3;
/// How many units a drawn read model has at most.
pub(crate) const MAX_WORK_UNITS: usize = 6;
/// How many positions the drawn order of the events has at most. An order
/// with fewer positions than events is used again from its start.
pub(crate) const MAX_PICKS: usize = 32;
/// How many cases a property on real files runs, fewer than the default
/// of 256, because each case writes and syncs files.
pub(crate) const CASES_ON_DISK: u32 = 32;
/// The start of a line that a crash interrupted.
pub(crate) const HALF_A_LINE: &[u8] = b"{\"id\":\"01a2553e-29b8";

/// Draws the main worktree's path `path`, which has no letter outside
/// ASCII, with the case of each letter drawn. Half of the spellings are in
/// lower case, so that two spellings of one path are often the same.
pub(crate) fn a_spelling_of(path: String) -> impl Strategy<Value = MainWorktreePath> {
    let upper = prop_oneof![
        Just(vec![false; path.len()]),
        prop::collection::vec(any::<bool>(), path.len()),
    ];
    upper.prop_map(move |upper| {
        let spelled: String = path
            .chars()
            .zip(upper)
            .map(|(c, u)| if u { c.to_ascii_uppercase() } else { c })
            .collect();
        worktree_path_of(&spelled)
    })
}

/// Draws a repository seen at `path` in a drawn case, as a recorded event
/// of the root log. The name of the repository's folder is drawn too, so
/// the events of one path differ in it.
fn a_repository_seen_at(path: String) -> impl Strategy<Value = RecordedEvent> {
    let recorded = a_recorded(&RootLog, drawn_root_event());
    (recorded, a_spelling_of(path)).prop_map(|(mut r, main_worktree)| {
        // `drawn_root_event` draws a path of its own, and the events of one
        // stream have to name one main worktree.
        match &mut r.event {
            Event::RepositorySeen(seen) => seen.main_worktree = main_worktree,
            Event::WorkUnitStarted(_)
            | Event::WorkUnitAcquired(_)
            | Event::WorkUnitReleased(_)
            | Event::WorkUnitArchived(_)
            | Event::WorkUnitRestored(_)
            | Event::WorkUnitFinished(_)
            | Event::RunStarted(_)
            | Event::StepInvoked(_)
            | Event::RunEnded(_)
            | Event::WorkItemActivityRecorded(_)
            | Event::StatusCorrected(_) => {
                unreachable!("a root event is no event of a unit's log")
            }
        }
        r
    })
}

/// Draws a few different paths of main worktrees, in lower case.
pub(crate) fn drawn_paths(
    count: impl Into<prop::collection::SizeRange>,
) -> impl Strategy<Value = BTreeSet<String>> {
    prop::collection::btree_set(FOLDER_PATH_PATTERN, count)
}

/// Draws the events of a few repositories, one stream per main worktree in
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
/// order of a read model's list, so two lists are compared sorted.
pub(crate) fn sorted_by_path(mut s: Vec<Repository>) -> Vec<Repository> {
    s.sort_by(|a, b| a.main_worktree.as_path().cmp(b.main_worktree.as_path()));
    s
}

/// Returns the repository that the first event of `stream`, the events of
/// one main worktree, names.
pub(crate) fn first_seen(stream: &[RecordedEvent]) -> Repository {
    match &stream[0].event {
        Event::RepositorySeen(r) => Repository {
            folder_name: r.folder_name.clone(),
            main_worktree: r.main_worktree.clone(),
        },
        Event::WorkUnitStarted(_)
        | Event::WorkUnitAcquired(_)
        | Event::WorkUnitReleased(_)
        | Event::WorkUnitArchived(_)
        | Event::WorkUnitRestored(_)
        | Event::WorkUnitFinished(_)
        | Event::RunStarted(_)
        | Event::StepInvoked(_)
        | Event::RunEnded(_)
        | Event::WorkItemActivityRecorded(_)
        | Event::StatusCorrected(_) => {
            unreachable!("a stream of a worktree holds only repositories seen")
        }
    }
}

/// Returns the repositories that the root log's read model holds after the
/// streams of events, sorted by path: the first event of each stream counts.
pub(crate) fn repositories_of(streams: &[Vec<RecordedEvent>]) -> Vec<Repository> {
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
            let read_model = loaded.as_ref().ok().and_then(|log| log.read_model.as_ref());
            (u.clone(), read_model.map(|s| s.start_event_id))
        })
        .collect()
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

    /// Returns the run that the read model holds once every event of this
    /// run is applied, where `id` is the run's id. The last drawn step is the
    /// step that the run is at, also where it comes after the run's end. The
    /// repository state is the one of the last drawn step that has one.
    pub(crate) fn run(&self, id: RunId) -> Run {
        let last = self.steps_after_end.last().or(self.steps.last());
        let mut latest_first = self
            .steps_after_end
            .iter()
            .rev()
            .chain(self.steps.iter().rev());
        Run {
            id,
            stage: self.started.stage.clone(),
            worktree: self.started.worktree.clone(),
            deferred_start: self.started.deferred_start.clone(),
            current_step: last.map(|s| RunStep {
                step: s.step.clone(),
                call: s.call.clone(),
                commands_to_itself: s.commands_to_itself.clone(),
                run_values: s.run_values.clone(),
                step_values: s.step_values.clone(),
                with_frame: s.with_frame,
            }),
            repo_state: latest_first.find_map(|s| s.repo_state.clone()),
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
        drawn_run_started(),
        steps(),
        any::<bool>(),
        steps(),
    )
        .prop_map(|(stage, started, steps, ended, after)| DrawnRun {
            started: RunStarted {
                stage: stage.to_owned(),
                ..started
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

/// Returns `e` as a recorded event of the unit `u`. Its id is new.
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
        // of the read model, the answer on the unfinished run of a stage,
        // and the run that the unit's summary shows.
        let u = work_unit_of_feed(1);

        // The events of the drawn runs are mixed with events that name a
        // run which no event started. Those must change nothing, so the
        // expected runs are built from the drawn runs alone. Each run is
        // one stream, which begins with the run's start, and the events of
        // no run are one more. The mix keeps the order inside a stream.
        let mut expected_by_id = BTreeMap::new();
        // A file two or more names below `versions/` counts as a copy of the
        // artifact that its folder is named after, here `a.md`. The name of
        // the copy, which katai makes from an id, can be any.
        let copy = FileRef {
            path: EventFilePath::try_from("versions/a.md/b.md".to_owned()).unwrap(),
            size: 0,
            sha256: Sha256Hex::of(b""),
        };
        // Each event that names no started run also names this copy, and no
        // event of a drawn run names one.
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

        // The unit's start and the mix are folded, and the read model holds
        // no artifact after any event. The artifacts are checked after each
        // event, because a later step of a drawn run would clear what a
        // stray event had left.
        let start = a_work_unit_started(&u, Vec::new());
        let mut unit = WorkUnitLog::apply(None, &start).expect("the first event starts the unit");
        for e in &mixed {
            unit = WorkUnitLog::apply(Some(unit), e).expect("no event ends the unit");
            prop_assert!(unit.artifact_manifest.is_empty());
        }
        // At the end the read model holds the expected runs in the order of
        // their starts.
        prop_assert_eq!(&unit.runs, &expected);

        // A second start of the unit changes nothing.
        let again = WorkUnitLog::apply(Some(unit.clone()), &a_work_unit_started(&u, Vec::new()));
        prop_assert_eq!(again.as_ref(), Some(&unit));

        // The unfinished run of each stage and the unit's summary are
        // checked against the expected runs. The test does not search for
        // the expected run, because that search would be the code under
        // test again. It checks what holds of each answer.
        for stage in RUN_STAGES {
            let unfinished_of_stage = |r: &Run| r.stage == stage && !r.ended;
            match unit.unfinished_run(stage) {
                // A run that is given is an unfinished run of the stage, and
                // no run of the stage that started after it is unfinished.
                Some(given) => {
                    prop_assert!(unfinished_of_stage(given), "{given:?}");
                    let at = expected.iter().position(|r| r.id == given.id);
                    let at = at.expect("the given run is one of the unit's runs");
                    prop_assert!(!expected[at + 1..].iter().any(unfinished_of_stage));
                }
                None => prop_assert!(!expected.iter().any(unfinished_of_stage)),
            }
        }
        match unit.summary().latest_unfinished_run {
            // The stage and the step are those of an unfinished run, and each
            // run that started after it ended.
            Some(shown) => {
                let is_shown = |r: &Run| {
                    let step = r.current_step.as_ref().map(|s| &s.step);
                    !r.ended && r.stage == shown.stage && step == shown.current_step.as_ref()
                };
                let is_last_unfinished = |at: usize| expected[at + 1..].iter().all(|r| r.ended);
                let mut runs = expected.iter().enumerate();
                prop_assert!(runs.any(|(at, r)| is_shown(r) && is_last_unfinished(at)), "{shown:?}");
            }
            None => prop_assert!(expected.iter().all(|r| r.ended)),
        }

        // The mix without the unit's start gives no unit.
        prop_assert_eq!(mixed.iter().fold(None, WorkUnitLog::apply), None);
    }
}

/// How many steps a drawn history has at most, those of a run that the unit
/// does not have included. This bound and the next one are picked and not
/// measured.
const MAX_HISTORY_STEPS: usize = 24;
/// How many lists of work items the steps of a drawn history share at most.
const MAX_LISTS: usize = 4;

/// The slugs of the work items in the drawn lists. They are few, so that two
/// lists often name the same work item.
const WORK_ITEM_SLUGS: [&str; 4] = ["a", "b", "c", "d"];

/// Draws a list of work items, each with one of `WORK_ITEM_SLUGS`, in a drawn
/// order.
fn drawn_list_of_known_slugs() -> impl Strategy<Value = WorkItems> {
    let slugs = prop::sample::subsequence(WORK_ITEM_SLUGS.to_vec(), 0..=WORK_ITEM_SLUGS.len());
    // Most work items have a status, so that one often goes through several
    // in a row.
    let values = (
        prop::option::of("#[0-9]{1,4}"),
        prop::option::weighted(0.8, drawn_work_item_status()),
    );
    let values = prop::collection::vec(values, WORK_ITEM_SLUGS.len());
    (slugs.prop_shuffle(), values).prop_map(|(slugs, values)| {
        let items = slugs.into_iter().zip(values);
        let items = items.map(|(slug, (ticket, status))| WorkItem {
            slug: Slug::try_from(slug.to_owned()).unwrap(),
            ticket,
            status,
        });
        WorkItems::try_from(items.collect::<Vec<_>>()).unwrap()
    })
}

/// Returns `list` and three lists that differ from it in one thing each: the
/// order, the tickets and the statuses.
fn with_one_thing_changed(list: &WorkItems) -> [WorkItems; 4] {
    let items = list.as_slice();
    let reversed = items.iter().rev().cloned().collect();
    let other_ticket = |w: &WorkItem| WorkItem {
        ticket: w.ticket.is_none().then(|| "#0".to_owned()),
        ..w.clone()
    };
    let other_status = |w: &WorkItem| WorkItem {
        status: Some(if w.status == Some(WorkItemStatus::Draft) {
            WorkItemStatus::Approved
        } else {
            WorkItemStatus::Draft
        }),
        ..w.clone()
    };
    [
        items.to_vec(),
        reversed,
        items.iter().map(other_ticket).collect(),
        items.iter().map(other_status).collect(),
    ]
    .map(|changed: Vec<WorkItem>| WorkItems::try_from(changed).unwrap())
}

/// Checks the statuses `after` an event at `at` that gives the status
/// `given`, or none, against those `before` it. The earlier ones stay, and
/// one is added only where the latest status changes.
fn check_statuses<S: Copy + fmt::Debug + PartialEq>(
    before: &[TimedStatus<S>],
    after: &[TimedStatus<S>],
    given: Option<S>,
    at: Timestamp,
) -> Result<(), TestCaseError> {
    let latest = latest_status(before);
    prop_assert!(after.starts_with(before), "{before:?} -> {after:?}");
    prop_assert_eq!(latest_status(after), given.or(latest));
    let added = &after[before.len()..];
    prop_assert_eq!(added.len(), usize::from(latest_status(after) != latest));
    prop_assert!(added.iter().all(|t| t.since == at), "{added:?} at {at}");
    Ok(())
}

/// Says whether the review of a work item was shown after an event. `before` is
/// the work item before it, and `after` has the statuses after it. `step` is
/// the event where it is a step of a run of the unit.
fn expected_is_review_shown(
    before: Option<&WorkItemState>,
    after: &WorkItemState,
    step: Option<&StepInvoked>,
) -> bool {
    let statuses_before = before.map_or(&[][..], |w| &w.statuses);
    let was_reviewed = statuses_before
        .iter()
        .any(|t| t.status == WorkItemStatus::Reviewed);
    let became_approved = after.statuses.len() > statuses_before.len()
        && latest_status(&after.statuses) == Some(WorkItemStatus::Approved);
    let change = step
        .and_then(|s| s.review_change.as_ref())
        .filter(|c| c.work_item == after.slug);
    match change {
        Some(c) => c.change == ReviewChange::Shown,
        None => before.is_some_and(|w| w.is_review_shown) && !(was_reviewed && became_approved),
    }
}

/// How many events of the unit's holder a drawn history has at most. This
/// bound and the next one are picked and not measured.
const MAX_HOLDER_EVENTS: usize = 12;
/// How many events of the unit's lifecycle a drawn history has at most.
const MAX_LIFECYCLE_EVENTS: usize = 6;
/// How many events that say what happened to a work item a drawn history has at
/// most. This bound is picked and not measured either.
const MAX_ACTIVITY_EVENTS: usize = 12;
/// The sessions that take a drawn unit and let go of it, each as its agent's
/// name and its id. Two share the agent and two share the id, so a comparison
/// of only one of the two takes one session for another.
const HOLDERS: [(&str, &str); 3] = [("claude-code", "a"), ("claude-code", "b"), ("codex", "a")];

/// Draws an event by which one of `HOLDERS` takes the unit or lets go of it,
/// with the key of that session. The event gets its key from
/// `AgentSession::key`, and the key beside it is made without that function,
/// so a test that compares the two fails where the function gives a wrong key.
fn drawn_holder_event() -> impl Strategy<Value = (Event, AgentSessionKey)> {
    (prop::sample::select(HOLDERS.to_vec()), any::<bool>()).prop_map(
        |((name, session), acquires)| {
            let key = AgentSessionKey {
                name: name.to_owned(),
                session: session.to_owned(),
            };
            let holder = AgentSession::new(name.to_owned(), session.to_owned()).key();
            let event = if acquires {
                WorkUnitAcquired { holder }.into()
            } else {
                WorkUnitReleased { holder }.into()
            };
            (event, key)
        },
    )
}

/// Returns the state that `e` puts its unit into, or `None` for an event of
/// another kind than those of the lifecycle.
pub(crate) fn lifecycle_state_of(e: &Event) -> Option<WorkUnitLifecycleState> {
    match e {
        Event::WorkUnitArchived(_) => Some(WorkUnitLifecycleState::Archived),
        Event::WorkUnitRestored(_) => Some(WorkUnitLifecycleState::InFlight),
        Event::WorkUnitFinished(_) => Some(WorkUnitLifecycleState::Finished),
        _ => None,
    }
}

proptest! {
    #[test]
    fn a_unit_keeps_its_latest_work_items_holder_and_lifecycle_and_every_status_with_its_time(
        lists in prop::collection::vec(drawn_list_of_known_slugs(), 1..=MAX_LISTS),
        // Each step comes with its run, the first or the second one of the
        // unit or one that the unit does not have, and with the list that a
        // step of the unit's runs carries, where it carries one.
        steps in prop::collection::vec(
            (
                prop::sample::select(vec![Some(0), Some(1), None]),
                prop::option::of(any::<Index>()),
                drawn_step_invoked(),
            ),
            1..=MAX_HISTORY_STEPS,
        ),
        (opens, ends) in any::<(Index, Index)>(),
        holder_events in prop::collection::vec(drawn_holder_event(), 0..=MAX_HOLDER_EVENTS),
        lifecycle_events in prop::collection::vec(
            drawn_lifecycle_event(),
            0..=MAX_LIFECYCLE_EVENTS,
        ),
        // Half of these events are for a work item with one of three slugs of
        // `WORK_ITEM_SLUGS`, and most of the others for one that no list names.
        activity_events in prop::collection::vec(
            drawn_work_item_activity_recorded(),
            0..=MAX_ACTIVITY_EVENTS,
        ),
        // The sessions that the events come from, used again from the start where
        // there are more events.
        origins in prop::collection::vec(
            prop::option::of(prop::sample::select(HOLDERS.to_vec())),
            1..=MAX_PICKS,
        ),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test applies the events of a drawn history one by one, and
        // checks the unit after each event against the unit before it.
        let u = work_unit_of_feed(1);

        // A step picks its list from the drawn lists and from lists that
        // differ from a drawn one in one thing. So a step often changes only
        // the order, only the tickets or only the statuses of the unit's
        // work items.
        let lists: Vec<WorkItems> = lists.iter().flat_map(with_one_thing_changed).collect();
        // Both runs are of one stage, so only the id in a step's event tells
        // them apart.
        let run_started = || {
            let started = RunStarted {
                stage: RUN_STAGES[0].to_owned(),
                worktree: resolved_path_of("/a"),
                deferred_start: None,
            };
            recorded_of(&u, started.into())
        };
        let (first, second) = (run_started(), run_started());
        let ids = [&first, &second].map(|e| RunId::started_by(e).unwrap());
        let mut events: Vec<RecordedEvent> = steps
            .into_iter()
            .map(|(run, list, s)| match run {
                Some(n) => StepInvoked {
                    run: ids[n],
                    stage: RUN_STAGES[0].to_owned(),
                    work_items: list.map(|i| i.get(&lists).clone()),
                    ..s
                },
                None => s,
            })
            .map(|s| recorded_of(&u, s.into()))
            .collect();
        // The second run starts and ends at drawn places, so steps of two
        // runs, and steps of an ended run, change the same unit. A step
        // before the start of its run is one of a run that the unit does not
        // have. Both places count in the list of the steps alone, so the end
        // goes in before the starts, which would move it. At least one step
        // stands between the start and the end of the second run.
        let opens_at = opens.index(events.len());
        let ends_at = opens_at + 1 + ends.index(events.len() - opens_at);
        let ended = RunEnded { run: ids[1], stage: RUN_STAGES[0].to_owned() };
        events.insert(ends_at, recorded_of(&u, ended.into()));
        events.insert(opens_at, second);
        // The first run starts before every step and does not end.
        events.insert(0, first);
        // The session that each event of the holder names, by the event's id.
        let mut session_by_id = BTreeMap::new();
        let holder_events = holder_events
            .into_iter()
            .map(|(e, session)| {
                let e = recorded_of(&u, e);
                session_by_id.insert(e.id, session);
                e
            })
            .collect();
        let lifecycle_events = lifecycle_events
            .into_iter()
            .map(|e| recorded_of(&u, e))
            .collect();
        let activity_events = activity_events
            .into_iter()
            .map(|e| recorded_of(&u, e.into()))
            .collect();
        // The events of the holder, of the lifecycle and of the work items come
        // at drawn places between those of the runs.
        let streams = vec![events, holder_events, lifecycle_events, activity_events];
        let events = interleaved(streams, &picks);
        // Without the start of the unit, no event makes one.
        prop_assert_eq!(events.iter().fold(None, WorkUnitLog::apply), None);

        // The start gives a unit that has no work item, no status and no
        // holder, and is in flight.
        let start = a_work_unit_started(&u, Vec::new());
        let mut unit = WorkUnitLog::apply(None, &start).expect("the first event starts the unit");
        prop_assert!(unit.work_items.is_empty());
        prop_assert!(unit.brief_statuses.is_empty() && unit.lessons_statuses.is_empty());
        prop_assert_eq!(&unit.last_holder, &None);
        prop_assert_eq!(unit.lifecycle_state, WorkUnitLifecycleState::InFlight);

        let mut runs = Vec::new();
        for (e, seconds) in events.into_iter().zip(1..) {
            // Each event has a time of its own, so a time names its event.
            let at = start.at + jiff::SignedDuration::from_secs(seconds);
            // The event comes from one of the sessions or from none.
            let origin = origins[usize::try_from(seconds).unwrap() % origins.len()];
            let agent = origin.map(|(name, id)| AgentSession::new(name.to_owned(), id.to_owned()));
            let meta = Meta { agent, ..e.meta };
            let e = RecordedEvent { at, meta, ..e };
            let after = WorkUnitLog::apply(Some(unit.clone()), &e).expect("no event ends the unit");
            runs.extend(RunId::started_by(&e));
            // Only a step of a run that has started changes the list of the work
            // items and the statuses, and only by what it carries.
            let step = match &e.event {
                Event::StepInvoked(s) if runs.contains(&s.run) => Some(s.as_ref()),
                _ => None,
            };

            let brief = step.and_then(|s| s.brief_status);
            check_statuses(&unit.brief_statuses, &after.brief_statuses, brief, at)?;
            let lessons = step.and_then(|s| s.lessons_status);
            check_statuses(&unit.lessons_statuses, &after.lessons_statuses, lessons, at)?;
            if let Some(list) = step.and_then(|s| s.work_items.as_ref()) {
                // The summary holds each work item with its latest status
                // alone, as the list does.
                prop_assert_eq!(&after.summary().work_items[..], list.as_slice());
                for w in &after.work_items {
                    let earlier = unit.work_items.iter().find(|b| b.slug == w.slug);
                    // What happened to a work item last stays with it, also
                    // where the list gives it no status. A work item that the
                    // list before lacked has nothing.
                    let activity = earlier.and_then(|b| b.latest_activity.as_ref());
                    prop_assert_eq!(w.latest_activity.as_ref(), activity);
                    let is_shown = expected_is_review_shown(earlier, w, step);
                    prop_assert_eq!(w.is_review_shown, is_shown);
                    if w.statuses.is_empty() {
                        continue;
                    }
                    // A work item that the list before lacked, or had
                    // without a status, has no earlier status.
                    let earlier = earlier.map_or(&[][..], |b| &b.statuses);
                    // The comparison with the list already pinned the latest
                    // status. This one pins that the earlier statuses stay and
                    // that a new one has the time of its event.
                    check_statuses(earlier, &w.statuses, latest_status(&w.statuses), at)?;
                }
            } else {
                // Without a list, the work items stay as they were. An event
                // that says what happened to one of them, or to its review,
                // changes that alone, and one for another work item changes
                // nothing.
                let mut expected = unit.work_items.clone();
                for w in &mut expected {
                    w.is_review_shown = expected_is_review_shown(Some(w), w, step);
                }
                if let Event::WorkItemActivityRecorded(a) = &e.event {
                    for w in expected.iter_mut().filter(|w| w.slug == a.work_item) {
                        w.latest_activity = Some(a.activity.clone());
                    }
                }
                prop_assert_eq!(&after.work_items, &expected);
            }

            // Only an event of the holder changes the holder.
            let named = session_by_id.get(&e.id);
            let holder = match &e.event {
                Event::WorkUnitAcquired(_) => named,
                // The release of a session that does not hold the unit
                // leaves the holder.
                Event::WorkUnitReleased(_) if unit.holder() == named => None,
                _ => unit.holder(),
            };
            prop_assert_eq!(after.holder(), holder);
            // The time of the last holder is that of the event that made it the
            // last holder, and then that of each event that comes from it, of any
            // kind.
            if let Some(h) = &after.last_holder {
                let earlier = unit.last_holder.as_ref().filter(|b| b.session == h.session);
                let is_own = origin == Some((h.session.name.as_str(), h.session.session.as_str()));
                let expected = earlier.filter(|_| !is_own).map_or(at, |b| b.last_event_at);
                prop_assert_eq!(h.last_event_at, expected);
            }
            // Only an event of the lifecycle changes the lifecycle state.
            let lifecycle_state = lifecycle_state_of(&e.event).unwrap_or(unit.lifecycle_state);
            prop_assert_eq!(after.lifecycle_state, lifecycle_state);
            unit = after;
        }

        // The start of the unit, applied again, changes nothing.
        prop_assert_eq!(WorkUnitLog::apply(Some(unit.clone()), &start), Some(unit));
    }
}

/// Writes the lines of `events` and then `end` into the log at `path`,
/// and makes the folder of the log first.
pub(crate) fn write_log(path: &Path, events: &[RecordedEvent], end: &[u8]) {
    let lines: Vec<Vec<u8>> = events.iter().map(RecordedEvent::to_line).collect();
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
    r.truncations.iter().map(|t| t.log_path.clone()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_start_builds_the_read_model_of_the_logs_and_a_second_start_writes_nothing_on_disk(
        repositories in drawn_repository_streams(),
        // One `work_unit_started` per unit, because the test of the fold pins
        // what a second one does.
        work_units in drawn_work_unit_streams(1),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
        unfinished in prop::collection::vec(any::<bool>(), 1..=MAX_WORK_UNITS + 1),
    ) {
        // The test writes the drawn events into the logs of a data folder,
        // some logs with an unfinished end, and starts twice.

        let tmp = TempDir::new().unwrap();
        // The data folder is not there yet. The write of the first log
        // makes it, or the start where no log is written.
        let data = tmp.path().join("data");
        // The first flag is the one of the root log, and the
        // flags are used again from their start where they run out.
        let mut unfinished = unfinished.iter().cycle().map(|u| if *u { HALF_A_LINE } else { b"" });
        let mut with_unfinished_end = BTreeSet::new();
        let mut write = |path: PathBuf, events: &[RecordedEvent]| {
            // The list of flags holds one at least, so it always gives a
            // next one.
            let end = unfinished.next().unwrap_or_default();
            // Only the root log can be without a byte, because each drawn
            // unit's log starts its unit. Such a root log is not written,
            // as at the first start of an owner.
            if events.is_empty() && end.is_empty() {
                return;
            }
            write_log(&path, events, end);
            if !end.is_empty() {
                with_unfinished_end.insert(path);
            }
        };
        // The events of the repositories come in a drawn order.
        write(root_log_path(&data), &interleaved(repositories.clone(), &picks));
        for stream in &work_units {
            let u = stream[0].meta.work_unit.clone().unwrap();
            write(work_unit_log_path(&data, &u), stream);
        }

        // The read model of the first start is compared with what was drawn.
        let (first, first_report) = load_logs(&data).unwrap();
        prop_assert_eq!(sorted_by_path(first.root_log.read_model.clone()), repositories_of(&repositories));
        prop_assert_eq!(started_ids(&first), work_units_of(&work_units));
        prop_assert_eq!(truncated_paths(&first_report), with_unfinished_end);
        // `a_work_unit_started_of` draws events that name no file, so no file
        // is missing, and each drawn unit's log starts its unit, so
        // every folder holds one.
        prop_assert!(
            first_report.missing_files.is_empty() && first_report.folders_without_work_unit.is_empty()
        );

        // The first start truncated each unfinished end, so the second one
        // finds nothing to truncate and changes no file.
        let after_first = snapshot(&data);
        let (second, second_report) = load_logs(&data).unwrap();
        prop_assert_eq!(&second.root_log.read_model, &first.root_log.read_model);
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
            working_folder: None,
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
    let line = String::from_utf8(a_work_unit_started(u, Vec::new()).to_line()).unwrap();
    assert!(line.contains(from), "the line holds no `{from}`");
    line.replace(from, to).into_bytes()
}

/// Returns what the caller of an append knew of the recorded event `r`:
/// all of it but its id, its unit, its files and katai's version, which
/// the log adds.
pub(crate) fn origin_of(r: &RecordedEvent) -> EventOrigin {
    EventOrigin {
        at: r.at,
        agent: r.meta.agent.clone(),
        working_folder: r.meta.working_folder.clone(),
        cause: r.meta.cause,
    }
}

/// What the folder of a unit holds in a row of the table of a start.
enum Holds {
    /// A log with these bytes.
    Log(Vec<u8>),
    /// A log with these bytes, and a file at this path below the folder.
    LogAndFile(Vec<u8>, EventFilePath),
    /// A log with these bytes that may only be read.
    #[cfg(unix)]
    ReadOnlyLog(Vec<u8>),
    /// No log.
    Nothing,
    /// A folder where the log should be.
    FolderForALog,
}

/// What a start came to for one unit: the loaded logs hold it, hold it
/// damaged, or do not hold it.
#[derive(Debug, PartialEq)]
enum WorkUnitOutcome {
    Ok,
    /// Damaged by the line with this number that cannot be read.
    DamagedAtLine(usize),
    /// Damaged by another error, such as a log that cannot be read or
    /// opened.
    Damaged,
    /// Not in the loaded logs.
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
/// holds, what the loaded logs hold of it, and what the first start reports.
type WorkUnitRow = (&'static str, WorkUnitKey, Holds, WorkUnitOutcome, Reports);

/// Returns the rows of the table of a start, one unit each.
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a row per thing that a start finds in the folder of a unit"
)]
fn work_unit_rows() -> Vec<WorkUnitRow> {
    let line = |k: &WorkUnitKey| a_work_unit_started(k, Vec::new()).to_line();
    let nothing = Reports::default;
    let gone = || FileRef {
        path: EventFilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    };
    let there = || FileRef {
        path: EventFilePath::try_from("messages/there.md".to_owned()).unwrap(),
        ..gone()
    };
    // `u(n)` is the key of unit n of `feed-518cce`.
    let u = work_unit_of_feed;
    vec![
        // A log whose whole lines can all be read starts its unit, and the
        // start reports a file that is gone and an end that it truncated.
        (
            "a good log",
            u(1),
            Holds::Log(line(&u(1))),
            WorkUnitOutcome::Ok,
            nothing(),
        ),
        (
            "a file that is gone",
            u(2),
            Holds::Log(a_work_unit_started(&u(2), vec![gone()]).to_line()),
            WorkUnitOutcome::Ok,
            Reports {
                missing: true,
                ..nothing()
            },
        ),
        (
            "an unfinished end",
            u(3),
            Holds::Log([line(&u(3)), HALF_A_LINE.to_vec()].concat()),
            WorkUnitOutcome::Ok,
            Reports {
                truncated: true,
                ..nothing()
            },
        ),
        // A folder without a log, or with a log that starts no unit, is no
        // unit, and the start reports the folder.
        (
            "no log",
            u(4),
            Holds::Nothing,
            WorkUnitOutcome::Absent,
            Reports {
                without_work_unit: true,
                ..nothing()
            },
        ),
        (
            "only an unfinished end",
            u(5),
            Holds::Log(HALF_A_LINE.to_vec()),
            WorkUnitOutcome::Absent,
            Reports {
                truncated: true,
                without_work_unit: true,
                ..nothing()
            },
        ),
        // A log with a line that cannot be read damages its unit. It is
        // left as it was found, its unfinished end included, so the start
        // reports no truncation.
        (
            "an unknown kind",
            u(6),
            Holds::Log(
                [
                    line(&u(6)),
                    a_changed_line(&u(6), "work_unit_started", "no_such_kind"),
                    HALF_A_LINE.to_vec(),
                ]
                .concat(),
            ),
            WorkUnitOutcome::DamagedAtLine(2),
            nothing(),
        ),
        // No katai writes version 0, which comes before every kind's first
        // version. Such a line damages its unit, and only a newer version
        // stops the start.
        (
            "a version below the first",
            u(7),
            Holds::Log(a_changed_line(&u(7), r#""v":1"#, r#""v":0"#)),
            WorkUnitOutcome::DamagedAtLine(1),
            nothing(),
        ),
        // A log that the disk refuses to read or to change damages its unit
        // too.
        (
            "a log that cannot be opened",
            u(8),
            Holds::FolderForALog,
            WorkUnitOutcome::Damaged,
            nothing(),
        ),
        // This log may only be read. The start reads its line and reports
        // the file that is gone, and then fails to truncate the unfinished
        // end. A start reports only a truncation that succeeded.
        #[cfg(unix)]
        (
            "a log that cannot be truncated",
            u(9),
            Holds::ReadOnlyLog(
                [
                    a_work_unit_started(&u(9), vec![gone()]).to_line(),
                    HALF_A_LINE.to_vec(),
                ]
                .concat(),
            ),
            WorkUnitOutcome::Damaged,
            Reports {
                missing: true,
                ..nothing()
            },
        ),
        // A start reads the units in the order of their numbers, so it reads
        // these after the damaged ones. A damaged unit takes nothing from
        // them: the start loads and reports them as it does the first ones.
        (
            "a file that is gone and an unfinished end after the damaged units",
            u(10),
            Holds::Log(
                [
                    a_work_unit_started(&u(10), vec![gone()]).to_line(),
                    HALF_A_LINE.to_vec(),
                ]
                .concat(),
            ),
            WorkUnitOutcome::Ok,
            Reports {
                truncated: true,
                missing: true,
                ..nothing()
            },
        ),
        (
            "no log after the damaged units",
            u(11),
            Holds::Nothing,
            WorkUnitOutcome::Absent,
            Reports {
                without_work_unit: true,
                ..nothing()
            },
        ),
        (
            "only an unfinished end after the damaged units",
            u(12),
            Holds::Log(HALF_A_LINE.to_vec()),
            WorkUnitOutcome::Absent,
            Reports {
                truncated: true,
                without_work_unit: true,
                ..nothing()
            },
        ),
        // The start looks for a file below the folder of the unit whose log
        // names it, so it reports no file that lies there.
        (
            "a file that is there",
            u(13),
            Holds::LogAndFile(
                a_work_unit_started(&u(13), vec![there()]).to_line(),
                there().path,
            ),
            WorkUnitOutcome::Ok,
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
        truncated: r.truncations.iter().any(|c| c.log_path == path),
        missing: r.missing_files.iter().any(|m| m.log_path == path),
        without_work_unit: r.folders_without_work_unit.contains(u),
    }
}

#[test]
fn two_starts_give_each_work_unit_folder_its_read_model_and_one_that_cannot_list_them_fails_on_disk()
 {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    // One data folder holds the units of one repository, one per row.

    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let mut rows = Vec::new();
    // Each unit's folder is made with what its row says.
    for row in work_unit_rows() {
        let (_, u, holds, _, _) = &row;
        let path = work_unit_log_path(data, u);
        fs::create_dir_all(work_unit_folder(data, u)).unwrap();
        match holds {
            Holds::Log(bytes) => fs::write(&path, bytes).unwrap(),
            Holds::LogAndFile(bytes, file) => {
                fs::write(&path, bytes).unwrap();
                let file = file.resolve_against(&work_unit_folder(data, u));
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, b"abc").unwrap();
            }
            #[cfg(unix)]
            Holds::ReadOnlyLog(bytes) => {
                fs::write(&path, bytes).unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
                // A user whom the rights do not stop, as root in a
                // container, can truncate the log, so its row has nothing
                // to show and is left out.
                if fs::OpenOptions::new().write(true).open(&path).is_ok() {
                    continue;
                }
            }
            Holds::Nothing => {}
            Holds::FolderForALog => fs::create_dir(&path).unwrap(),
        }
        rows.push(row);
    }

    // The first start gives each unit what its row says.
    let (first, first_report) = load_logs(data).unwrap();
    for (name, u, _, expected, reported) in &rows {
        let path = work_unit_log_path(data, u);
        assert_eq!(&classify_work_unit(&first, u), expected, "{name}");
        assert_eq!(&reports(&first_report, u, &path), reported, "{name}");
    }

    // The second start truncates nothing. The first one truncated each
    // unfinished end but that of a damaged unit's log, which stays: a start
    // leaves such a log as it found it, or the disk refuses the change.
    let (second, second_report) = load_logs(data).unwrap();
    assert_eq!(second_report.truncations, Vec::new());
    for (name, u, holds, expected, reported) in &rows {
        let path = work_unit_log_path(data, u);
        // Each unit is found as the first start found it.
        assert_eq!(&classify_work_unit(&second, u), expected, "{name}");
        // The second start reports what the row says of the first, but
        // for the truncation.
        let again = Reports {
            truncated: false,
            missing: reported.missing,
            without_work_unit: reported.without_work_unit,
        };
        assert_eq!(reports(&second_report, u, &path), again, "{name}");
        // The log of a damaged unit still holds the bytes that it held.
        match (holds, expected) {
            (Holds::Log(bytes), WorkUnitOutcome::DamagedAtLine(_)) => {
                assert_eq!(&fs::read(&path).unwrap(), bytes, "{name}");
            }
            #[cfg(unix)]
            (Holds::ReadOnlyLog(bytes), _) => {
                assert_eq!(&fs::read(&path).unwrap(), bytes, "{name}");
            }
            // A start makes no log in a folder that has none.
            (Holds::Nothing, _) => assert!(!path.exists(), "{name}"),
            _ => {}
        }
    }

    // On Unix, a start runs without the rights of one folder at a time.
    #[cfg(unix)]
    {
        let good = work_unit_of_feed(1);
        // Without the rights of the folder of unit 1, whose log is good,
        // the start cannot look for that log, which damages the unit as a
        // log that cannot be read does. Each other unit is what its row
        // says.
        without_permissions(&work_unit_folder(data, &good), || {
            let (third, _) = load_logs(data).unwrap();
            for (name, u, _, expected, _) in &rows {
                let expected = if *u == good {
                    &WorkUnitOutcome::Damaged
                } else {
                    expected
                };
                assert_eq!(&classify_work_unit(&third, u), expected, "{name}");
            }
        });
        // Without the rights of the folder of a repository's units, or of
        // the folder of all repositories, the units behind it cannot be
        // listed, so the start fails.
        let work_units = work_units_folder(data, &good.repository_folder_name);
        for folder in [work_units, data.join("repos")] {
            without_permissions(&folder, || {
                let stopped = load_logs(data);
                let folder = folder.display();
                assert!(matches!(stopped, Err(ReadModelError::File(_))), "{folder}");
            });
        }
    }
}

/// The case that a start fails with, without what it carries.
#[derive(Debug, PartialEq)]
enum ReadModelErrorCase {
    /// The root log, at this line where a line stopped it.
    RootLog(Option<usize>),
    /// A newer version in the log of this unit.
    NewerVersion(WorkUnitKey),
    /// The folders of the units could not be listed.
    File,
}

/// Puts into a data folder what a row of the table of failed starts says
/// lies there. Its second argument is the path of
/// `unreadable-line.jsonl` in `fixtures/logs/`, a log whose second line
/// is `not json`.
type Prepare = fn(&Path, &Path);

#[test]
fn a_start_fails_on_an_unreadable_root_log_a_newer_version_and_units_that_cannot_be_listed_on_disk()
{
    let fixture = fixture_path("unreadable-line.jsonl");
    let rows: [(&str, Prepare, ReadModelErrorCase); 4] = [
        (
            "the root log holds a line that cannot be read",
            |data, fixture| {
                fs::copy(fixture, root_log_path(data)).unwrap();
            },
            ReadModelErrorCase::RootLog(Some(2)),
        ),
        (
            "the root log is a folder",
            |data, _| fs::create_dir(root_log_path(data)).unwrap(),
            ReadModelErrorCase::RootLog(None),
        ),
        (
            "unit 1 holds a `WorkUnitStarted` event in version 2",
            |data, _| {
                let u = work_unit_of_feed(1);
                fs::create_dir_all(work_unit_folder(data, &u)).unwrap();
                let line = a_changed_line(&u, r#""v":1"#, r#""v":2"#);
                fs::write(work_unit_log_path(data, &u), line).unwrap();
            },
            ReadModelErrorCase::NewerVersion(work_unit_of_feed(1)),
        ),
        // `repos` is where the folders of the repositories lie, so a file
        // of that name cannot be listed.
        (
            "`repos` is a file",
            |data, _| fs::write(data.join("repos"), b"").unwrap(),
            ReadModelErrorCase::File,
        ),
    ];
    for (name, prepare, expected) in rows {
        let tmp = TempDir::new().unwrap();
        prepare(tmp.path(), &fixture);
        let stopped = match load_logs(tmp.path()) {
            Err(ReadModelError::RootLog {
                source: LogError::UnreadableLine { line, .. },
            }) => ReadModelErrorCase::RootLog(Some(line)),
            Err(ReadModelError::RootLog { .. }) => ReadModelErrorCase::RootLog(None),
            Err(ReadModelError::NewerVersion { work_unit, .. }) => {
                ReadModelErrorCase::NewerVersion(work_unit)
            }
            Err(ReadModelError::File(_)) => ReadModelErrorCase::File,
            Ok((l, _)) => panic!("{name}: the start gave {:?}", l.root_log.read_model),
        };
        assert_eq!(stopped, expected, "{name}");
    }
}

#[test]
fn a_first_start_makes_the_root_log_on_disk() {
    let tmp = TempDir::new().unwrap();
    // The data folder is not there, as at the first start of an owner.
    let data = tmp.path().join("data");
    let (l, r) = load_logs(&data).unwrap();
    assert_eq!(fs::read(root_log_path(&data)).unwrap(), b"");
    assert!(
        l.root_log.read_model.is_empty() && l.work_units.is_empty() && r.truncations.is_empty()
    );
    assert!(r.missing_files.is_empty() && r.folders_without_work_unit.is_empty());
}

/// Returns the keys of the units `numbers` of `repository`.
fn keys_of(repository: &str, numbers: impl IntoIterator<Item = u32>) -> Vec<WorkUnitKey> {
    numbers
        .into_iter()
        .map(|number| WorkUnitKey {
            repository_folder_name: repository.to_owned(),
            number,
        })
        .collect()
}

#[test]
fn next_work_unit_number_is_one_more_than_the_highest_of_its_repository() {
    let rows = [
        ("no unit", Vec::new(), 1),
        ("a unit 4", keys_of("feed-518cce", [4]), 5),
        // The name of a unit's folder has four digits up to 9999, and the
        // numbers go on after it. As texts, `9999` sorts after `10000`.
        (
            "a number of five digits",
            keys_of("feed-518cce", [9_999, 10_000]),
            10_001,
        ),
        // The units of another repository change nothing.
        (
            "a higher number in another repository",
            [keys_of("feed-518cce", [4]), keys_of("shop-0a1b2c", [9])].concat(),
            5,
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
fn claim_work_unit_number_takes_the_first_free_number_after_the_highest_known_in_work_units_on_disk()
 {
    let tmp = TempDir::new().unwrap();
    // Units 1 and 2 are known, and the disk holds no folder of them, so
    // a claim that started at 1 would return unit 1.
    let known = keys_of("feed-518cce", [1, 2]);
    // The disk holds the folder of unit 3, which a claim made before a
    // crash, and that folder keeps its number.
    fs::create_dir_all(work_unit_folder(tmp.path(), &work_unit_of_feed(3))).unwrap();
    let u = claim_work_unit_number(tmp.path(), &known, "feed-518cce").unwrap();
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
