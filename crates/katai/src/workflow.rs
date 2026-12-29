//! The workflow: the stages that a unit passes, in their order, and which of
//! them a unit waits for (ADR-10). The statuses come from the read model of
//! the unit. Which work items have passing checks comes from the repository
//! state of the run. The module also says when the work of a unit is done, which
//! unit is that of `setup` typed alone, which runs a start ends and which unit
//! is archived once its session leaves it (ADR-26).

use std::collections::BTreeSet;

use crate::event::{BriefStatus, LessonsStatus, WorkItemStatus};
use crate::read_model::{Run, WorkItemState, WorkUnit, WorkUnitLifecycleState, latest_status};
use crate::repository_state::{ChecksState, PullRequest, PullRequestState, RepositoryState};
use crate::slug::Slug;
use crate::word_enum::WordEnum;

#[cfg(test)]
pub(crate) mod tests;

/// A stage that a unit passes. `doc/stages.md` says what each does.
/// The test stage in `steps/test_stage.rs` is no such stage, because it does
/// no work of a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkflowStage {
    Setup,
    Seed,
    Plan,
    Build,
    Retrospective,
    Merge,
}

impl WordEnum for WorkflowStage {
    /// The stages in the order in which a unit passes them.
    const ALL: &'static [Self] = &[
        Self::Setup,
        Self::Seed,
        Self::Plan,
        Self::Build,
        Self::Retrospective,
        Self::Merge,
    ];

    /// Returns the stage's name, as `katai step <stage>` carries it.
    fn word(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Seed => "seed",
            Self::Plan => "plan",
            Self::Build => "build",
            Self::Retrospective => "retrospective",
            Self::Merge => "merge",
        }
    }
}

/// Returns the work items whose pull request in `r` has passing checks, for
/// `current_stage`. A merged pull request counts whatever its checks say, because
/// it needs no repair. An open one without a check counts too. The checks count
/// wherever they run (ADR-31).
pub fn find_work_items_with_passing_checks(r: &RepositoryState) -> BTreeSet<Slug> {
    let is_green = |p: &PullRequest| match p.state {
        PullRequestState::Merged => true,
        PullRequestState::Open => matches!(p.checks, ChecksState::Passed | ChecksState::None),
        // Nothing of a pull request that was closed without a merge can merge.
        PullRequestState::Closed => false,
    };
    r.pull_requests
        .iter()
        .flatten()
        // A work item without a pull request has nothing that could merge, so it
        // does not count.
        .filter(|(_, l)| l.pull_request.as_ref().is_some_and(is_green))
        .map(|(slug, _)| slug.clone())
        .collect()
}

/// Says whether the work item `w` is reviewed and has passing checks. One that
/// is merged already counts too.
fn is_ready_to_merge(w: &WorkItemState, work_items_with_passing_checks: &BTreeSet<Slug>) -> bool {
    match latest_status(&w.statuses) {
        Some(WorkItemStatus::Merged) => true,
        Some(WorkItemStatus::Reviewed) => work_items_with_passing_checks.contains(&w.slug),
        Some(WorkItemStatus::Draft | WorkItemStatus::Approved) | None => false,
    }
}

/// Says whether the unit `u`, whose plans are all approved, waits for the
/// build.
fn needs_build(u: &WorkUnit, work_items_with_passing_checks: &BTreeSet<Slug>) -> bool {
    match latest_status(&u.lessons_statuses) {
        // The build writes the lessons as `waiting` at its end, so a build
        // that stopped before that is not finished.
        None => true,
        // Before the lessons are recorded, the build repairs every failed
        // check.
        Some(LessonsStatus::Waiting) => !u
            .work_items
            .iter()
            .all(|w| is_ready_to_merge(w, work_items_with_passing_checks)),
        // Once the lessons are recorded, the unit goes to the merge whatever
        // its checks say. Only a work item whose approval the merge withdrew
        // is `approved` again, and the build repairs it.
        Some(LessonsStatus::Recorded) => u
            .work_items
            .iter()
            .any(|w| latest_status(&w.statuses) == Some(WorkItemStatus::Approved)),
    }
}

