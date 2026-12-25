//! The tests of the workflow. They run on units that they build as values,
//! because the workflow reads no log and no file.

use super::*;
use crate::event::EventId;
use crate::event::tests::{WorkItem, drawn_brief_status, drawn_lessons_status, drawn_work_items};
use crate::state::{Run, TimedStatus};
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
/// The statuses of a work item whose approval the merge withdrew.
const WITHDRAWN: &[WorkItemStatus] = &[
    WorkItemStatus::Draft,
    WorkItemStatus::Approved,
    WorkItemStatus::Reviewed,
    WorkItemStatus::Approved,
];

/// Returns `statuses` as the state holds them. Their times are all the same,
/// because the workflow reads no time.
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

fn work_item(slug: Slug, statuses: &[WorkItemStatus]) -> WorkItemState {
    WorkItemState {
        slug,
        ticket: None,
        statuses: timed(statuses),
    }
}

/// Returns a run of `stage`. Its id is read as JSON, because only the event
/// of a start gives one.
fn run_of(stage: WorkflowStage, ended: bool) -> Run {
    let id = serde_json::to_value(EventId::at(Timestamp::UNIX_EPOCH)).unwrap();
    Run {
        id: serde_json::from_value(id).unwrap(),
        stage: stage.word().to_owned(),
        checkout: serde_json::from_value("/feed".into()).unwrap(),
        current_step: None,
        ended,
    }
}

fn work_unit(
    runs: Vec<Run>,
    brief: &[BriefStatus],
    work_items: Vec<WorkItemState>,
    lessons: &[LessonsStatus],
) -> WorkUnit {
    WorkUnit {
        started: EventId::at(Timestamp::UNIX_EPOCH),
        runs,
        work_items,
        brief_statuses: timed(brief),
        lessons_statuses: timed(lessons),
        artifact_manifest: BTreeMap::new(),
    }
}

/// Returns a unit without a brief that has a run for each entry of `runs`,
/// which holds the stage and whether the run ended.
fn work_unit_without_brief(runs: &[(WorkflowStage, bool)]) -> WorkUnit {
    let runs = runs.iter().map(|(s, ended)| run_of(*s, *ended)).collect();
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
        vec![run_of(WorkflowStage::Seed, true)],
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

#[test]
fn each_combination_of_statuses_gives_its_stage() {
    let seeded = &[BriefStatus::Seeded];
    let waiting = &[LessonsStatus::Waiting];
    // Each row has a name, a unit, the slugs of its work items with passing
    // checks and the stage that the unit waits for. The units with recorded
    // lessons are in the next test.
    let rows: [(&str, WorkUnit, &[&str], Option<WorkflowStage>); 15] = [
        (
            "no brief, and the seed runs",
            work_unit_without_brief(&[(WorkflowStage::Seed, false)]),
            &[],
            Some(WorkflowStage::Seed),
        ),
        (
            "no brief, and the seed ended",
            work_unit_without_brief(&[(WorkflowStage::Seed, true)]),
            &[],
            Some(WorkflowStage::Seed),
        ),
        (
            "no brief, and the seed led to setup",
            work_unit_without_brief(&[(WorkflowStage::Seed, false), (WorkflowStage::Setup, false)]),
            &[],
            Some(WorkflowStage::Seed),
        ),
        (
            "no brief, and setup was typed alone",
            work_unit_without_brief(&[(WorkflowStage::Setup, false)]),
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
            "one draft",
            seeded_work_unit(PLANNED, &[("a", APPROVED), ("b", DRAFT)], &[]),
            &[],
            Some(WorkflowStage::Plan),
        ),
        (
            "one work item without a status",
            seeded_work_unit(PLANNED, &[("a", APPROVED), ("b", &[])], &[]),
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
    for (name, u, green, expected) in rows {
        let green = green.iter().map(|s| slug_of(s)).collect();
        assert_eq!(current_stage(&u, &green), expected, "{name}");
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
        green in drawn_passing_checks(),
    ) {
        let u = seeded_work_unit(
            PLANNED,
            &[("a", other), ("b", unplanned)],
            lessons.as_slice(),
        );
        prop_assert_eq!(current_stage(&u, &green), Some(WorkflowStage::Plan));
    }

    #[test]
    fn once_lessons_are_recorded_only_an_approved_work_item_leads_to_the_build(
        histories in prop::collection::vec(
            prop::sample::select(vec![APPROVED, REVIEWED, WITHDRAWN, MERGED]),
            1..=4,
        ),
        green in drawn_passing_checks(),
        other_green in drawn_passing_checks(),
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
        prop_assert_eq!(current_stage(&u, &green), expected);
        prop_assert_eq!(current_stage(&u, &other_green), expected);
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
        let green = items
            .iter()
            .zip(passing)
            .filter(|(_, passes)| *passes)
            .map(|(i, _)| i.slug.clone())
            .collect();
        let u = work_unit(
            vec![run_of(WorkflowStage::Seed, true)],
            brief.as_slice(),
            items
                .iter()
                .map(|i| work_item(i.slug.clone(), i.status.as_slice()))
                .collect(),
            lessons.as_slice(),
        );

        let is_finished = brief == Some(BriefStatus::Planned)
            && !items.is_empty()
            && items.iter().all(|i| i.status == Some(WorkItemStatus::Merged))
            && lessons == Some(LessonsStatus::Recorded);
        let stage = current_stage(&u, &green);
        prop_assert_eq!(stage.is_none(), is_finished);
        prop_assert_ne!(stage, Some(WorkflowStage::Setup));
    }
}
