//! The tests of the workflow. They run on units that they build as values,
//! because the workflow reads no log and no file.

use super::*;
use crate::event::EventId;
use crate::event::tests::{
    WorkItem, drawn_brief_status, drawn_lessons_status, drawn_work_items, resolved_path_of,
};
use crate::read_model::{Run, TimedStatus, WorkUnitLifecycleState};
use crate::repository_state::{BranchName, LookupSource, PullRequestLookupResult};
use crate::slug::drawn_slug;
use crate::typed_key::TextSerializable;
use jiff::Timestamp;
use proptest::prelude::*;
use std::collections::BTreeMap;

/// The statuses of a brief whose plans are reported.
const PLANNED: &[BriefStatus] = &[BriefStatus::Seeded, BriefStatus::Planned];
/// The statuses of lessons that are recorded.
const RECORDED: &[LessonsStatus] = &[LessonsStatus::Waiting, LessonsStatus::Recorded];
/// The statuses of a work item up to each status, the latest last.
const DRAFT: &[WorkItemStatus] = &[WorkItemStatus::Draft];
const APPROVED: &[WorkItemStatus] = &[WorkItemStatus::Draft, WorkItemStatus::Approved];
const REVIEWED: &[WorkItemStatus] = &[
    WorkItemStatus::Draft,
    WorkItemStatus::Approved,
    WorkItemStatus::Reviewed,
];
const MERGED: &[WorkItemStatus] = &[
    WorkItemStatus::Draft,
    WorkItemStatus::Approved,
    WorkItemStatus::Reviewed,
    WorkItemStatus::Merged,
];
/// The statuses of a work item for which the merge withdrew the approval of
/// its pull request. The approval of its plan stands, so it is `approved`
/// again.
const WITHDRAWN: &[WorkItemStatus] = &[
    WorkItemStatus::Draft,
    WorkItemStatus::Approved,
    WorkItemStatus::Reviewed,
    WorkItemStatus::Approved,
];

/// Returns `statuses` as the read model holds them. Their times are all the
/// same, because the workflow reads no time.
fn timed<S: Copy>(statuses: &[S]) -> Vec<TimedStatus<S>> {
    statuses
        .iter()
        .map(|s| TimedStatus {
            status: *s,
            since: Timestamp::UNIX_EPOCH,
        })
        .collect()
}

fn slug_of(text: &str) -> Slug {
    Slug::try_from(text.to_owned()).unwrap()
}

pub(crate) fn work_item(slug: Slug, statuses: &[WorkItemStatus]) -> WorkItemState {
    WorkItemState {
        slug,
        ticket: None,
        statuses: timed(statuses),
        latest_activity: None,
        is_review_shown: false,
    }
}

/// Returns a run of `stage` that has not ended. Its id is read as JSON,
/// because only the event of a start gives an id.
fn unfinished_run(stage: WorkflowStage) -> Run {
    let id = serde_json::to_value(EventId::at(Timestamp::UNIX_EPOCH)).unwrap();
    Run {
        id: serde_json::from_value(id).unwrap(),
        stage: stage.word().to_owned(),
        worktree: resolved_path_of("/feed"),
        deferred_start: None,
        current_step: None,
        repo_state: None,
        ended: false,
    }
}

fn ended_run(stage: WorkflowStage) -> Run {
    Run {
        ended: true,
        ..unfinished_run(stage)
    }
}

pub(crate) fn work_unit(
    runs: Vec<Run>,
    brief: &[BriefStatus],
    work_items: Vec<WorkItemState>,
    lessons: &[LessonsStatus],
) -> WorkUnit {
    WorkUnit {
        start_event_id: EventId::at(Timestamp::UNIX_EPOCH),
        last_holder: None,
        lifecycle_state: WorkUnitLifecycleState::InFlight,
        runs,
        work_items,
        brief_statuses: timed(brief),
        lessons_statuses: timed(lessons),
        artifact_manifest: BTreeMap::new(),
    }
}

fn work_unit_without_brief(runs: Vec<Run>) -> WorkUnit {
    work_unit(runs, &[], Vec::new(), &[])
}

/// Returns a unit whose seed ended, with a work item for each entry of
/// `work_items`, which holds its slug and its statuses.
fn seeded_work_unit(
    brief: &[BriefStatus],
    work_items: &[(&str, &[WorkItemStatus])],
    lessons: &[LessonsStatus],
) -> WorkUnit {
    work_unit(
        vec![ended_run(WorkflowStage::Seed)],
        brief,
        work_items
            .iter()
            .map(|(slug, statuses)| work_item(slug_of(slug), statuses))
            .collect(),
        lessons,
    )
}

#[test]
fn stages_are_listed_by_name_in_workflow_order() {
    assert_eq!(
        WorkflowStage::words(),
        ["setup", "seed", "plan", "build", "retrospective", "merge"]
    );
}

