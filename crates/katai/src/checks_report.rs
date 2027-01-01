//! Which checks of a work item have to run, and why, and how much of its change the initial
//! readers have not seen. The module computes it each time that a command asks, from the
//! files of the unit, such as the tasks and the answers in `checks/`, from the statuses of
//! the work items and from git. Nothing of it is stored, because a second store could
//! disagree with those files (ADR-18).
//!
//! The initial readers are those of the checks that have to run once. They read the whole
//! plan or the whole change. A follow-up read is the check whose reader gets only what
//! changed since an earlier reader. Below an answer stand its closing lines, which say what
//! was done about each finding. One that names a commit says that the commit repairs the
//! finding, and that commit is a repair.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::branch_points::{
    WorkItemStack, find_branch_point, find_branch_tip, find_changed_work_items, has_changed_below,
    list_other_work_items, list_work_items_above,
};
use crate::check_answers::FindingStatus;
use crate::checks::{
    CheckDefinition, CheckTarget, CheckTask, CheckTrigger, StackSnapshot, read_check_tasks,
    strip_base_line,
};
use crate::commit_id::CommitId;
use crate::event::WorkItemStatus;
use crate::files::{FileError, checks_folder, list_artifacts, plan_path, read_file};
use crate::git_queries::{
    ChangedFile, CommitPatch, DiffTarget, find_commit, has_commit, list_changed_files,
    list_commit_patches, list_line_commits, read_file_at_commit, select_unmatched_commits,
};
use crate::plan_header::{PlanReadError, read_plan_text};
use crate::programs::{Git, GitQueryError};
use crate::slug::Slug;

/// Why katai cannot say which checks have to run.
#[derive(Debug)]
pub enum ChecksReportError {
    /// A task, an answer, the copy of a plan, an artifact or the list of the artifacts could
    /// not be read.
    File(FileError),
    /// The plan of the work item is missing or could not be read.
    Plan(PlanReadError),
    /// git did not say what the change is, or what of it is new.
    Git(GitQueryError),
}

impl fmt::Display for ChecksReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(e) => e.fmt(f),
            Self::Plan(e) => e.fmt(f),
            Self::Git(e) => e.fmt(f),
        }
    }
}

impl Error for ChecksReportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::File(e) => Some(e),
            Self::Plan(e) => Some(e),
            Self::Git(e) => Some(e),
        }
    }
}

/// The change of a work item as it is now.
pub struct CurrentChange {
    /// The head of the branch.
    pub head: CommitId,
    pub stack_snapshot: StackSnapshot,
}

/// Reads the change of `work_item`, or returns `None` where it has no plan or no branch,
/// and where the branch has no commit in common with those below it.
fn read_current_change(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    work_item: &Slug,
) -> Result<Option<CurrentChange>, GitQueryError> {
    let Some(header) = s.plan_headers.get(work_item) else {
        return Ok(None);
    };
    let Some(tip) = find_branch_tip(git, folder, &header.branch)? else {
        return Ok(None);
    };
    let head = tip.commit;
    let point = find_branch_point(git, folder, s, work_item, &head)?;
    let Some((branch_point, branch_below)) = point else {
        return Ok(None);
    };
    let other_work_items = list_other_work_items(git, folder, s, work_item, &branch_point.commit)?;
    Ok(Some(CurrentChange {
        head,
        stack_snapshot: StackSnapshot {
            branch_point,
            branch_below,
            other_work_items,
        },
    }))
}

/// The copy of a plan that was saved with a task.
pub struct SavedPlan {
    pub path: PathBuf,
    pub text: String,
}

