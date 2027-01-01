//! Which checks of a work item have to run, and why. The module computes it from the
//! tasks and the answers in `checks/` and from the plan, each time that a command asks.
//! Nothing of it is stored, because a second store could disagree with those files
//! (ADR-18).

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::branch_points::WorkUnitStack;
use crate::check_answers::FindingStatus;
use crate::checks::{
    CheckDefinition, CheckTarget, CheckTask, CheckTrigger, read_check_tasks, strip_base_line,
};
use crate::event::WorkItemStatus;
use crate::files::{FileError, checks_folder, list_artifacts, plan_path, read_file};
use crate::plan_header::{PlanReadError, read_plan_text};
use crate::slug::Slug;

/// Why katai cannot say which checks have to run.
#[derive(Debug)]
pub enum ChecksReportError {
    /// A task, an answer or the list of the artifacts could not be read.
    File(FileError),
    /// The plan of the work item is missing or could not be read.
    Plan(PlanReadError),
}

impl fmt::Display for ChecksReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(e) => e.fmt(f),
            Self::Plan(e) => e.fmt(f),
        }
    }
}

impl Error for ChecksReportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::File(e) => Some(e),
            Self::Plan(e) => Some(e),
        }
    }
}

/// What was read of one work item, from which its report is computed.
pub struct ChecksReportInput {
    pub work_item: Slug,
    /// The work items of the unit with their branches.
    pub stack: WorkUnitStack,
    /// Every task of the work item, those of its plan and those of its change.
    pub tasks: Vec<CheckTask>,
    pub plan_text: String,
    /// The text of the plan that was saved with a task, by the path of the task. A task
    /// of a check that saves none is missing here.
    pub saved_plans: BTreeMap<PathBuf, String>,
    /// The artifacts of the unit, as `list_artifacts` returns them.
    pub artifacts: Vec<String>,
}

impl ChecksReportInput {
    /// Returns the status of the work item, or `None` before its plan is written.
    fn status(&self) -> Option<WorkItemStatus> {
        self.stack
            .work_items
            .iter()
            .find(|w| w.slug == self.work_item)
            .and_then(|w| w.status)
    }
}

/// Reads what the report of `work_item` is computed from, in the folder of its unit.
/// `stack` has the work items of the unit. `definitions` say which of the checks saves a
/// plan.
pub fn read_checks_report_input(
    work_unit_folder: &Path,
    work_item: &Slug,
    stack: WorkUnitStack,
    definitions: &[CheckDefinition],
) -> Result<ChecksReportInput, ChecksReportError> {
    let tasks = read_check_tasks(&checks_folder(work_unit_folder), work_item)
        .map_err(ChecksReportError::File)?;
    let mut saved_plans = BTreeMap::new();
    for t in &tasks {
        let saved = definitions
            .iter()
            .find(|d| d.name == t.header.check.as_str())
            .and_then(|d| t.saved_plan_path(d));
        let Some(saved) = saved else { continue };
        if let Some(bytes) = read_file(&saved).map_err(ChecksReportError::File)? {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            saved_plans.insert(t.path.clone(), text);
        }
    }
    Ok(ChecksReportInput {
        work_item: work_item.clone(),
        stack,
        plan_text: read_plan_text(&plan_path(work_unit_folder, work_item.as_str()))
            .map_err(ChecksReportError::Plan)?,
        artifacts: list_artifacts(work_unit_folder).map_err(ChecksReportError::File)?,
        tasks,
        saved_plans,
    })
}

/// Why a check has to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckReason {
    NeverPrepared,
    FindingsClosed,
    PlanChanged,
    FileWritten,
}

impl CheckReason {
    /// Returns the reason as the clause after "because".
    pub fn describe(&self) -> &'static str {
        match self {
            Self::NeverPrepared => "no reader was given this work item for it",
            Self::FindingsClosed => "the findings that it waits for are closed",
            Self::PlanChanged => "the plan is no longer the text that was read",
            Self::FileWritten => "the text that it reads is written",
        }
    }
}

/// A check whose task is to be written.
pub struct CheckToRun<'a> {
    pub definition: &'a CheckDefinition,
    /// Empty where the caller asked for the check by its name.
    pub reasons: Vec<CheckReason>,
}

/// What has to run for one target of a work item, and what is open in all its checks.
pub struct ChecksReport<'a> {
    /// Only the checks of the target.
    pub to_run: Vec<CheckToRun<'a>>,
    /// The tasks that wait for their answer, those of the plan and those of the change.
    pub unanswered: Vec<CheckTask>,
    /// The tasks that count, those of the plan and those of the change. Every answer of
    /// the work item is in them.
    pub tasks: Vec<CheckTask>,
}