// The drawn tests below cover the units with a planned brief and a work item
// without an approved plan, and those with recorded lessons.
#[test]
fn each_combination_of_statuses_gives_its_stage() {
    let seeded = &[BriefStatus::Seeded];
    let waiting = &[LessonsStatus::Waiting];
    // Each row has a name, a unit, the slugs of its work items with passing
    // checks and the stage that the unit waits for.
    let rows: [(&str, WorkUnit, &[&str], Option<WorkflowStage>); 13] = [
        (
            "no brief, and the seed runs",
            work_unit_without_brief(vec![unfinished_run(WorkflowStage::Seed)]),
            &[],
            Some(WorkflowStage::Seed),
        ),
        // A seed that ended without a brief can be started again in its unit.
        (
            "no brief, and the seed ended",
            work_unit_without_brief(vec![ended_run(WorkflowStage::Seed)]),
            &[],
            Some(WorkflowStage::Seed),
        ),
        (
            "no brief, and the seed led to setup",
            work_unit_without_brief(vec![
                unfinished_run(WorkflowStage::Seed),
                unfinished_run(WorkflowStage::Setup),
            ]),
            &[],
            Some(WorkflowStage::Seed),
        ),
        (
            "no brief, and setup was typed alone",
            work_unit_without_brief(vec![unfinished_run(WorkflowStage::Setup)]),
            &[],
            None,
        ),
        (
            "a seeded brief",
            seeded_work_unit(seeded, &[("a", &[])], &[]),
            &[],
            Some(WorkflowStage::Plan),
        ),
        (
            "a seeded brief beside approved work items",
            seeded_work_unit(seeded, &[("a", APPROVED), ("b", APPROVED)], &[]),
            &[],
            Some(WorkflowStage::Plan),
        ),
        (
            "a planned brief without a work item",
            seeded_work_unit(PLANNED, &[], &[]),
            &[],
            Some(WorkflowStage::Plan),
        ),
        (
            "all approved",
            seeded_work_unit(PLANNED, &[("a", APPROVED), ("b", APPROVED)], &[]),
            &[],
            Some(WorkflowStage::Build),
        ),
        (
            "all reviewed and green, and no lessons",
            seeded_work_unit(PLANNED, &[("a", REVIEWED), ("b", REVIEWED)], &[]),
            &["a", "b"],
            Some(WorkflowStage::Build),
        ),
        (
            "waiting lessons, and an approved work item with a green head",
            seeded_work_unit(PLANNED, &[("a", REVIEWED), ("b", APPROVED)], waiting),
            &["a", "b"],
            Some(WorkflowStage::Build),
        ),
        (
            "waiting lessons, and one head that is not green",
            seeded_work_unit(PLANNED, &[("a", REVIEWED), ("b", REVIEWED)], waiting),
            &["a"],
            Some(WorkflowStage::Build),
        ),
        (
            "waiting lessons, all reviewed and green",
            seeded_work_unit(PLANNED, &[("a", REVIEWED), ("b", REVIEWED)], waiting),
            &["a", "b"],
            Some(WorkflowStage::Retrospective),
        ),
        (
            "waiting lessons, one merged and the other green",
            seeded_work_unit(PLANNED, &[("a", MERGED), ("b", REVIEWED)], waiting),
            &["b"],
            Some(WorkflowStage::Retrospective),
        ),
    ];
    for (name, u, slugs, expected) in rows {
        let with_passing_checks = slugs.iter().map(|s| slug_of(s)).collect();
        assert_eq!(current_stage(&u, &with_passing_checks), expected, "{name}");
    }
}

/// Draws whether a work item counts as one with passing checks, and what a lookup
/// says of its pull request that leads to that.
fn drawn_lookup() -> impl Strategy<Value = (bool, PullRequestLookupResult)> {
    use ChecksState::{Failed, None as NoCheck, Passed, Pending};
    use PullRequestState::{Closed, Merged, Open};
    let pull_request = |state: PullRequestState, checks: &'static [ChecksState]| {
        prop::sample::select(checks).prop_map(move |checks| {
            Some(PullRequest {
                state,
                checks,
                base_branch: BranchName::parse("main").unwrap(),
                merged_at: None,
                merge_commit: None,
            })
        })
    };
    let green = prop_oneof![
        pull_request(Merged, ChecksState::ALL),
        pull_request(Open, &[Passed, NoCheck]),
    ];
    let not_green = prop_oneof![
        Just(None),
        pull_request(Closed, ChecksState::ALL),
        pull_request(Open, &[Pending, Failed]),
    ];
    // The source is drawn because an answer of the session counts as much as a
    // read of katai does.
    let source = prop::sample::select(vec![
        LookupSource::Katai,
        LookupSource::Session {
            read_error: "no login".to_owned(),
        },
    ]);
    let counted = prop_oneof![
        green.prop_map(|p| (true, p)),
        not_green.prop_map(|p| (false, p)),
    ];
    (counted, source).prop_map(|((counts, pull_request), source)| {
        let lookup = PullRequestLookupResult {
            pull_request,
            source,
        };
        (counts, lookup)
    })
}