/// What was read of one work item, from which its report is computed.
pub struct ChecksReportInput {
    pub work_item: Slug,
    /// The work items of the unit with their branches.
    pub stack: WorkItemStack,
    /// `None` where the report is about the plan, and where `read_current_change` finds no
    /// change.
    pub current_change: Option<CurrentChange>,
    /// Every task of the work item, those of its plan and those of its change.
    pub tasks: Vec<CheckTask>,
    pub plan_text: String,
    /// The copy of the plan that was saved with a task, by the path of the task. A task
    /// of a check that saves none is missing here.
    pub saved_plans: BTreeMap<PathBuf, SavedPlan>,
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

/// Reads the input of the report on the plan or the change of `work_item`, as `target` says.
/// The unit has the folder `work_unit_folder` and the work items of `stack`, and `folder` is
/// in its repository. `definitions` say which of the checks saves a plan.
pub fn read_checks_report_input(
    git: &Git,
    folder: &Path,
    work_unit_folder: &Path,
    work_item: &Slug,
    stack: WorkItemStack,
    target: CheckTarget,
    definitions: &[CheckDefinition],
) -> Result<ChecksReportInput, ChecksReportError> {
    let current_change = match target {
        CheckTarget::Plan => None,
        CheckTarget::Change => {
            read_current_change(git, folder, &stack, work_item).map_err(ChecksReportError::Git)?
        }
    };
    let tasks = read_check_tasks(&checks_folder(work_unit_folder), work_item)
        .map_err(ChecksReportError::File)?;
    let mut saved_plans = BTreeMap::new();
    for t in &tasks {
        let saved = definitions
            .iter()
            .find(|d| d.name == t.header.check.as_str())
            .and_then(|d| t.saved_plan_path(d));
        let Some(path) = saved else { continue };
        if let Some(bytes) = read_file(&path).map_err(ChecksReportError::File)? {
            // katai wrote the copy as UTF-8. One that somebody damaged differs from the plan,
            // and the check then runs again.
            let text = String::from_utf8_lossy(&bytes).into_owned();
            saved_plans.insert(t.path.clone(), SavedPlan { path, text });
        }
    }
    Ok(ChecksReportInput {
        work_item: work_item.clone(),
        stack,
        current_change,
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
    /// The number of commits of the work item that no reader has read.
    NewCommits(usize),
    /// The work item was rebased, and the work items below it are not the ones that its last
    /// reader had there, or have other commits.
    RebasedOntoChangedWorkItem,
}

impl CheckReason {
    /// Returns the reason as the clause after "because".
    fn describe(&self) -> String {
        match self {
            Self::NeverPrepared => "no reader was given this work item for it".to_owned(),
            Self::FindingsClosed => "the findings that it waits for are closed".to_owned(),
            Self::PlanChanged => "the plan is no longer the text that was read".to_owned(),
            Self::FileWritten => "the text that it reads is written".to_owned(),
            Self::NewCommits(1) => "no reader has read 1 commit of the work item".to_owned(),
            Self::NewCommits(n) => format!("no reader has read {n} commits of the work item"),
            Self::RebasedOntoChangedWorkItem => {
                "the work item was rebased onto a changed one".to_owned()
            }
        }
    }
}

/// A check whose task is to be written.
pub struct CheckToRun<'a> {
    pub definition: &'a CheckDefinition,
    /// Empty where the caller asked for the check by its name. A follow-up read of a change
    /// can have two.
    pub reasons: Vec<CheckReason>,
}

impl CheckToRun<'_> {
    /// Returns the sentence that says why the check has to run, or `None` where there is no
    /// reason.
    pub fn describe(&self) -> Option<String> {
        let reasons: Vec<_> = self.reasons.iter().map(CheckReason::describe).collect();
        let name = self.definition.name;
        (!reasons.is_empty()).then(|| format!("To run: {name}, because {}.", reasons.join(" and ")))
    }
}

/// Returns how long before `now` something happened `at`, as `3 minutes`.
pub fn format_age(at: Timestamp, now: Timestamp) -> String {
    // Whoever reads it judges by it whether an agent is still at work, and needs no more
    // than whole minutes for that.
    let age = now.duration_since(at);
    match (age.as_mins(), age.as_hours()) {
        (..1, _) => "less than a minute".to_owned(),
        (1, _) => "1 minute".to_owned(),
        (minutes @ ..120, _) => format!("{minutes} minutes"),
        (_, hours @ ..48) => format!("{hours} hours"),
        (_, hours) => format!("{} days", hours / 24),
    }
}

/// Returns the sentence that says of the task `t` that it waits for its answer.
pub fn format_unanswered_task(t: &CheckTask, now: Timestamp) -> String {
    let age = format_age(t.header.prepared_at, now);
    format!("No answer yet: {}, prepared {age} ago.", t.header.check)
}

/// How many lines of a change are newer than what one of the initial readers read.
pub struct ChangedLineCounts {
    pub newer: usize,
    pub total: usize,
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
    /// `None` for a plan, where the work item has no change, and where no initial reader has a
    /// task yet.
    pub changed_line_counts: Option<ChangedLineCounts>,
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

/// Says whether the plan differs from the copy that was saved with the task `t`. Another line
/// `Base:` in the header does not count, because it does not say what is built (ADR-18).
pub fn has_plan_changed(w: &ChecksReportInput, t: &CheckTask) -> bool {
    // Somebody can have deleted the copy. Nothing then shows that the plan is the same,
    // and a check too many does less harm than one that is missing.
    w.saved_plans
        .get(&t.path)
        .is_none_or(|saved| strip_base_line(&saved.text) != strip_base_line(&w.plan_text))
}

/// Returns those of `tasks` that are tasks of the check `name`.
fn select_tasks_of_check<'a>(tasks: &[&'a CheckTask], name: &str) -> Vec<&'a CheckTask> {
    let is_of_check = |t: &&CheckTask| t.header.check.as_str() == name;
    tasks.iter().copied().filter(is_of_check).collect()
}

