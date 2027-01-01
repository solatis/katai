//! What a command changed about a unit, found by comparing the unit before the
//! command's writes with the unit after them, so that the output of the command
//! can name it (ADR-4).

use serde::{Deserialize, Serialize};

use crate::event::{BriefStatus, LessonsStatus, WorkItemStatus};
use crate::files::WorkUnitKey;
use crate::programs::escape_control_characters;
use crate::read_model::{Run, WorkItemState, WorkUnit, WorkUnitLifecycleState, latest_status};
use crate::slug::Slug;
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// One state of a unit that a command changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkUnitChange {
    /// The command made the unit.
    WorkUnitStarted,
    /// `old_value` is `None` where the brief had no status.
    BriefStatus {
        old_value: Option<BriefStatus>,
        new_value: BriefStatus,
    },
    /// `old_value` is `None` where the lessons had no status.
    LessonsStatus {
        old_value: Option<LessonsStatus>,
        new_value: LessonsStatus,
    },
    /// The unit's list of work items has no `work_item` any more.
    WorkItemRemoved {
        work_item: Slug,
    },
    WorkItemAdded {
        work_item: Slug,
    },
    /// A value is `None` where the work item had, or has, no status.
    WorkItemStatus {
        work_item: Slug,
        old_value: Option<WorkItemStatus>,
        new_value: Option<WorkItemStatus>,
    },
    /// A run of the stage named `stage` ended.
    RunEnded {
        stage: String,
    },
    /// A run of the stage named `stage` started.
    RunStarted {
        stage: String,
    },
    LifecycleState {
        old_value: WorkUnitLifecycleState,
        new_value: WorkUnitLifecycleState,
    },
    /// The calling session took the unit. A command gives a unit to no other
    /// session.
    WorkUnitAcquired,
    /// The calling session let go of the unit.
    WorkUnitReleased,
}

/// What a command changed about one unit. `changes` is empty where the command
/// changed nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkUnitChanges {
    pub work_unit: WorkUnitKey,
    pub changes: Vec<WorkUnitChange>,
}

/// Returns what differs between `before` and `after`, the work items of one unit:
/// the ones that left the list, and then each one that joined it or has another
/// status, in the order of `after`. One that joined the list with a status gives
/// two changes.
fn find_work_item_changes(
    before: &[WorkItemState],
    after: &[WorkItemState],
) -> Vec<WorkUnitChange> {
    let find =
        |items: &[WorkItemState], slug: &Slug| items.iter().find(|w| w.slug == *slug).cloned();
    let removed = before
        .iter()
        .filter(|b| find(after, &b.slug).is_none())
        .map(|b| WorkUnitChange::WorkItemRemoved {
            work_item: b.slug.clone(),
        });
    let added_or_changed = after.iter().flat_map(|w| {
        let earlier = find(before, &w.slug);
        let added = earlier.is_none().then(|| WorkUnitChange::WorkItemAdded {
            work_item: w.slug.clone(),
        });
        let old_value = earlier.and_then(|b| latest_status(&b.statuses));
        let new_value = latest_status(&w.statuses);
        let status = (old_value != new_value).then(|| WorkUnitChange::WorkItemStatus {
            work_item: w.slug.clone(),
            old_value,
            new_value,
        });
        added.into_iter().chain(status)
    });
    removed.chain(added_or_changed).collect()
}

/// Returns what differs between `before` and `after`, the runs of one unit: the
/// earlier runs that ended, and then the runs that started. Each group is in the
/// order in which a command does it. A command ends the run first that started
/// last, as `end_unfinished_runs` does.
fn find_run_changes(before: &[Run], after: &[Run]) -> Vec<WorkUnitChange> {
    let ended = |r: &Run| WorkUnitChange::RunEnded {
        stage: r.stage.clone(),
    };
    let ended_runs = after
        .iter()
        .rev()
        .filter(|r| r.ended && before.iter().any(|b| b.id == r.id && !b.ended))
        .map(ended);
    let started_runs = after
        .iter()
        .filter(|r| before.iter().all(|b| b.id != r.id))
        .flat_map(|r| {
            let started = WorkUnitChange::RunStarted {
                stage: r.stage.clone(),
            };
            // One command can start a run and end it, as where the first step of a
            // stage is also its last one and the work is done. Such a run gives
            // both changes.
            std::iter::once(started).chain(r.ended.then(|| ended(r)))
        });
    ended_runs.chain(started_runs).collect()
}