/// Says whether the unit `u` waits for the stage `s`, given that it waits for
/// no earlier one.
fn needs_stage(
    u: &WorkUnit,
    s: WorkflowStage,
    work_items_with_passing_checks: &BTreeSet<Slug>,
) -> bool {
    let brief = latest_status(&u.brief_statuses);
    match s {
        // No status of a unit leads to `setup`. A `start` that finds a
        // setting missing does, or the owner types it.
        WorkflowStage::Setup => false,
        // A unit without a brief in which no seed ran waits for no stage. For
        // the unit of `setup` typed alone, the seed's `start` is refused too
        // (ADR-26), so a refusal must not name the seed.
        WorkflowStage::Seed => {
            brief.is_none() && u.runs.iter().any(|r| r.stage == WorkflowStage::Seed.word())
        }
        // Every later stage works from the brief.
        _ if brief.is_none() => false,
        // A stage that stopped between two steps can leave a `seeded` brief
        // beside approved work items, no work item, or one without a status.
        // The plan stage gives each of them what is missing.
        WorkflowStage::Plan => {
            brief == Some(BriefStatus::Seeded)
                || u.work_items.is_empty()
                || u.work_items.iter().any(|w| {
                    matches!(
                        latest_status(&w.statuses),
                        None | Some(WorkItemStatus::Draft)
                    )
                })
        }
        WorkflowStage::Build => needs_build(u, work_items_with_passing_checks),
        WorkflowStage::Retrospective => {
            latest_status(&u.lessons_statuses) == Some(LessonsStatus::Waiting)
        }
        WorkflowStage::Merge => u
            .work_items
            .iter()
            .any(|w| latest_status(&w.statuses) != Some(WorkItemStatus::Merged)),
    }
}

/// Returns the stage that the unit `u` waits for. Returns `None` where its
/// brief is planned, it has work items, all of them are merged and its lessons
/// are recorded, and for a unit without a brief in which no seed ran, such as
/// that of `setup` typed alone.
/// A stage that hands `u` over asks this once its last status is recorded, and
/// the stage that this returns is the next one.
/// `work_items_with_passing_checks` is what `find_work_items_with_passing_checks`
/// returns for the repository state of the run, and is empty where the run has
/// none. With the empty set, a unit whose plans are approved and whose lessons
/// have the status `waiting` waits for the build until all its work items are
/// merged, also where all of them are reviewed.
pub fn current_stage(
    u: &WorkUnit,
    work_items_with_passing_checks: &BTreeSet<Slug>,
) -> Option<WorkflowStage> {
    // The first stage that applies wins, so a unit waits for the earliest
    // one that has work for it.
    WorkflowStage::ALL
        .iter()
        .copied()
        .find(|s| needs_stage(u, *s, work_items_with_passing_checks))
}

/// Says whether the work of the unit `u` is done: it has a brief, and it waits
/// for no stage, as `current_stage` says. A unit without a brief can wait for no
/// stage either, such as that of `setup` typed alone, and its work is not done.
pub fn is_work_done(u: &WorkUnit) -> bool {
    // No checks are handed over, because they only choose between the build and
    // the retrospective, and a unit that waits for either is not done.
    latest_status(&u.brief_statuses).is_some() && current_stage(u, &BTreeSet::new()).is_none()
}

/// Says whether `u` is the unit of `setup` typed alone. That is a `setup` that
/// the owner started and no other stage led to. Such a unit holds runs, and all
/// of them are of `setup`. A stage that leads to `setup` records its own run
/// first, so its unit also holds a run of that stage (ADR-26).
pub fn is_setup_alone(u: &WorkUnit) -> bool {
    !u.runs.is_empty()
        && u.runs
            .iter()
            .all(|r| r.stage == WorkflowStage::Setup.word())
}

/// Returns the runs of the unit `u` that a start of the stage named `stage`
/// ends: the unfinished ones of every other stage. The start of `setup` ends
/// none, because the stage that led to it goes on after it (ADR-26).
pub fn runs_ended_by_start<'a>(u: &'a WorkUnit, stage: &'a str) -> impl Iterator<Item = &'a Run> {
    let is_setup = stage == WorkflowStage::Setup.word();
    u.unfinished_runs()
        .filter(move |r| !is_setup && r.stage != stage)
}

/// Says whether the caller archives the unit `u`, after it ends the unfinished
/// runs of the unit, once the session of the unit goes on to another one. Such
/// a unit is in flight, holds a run and has no brief, so no next stage can take
/// it up. A unit without a run, such as that of a post, keeps waiting for its
/// replies (ADR-26).
pub fn is_archived_when_left(u: &WorkUnit) -> bool {
    u.lifecycle_state == WorkUnitLifecycleState::InFlight
        && !u.runs.is_empty()
        && latest_status(&u.brief_statuses).is_none()
}
