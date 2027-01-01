//! The tests of the correction of a status. Each runs on a real event store in a
//! temporary data folder.

use super::*;
use crate::event::tests::{
    drawn_brief_status, drawn_lessons_status, drawn_work_item_status, worktree_path_of,
};
use crate::event::{
    BriefStatus, LessonsStatus, ReviewChange, RunEnded, StepInvoked, WorkItem,
    WorkItemReviewChange, WorkItemStatus, WorkItems, WorkUnitArchived, WorkUnitFinished,
};
use crate::event_store::messages::{FindWorkUnitError, join_all_tasks};
use crate::event_store::tests::started;
use crate::files::work_unit_log_path;
use crate::log::tests::origin_at_a_fixed_time;
use crate::read_model::tests::CASES_ON_DISK;
use crate::read_model::{TimedStatus, WorkItemReview, latest_status};
use crate::slug::Slug;
use crate::stage_calls::call_stage;
use crate::stage_calls::tests::{
    WORK_ITEM_A_OPTIONS, a_start, append_changed_step, files_below, key_of, kinds_of, lines_added,
    make_crashed_data_folder,
};
use crate::steps::test_stage::TestStage;
use crate::work_unit_change::WorkUnitChange;
use jiff::SignedDuration;
use proptest::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use tempfile::TempDir;
use tokio::runtime::Runtime;

fn slug_of(text: &str) -> Slug {
    Slug::try_from(text.to_owned()).unwrap()
}

/// What a correction can read or change of a unit. The drawn test makes its unit
/// from one. After each correction it works out the next one with `with_status` and
/// `expected_outcome`, which use none of the tested code.
#[derive(Clone, Debug, PartialEq)]
struct UnitState {
    lifecycle_state: WorkUnitLifecycleState,
    brief: Option<BriefStatus>,
    lessons: Option<LessonsStatus>,
    /// The latest status of each work item, by its slug.
    work_items: BTreeMap<Slug, Option<WorkItemStatus>>,
    /// Whether the unit's one run, of the test stage, has not ended.
    has_unfinished_run: bool,
}

impl UnitState {
    /// Returns the state of a unit in flight whose work is done and whose run has
    /// not ended. A unit is in it between the steps `complete` and `report` of the
    /// merge (ADR-26).
    fn with_work_done() -> Self {
        Self {
            lifecycle_state: WorkUnitLifecycleState::InFlight,
            brief: Some(BriefStatus::Planned),
            lessons: Some(LessonsStatus::Recorded),
            work_items: BTreeMap::from([(slug_of("a"), Some(WorkItemStatus::Merged))]),
            has_unfinished_run: true,
        }
    }

    /// Returns the state of the unit whose read model is `u`.
    fn of(u: &WorkUnit) -> Self {
        Self {
            lifecycle_state: u.lifecycle_state,
            brief: latest_status(&u.brief_statuses),
            lessons: latest_status(&u.lessons_statuses),
            work_items: u
                .work_items
                .iter()
                .map(|w| (w.slug.clone(), latest_status(&w.statuses)))
                .collect(),
            has_unfinished_run: u.unfinished_runs().next().is_some(),
        }
    }

    /// Says whether the work is done, by the statuses that finished work has.
    fn is_done(&self) -> bool {
        self.brief == Some(BriefStatus::Planned)
            && self.lessons == Some(LessonsStatus::Recorded)
            && self
                .work_items
                .values()
                .all(|s| *s == Some(WorkItemStatus::Merged))
    }
}

/// The review of the work item `a`, as the drawn test expects it after each correction.
struct ExpectedReview {
    /// Whether `a` has had the status `Reviewed` at any time.
    was_reviewed: bool,
    review: WorkItemReview,
}

impl ExpectedReview {
    /// Returns the review that `make_unit` leaves in a unit with the state `s`.
    fn at_start(s: &UnitState) -> Self {
        Self {
            was_reviewed: s.work_items[&slug_of("a")] == Some(WorkItemStatus::Reviewed),
            review: WorkItemReview {
                is_shown: true,
                approval_withdrawn: false,
            },
        }
    }

    /// Returns the review after the status of `a` changed to `status`.
    fn after(self, status: WorkItemStatus) -> Self {
        let approval_withdrawn = self.was_reviewed && status == WorkItemStatus::Approved;
        Self {
            was_reviewed: self.was_reviewed || status == WorkItemStatus::Reviewed,
            review: WorkItemReview {
                is_shown: self.review.is_shown && !approval_withdrawn,
                approval_withdrawn,
            },
        }
    }
}

