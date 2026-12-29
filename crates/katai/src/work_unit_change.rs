//! What a command changed about a unit, found by comparing the unit before the
//! command's writes with the unit after them, so that the output of the command
//! can name it (ADR-4).

use serde::{Deserialize, Serialize};

use crate::event::{BriefStatus, LessonsStatus, WorkItemStatus};
use crate::files::WorkUnitKey;
use crate::programs::escape_control_characters;
use crate::read_model::{WorkUnit, WorkUnitLifecycleState, latest_status};
use crate::slug::Slug;
use crate::word_enum::WordEnum;

/// One state of a unit that a command changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkUnitChange {
    BriefStatus {
        old_value: BriefStatus,
        new_value: BriefStatus,
    },
    /// `old_value` is `None` where the lessons had no status.
    LessonsStatus {
        old_value: Option<LessonsStatus>,
        new_value: LessonsStatus,
    },
    /// `old_value` is `None` where the work item had no status.
    WorkItemStatus {
        work_item: Slug,
        old_value: Option<WorkItemStatus>,
        new_value: WorkItemStatus,
    },
    /// A run of the stage named `stage` ended.
    RunEnded { stage: String },
    LifecycleState {
        old_value: WorkUnitLifecycleState,
        new_value: WorkUnitLifecycleState,
    },
}

/// What a command changed about one unit. `changes` is empty where the command
/// changed nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkUnitChanges {
    pub work_unit: WorkUnitKey,
    pub changes: Vec<WorkUnitChange>,
}

/// Returns what differs between `before` and `after`, two read models of one
/// unit: the statuses, then the runs that ended, in the order in which they
/// started, then the lifecycle state. Leaves out what the correction of a status,
/// which calls it, cannot cause: the first status of a brief, because the
/// correction refuses a unit without one, a run that started, a work item that
/// joined or left the list, and a status that was taken away.
pub fn find_work_unit_changes(before: &WorkUnit, after: &WorkUnit) -> Vec<WorkUnitChange> {
    let brief = latest_status(&before.brief_statuses)
        .zip(latest_status(&after.brief_statuses))
        .filter(|(old_value, new_value)| old_value != new_value)
        .map(|(old_value, new_value)| WorkUnitChange::BriefStatus {
            old_value,
            new_value,
        });
    let old_lessons = latest_status(&before.lessons_statuses);
    let lessons = latest_status(&after.lessons_statuses)
        .filter(|new_value| old_lessons != Some(*new_value))
        .map(|new_value| WorkUnitChange::LessonsStatus {
            old_value: old_lessons,
            new_value,
        });
    let work_items = after.work_items.iter().filter_map(|w| {
        let earlier = before.work_items.iter().find(|b| b.slug == w.slug)?;
        let old_value = latest_status(&earlier.statuses);
        let new_value = latest_status(&w.statuses).filter(|s| old_value != Some(*s))?;
        Some(WorkUnitChange::WorkItemStatus {
            work_item: w.slug.clone(),
            old_value,
            new_value,
        })
    });
    let ended_runs = before
        .unfinished_runs()
        .filter(|b| after.runs.iter().any(|r| r.id == b.id && r.ended))
        .map(|r| WorkUnitChange::RunEnded {
            stage: r.stage.clone(),
        });
    let lifecycle_state = (before.lifecycle_state != after.lifecycle_state).then_some(
        WorkUnitChange::LifecycleState {
            old_value: before.lifecycle_state,
            new_value: after.lifecycle_state,
        },
    );
    // The lifecycle state comes last, because the statuses and the ended runs
    // explain it to the reader of the output.
    brief
        .into_iter()
        .chain(lessons)
        .chain(work_items)
        .chain(ended_runs)
        .chain(lifecycle_state)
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
        WorkUnitChange::BriefStatus {
            old_value,
            new_value,
        } => format!("brief is {} (was {})", new_value.word(), old_value.word()),
        WorkUnitChange::LessonsStatus {
            old_value,
            new_value,
        } => {
            let old = format_old_status(old_value.map(WordEnum::word));
            format!("lessons are {} ({old})", new_value.word())
        }
        WorkUnitChange::WorkItemStatus {
            work_item,
            old_value,
            new_value,
        } => {
            let old = format_old_status(old_value.map(WordEnum::word));
            format!("work item {work_item} is {} ({old})", new_value.word())
        }
        WorkUnitChange::RunEnded { stage } => format!("the run of {stage} ended"),
        WorkUnitChange::LifecycleState {
            old_value,
            new_value,
        } => format!("{} (was {})", new_value.as_str(), old_value.as_str()),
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