/// Says whether each of the checks `names` has its answers, and no finding in them is open.
fn are_checks_closed<'a>(tasks: &[&CheckTask], names: impl IntoIterator<Item = &'a str>) -> bool {
    names.into_iter().all(|name| {
        let tasks = select_tasks_of_check(tasks, name);
        // A check without a task has found nothing yet, so it is waited for.
        !tasks.is_empty() && tasks.into_iter().all(are_findings_closed)
    })
}

/// Lists the names of the checks of `target` whose readers are the initial readers.
fn list_initial_checks(
    definitions: &[CheckDefinition],
    target: CheckTarget,
) -> impl Iterator<Item = &'static str> {
    definitions
        .iter()
        .filter(move |d| d.target == target && matches!(d.trigger, CheckTrigger::Once))
        .map(|d| d.name)
}

/// Returns the task of `target` that was prepared before those of the other initial readers,
/// or `None` where no initial reader has one. Of each initial check the newest task counts.
fn find_earliest_initial_reading<'a>(
    tasks: &[&'a CheckTask],
    definitions: &[CheckDefinition],
    target: CheckTarget,
) -> Option<&'a CheckTask> {
    // One initial reader that read again says nothing for another one that did not, so the
    // earliest of the newest tasks counts.
    list_initial_checks(definitions, target)
        .filter_map(|name| {
            select_tasks_of_check(tasks, name)
                .into_iter()
                .max_by_key(|t| t.header.prepared_at)
        })
        .min_by_key(|t| t.header.prepared_at)
}

/// Returns the earlier task with which a follow-up read of the plan of `w` compares. Its
/// reader gets what changed since the text of that task. Returns `None` where nobody has
/// read the plan.
pub fn find_earlier_plan_reading<'a>(
    w: &'a ChecksReportInput,
    definitions: &[CheckDefinition],
) -> Option<&'a CheckTask> {
    // An earlier follow-up read of the plan does not count. Each one starts at the text
    // that the initial readers read (ADR-18).
    let tasks = select_current_tasks(&w.tasks);
    find_earliest_initial_reading(&tasks, definitions, CheckTarget::Plan)
}

/// Says whether the reader of the task `t` reads what changed in a change since an earlier
/// reading.
fn is_follow_up_read_of_change(t: &CheckTask, definitions: &[CheckDefinition]) -> bool {
    definitions.iter().any(|d| {
        d.name == t.header.check.as_str()
            && d.target == CheckTarget::Change
            && d.is_follow_up_read()
    })
}