/// Makes unit 1 of `feed` in the state `s`. One of its work items is `a`, whose review was
/// shown to the owner.
async fn make_unit(store: &Arc<EventStore>, s: &UnitState) {
    let u = key_of("feed", 1);
    // A start makes the unit with its run.
    let start = a_start("feed", "s1", None, WORK_ITEM_A_OPTIONS);
    call_stage::<TestStage>(store, start).await.unwrap();
    let work_items = s
        .work_items
        .iter()
        .map(|(slug, status)| WorkItem {
            slug: slug.clone(),
            ticket: None,
            status: *status,
        })
        .collect::<Vec<_>>();
    // A step of that run gives the work items and all statuses.
    append_changed_step(store, &u, |i| StepInvoked {
        work_items: Some(WorkItems::try_from(work_items).unwrap()),
        brief_status: s.brief,
        lessons_status: s.lessons,
        review_change: Some(WorkItemReviewChange {
            work_item: slug_of("a"),
            change: ReviewChange::Shown,
        }),
        ..i
    })
    .await;
    // Then the run ends, and the unit is archived or finished, where `s` says so.
    let o = origin_at_a_fixed_time();
    if !s.has_unfinished_run {
        let unit = store.find_work_unit(&u).await.unwrap();
        let ended = RunEnded {
            run: unit.runs[0].id,
            stage: unit.runs[0].stage.clone(),
        };
        store
            .append_to_work_unit_log(&u, ended, o.clone(), Vec::new())
            .await
            .unwrap();
    }
    match s.lifecycle_state {
        WorkUnitLifecycleState::InFlight => {}
        WorkUnitLifecycleState::Archived => {
            store
                .append_to_work_unit_log(&u, WorkUnitArchived {}, o, Vec::new())
                .await
                .unwrap();
        }
        WorkUnitLifecycleState::Finished => {
            store
                .append_to_work_unit_log(&u, WorkUnitFinished {}, o, Vec::new())
                .await
                .unwrap();
        }
    }
    let unit = store.find_work_unit(&u).await.unwrap();
    assert_eq!(UnitState::of(&unit), *s, "the unit is made as asked");
}

fn drawn_unit_state() -> impl Strategy<Value = UnitState> {
    let lifecycle_state = || {
        prop::sample::select(vec![
            WorkUnitLifecycleState::InFlight,
            WorkUnitLifecycleState::Archived,
            WorkUnitLifecycleState::Finished,
        ])
    };
    let any_state = (
        lifecycle_state(),
        prop::option::of(drawn_brief_status()),
        prop::option::of(drawn_lessons_status()),
        prop::option::of(drawn_work_item_status()),
        prop::option::of(prop::option::of(drawn_work_item_status())),
        any::<bool>(),
    )
        .prop_map(
            |(lifecycle_state, brief, lessons, a, b, has_unfinished_run)| {
                let b = b.map(|status| (slug_of("b"), status));
                UnitState {
                    lifecycle_state,
                    brief,
                    lessons,
                    work_items: std::iter::once((slug_of("a"), a)).chain(b).collect(),
                    has_unfinished_run,
                }
            },
        );
    // The work is done, or lacks the last status of its work item. One correction
    // then completes or reopens it, which the state above seldom leads to.
    let near_the_end = (lifecycle_state(), any::<bool>(), any::<bool>()).prop_map(
        |(lifecycle_state, is_merged, has_unfinished_run)| {
            let status = if is_merged {
                WorkItemStatus::Merged
            } else {
                WorkItemStatus::Reviewed
            };
            UnitState {
                lifecycle_state,
                work_items: BTreeMap::from([(slug_of("a"), Some(status))]),
                has_unfinished_run,
                ..UnitState::with_work_done()
            }
        },
    );
    prop_oneof![
        2 => any_state,
        2 => near_the_end,
        1 => Just(UnitState::with_work_done()),
    ]
}

/// A correction as the drawn test makes it in unit 1.
#[derive(Clone, Debug)]
struct DrawnCorrection {
    correction: StatusCorrection,
    reopens: bool,
    /// Whether it names the repository `site`, which has no unit.
    is_elsewhere: bool,
    /// Whether the test makes it twice in a row.
    is_repeated: bool,
}