/// Returns those of `tasks` that still count: each one with an answer, and each one
/// without an answer where no later task of the same check has one. The reader of any
/// other one was replaced, and a reader that died would otherwise hold back each check
/// that waits for it.
fn select_current_tasks(tasks: &[CheckTask]) -> Vec<&CheckTask> {
    let is_replaced = |t: &CheckTask| {
        t.answer.is_none()
            && tasks.iter().any(|later| {
                later.header.check == t.header.check
                    && later.header.prepared_at > t.header.prepared_at
                    && later.answer.is_some()
            })
    };
    tasks.iter().filter(|t| !is_replaced(t)).collect()
}

/// Says whether `t` has its answer, and whether no finding in it is open. A finding that
/// waits for the owner counts as closed, so that no check waits for the owner's answer
/// (ADR-18).
fn are_findings_closed(t: &CheckTask) -> bool {
    t.answer
        .as_ref()
        .is_some_and(|a| a.findings.iter().all(|f| f.status != FindingStatus::Open))
}

/// Says whether the plan differs from the copy that was saved with the task `t`.
fn has_plan_changed(w: &ChecksReportInput, t: &CheckTask) -> bool {
    // Somebody can have deleted the copy. Nothing then shows that the plan is the same,
    // and a check too many does less harm than one that is missing.
    w.saved_plans
        .get(&t.path)
        .is_none_or(|saved| strip_base_line(saved) != strip_base_line(&w.plan_text))
}

/// Returns why the check `d` has to run, or `None` where it has not. `tasks` are the
/// tasks of the work item that still count.
fn find_reason(
    w: &ChecksReportInput,
    tasks: &[&CheckTask],
    d: &CheckDefinition,
) -> Option<CheckReason> {
    // After the owner's review only a rebase makes a check have to run, also where the
    // plan changed since (ADR-18). A rebase matters to one trigger alone.
    let is_after_review = matches!(
        w.status(),
        Some(WorkItemStatus::Reviewed | WorkItemStatus::Merged)
    );
    if is_after_review && !matches!(d.trigger, CheckTrigger::WhenChangesUnread) {
        return None;
    }
    let tasks_of = |name: &str| {
        let is_named = move |t: &&CheckTask| t.header.check.as_str() == name;
        tasks.iter().copied().filter(is_named).collect::<Vec<_>>()
    };
    let own = tasks_of(d.name);
    match d.trigger {
        // A task without an answer counts too. The reader can still be at work, and only
        // whoever started it can tell.
        CheckTrigger::Once => own.is_empty().then_some(CheckReason::NeverPrepared),
        CheckTrigger::AfterFindingsClosed { checks } => {
            // A check without a task has found nothing yet, so this one waits for it.
            let is_done = |name: &&str| {
                let tasks = tasks_of(name);
                !tasks.is_empty() && tasks.into_iter().all(are_findings_closed)
            };
            if !checks.iter().all(is_done) {
                return None;
            }
            match own.iter().max_by_key(|t| t.header.prepared_at) {
                None => Some(CheckReason::FindingsClosed),
                Some(t) if t.answer.is_none() => None,
                Some(t) => has_plan_changed(w, t).then_some(CheckReason::PlanChanged),
            }
        }
        CheckTrigger::WhenFileWritten { file_suffix } => {
            let file = format!("{}{file_suffix}", w.work_item);
            (own.is_empty() && w.artifacts.contains(&file)).then_some(CheckReason::FileWritten)
        }
        // Temporary: such a check runs only by name. This ends where the report compares
        // the commits of the work item with those that its readers read.
        CheckTrigger::WhenChangesUnread => None,
    }
}

/// Computes what has to run for `target`, and what is open, from what was read of the
/// work item.
pub fn compute_checks_report<'a>(
    w: &ChecksReportInput,
    target: CheckTarget,
    definitions: &'a [CheckDefinition],
) -> ChecksReport<'a> {
    let tasks = select_current_tasks(&w.tasks);
    let to_run = definitions
        .iter()
        .filter(|d| d.target == target)
        .filter_map(|d| {
            find_reason(w, &tasks, d).map(|reason| CheckToRun {
                definition: d,
                reasons: vec![reason],
            })
        })
        .collect();
    let unanswered = tasks.iter().filter(|t| t.answer.is_none());
    ChecksReport {
        to_run,
        unanswered: unanswered.copied().cloned().collect(),
        tasks: tasks.into_iter().cloned().collect(),
    }
}