/// Returns the task from whose commit a follow-up read of a change goes on, or `None` where
/// nobody has read the change: the last follow-up read or what `find_earliest_initial_reading`
/// returns, whichever is later.
fn choose_earlier_reading<'a>(
    tasks: &[&'a CheckTask],
    definitions: &[CheckDefinition],
) -> Option<&'a CheckTask> {
    // An initial reader counts from the moment that it has its task, because it reads the
    // whole change. A follow-up read counts only with its answer. Its reader can be lost,
    // and the one that takes its place has to get the same commits.
    let last_follow_up = tasks
        .iter()
        .copied()
        .filter(|t| t.answer.is_some() && is_follow_up_read_of_change(t, definitions))
        .max_by_key(|t| t.header.prepared_at);
    let initial = find_earliest_initial_reading(tasks, definitions, CheckTarget::Change);
    initial
        .into_iter()
        .chain(last_follow_up)
        .max_by_key(|t| t.header.prepared_at)
}

/// Lists the commits of the change `current`, the oldest first.
pub fn list_current_commits(
    git: &Git,
    folder: &Path,
    current: &CurrentChange,
) -> Result<Vec<CommitPatch>, GitQueryError> {
    let point = &current.stack_snapshot.branch_point.commit;
    list_commit_patches(git, folder, &current.head, &[point])
}

/// Lists the commits that the work item had when the task `reading` was written. The list is
/// empty where git has removed them, as it does some time after a rebase.
fn list_commits_at_reading(
    git: &Git,
    folder: &Path,
    reading: &CheckTask,
) -> Result<Vec<CommitPatch>, GitQueryError> {
    let Some(snapshot) = &reading.header.stack_snapshot else {
        // Somebody took the lines on the snapshot out of the file of the task.
        return Ok(Vec::new());
    };
    let (head, start) = (&reading.header.commit, &snapshot.branch_point.commit);
    if has_commit(git, folder, head)? && has_commit(git, folder, start)? {
        list_commit_patches(git, folder, head, &[start])
    } else {
        Ok(Vec::new())
    }
}

/// Lists the commits that the closing lines of the follow-up reads among `tasks` name, each
/// one once. A commit that git has removed since is missing in the list.
fn list_repairs_of_follow_up_reads(
    git: &Git,
    folder: &Path,
    tasks: &[&CheckTask],
    definitions: &[CheckDefinition],
) -> Result<Vec<CommitPatch>, GitQueryError> {
    let named = tasks
        .iter()
        .filter(|t| is_follow_up_read_of_change(t, definitions))
        .filter_map(|t| t.answer.as_ref())
        .flat_map(|a| &a.findings)
        .filter_map(|f| match &f.status {
            FindingStatus::Closed { commit } => commit.as_deref(),
            FindingStatus::Open | FindingStatus::AwaitingOwner => None,
        });
    let mut repairs: Vec<CommitPatch> = Vec::new();
    for name in named {
        let Some(commit) = find_commit(git, folder, name)? else {
            continue;
        };
        if repairs.iter().any(|r| r.commit == commit) {
            continue;
        }
        // The first commit of a repository has no parent, and nothing is left out then.
        let parent = find_commit(git, folder, &format!("{}^", commit.as_str()))?;
        let without: Vec<&CommitId> = parent.iter().collect();
        let patches = list_commit_patches(git, folder, &commit, &without)?;
        // For a merge commit git also lists the commits that it brought in.
        repairs.extend(patches.into_iter().filter(|p| p.commit == commit));
    }
    Ok(repairs)
}

/// The commits that a follow-up read need not read, by where katai knows them from.
struct KnownCommits {
    /// Those that the work item had at the earlier reading after which this one goes on.
    at_reading: Vec<CommitPatch>,
    /// The repairs of the findings of that reading, where it was a follow-up read.
    repairs_of_reading: Vec<CommitPatch>,
    /// The repairs of the findings of the other follow-up reads.
    repairs_of_others: Vec<CommitPatch>,
}

/// Returns those of the commits `current` of a change that are not `known`.
fn select_new_commits(current: &[CommitPatch], known: KnownCommits) -> Vec<CommitId> {
    // The repairs of the findings of a follow-up read count as known. Otherwise each such
    // read would make the next one have to run, and the checks would never end.
    let (mut all, mut of_others) = (known.at_reading, known.repairs_of_others);
    // The reader of the earlier reading can have read a repair of another follow-up read.
    // Such a repair stands in `all` already, and a second time it would hide a new commit
    // with the same lines.
    let not_read = select_unmatched_commits(&of_others, &all);
    of_others.retain(|r| not_read.contains(&r.commit));
    all.extend(of_others);
    // The repairs of its own findings came after it. Such a repair can have the same changed
    // lines as a commit that the reader read, because the same edit can be made at two
    // places. So only the id says whether a repair is in `all` already, which it is where a
    // closing line names a commit that the reader had.
    let mut of_reading = known.repairs_of_reading;
    of_reading.retain(|r| all.iter().all(|k| k.commit != r.commit));
    all.extend(of_reading);
    select_unmatched_commits(current, &all)
}