fn drawn_correction() -> impl Strategy<Value = DrawnCorrection> {
    let slug = prop_oneof![
        5 => Just("a"),
        2 => Just("b"),
        1 => Just("unknown"),
    ];
    // At least half of the corrections of a work item set `Merged`, so that many of
    // them complete the work.
    let work_item = (
        slug,
        prop_oneof![drawn_work_item_status(), Just(WorkItemStatus::Merged)],
    )
        .prop_map(|(slug, status)| StatusCorrection::WorkItem {
            work_item: slug_of(slug),
            status,
        });
    let correction = prop_oneof![
        1 => drawn_brief_status().prop_map(StatusCorrection::Brief),
        1 => drawn_lessons_status().prop_map(StatusCorrection::Lessons),
        2 => work_item,
    ];
    (
        correction,
        any::<bool>(),
        prop::bool::weighted(0.1),
        any::<bool>(),
    )
        .prop_map(
            |(correction, reopens, is_elsewhere, is_repeated)| DrawnCorrection {
                correction,
                reopens,
                is_elsewhere,
                is_repeated,
            },
        )
}

/// What the table in `expected_outcome` says of a correction. A correction in
/// another repository or of an unknown work item is not in the table.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    NoBrief,
    RefusedAsFinished,
    /// The status holds already.
    NothingToCorrect,
    /// The status changes, and the unit is then in this state.
    Corrected(WorkUnitLifecycleState),
}

/// Returns the outcome of a correction in a unit in the state `before`. `changes`
/// says whether the correction gives another status than the one that holds, and
/// `done` whether the work is done with the status that it gives.
fn expected_outcome(before: &UnitState, changes: bool, done: bool, reopens: bool) -> Outcome {
    use WorkUnitLifecycleState::{Archived, Finished, InFlight};
    // The first row that fits decides, by the rules of ADR-26. A unit whose brief has
    // no status takes no correction at all. A status that holds already is no error
    // in a finished unit, so that a command can be run again. The owner gave an
    // archived unit up, so a correction does not take it back.
    match (before.brief, changes, before.lifecycle_state, done, reopens) {
        (None, _, _, _, _) => Outcome::NoBrief,
        (_, false, _, _, _) => Outcome::NothingToCorrect,
        (_, true, Finished, _, false) => Outcome::RefusedAsFinished,
        (_, true, Finished, _, true) | (_, true, InFlight, false, _) => {
            Outcome::Corrected(InFlight)
        }
        (_, true, InFlight, true, _) => Outcome::Corrected(Finished),
        (_, true, Archived, _, _) => Outcome::Corrected(Archived),
    }
}

/// Returns `before` with the status that the correction `c` gives, and the change of
/// that status. The lifecycle state is still that of `before`, and `expected_outcome`
/// says which one follows. The change is `None` where the unit has the status
/// already. The whole result is `None` where the unit has no work item that `c`
/// names.
fn with_status(
    before: &UnitState,
    c: &StatusCorrection,
) -> Option<(UnitState, Option<WorkUnitChange>)> {
    let mut after = before.clone();
    // Each `replace` puts the new status into `after` and returns the old one.
    let change = match c {
        StatusCorrection::Brief(new_value) => WorkUnitChange::BriefStatus {
            old_value: after.brief.replace(*new_value),
            new_value: *new_value,
        },
        StatusCorrection::Lessons(new_value) => WorkUnitChange::LessonsStatus {
            old_value: after.lessons.replace(*new_value),
            new_value: *new_value,
        },
        StatusCorrection::WorkItem { work_item, status } => WorkUnitChange::WorkItemStatus {
            work_item: work_item.clone(),
            old_value: after.work_items.get_mut(work_item)?.replace(*status),
            new_value: Some(*status),
        },
    };
    let has_changed = after != *before;
    Some((after, has_changed.then_some(change)))
}