/// Returns what differs between `before` and `after`, two read models of one unit.
/// `before` is `None` for a unit that the command made.
///
/// It leaves out the step that a run is at, because the title of the printed step
/// names it. It also leaves out the tickets, the order of the work items and the artifacts,
/// because the session itself wrote them (ADR-4). The activity of a work item is
/// left out too, because neither a call of a step nor a command that corrects a
/// status records one. Whether the owner was shown the review of a work item is not
/// compared either.
pub fn find_work_unit_changes(before: Option<&WorkUnit>, after: &WorkUnit) -> Vec<WorkUnitChange> {
    // The pattern names every field, so that a new one does not compile until
    // someone decides here whether a change of it is reported.
    let WorkUnit {
        start_event_id: _,
        last_holder: _,
        lifecycle_state,
        runs,
        work_items,
        brief_statuses,
        lessons_statuses,
        artifact_manifest: _,
    } = after;
    let started = before.is_none().then_some(WorkUnitChange::WorkUnitStarted);
    // No event takes the status of the brief or of the lessons away, so a change
    // always has a new value. A work item can lose its status.
    let old_brief = before.and_then(|b| latest_status(&b.brief_statuses));
    let brief = latest_status(brief_statuses)
        .filter(|new_value| old_brief != Some(*new_value))
        .map(|new_value| WorkUnitChange::BriefStatus {
            old_value: old_brief,
            new_value,
        });
    let old_lessons = before.and_then(|b| latest_status(&b.lessons_statuses));
    let lessons = latest_status(lessons_statuses)
        .filter(|new_value| old_lessons != Some(*new_value))
        .map(|new_value| WorkUnitChange::LessonsStatus {
            old_value: old_lessons,
            new_value,
        });
    let work_items = find_work_item_changes(before.map_or(&[][..], |b| &b.work_items), work_items);
    let runs = find_run_changes(before.map_or(&[][..], |b| &b.runs), runs);
    let old_state = before.map_or(WorkUnitLifecycleState::INITIAL, |b| b.lifecycle_state);
    let lifecycle_state =
        (old_state != *lifecycle_state).then_some(WorkUnitChange::LifecycleState {
            old_value: old_state,
            new_value: *lifecycle_state,
        });
    // `last_holder` stays after a session let go of the unit, so the holders are
    // compared and not that field.
    let holder = match (before.and_then(WorkUnit::holder), after.holder()) {
        (Some(_), None) => Some(WorkUnitChange::WorkUnitReleased),
        (old, Some(new)) if old != Some(new) => Some(WorkUnitChange::WorkUnitAcquired),
        _ => None,
    };
    // The lifecycle state and the holder come last, because the statuses and the
    // runs explain them to the reader of the output.
    started
        .into_iter()
        .chain(brief)
        .chain(lessons)
        .chain(work_items)
        .chain(runs)
        .chain(lifecycle_state)
        .chain(holder)
        .collect()
}

/// Returns a line per change of `c`, each with the unit's name, as `unit 41 of
/// feed-518cce: lessons are recorded (was waiting)`, or one line that says that
/// nothing changed.
pub fn format_work_unit_changes(c: &WorkUnitChanges) -> Vec<String> {
    let format_old_status = |old: Option<&'static str>| {
        old.map_or_else(|| "had no status".to_owned(), |w| format!("was {w}"))
    };
    let format_change = |change: &WorkUnitChange| match change {
        WorkUnitChange::WorkUnitStarted => "started".to_owned(),
        WorkUnitChange::BriefStatus {
            old_value,
            new_value,
        } => {
            let old = format_old_status(old_value.map(WordEnum::word));
            format!("brief is {} ({old})", new_value.word())
        }
        WorkUnitChange::LessonsStatus {
            old_value,
            new_value,
        } => {
            let old = format_old_status(old_value.map(WordEnum::word));
            format!("lessons are {} ({old})", new_value.word())
        }
        WorkUnitChange::WorkItemRemoved { work_item } => format!("work item {work_item} removed"),
        WorkUnitChange::WorkItemAdded { work_item } => format!("work item {work_item} added"),
        WorkUnitChange::WorkItemStatus {
            work_item,
            old_value,
            new_value,
        } => {
            let old = format_old_status(old_value.map(WordEnum::word));
            let new = new_value.map_or_else(
                || "has no status".to_owned(),
                |s| format!("is {}", s.word()),
            );
            format!("work item {work_item} {new} ({old})")
        }
        WorkUnitChange::RunEnded { stage } => format!("the run of {stage} ended"),
        WorkUnitChange::RunStarted { stage } => format!("the run of {stage} started"),
        WorkUnitChange::LifecycleState {
            old_value,
            new_value,
        } => format!("{} (was {})", new_value.word(), old_value.word()),
        // "Held" and "released" are katai's own words, which a session need not
        // know.
        WorkUnitChange::WorkUnitAcquired => "this session now works on it".to_owned(),
        WorkUnitChange::WorkUnitReleased => "this session no longer works on it".to_owned(),
    };
    let texts = if c.changes.is_empty() {
        vec!["nothing changed".to_owned()]
    } else {
        c.changes.iter().map(format_change).collect()
    };
    texts
        .into_iter()
        // The name of the unit has its repository, because one command can change
        // units of two repositories. The name of a stage comes from a log and can
        // hold a control character.
        .map(|text| escape_control_characters(&format!("{}: {text}", c.work_unit)))
        .collect()
}