/// A rebase of the work item after which the work items below it are not the ones that its
/// last reader had there, or have other commits.
pub struct RebaseOntoChangedWorkItem {
    /// The work items below whose commits git could not compare, because it has removed
    /// some of them.
    pub uncompared_work_items: Vec<Slug>,
}

/// What a follow-up read of a change has to read.
pub struct UnreadChanges {
    /// The task of the reading after which the changes came.
    pub earlier_reading: CheckTask,
    /// The oldest one comes first. The repairs of the findings of follow-up reads are left
    /// out, although nobody has read them.
    pub new_commits: Vec<CommitId>,
    /// `None` where the work item was not rebased, and where a rebase only brought other
    /// work on the unit's base below it. `has_changed_below` names the exceptions.
    pub rebase_onto_changed_work_item: Option<RebaseOntoChangedWorkItem>,
}

/// Returns the rebase since the task `earlier` of the work item `w`, whose change is
/// `current`, or `None` where what lies below the work item did not change.
fn find_rebase_onto_changed_work_item(
    git: &Git,
    folder: &Path,
    w: &ChecksReportInput,
    current: &CurrentChange,
    earlier: &CheckTask,
) -> Result<Option<RebaseOntoChangedWorkItem>, GitQueryError> {
    let Some(old) = &earlier.header.stack_snapshot else {
        // Somebody took the lines on the snapshot out of the file of the task. All commits
        // but the repairs of follow-up reads count as new then, so the reader gets them
        // without the rebase.
        return Ok(None);
    };
    let new = &current.stack_snapshot;
    // The work item below can have changed while this one still lies on its old commits. The
    // reader of this one had the same old commits below it.
    if old.branch_point.commit == new.branch_point.commit {
        return Ok(None);
    }
    let (old, new) = (&old.other_work_items, &new.other_work_items);
    let changed = find_changed_work_items(git, folder, &w.stack, old, new)?;
    let above = list_work_items_above(&w.stack.plan_headers, &w.work_item);
    Ok(
        has_changed_below(old, new, &above, &changed).then(|| RebaseOntoChangedWorkItem {
            uncompared_work_items: changed
                .into_iter()
                .filter(|c| !c.was_compared)
                .map(|c| c.work_item)
                .collect(),
        }),
    )
}

/// Reads what a follow-up read of the change of `w` has to read, or returns `None` where `w`
/// has no change or nobody has read it yet.
pub fn read_unread_changes(
    git: &Git,
    folder: &Path,
    w: &ChecksReportInput,
    definitions: &[CheckDefinition],
) -> Result<Option<UnreadChanges>, GitQueryError> {
    let tasks = select_current_tasks(&w.tasks);
    let (Some(current), Some(earlier)) = (
        &w.current_change,
        choose_earlier_reading(&tasks, definitions),
    ) else {
        return Ok(None);
    };
    let (of_earlier, of_others): (Vec<&CheckTask>, Vec<&CheckTask>) =
        tasks.iter().partition(|t| t.path == earlier.path);
    let known = KnownCommits {
        at_reading: list_commits_at_reading(git, folder, earlier)?,
        repairs_of_others: list_repairs_of_follow_up_reads(git, folder, &of_others, definitions)?,
        repairs_of_reading: list_repairs_of_follow_up_reads(git, folder, &of_earlier, definitions)?,
    };
    let commits = list_current_commits(git, folder, current)?;
    Ok(Some(UnreadChanges {
        earlier_reading: earlier.clone(),
        new_commits: select_new_commits(&commits, known),
        rebase_onto_changed_work_item: find_rebase_onto_changed_work_item(
            git, folder, w, current, earlier,
        )?,
    }))
}