/// Returns when the latest status of what `c` names in `u` was given.
fn latest_status_time(u: &WorkUnit, c: &StatusCorrection) -> Option<Timestamp> {
    fn time_of<S>(statuses: &[TimedStatus<S>]) -> Option<Timestamp> {
        statuses.last().map(|s| s.since)
    }
    match c {
        StatusCorrection::Brief(_) => time_of(&u.brief_statuses),
        StatusCorrection::Lessons(_) => time_of(&u.lessons_statuses),
        StatusCorrection::WorkItem { work_item, .. } => {
            let w = u.work_items.iter().find(|w| w.slug == *work_item)?;
            time_of(&w.statuses)
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_correction_leaves_the_unit_as_the_table_says_and_reports_what_changed_on_disk(
        start in drawn_unit_state(),
        corrections in prop::collection::vec(drawn_correction(), 1..=6),
    ) {
        // The corrections run one after the other in one unit, and `state` holds what
        // the unit should be.

        let tmp = TempDir::new().unwrap();
        let rt = Runtime::new().unwrap();
        let (store, _panic_notices) = started(&rt, tmp.path());
        let u = key_of("feed", 1);
        rt.block_on(make_unit(&store, &start));
        // katai knows the repository `site`, which has no unit.
        let (feed, site) = (worktree_path_of("/src/feed"), worktree_path_of("/src/site"));
        rt.block_on(store.find_or_record_repository(&site, origin_at_a_fixed_time())).unwrap();

        let calls = corrections
            .into_iter()
            .flat_map(|c| vec![c.clone(); if c.is_repeated { 2 } else { 1 }]);
        let log_path = work_unit_log_path(tmp.path(), &u);
        let mut review = ExpectedReview::at_start(&start);
        let mut state = start;
        for (c, seconds) in calls.zip(1..) {
            // Each correction has a time of its own, so the time of a status tells
            // which correction gave it.
            let mut o = origin_at_a_fixed_time();
            o.at += SignedDuration::from_secs(seconds);
            let at = o.at;
            let log_before = fs::read(&log_path).unwrap();
            let worktree = if c.is_elsewhere { &site } else { &feed };
            let answer = rt.block_on(correct_status(
                &store,
                worktree.clone(),
                1,
                c.correction.clone(),
                c.reopens,
                o,
            ));
            let unit = rt.block_on(store.find_work_unit(&u)).unwrap();
            let writes_nothing = fs::read(&log_path).unwrap() == log_before;

            // A refused correction gives its error and leaves the log as it was, and
            // the next correction follows.
            let corrected = with_status(&state, &c.correction);
            let (corrected, status_change) = match corrected {
                _ if c.is_elsewhere => {
                    let is_unknown = matches!(
                        answer,
                        Err(StatusCorrectionError::Turn(TurnError::FindWorkUnit(
                            FindWorkUnitError::UnknownWorkUnit { .. }
                        )))
                    );
                    prop_assert!(is_unknown, "{:?}", answer);
                    prop_assert!(writes_nothing);
                    continue;
                }
                None => {
                    prop_assert!(matches!(answer, Err(StatusCorrectionError::UnknownWorkItem(_))));
                    prop_assert!(writes_nothing);
                    continue;
                }
                Some(corrected) => corrected,
            };
            let changes = corrected != state;
            let outcome = expected_outcome(&state, changes, corrected.is_done(), c.reopens);
            let mut expected = match outcome {
                Outcome::NoBrief => {
                    let has_no_brief = matches!(answer, Err(StatusCorrectionError::NoBrief { .. }));
                    prop_assert!(has_no_brief, "{:?}", answer);
                    prop_assert!(writes_nothing);
                    continue;
                }
                Outcome::RefusedAsFinished => {
                    let e = answer.unwrap_err();
                    let is_finished = matches!(e, StatusCorrectionError::WorkUnitFinished { .. });
                    prop_assert!(is_finished, "{:?}", e);
                    prop_assert!(writes_nothing);
                    continue;
                }
                Outcome::NothingToCorrect => state.clone(),
                Outcome::Corrected(lifecycle_state) => {
                    prop_assert_eq!(latest_status_time(&unit, &c.correction), Some(at));
                    UnitState { lifecycle_state, ..corrected }
                }
            };
            // For an accepted correction, the unit, the log and the reported changes
            // are checked.
            //
            // No run goes on in a unit that was finished before the correction or
            // is finished after it.
            let finished = WorkUnitLifecycleState::Finished;
            let ends_run = state.has_unfinished_run
                && (state.lifecycle_state == finished || expected.lifecycle_state == finished);
            expected.has_unfinished_run = state.has_unfinished_run && !ends_run;
            prop_assert_eq!(&UnitState::of(&unit), &expected, "{:?}", c);
            prop_assert_eq!(writes_nothing, expected == state);

            let run_ended = ends_run.then(|| WorkUnitChange::RunEnded { stage: "test".to_owned() });
            let (old_value, new_value) = (state.lifecycle_state, expected.lifecycle_state);
            let lifecycle_change = (old_value != new_value)
                .then_some(WorkUnitChange::LifecycleState { old_value, new_value });
            // `find_work_unit_changes` puts the changes in this order.
            let reported = WorkUnitChanges {
                work_unit: u.clone(),
                changes: [status_change, run_ended, lifecycle_change]
                    .into_iter()
                    .flatten()
                    .collect(),
            };
            prop_assert_eq!(answer.unwrap(), reported, "{:?}", c);
            let a = slug_of("a");
            if expected.work_items[&a] != state.work_items[&a] {
                review = review.after(expected.work_items[&a].expect("a correction gives one"));
            }
            let corrected_a = unit.work_items.iter().find(|w| w.slug == a).unwrap();
            prop_assert_eq!(corrected_a.review(), review.review);
            state = expected;
        }
        rt.block_on(join_all_tasks(store.close()));
    }
}

/// Makes unit 1 of `feed` with the state `s` and corrects the status of its work
/// item `a` to `status`, which writes events of the kinds `expected_kinds`. A crash
/// can leave none of these events, some of them or all. For each such number of
/// events it corrects the status again in a data folder with only these, and checks
/// that the unit is the same as after the whole correction. `case` names the
/// correction in a failure.
fn check_cut_correction(
    case: &str,
    s: &UnitState,
    status: WorkItemStatus,
    expected_kinds: &[&str],
) {
    let rt = Runtime::new().unwrap();
    let u = key_of("feed", 1);
    // A unit in flight needs no `reopens`, and it does no harm there.
    let reopens = true;
    let correct = |store: &Arc<EventStore>| {
        let correction = StatusCorrection::WorkItem {
            work_item: slug_of("a"),
            status,
        };
        rt.block_on(correct_status(
            store,
            worktree_path_of("/src/feed"),
            1,
            correction,
            reopens,
            origin_at_a_fixed_time(),
        ))
        .unwrap();
        rt.block_on(store.find_work_unit(&u)).unwrap()
    };

    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let (store, _panic_notices) = started(&rt, data);
    rt.block_on(make_unit(&store, s));
    let before = files_below(data);
    let whole = correct(&store);
    rt.block_on(join_all_tasks(store.close()));

    let added = lines_added(&work_unit_log_path(data, &u), &before);
    assert_eq!(kinds_of(&added), expected_kinds, "{case}");

    for kept in 0..=added.len() {
        let cut = make_crashed_data_folder(data, &before, &added[..kept]);
        let (store, _panic_notices) = started(&rt, cut.path());
        assert_eq!(correct(&store), whole, "{case}, {kept} lines kept");
        rt.block_on(join_all_tasks(store.close()));
    }
}

#[test]
fn a_correction_whose_caller_leaves_runs_to_its_end_on_disk() {
    // This test is an example, because its case is a caller that leaves, and no
    // drawn value changes it.
    let tmp = TempDir::new().unwrap();
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, tmp.path());
    rt.block_on(make_unit(&store, &UnitState::with_work_done()));
    let correct = || {
        let correction = StatusCorrection::Lessons(LessonsStatus::Waiting);
        let (c, o) = (worktree_path_of("/src/feed"), origin_at_a_fixed_time());
        correct_status(&store, c, 1, correction, false, o)
    };

    // The correction is polled once, so that it asks for its turn, and dropped.
    // The same correction after it is served later and finds the status changed.
    let repeated = rt.block_on(async {
        tokio::select! {
            biased;
            _ = correct() => {}
            () = std::future::ready(()) => {}
        }
        correct().await.unwrap()
    });
    assert_eq!(repeated.changes, []);
    let unit = rt
        .block_on(store.find_work_unit(&key_of("feed", 1)))
        .unwrap();
    assert_eq!(UnitState::of(&unit).lessons, Some(LessonsStatus::Waiting));
    rt.block_on(join_all_tasks(store.close()));
}

#[test]
fn a_correction_that_a_crash_cut_off_is_completed_by_a_repeat_on_disk() {
    // This test is an example, because a drawn unit seldom gets a correction that
    // writes two events. Both corrections below write two.
    let done = UnitState::with_work_done();
    // The correction finishes the unit and ends its run.
    let almost_done = UnitState {
        work_items: BTreeMap::from([(slug_of("a"), Some(WorkItemStatus::Reviewed))]),
        ..done.clone()
    };
    check_cut_correction(
        "finishes the unit",
        &almost_done,
        WorkItemStatus::Merged,
        &["status_corrected", "run_ended"],
    );
    // An earlier crash left the run, and the correction reopens the unit.
    let finished_with_a_run = UnitState {
        lifecycle_state: WorkUnitLifecycleState::Finished,
        ..done
    };
    check_cut_correction(
        "reopens a finished unit with a run",
        &finished_with_a_run,
        WorkItemStatus::Approved,
        &["run_ended", "status_corrected"],
    );
}