proptest! {
    #[test]
    fn a_work_item_has_passing_checks_where_its_pull_request_is_merged_passed_or_without_a_check(
        drawn in prop::collection::btree_map(drawn_slug(), drawn_lookup(), 0..=4),
    ) {
        let expected: BTreeSet<_> = drawn
            .iter()
            .filter(|(_, (counts, _))| *counts)
            .map(|(slug, _)| slug.clone())
            .collect();
        let r = RepositoryState {
            read_at: Timestamp::UNIX_EPOCH,
            pull_requests: Some(drawn.into_iter().map(|(slug, (_, l))| (slug, l)).collect()),
            default_branch: None,
        };
        prop_assert_eq!(find_work_items_with_passing_checks(&r), expected);
    }
}

/// Draws which of the work items `a` to `d` have passing checks.
fn drawn_passing_checks() -> impl Strategy<Value = BTreeSet<Slug>> {
    prop::sample::subsequence(vec!["a", "b", "c", "d"], 0..=4)
        .prop_map(|slugs| slugs.into_iter().map(slug_of).collect())
}

proptest! {
    #[test]
    fn missing_plan_leads_to_the_plan_whatever_the_lessons_say(
        unplanned in prop::sample::select(vec![&[], DRAFT]),
        other in prop::sample::select(vec![APPROVED, REVIEWED, MERGED]),
        lessons in prop::option::of(drawn_lessons_status()),
        with_passing_checks in drawn_passing_checks(),
    ) {
        let u = seeded_work_unit(
            PLANNED,
            &[("a", other), ("b", unplanned)],
            lessons.as_slice(),
        );
        prop_assert_eq!(current_stage(&u, &with_passing_checks), Some(WorkflowStage::Plan));
    }

    #[test]
    fn once_lessons_are_recorded_only_an_approved_work_item_leads_to_the_build(
        histories in prop::collection::vec(
            prop::sample::select(vec![APPROVED, REVIEWED, WITHDRAWN, MERGED]),
            1..=4,
        ),
        with_passing_checks in drawn_passing_checks(),
    ) {
        let work_items: Vec<_> = ["a", "b", "c", "d"]
            .into_iter()
            .zip(histories.iter().copied())
            .collect();
        let u = seeded_work_unit(PLANNED, &work_items, RECORDED);

        let latest: Vec<_> = histories.iter().filter_map(|h| h.last()).collect();
        let expected = if latest.contains(&&WorkItemStatus::Approved) {
            Some(WorkflowStage::Build)
        } else if latest.iter().all(|s| **s == WorkItemStatus::Merged) {
            None
        } else {
            Some(WorkflowStage::Merge)
        };
        // `expected` reads no checks, so the drawn checks must not change the
        // stage.
        prop_assert_eq!(current_stage(&u, &with_passing_checks), expected);
    }

    #[test]
    fn work_unit_has_a_stage_until_it_is_merged_with_recorded_lessons(
        brief in prop::option::of(drawn_brief_status()),
        lessons in prop::option::of(drawn_lessons_status()),
        // Each work item comes with whether its checks pass.
        drawn in drawn_work_items().prop_flat_map(|w| {
            let items: Vec<WorkItem> = w.into();
            let passing = prop::collection::vec(any::<bool>(), items.len());
            (Just(items), passing)
        }),
    ) {
        let (items, passing) = drawn;
        let with_passing_checks = items
            .iter()
            .zip(passing)
            .filter(|(_, passes)| *passes)
            .map(|(i, _)| i.slug.clone())
            .collect();
        // A unit without a brief has a stage only where a seed ran, so each
        // drawn unit has a run of the seed.
        let u = work_unit(
            vec![ended_run(WorkflowStage::Seed)],
            brief.as_slice(),
            items
                .iter()
                .map(|i| work_item(i.slug.clone(), i.status.as_slice()))
                .collect(),
            lessons.as_slice(),
        );

        let is_done = brief == Some(BriefStatus::Planned)
            && !items.is_empty()
            && items.iter().all(|i| i.status == Some(WorkItemStatus::Merged))
            && lessons == Some(LessonsStatus::Recorded);
        let stage = current_stage(&u, &with_passing_checks);
        prop_assert_eq!(stage.is_none(), is_done);
        // No status leads to `setup`, so it is never the stage that the unit
        // has.
        prop_assert_ne!(stage, Some(WorkflowStage::Setup));

        // Without the run of the seed, a unit without a brief waits for no
        // stage, and its work is still not done.
        prop_assert_eq!(is_work_done(&WorkUnit { runs: Vec::new(), ..u }), is_done);
    }
}