/// Counts the lines of the change `current` that are there now, and those of them that one
/// of `new_commits` wrote.
fn count_changed_lines(
    git: &Git,
    folder: &Path,
    current: &CurrentChange,
    new_commits: &[CommitId],
) -> Result<ChangedLineCounts, GitQueryError> {
    let point = &current.stack_snapshot.branch_point.commit;
    let head = &current.head;
    let mut counts = ChangedLineCounts { newer: 0, total: 0 };
    for file in list_changed_files(git, folder, point, &DiffTarget::Commit(head.clone()))? {
        let path = match file {
            ChangedFile::Added { path }
            | ChangedFile::Modified { path }
            | ChangedFile::Renamed { path, .. } => path,
            // It has no line to count.
            ChangedFile::Deleted { .. } => continue,
        };
        // A submodule is no file, and the lines of a binary one mean nothing.
        let is_text =
            read_file_at_commit(git, folder, head, &path)?.is_some_and(|bytes| !bytes.contains(&0));
        if is_text {
            let line_commits = list_line_commits(git, folder, point, head, &path)?;
            counts.total += line_commits.len();
            counts.newer += line_commits
                .iter()
                .filter(|c| new_commits.contains(c))
                .count();
        }
    }
    Ok(counts)
}

/// Counts the changed lines of the work item `w` and those that not every initial reader has
/// read, or returns `None` where `w` has no change or no initial reader has a task.
pub fn read_changed_line_counts(
    git: &Git,
    folder: &Path,
    w: &ChecksReportInput,
    definitions: &[CheckDefinition],
) -> Result<Option<ChangedLineCounts>, GitQueryError> {
    let tasks = select_current_tasks(&w.tasks);
    let Some(current) = &w.current_change else {
        return Ok(None);
    };
    // The count starts at the initial readers also where a follow-up read came after them,
    // because it says how much of the change only a follow-up read has seen.
    let reading = find_earliest_initial_reading(&tasks, definitions, CheckTarget::Change);
    let Some(reading) = reading else {
        return Ok(None);
    };
    let new_commits = select_unmatched_commits(
        &list_current_commits(git, folder, current)?,
        &list_commits_at_reading(git, folder, reading)?,
    );
    count_changed_lines(git, folder, current, &new_commits).map(Some)
}

/// Returns why the follow-up read of a change has to run for what is `unread`, or nothing
/// where it has not. `is_initial_reading_closed` says whether each initial reader answered
/// and its findings are closed.
fn select_change_follow_up_reasons(
    unread: &UnreadChanges,
    status: Option<WorkItemStatus>,
    is_initial_reading_closed: bool,
) -> Vec<CheckReason> {
    // A rebase is a reason of its own. It waits for no finding, and it counts after the
    // owner's review too (ADR-18).
    let rebase = unread
        .rebase_onto_changed_work_item
        .as_ref()
        .map(|_| CheckReason::RebasedOntoChangedWorkItem);
    // New commits wait until the findings of the initial readers are closed, and after the
    // review they make no check have to run (ADR-18).
    let count = unread.new_commits.len();
    let has_commits_to_read =
        count > 0 && is_initial_reading_closed && status != Some(WorkItemStatus::Reviewed);
    let commits = has_commits_to_read.then_some(CheckReason::NewCommits(count));
    rebase.into_iter().chain(commits).collect()
}

/// Returns why the follow-up read of the plan of `w` has to run, or `None` where it has not.
/// `own` are its tasks so far. The caller calls this only once the findings of the initial
/// readers are closed.
fn select_plan_follow_up_reason(
    w: &ChecksReportInput,
    tasks: &[&CheckTask],
    own: &[&CheckTask],
    definitions: &[CheckDefinition],
) -> Option<CheckReason> {
    let reading = find_earliest_initial_reading(tasks, definitions, CheckTarget::Plan)?;
    // The initial readers read a plan again where the caller names them, and each such round
    // gets one follow-up read. Where the plan changes after that read, as by an answer of
    // the owner, no check of the plan has to run (ADR-18).
    let is_round_closed = own
        .iter()
        .any(|t| t.header.prepared_at > reading.header.prepared_at);
    (!is_round_closed && has_plan_changed(w, reading)).then_some(CheckReason::PlanChanged)
}

/// Returns why the follow-up read `d` has to run, or nothing where it has not.
fn select_follow_up_reasons(
    w: &ChecksReportInput,
    unread: Option<&UnreadChanges>,
    tasks: &[&CheckTask],
    d: &CheckDefinition,
    definitions: &[CheckDefinition],
) -> Vec<CheckReason> {
    let own = select_tasks_of_check(tasks, d.name);
    // The reader of such a task can still be at work.
    if own.iter().any(|t| t.answer.is_none()) {
        return Vec::new();
    }
    let is_initial_reading_closed =
        are_checks_closed(tasks, list_initial_checks(definitions, d.target));
    match d.target {
        CheckTarget::Change => unread.map_or_else(Vec::new, |u| {
            select_change_follow_up_reasons(u, w.status(), is_initial_reading_closed)
        }),
        CheckTarget::Plan if is_initial_reading_closed => {
            select_plan_follow_up_reason(w, tasks, &own, definitions)
                .into_iter()
                .collect()
        }
        CheckTarget::Plan => Vec::new(),
    }
}

/// Returns why the check `d` has to run, or nothing where it has not. `tasks` are the tasks
/// of the work item that still count, and `unread` is what `read_unread_changes` returned.
fn select_reasons(
    w: &ChecksReportInput,
    unread: Option<&UnreadChanges>,
    tasks: &[&CheckTask],
    d: &CheckDefinition,
    definitions: &[CheckDefinition],
) -> Vec<CheckReason> {
    // After the owner's review only a rebase makes a check have to run, also where the
    // plan changed since (ADR-18). It matters to the follow-up read of the change alone.
    // Once the work item is merged, nobody rebases it.
    let can_run = match w.status() {
        Some(WorkItemStatus::Merged) => false,
        Some(WorkItemStatus::Reviewed) => d.is_follow_up_read() && d.target == CheckTarget::Change,
        _ => true,
    };
    if !can_run {
        return Vec::new();
    }
    let own = select_tasks_of_check(tasks, d.name);
    let reason = match d.trigger {
        // A task without an answer counts too. The reader can still be at work, and only
        // whoever started it can tell.
        CheckTrigger::Once => own.is_empty().then_some(CheckReason::NeverPrepared),
        CheckTrigger::AfterFindingsClosed { checks } => {
            if !are_checks_closed(tasks, checks.iter().copied()) {
                return Vec::new();
            }
            match own.iter().max_by_key(|t| t.header.prepared_at) {
                None => Some(CheckReason::FindingsClosed),
                // Its reader can still be at work. A plan that changed meanwhile makes the
                // check have to run again once the answer is there.
                Some(t) if t.answer.is_none() => None,
                Some(t) => has_plan_changed(w, t).then_some(CheckReason::PlanChanged),
            }
        }
        CheckTrigger::WhenFileWritten { file_suffix } => {
            let file = format!("{}{file_suffix}", w.work_item);
            (own.is_empty() && w.artifacts.contains(&file)).then_some(CheckReason::FileWritten)
        }
        CheckTrigger::WhenChangesUnread => {
            return select_follow_up_reasons(w, unread, tasks, d, definitions);
        }
    };
    reason.into_iter().collect()
}

/// Computes what has to run for `target`, and what is open, from what was read of the
/// work item. `unread` is what `read_unread_changes` returned.
pub fn compute_checks_report<'a>(
    w: &ChecksReportInput,
    unread: Option<&UnreadChanges>,
    changed_line_counts: Option<ChangedLineCounts>,
    target: CheckTarget,
    definitions: &'a [CheckDefinition],
) -> ChecksReport<'a> {
    let tasks = select_current_tasks(&w.tasks);
    let to_run = definitions
        .iter()
        .filter(|d| d.target == target)
        .map(|d| CheckToRun {
            definition: d,
            reasons: select_reasons(w, unread, &tasks, d, definitions),
        })
        .filter(|r| !r.reasons.is_empty())
        .collect();
    let unanswered = tasks.iter().filter(|t| t.answer.is_none());
    ChecksReport {
        to_run,
        unanswered: unanswered.copied().cloned().collect(),
        tasks: tasks.into_iter().cloned().collect(),
        changed_line_counts,
    }
}
