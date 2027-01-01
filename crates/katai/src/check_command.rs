//! What the commands of `katai check` do between the command line and their
//! output. `main.rs` prints what they return. The commands run git themselves and
//! not through the server, because a command has the owner's credentials (ADR-42).
//!
//! The initial readers are those of the checks that have to run once, and they read the
//! whole plan or the whole change. A follow-up read is a check whose reader gets only what
//! changed since an earlier reader.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::branch_points::{
    WorkItemStack, find_branch_tip, find_work_items_merged_into_unit_base, read_plan_headers,
};
use crate::check_answers::{
    CheckAnswer, CheckAnswerParseError, format_answer_block, parse_answer_file, parse_check_answer,
};
use crate::checks::{
    CheckDefinition, CheckTarget, CheckTask, CheckTaskContext, CheckTaskHeader, StackSnapshot,
    compose_check_task, count_findings, find_instruction_files, find_paths_named_in,
    format_answer_form, format_open_findings, next_check_task_paths, read_check_task,
    read_check_tasks, write_check_task,
};
use crate::checks_report::{
    CheckReason, CheckToRun, ChecksReport, ChecksReportInput, UnreadChanges, compute_checks_report,
    find_earlier_plan_reading, has_plan_changed, read_changed_line_counts,
    read_checks_report_input, read_unread_changes,
};
use crate::client::{
    ClientError, report_work_item_activity, request_work_unit_holder_check, request_work_unit_list,
};
use crate::command_context::{
    CommandContext, CommandInput, WorkUnitBaseBranchError, find_work_unit_base_branch,
    load_command_context,
};
use crate::commit_id::CommitId;
use crate::event::{CheckFindingCounts, WorkItem, WorkItemActivity, WorkItemActivityRecorded};
use crate::files::{
    FileError, WorkUnitKey, acquire_lock, canonical_or_given, checks_folder, local_note_path,
    lock_for_edit, parent_folder, paths_eq_ignore_case, plan_path, repository_folder_name,
    work_unit_folder, worktrees_folder,
};
use crate::follow_up_input::{
    compose_change_follow_up_input, compose_plan_follow_up_input, read_change_follow_up_parts,
};
use crate::git_queries::{
    ChangedFile, DiffTarget, OperationInProgress, WorkUnitBaseBranch, list_changed_files,
    list_files_at_commit, list_worktrees, read_diff, read_file_diff, read_worktree_status,
};
use crate::plan_header::{PlanHeader, read_plan_header};
use crate::programs::{Git, escape_control_characters};
use crate::reader_worktrees::{
    find_unused_reader_worktrees, make_reader_worktree, remove_reader_worktrees,
};
use crate::repository_state::BranchName;
use crate::server::{WorkItemActivityRequest, WorkUnitListQuery, WorkUnitRequestQuery};
use crate::slug::Slug;
use crate::steps::format::join_parts;
use crate::subagents::{SubagentSpec, format_subagent_start, format_subagent_wait};
use crate::typed_key::TextSerializable as _;

#[cfg(test)]
mod tests;

/// Why a command of `katai check` failed. Only a failed write, which is an `Other`, can
/// leave a part of the tasks or of an answer on the disk. Any failure can leave an empty
/// lock file and its folder, which the next call uses. Each text is one line, and below
/// the line of `InvalidAnswer` stands the form that an answer has.
#[derive(Debug)]
pub enum CheckCommandError {
    /// katai has no check `name`. `known` are the names of those that it has.
    UnknownCheck {
        name: String,
        known: Vec<&'static str>,
    },
    /// The call asks for the checks of `target` and names `check`, which reads the other
    /// target.
    WrongTarget {
        check: &'static str,
        target: CheckTarget,
    },
    /// The call names a follow-up read, and there is nothing that it could read.
    /// `last_check` is the check with the earlier reading from which it would go on, or
    /// `None` where nobody has read the work item yet.
    NothingToFollowUp {
        last_check: Option<Slug>,
    },
    /// The worktree of the work item holds changes that no commit has, in `files`.
    UncommittedChanges {
        files: Vec<String>,
    },
    /// `operation` stopped in the worktree of the work item. `files` are the changed
    /// files there, which can be none. A worktree with both gives this error and not
    /// `UncommittedChanges`, because whoever ends the operation settles the files too.
    OperationInProgress {
        operation: OperationInProgress,
        files: Vec<String>,
    },
    /// Neither the repository nor `origin` has `branch`, which is the branch of the
    /// work item or the one on the line `Base:` of its plan.
    MissingBranch {
        branch: BranchName,
    },
    /// The branch of the work item and its base branch share no commit, so nothing
    /// says where the change starts.
    NoMergeBase {
        branch: BranchName,
        base_branch: BranchName,
    },
    WorkUnitBaseBranch(WorkUnitBaseBranchError),
    /// The file `path` is no task of the unit `work_unit_number`.
    NotATask {
        path: PathBuf,
        work_unit_number: u32,
    },
    /// The answer has not the form that its task gives. The reader corrects it and
    /// sends it again.
    InvalidAnswer(CheckAnswerParseError),
    /// The server did not say that the session holds the unit. One session at a time
    /// holds it, and only that one may write for it (ADR-22). The reader has to give
    /// its answer in its last message, or nobody sees it.
    SubmissionRefused(ClientError),
    /// What a function that the command called returned, such as the error of a
    /// plan that is not there.
    Other(Box<dyn Error>),
}

/// Returns the name of `o` with its article, as git's messages have it.
fn describe_operation(o: OperationInProgress) -> &'static str {
    match o {
        OperationInProgress::Rebase => "a rebase",
        OperationInProgress::Merge => "a merge",
        OperationInProgress::CherryPick => "a cherry-pick",
        OperationInProgress::Revert => "a revert",
    }
}

/// Joins paths of a repository for an error of one line.
fn join_paths(paths: &[String]) -> String {
    escape_control_characters(&paths.join(", "))
}

impl fmt::Display for CheckCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCheck { name, known } => {
                write!(
                    f,
                    "katai has no check `{}`. It has: {}",
                    escape_control_characters(name),
                    known.join(", ")
                )
            }
            Self::WrongTarget { check, target } => {
                let target = match target {
                    CheckTarget::Plan => "plan",
                    CheckTarget::Change => "code",
                };
                write!(f, "the check `{check}` does not read the {target}")
            }
            Self::NothingToFollowUp { last_check: None } => write!(
                f,
                "nobody has read the work item yet, so a follow-up read has nothing to go on from. Prepare its first checks"
            ),
            Self::NothingToFollowUp {
                last_check: Some(check),
            } => write!(
                f,
                "nothing changed that is newer than what the check `{check}` read, so a follow-up read has nothing to read"
            ),
            Self::UncommittedChanges { files } => write!(
                f,
                "the worktree of the work item has uncommitted changes, which no reader would see: {}. Commit or stash them first",
                join_paths(files)
            ),
            Self::OperationInProgress { operation, files } => {
                write!(
                    f,
                    "{} is in progress in the worktree of the work item, so its branch does not hold the finished change. Finish or abort it first",
                    describe_operation(*operation)
                )?;
                if files.is_empty() {
                    Ok(())
                } else {
                    write!(
                        f,
                        ". These files have uncommitted changes: {}",
                        join_paths(files)
                    )
                }
            }
            Self::MissingBranch { branch } => write!(
                f,
                "there is no branch `{}`, neither a local one nor one of `origin`",
                branch.to_text()
            ),
            Self::NoMergeBase {
                branch,
                base_branch,
            } => write!(
                f,
                "the branch `{}` shares no commit with its base branch `{}`",
                branch.to_text(),
                base_branch.to_text()
            ),
            Self::WorkUnitBaseBranch(e) => e.fmt(f),
            Self::NotATask {
                path,
                work_unit_number,
            } => write!(
                f,
                "{} is no task of a check of unit {work_unit_number}",
                escape_control_characters(&path.display().to_string())
            ),
            Self::InvalidAnswer(e) => write!(
                f,
                "the answer is not saved, because {e}. Correct it and send it again in this form:\n\n{}",
                format_answer_form()
            ),
            Self::SubmissionRefused(e) => write!(
                f,
                "the answer is not saved, so give it in your last message: {e}"
            ),
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl Error for CheckCommandError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::WorkUnitBaseBranch(e) => Some(e),
            Self::InvalidAnswer(e) => Some(e),
            Self::SubmissionRefused(e) => Some(e),
            Self::Other(e) => Some(&**e),
            Self::UnknownCheck { .. }
            | Self::WrongTarget { .. }
            | Self::NothingToFollowUp { .. }
            | Self::NotATask { .. }
            | Self::UncommittedChanges { .. }
            | Self::OperationInProgress { .. }
            | Self::MissingBranch { .. }
            | Self::NoMergeBase { .. } => None,
        }
    }
}

/// Wraps `e`, which a function that the command called returned.
fn wrap_other(e: impl Into<Box<dyn Error>>) -> CheckCommandError {
    CheckCommandError::Other(e.into())
}

/// What the readers of one target get, read before anything is written.
struct CheckInput {
    target: CheckTarget,
    /// The plan, or the diff of the change.
    text: String,
    /// The commit at which the readers read the code.
    commit: CommitId,
    instruction_files: Vec<String>,
    /// Where the change left the branch below it and which other work items are in its branch,
    /// or `None` for a plan.
    stack_snapshot: Option<StackSnapshot>,
}

/// Returns what the readers of the plan `text` get. They read the code at the commit
/// of `unit_base_branch`. That holds also where the plan's own base is the branch of
/// another work item, because that branch need not be there yet when a plan is
/// checked.
fn read_plan_input(
    git: &Git,
    main_worktree: &Path,
    text: &str,
    unit_base_branch: &WorkUnitBaseBranch,
) -> Result<CheckInput, CheckCommandError> {
    let commit = unit_base_branch.commit.clone();
    let tracked = list_files_at_commit(git, main_worktree, &commit).map_err(wrap_other)?;
    let touched = find_paths_named_in(text, &tracked);
    Ok(CheckInput {
        target: CheckTarget::Plan,
        instruction_files: find_instruction_files(&tracked, &touched),
        text: text.to_owned(),
        commit,
        stack_snapshot: None,
    })
}

/// Returns the commit of the branch `branch` of a work item.
fn find_work_item_branch_commit(
    git: &Git,
    main_worktree: &Path,
    branch: &BranchName,
) -> Result<CommitId, CheckCommandError> {
    find_branch_tip(git, main_worktree, branch)
        .map_err(wrap_other)?
        .map(|tip| tip.commit)
        .ok_or_else(|| CheckCommandError::MissingBranch {
            branch: branch.clone(),
        })
}

/// Checks that the commits of the branch `branch` are the whole change. They are not
/// where the worktree that has the branch checked out holds uncommitted changes, or
/// where a rebase, a merge, a cherry-pick or a revert is in progress there.
fn check_change_is_whole(
    git: &Git,
    main_worktree: &Path,
    branch: &BranchName,
) -> Result<(), CheckCommandError> {
    let worktrees = list_worktrees(git, main_worktree).map_err(wrap_other)?;
    // The folder that has the branch checked out or in a rebase is the one whose
    // state counts. Where none has it, nothing uncommitted can belong to it.
    let Some(worktree) = worktrees.iter().find(|w| w.branch.as_ref() == Some(branch)) else {
        return Ok(());
    };
    let status = read_worktree_status(git, &worktree.path).map_err(wrap_other)?;
    let files = status.uncommitted_files;
    match status.operation_in_progress {
        // While a rebase is stopped, the branch still has its old commits, because git
        // moves it only at the end. Readers would read what is about to be replaced.
        // While one of the others is stopped, the branch lacks a commit.
        Some(operation) => Err(CheckCommandError::OperationInProgress { operation, files }),
        None if files.is_empty() => Ok(()),
        None => Err(CheckCommandError::UncommittedChanges { files }),
    }
}

/// Reads what the readers of a change get: the diff from the commit where the branch of the
/// work item left the branch below it, and what the change lies on. `read` is what was read
/// of the work item for the report on its checks, and `h` is the header of its plan.
fn read_change_input(
    git: &Git,
    main_worktree: &Path,
    h: &PlanHeader,
    read: &ChecksReportInput,
) -> Result<CheckInput, CheckCommandError> {
    check_change_is_whole(git, main_worktree, &h.branch)?;
    // Only the error counts here. It names the branch where git has none of that name.
    find_work_item_branch_commit(git, main_worktree, &h.branch)?;
    let s = &read.stack;
    let base_branch = &h.base_branch;
    let is_of_unit = *base_branch == s.unit_base_branch.name
        || s.plan_headers.values().any(|h| h.branch == *base_branch);
    if !is_of_unit {
        // The branch of a work item can be missing, because nobody started it or because
        // it was merged. Any other name that git does not know is a mistake in the plan,
        // and without this line the diff would start at the unit's base.
        find_work_item_branch_commit(git, main_worktree, base_branch)?;
    }
    // The branch of the work item is there, so the change is missing only where the branch
    // shares no commit with any that it can have been cut from.
    let current = read
        .current_change
        .as_ref()
        .ok_or_else(|| CheckCommandError::NoMergeBase {
            branch: h.branch.clone(),
            base_branch: base_branch.clone(),
        })?;
    let (head, from) = (&current.head, &current.stack_snapshot.branch_point.commit);
    let tracked = list_files_at_commit(git, main_worktree, head).map_err(wrap_other)?;
    let target = DiffTarget::Commit(head.clone());
    let touched: Vec<String> = list_changed_files(git, main_worktree, from, &target)
        .map_err(wrap_other)?
        .into_iter()
        // A renamed file changes the folder that it left too, so the instructions of
        // that folder hold as well.
        .flat_map(ChangedFile::into_paths)
        .collect();
    Ok(CheckInput {
        target: CheckTarget::Change,
        text: read_diff(git, main_worktree, from, head).map_err(wrap_other)?,
        commit: head.clone(),
        instruction_files: find_instruction_files(&tracked, &touched),
        stack_snapshot: Some(current.stack_snapshot.clone()),
    })
}

/// Returns what a follow-up read of the change of `read` gets, or fails where `unread` has
/// nothing to read. The unit has the folder `work_unit_folder`.
fn read_change_follow_up_text(
    git: &Git,
    main_worktree: &Path,
    work_unit_folder: &Path,
    read: &ChecksReportInput,
    unread: Option<&UnreadChanges>,
) -> Result<String, CheckCommandError> {
    // `read_change_input` came before and refused a work item without a change, so only the
    // earlier reading can be missing here.
    let (Some(current), Some(unread)) = (&read.current_change, unread) else {
        return Err(CheckCommandError::NothingToFollowUp { last_check: None });
    };
    if unread.new_commits.is_empty() && unread.rebase_onto_changed_work_item.is_none() {
        return Err(CheckCommandError::NothingToFollowUp {
            last_check: Some(unread.earlier_reading.header.check.clone()),
        });
    }
    let parts =
        read_change_follow_up_parts(git, main_worktree, work_unit_folder, read, current, unread)
            .map_err(wrap_other)?;
    Ok(compose_change_follow_up_input(&parts))
}

/// Returns what a follow-up read of the plan of `read` gets, or fails where nobody has read
/// the plan, or nothing changed in it since. The unit has the folder `work_unit_folder`.
fn read_plan_follow_up_text(
    git: &Git,
    main_worktree: &Path,
    work_unit_folder: &Path,
    read: &ChecksReportInput,
    definitions: &[CheckDefinition],
) -> Result<String, CheckCommandError> {
    let Some(earlier) = find_earlier_plan_reading(read, definitions) else {
        return Err(CheckCommandError::NothingToFollowUp { last_check: None });
    };
    if !has_plan_changed(read, earlier) {
        return Err(CheckCommandError::NothingToFollowUp {
            last_check: Some(earlier.header.check.clone()),
        });
    }
    // A copy of the plan was saved with the earlier task. Where somebody deleted it, the
    // reader gets the whole plan as new.
    let saved = read.saved_plans.get(&earlier.path);
    let saved_path = saved.map(|s| s.path.as_path());
    let plan = plan_path(work_unit_folder, read.work_item.as_str());
    let diff = read_file_diff(git, main_worktree, saved_path, &plan).map_err(wrap_other)?;
    Ok(compose_plan_follow_up_input(&read.plan_text, &diff))
}

/// Reads what the follow-up reads among `checks` get, with the target that each text is
/// about. `unread` is what no reader of the change has seen.
fn read_follow_up_texts(
    cx: &CommandContext,
    work_unit_folder: &Path,
    checks: &[CheckToRun],
    read: &ChecksReportInput,
    unread: Option<&UnreadChanges>,
    definitions: &[CheckDefinition],
) -> Result<Vec<(CheckTarget, String)>, CheckCommandError> {
    let (git, folder) = (&cx.git, cx.repository.main_worktree.as_path());
    checks
        .iter()
        .map(|r| r.definition)
        .filter(|d| d.is_follow_up_read())
        .map(|d| {
            let text = match d.target {
                CheckTarget::Plan => {
                    read_plan_follow_up_text(git, folder, work_unit_folder, read, definitions)
                }
                CheckTarget::Change => {
                    read_change_follow_up_text(git, folder, work_unit_folder, read, unread)
                }
            };
            Ok((d.target, text?))
        })
        .collect()
}

/// Asks the server whether the session of `cx` holds the unit `work_unit_number`, and
/// fails where it does not.
fn check_session_holds_unit(cx: &CommandContext, work_unit_number: u32) -> Result<(), ClientError> {
    let q = WorkUnitRequestQuery {
        main_worktree: cx.repository.main_worktree.clone(),
        work_unit_number,
    };
    request_work_unit_holder_check(&cx.server, &q, &cx.caller)
}

/// Reports to the server that `activity` happened to `work_item`, for the session of
/// `cx`, which runs its command in `folder`.
fn report_activity(
    cx: &CommandContext,
    folder: &Path,
    work_unit_number: u32,
    work_item: &Slug,
    activity: WorkItemActivity,
) -> Result<(), ClientError> {
    let r = WorkItemActivityRequest {
        main_worktree: cx.repository.main_worktree.clone(),
        work_unit_number,
        working_folder: folder.to_path_buf(),
        event: WorkItemActivityRecorded {
            work_item: work_item.clone(),
            activity,
        },
    };
    report_work_item_activity(&cx.server, &r, &cx.caller)
}

/// Asks the server for the work items of the unit `work_unit_number`, each with its
/// latest status.
fn read_work_items(
    cx: &CommandContext,
    work_unit_number: u32,
) -> Result<Vec<WorkItem>, CheckCommandError> {
    let q = WorkUnitListQuery {
        main_worktree: Some(cx.repository.main_worktree.clone()),
        // The server checked before whether the session holds the unit. This query only looks
        // the unit up, whatever its state.
        includes_ended: true,
    };
    request_work_unit_list(&cx.server, &q)
        .map_err(wrap_other)?
        .repositories
        .into_iter()
        // The query names one repository, so there is at most one.
        .find_map(|mut r| r.work_units.remove(&work_unit_number))
        .ok_or_else(|| wrap_other(format!("the server has no unit {work_unit_number}")))?
        .map(|summary| summary.work_items)
        // The error of a damaged unit arrives as text.
        .map_err(wrap_other)
}

/// Reads the work items of the unit `work_unit_number`, whose folder is
/// `work_unit_folder`, with their plans and with what git knows of their branches.
fn read_work_item_stack(
    cx: &CommandContext,
    work_unit_folder: &Path,
    work_unit_number: u32,
) -> Result<WorkItemStack, CheckCommandError> {
    let work_items = read_work_items(cx, work_unit_number)?;
    let slugs = work_items.iter().map(|w| &w.slug);
    let plan_headers = read_plan_headers(work_unit_folder, slugs).map_err(wrap_other)?;
    let unit_base_branch =
        find_work_unit_base_branch(cx).map_err(CheckCommandError::WorkUnitBaseBranch)?;
    let merged_into_unit_base = find_work_items_merged_into_unit_base(
        &cx.git,
        cx.repository.main_worktree.as_path(),
        &work_items,
        &plan_headers,
        // This command does not ask the host, so that it works without a network.
        &BTreeMap::new(),
        &unit_base_branch,
    )
    .map_err(wrap_other)?;
    Ok(WorkItemStack {
        work_items,
        plan_headers,
        merged_into_unit_base,
        unit_base_branch,
    })
}

/// Returns the check `name` of `definitions`.
fn find_check<'a>(
    definitions: &'a [CheckDefinition],
    name: &str,
) -> Result<&'a CheckDefinition, CheckCommandError> {
    definitions
        .iter()
        .find(|d| d.name == name)
        .ok_or_else(|| CheckCommandError::UnknownCheck {
            name: name.to_owned(),
            known: definitions.iter().map(|d| d.name).collect(),
        })
}

/// Which checks a call of `katai check prepare` chooses.
pub enum CheckSelection {
    /// What has to run for the plan or for the code.
    ByTrigger(CheckTarget),
    /// The checks that `--check` names, at least one. Each is prepared also where it
    /// does not have to run. `target` is what `--plan` gave, and a named check that reads
    /// the other target is then refused.
    Named {
        checks: Vec<String>,
        target: Option<CheckTarget>,
    },
}

/// Returns the checks that `s` names, or none where the triggers decide.
fn find_named_checks<'a>(
    definitions: &'a [CheckDefinition],
    s: &CheckSelection,
) -> Result<Vec<CheckToRun<'a>>, CheckCommandError> {
    let CheckSelection::Named { checks, target } = s else {
        return Ok(Vec::new());
    };
    let find = |name: &String| {
        let d = find_check(definitions, name)?;
        match *target {
            Some(target) if target != d.target => Err(CheckCommandError::WrongTarget {
                check: d.name,
                target,
            }),
            _ => Ok(CheckToRun {
                definition: d,
                reasons: Vec::new(),
            }),
        }
    };
    checks.iter().map(find).collect()
}

/// The call of `katai check prepare`.
pub struct PrepareChecksCall {
    pub work_unit_number: u32,
    pub work_item: Slug,
    pub selection: CheckSelection,
}

/// What `katai check prepare` prints.
#[derive(Debug)]
pub struct PrepareChecksOutput {
    /// Which checks have to run and why, how to start each reader, how to wait for them,
    /// which findings of the work item are open, and which readers have not answered.
    pub text: String,
    /// What went wrong after the tasks were written.
    pub warnings: Vec<String>,
}

/// What all tasks of one call have in common.
struct SharedTaskValues<'a> {
    /// The folder that the tasks go into.
    checks: &'a Path,
    call: &'a PrepareChecksCall,
    plan_text: &'a str,
    /// What the reader of each follow-up read among the checks gets, with what it reads. The
    /// readers of all other checks get the text of a `CheckInput`.
    follow_up_texts: &'a [(CheckTarget, String)],
    /// Whether the work items below the change are others than at its last reading, or have
    /// other commits.
    was_rebased_onto_changed_work_item: bool,
    /// The owner's note on the repository, or `None` where there is none.
    local_note: Option<&'a Path>,
    standards_folder: &'a str,
    prepared_at: Timestamp,
}

/// Writes the next task of the check `d`, and returns the task. Its reader reads
/// `input_text` and opens the code in `worktree`, at the commit and with the instruction
/// files of `input`. The caller holds the lock of the work item.
fn write_task(
    v: &SharedTaskValues,
    d: &CheckDefinition,
    input: &CheckInput,
    input_text: &str,
    worktree: &Path,
) -> Result<CheckTask, FileError> {
    let c = v.call;
    let paths = next_check_task_paths(v.checks, &c.work_item, d)?;
    let header = CheckTaskHeader {
        work_unit_number: c.work_unit_number,
        work_item: c.work_item.clone(),
        check: Slug::try_from(d.name.to_owned()).expect("the name of a check is a slug"),
        commit: input.commit.clone(),
        prepared_at: v.prepared_at,
        stack_snapshot: input.stack_snapshot.clone(),
    };
    let task_context = CheckTaskContext {
        work_item: &c.work_item,
        input: &paths.input,
        worktree,
        commit: &input.commit,
        instruction_files: &input.instruction_files,
        local_note: v.local_note,
        standards_folder: v.standards_folder,
        // A plan lies on no other work item, so a rebase changes nothing for its reader.
        was_rebased_onto_changed_work_item: v.was_rebased_onto_changed_work_item
            && d.target == CheckTarget::Change,
    };
    let text = compose_check_task(&header, d, &task_context, &paths.task);
    // A later call compares the copy with the plan, and the check has to run again where the
    // two differ.
    let saved_plan = d.compares_change_with_plan().then_some(v.plan_text);
    write_check_task(&paths, input_text, saved_plan, &text)?;
    Ok(CheckTask {
        header,
        path: paths.task,
        answer: None,
    })
}

/// Reads what the readers of `checks` get, once for each target that one of them has.
/// `h` is the header of the plan of the work item.
fn read_check_inputs(
    cx: &CommandContext,
    checks: &[CheckToRun],
    h: &PlanHeader,
    read: &ChecksReportInput,
) -> Result<Vec<CheckInput>, CheckCommandError> {
    let s = &read.stack;
    let main_worktree = cx.repository.main_worktree.as_path();
    [CheckTarget::Plan, CheckTarget::Change]
        .into_iter()
        .filter(|target| checks.iter().any(|r| r.definition.target == *target))
        .map(|target| match target {
            CheckTarget::Plan => {
                read_plan_input(&cx.git, main_worktree, &read.plan_text, &s.unit_base_branch)
            }
            CheckTarget::Change => read_change_input(&cx.git, main_worktree, h, read),
        })
        .collect()
}

/// Writes the next task of each of `checks`, and returns the tasks in the same order.
/// `inputs` has what the readers of each target of these checks get. A reader of the
/// plan opens the code in `main_worktree`, and one of the change in `reader_worktree`, which
/// the caller makes where one of `checks` reads the change.
fn write_tasks(
    v: &SharedTaskValues,
    checks: &[CheckToRun],
    inputs: &[CheckInput],
    main_worktree: &Path,
    reader_worktree: Option<&Path>,
) -> Result<Vec<CheckTask>, FileError> {
    checks
        .iter()
        .map(|r| {
            let d = r.definition;
            let input = inputs
                .iter()
                .find(|input| input.target == d.target)
                .expect("the input of each target of these checks was read");
            let worktree = match d.target {
                CheckTarget::Plan => main_worktree,
                CheckTarget::Change => {
                    reader_worktree.expect("a check of a change has a reader worktree")
                }
            };
            let input_text = if d.is_follow_up_read() {
                let mut texts = v.follow_up_texts.iter();
                let (_, text) = texts
                    .find(|(target, _)| *target == d.target)
                    .expect("what changed was read for this check");
                text
            } else {
                &input.text
            };
            write_task(v, d, input, input_text, worktree)
        })
        .collect()
}

/// Reports for each of `inputs` that its readers were given it, and that the work item
/// has `findings`, which are those of the answers so far. Returns a warning for each report
/// that failed.
fn report_prepared_checks(
    cx: &CommandContext,
    folder: &Path,
    c: &PrepareChecksCall,
    inputs: &[CheckInput],
    findings: CheckFindingCounts,
) -> Vec<String> {
    let report = |input: &CheckInput| {
        let activity = WorkItemActivity::ChecksPrepared {
            commit: input.commit.clone(),
            findings,
        };
        report_activity(cx, folder, c.work_unit_number, &c.work_item, activity)
            .err()
            .map(|e| format!("the tasks are written, but `katai status` does not show it: {e}"))
    };
    inputs.iter().filter_map(report).collect()
}

/// Returns how the session of `cx` starts the reader of each of `checks`, and how it waits
/// for them. Above the start of a check that has to run stands why it has to. `tasks`
/// holds the task of each check, in the same order.
fn format_reader_starts(
    cx: &CommandContext,
    checks: &[CheckToRun],
    tasks: &[CheckTask],
) -> Vec<String> {
    if checks.is_empty() {
        return vec!["No new check to run.".to_owned()];
    }
    let agent = cx.caller.agent;
    let capabilities = agent.capabilities();
    checks
        .iter()
        .zip(tasks)
        .flat_map(|(r, task)| {
            let d = r.definition;
            let reasons: Vec<_> = r.reasons.iter().map(CheckReason::describe).collect();
            // A check that the caller named has no reason, and the caller knows its own.
            let why = (!reasons.is_empty())
                .then(|| format!("To run: {}, because {}.", d.name, reasons.join(" and ")));
            let reader = SubagentSpec {
                name: d.subagent,
                role: d.role,
                prompt: &format!("Read your task from `{}` and do it.", task.path.display()),
            };
            why.into_iter()
                .chain(format_subagent_start(&reader, &cx.settings, &capabilities))
        })
        .chain([format_subagent_wait(&agent.subagent_wait_method())])
        .collect()
}

/// Removes the reader worktrees of `work_item`, the worktrees that katai made for the
/// readers of a change, in which nobody reads any more. `worktrees` is the folder that
/// they lie in, and `tasks` are all tasks of `work_item`. Returns a warning for each
/// worktree that git kept. One whose task never gets an answer stays without a warning,
/// because its reader may still read.
fn remove_old_reader_worktrees(
    cx: &CommandContext,
    worktrees: &Path,
    work_item: &Slug,
    tasks: &[CheckTask],
) -> Vec<String> {
    let main_worktree = cx.repository.main_worktree.as_path();
    let all = match list_worktrees(&cx.git, main_worktree) {
        Ok(all) => all,
        Err(e) => return vec![format!("no old reader worktree was removed: {e}")],
    };
    // git lists resolved paths, and the data folder can be reached through a link.
    let folder = canonical_or_given(worktrees);
    let unused = find_unused_reader_worktrees(&all, &folder, work_item, tasks);
    remove_reader_worktrees(&cx.git, main_worktree, &unused)
        .into_iter()
        .map(|(path, reason)| {
            let path = escape_control_characters(&path.display().to_string());
            format!("the old reader worktree {path} stays: {reason}")
        })
        .collect()
}

/// Returns a line for the change among `inputs` whose first commit is only a guess, or
/// `None` where git knew it.
fn format_branch_point_guess(inputs: &[CheckInput]) -> Option<String> {
    let point = inputs
        .iter()
        .filter_map(|input| input.stack_snapshot.as_ref())
        .map(|s| &s.branch_point)
        .find(|point| point.is_guess)?;
    Some(format!(
        "The diff starts at {}, which is a guess: git has no record of the earlier commits of one of the branches below. The diff can show commits of another work item.",
        point.commit.abbreviated()
    ))
}

/// Returns the target that the report is about: the one that `s` asks for, or the change
/// where one of the checks `named` reads it. Where others of them read the plan, the report
/// lacks nothing of it, because its findings and open tasks are those of both targets, and
/// only a change has lines to count.
fn find_report_target(s: &CheckSelection, named: &[CheckToRun]) -> CheckTarget {
    match *s {
        CheckSelection::ByTrigger(target) => target,
        CheckSelection::Named { .. } => {
            let reads_change = named
                .iter()
                .any(|r| r.definition.target == CheckTarget::Change);
            if reads_change {
                CheckTarget::Change
            } else {
                CheckTarget::Plan
            }
        }
    }
}

/// Returns the lines that the command prints below the starts of the readers: the open
/// findings, each task without an answer with its age at `now`, and how many changed
/// lines the initial readers have not seen.
fn format_checks_report(r: &ChecksReport, now: Timestamp) -> String {
    let unanswered = r.unanswered.iter().map(|t| {
        // The caller judges by the age whether the reader is lost, so whole minutes are
        // enough.
        let age = match now.duration_since(t.header.prepared_at).as_mins() {
            ..1 => "less than a minute".to_owned(),
            1 => "1 minute".to_owned(),
            minutes => format!("{minutes} minutes"),
        };
        format!("No answer yet: {}, prepared {age} ago.", t.header.check)
    });
    let counts = r.changed_line_counts.as_ref().map(|c| {
        format!(
            "{} of {} changed lines are newer than the initial readers.",
            c.newer, c.total
        )
    });
    format_open_findings(&r.tasks)
        .into_iter()
        .chain(unanswered)
        .chain(counts)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Runs `katai check prepare`: writes the task of each check that the call names, or of
/// each one that has to run where it names none, and returns how to start the readers and
/// what is open. `definitions` are the checks that katai has, and a test passes its own.
/// `standards_folder` is that of the calling agent, whose rule files a task names, and
/// `now` is the present time, which each task gets. Where it fails before its first
/// write, there is no task and no event. Where a later write fails, the tasks that are
/// written stay without an event and without a reader. A task that is written counts as
/// asked, so the next call prepares such a check again only where it is named.
pub fn prepare_checks(
    i: &CommandInput,
    definitions: &[CheckDefinition],
    standards_folder: &str,
    c: &PrepareChecksCall,
    now: Timestamp,
) -> Result<PrepareChecksOutput, CheckCommandError> {
    // We read everything first, so that a failure leaves no half of a task behind.
    //
    // 1. We load the context of the command, and ask the server whether the session
    //    holds the unit. The server would refuse the event of any other session, and
    //    by then the tasks would be written.
    // 2. We find the definition of each named check, so that a wrong name is refused
    //    before the wait for the lock.
    // 3. We take the lock of the work item and hold it to the end. Two calls that
    //    make one reader worktree at the same moment both fail. The lock also keeps
    //    the number of a new task unique, and it keeps this call from removing a
    //    reader worktree that another one is about to use.
    // 4. We read the state of the work item and compute what is open and what has to run.
    //    The wait for the lock can take long, and another call can write tasks meanwhile,
    //    so nothing of this is read before. A plan whose header is wrong ends the call
    //    here, also where only the plan is checked.
    // 5. We read what the readers get, once for each target that a check has. A change
    //    that is not committed whole ends the call here, and so does a follow-up read for
    //    which nothing is new. Where no check has to run, such a change is no error,
    //    because nobody is about to read it.
    // 6. We make the reader worktree for a change, and write the input and the task
    //    of each check.
    // 7. We report one event per target, because each has a commit of its own. The
    //    counts in it are those of the whole work item, which `katai status` shows.
    //    From here on the tasks are there, so a failure is a warning, and the session
    //    still learns how to start their readers.
    // 8. We remove the reader worktrees that nobody reads any more. The new tasks
    //    are written by now, so the present one counts as in use.
    // 9. We return the starts of the readers, the wait, and what was open before this
    //    call. The report is of step 4, so the new tasks are not named as tasks that
    //    wait for their answer. Their starts stand above it.

    // 1. load the context and ask for the holder
    let cx = load_command_context(i).map_err(wrap_other)?;
    let main_worktree = &cx.repository.main_worktree;
    check_session_holds_unit(&cx, c.work_unit_number).map_err(wrap_other)?;

    // 2. find the named checks
    let named = find_named_checks(definitions, &c.selection)?;
    let data_folder = i.paths.data_folder();
    let unit = WorkUnitKey {
        repository_folder_name: repository_folder_name(main_worktree),
        number: c.work_unit_number,
    };
    let unit_folder = work_unit_folder(data_folder, &unit);
    let plan = plan_path(&unit_folder, c.work_item.as_str());

    // 3. take the lock
    let worktrees = worktrees_folder(data_folder, &unit);
    // The lock of a work item is a file beside the path of its worktree, and the worktree
    // itself need not be there. Each call of this command for the work item takes it.
    let _lock = acquire_lock(&worktrees.join(c.work_item.as_str())).map_err(wrap_other)?;

    // 4. find what has to run
    let header = read_plan_header(&plan).map_err(wrap_other)?;
    let stack = read_work_item_stack(&cx, &unit_folder, c.work_unit_number)?;
    let target = find_report_target(&c.selection, &named);
    let main_folder = main_worktree.as_path();
    let read = read_checks_report_input(
        &cx.git,
        main_folder,
        &unit_folder,
        &c.work_item,
        stack,
        target,
        definitions,
    )
    .map_err(wrap_other)?;
    let counts =
        read_changed_line_counts(&cx.git, main_folder, &read, definitions).map_err(wrap_other)?;
    let unread =
        read_unread_changes(&cx.git, main_folder, &read, definitions).map_err(wrap_other)?;
    let mut report = compute_checks_report(&read, unread.as_ref(), counts, target, definitions);
    if !named.is_empty() {
        // The caller decided what runs, and learns from the report only what is open.
        report.to_run = named;
    }

    // 5. read what the readers get
    let inputs = read_check_inputs(&cx, &report.to_run, &header, &read)?;
    // A follow-up read has an input too, for the commit and the instruction files. Its text
    // is another one than that of the other checks.
    let follow_up_texts = read_follow_up_texts(
        &cx,
        &unit_folder,
        &report.to_run,
        &read,
        unread.as_ref(),
        definitions,
    )?;
    let checks = checks_folder(&unit_folder);
    // The local note says how work goes in the repository, as its instruction files do.
    // No commit holds it, so the reader gets its path apart from them.
    let note = local_note_path(data_folder, &unit.repository_folder_name);
    let shared_values = SharedTaskValues {
        checks: &checks,
        call: c,
        plan_text: &read.plan_text,
        follow_up_texts: &follow_up_texts,
        was_rebased_onto_changed_work_item: unread
            .as_ref()
            .is_some_and(|u| u.rebase_onto_changed_work_item.is_some()),
        local_note: note.is_file().then_some(note.as_path()),
        standards_folder,
        prepared_at: now,
    };

    // 6. make the reader worktree and write the tasks
    let head = inputs
        .iter()
        .find(|input| input.target == CheckTarget::Change)
        .map(|input| &input.commit);
    let reader_worktree = head
        .map(|head| make_reader_worktree(&cx.git, main_folder, &worktrees, &c.work_item, head))
        .transpose()
        .map_err(wrap_other)?;
    let written = write_tasks(
        &shared_values,
        &report.to_run,
        &inputs,
        main_folder,
        reader_worktree.as_deref(),
    )
    .map_err(wrap_other)?;
    let tasks = [read.tasks.as_slice(), written.as_slice()].concat();

    // 7. report the events
    let mut warnings = report_prepared_checks(&cx, i.folder, c, &inputs, count_findings(&tasks));

    // 8. remove the old reader worktrees
    let removal = remove_old_reader_worktrees(&cx, &worktrees, &c.work_item, &tasks);
    warnings.extend(removal);

    // 9. return the text
    let parts = format_reader_starts(&cx, &report.to_run, &written)
        .into_iter()
        .chain(format_branch_point_guess(&inputs))
        .chain([format_checks_report(&report, now)]);
    Ok(PrepareChecksOutput {
        text: join_parts(parts),
        warnings,
    })
}

/// What `katai check submit-answer` prints.
#[derive(Debug)]
pub struct SubmitAnswerOutput {
    pub answer_file: PathBuf,
    /// Why `katai status` does not show the answer, where the report of it failed.
    pub warning: Option<String>,
}

/// Reads the task at `path`, or returns `None` where it is no task that lies directly
/// in the folder `checks`.
fn read_task_in(checks: &Path, path: &Path) -> Result<Option<CheckTask>, FileError> {
    // The command writes beside the path that it is given, so with a task in any
    // other folder it would write there. A path that the reader typed in another case
    // is no mistake, as everywhere in katai.
    let folder = canonical_or_given(parent_folder(path));
    if paths_eq_ignore_case(&folder, &canonical_or_given(checks)) {
        read_check_task(path.to_path_buf())
    } else {
        Ok(None)
    }
}

/// Returns the bytes `file` of an answer file with the block of `answer` below them.
/// Nothing that stands in the file moves, and its findings keep their numbers.
fn add_answer(file: &[u8], answer: &CheckAnswer) -> Vec<u8> {
    let findings = parse_answer_file(&String::from_utf8_lossy(file)).findings;
    let last_number = findings.iter().map(|f| f.number).max().unwrap_or(0);
    let block = format_answer_block(answer, last_number + 1);
    let gap: &[u8] = match file {
        [] => b"",
        [.., b'\n'] => b"\n",
        // Whoever closed the last finding wrote a line at the end of the file, and can
        // have left out its line feed.
        _ => b"\n\n",
    };
    [file, gap, block.as_bytes()].concat()
}

/// Reports that `task`, whose folder is `checks`, got an answer. Returns the reason
/// where the report failed.
fn report_answer(
    cx: &CommandContext,
    folder: &Path,
    work_unit_number: u32,
    checks: &Path,
    task: CheckTaskHeader,
) -> Result<(), Box<dyn Error>> {
    let tasks = read_check_tasks(checks, &task.work_item)?;
    let activity = WorkItemActivity::CheckAnswerSubmitted {
        commit: task.commit,
        check: task.check,
        findings: count_findings(&tasks),
    };
    report_activity(cx, folder, work_unit_number, &task.work_item, activity)?;
    Ok(())
}

/// Runs `katai check submit-answer`: adds `answer` to the answer file of the task at
/// `task`. Returns what it prints.
pub fn submit_answer(
    i: &CommandInput,
    work_unit_number: u32,
    task: &Path,
    answer: &[u8],
) -> Result<SubmitAnswerOutput, CheckCommandError> {
    // We refuse everything that can be refused, then save the answer, then report it.
    //
    // 1. We check that the path is a task of the unit, and read its header. Only a
    //    file that lies directly in `checks/`, has the name of a task and a whole
    //    header is one.
    // 2. We read the answer into a `CheckAnswer`, which only the right form gives. The
    //    refusal holds the form, so that the reader can send the answer again.
    // 3. We ask the server whether the session holds the unit. The refusal tells the
    //    reader to give its answer in its last message. It comes after the check of
    //    the form, so that the answer in that message has the form already.
    // 4. We take the lock of the answer file, number the findings after the last one
    //    there and add the block. Two readers can answer one task at the same moment,
    //    where the session started a second one because it took the first for lost.
    //    Without the lock one of the answers would be lost.
    // 5. We report the event with the counts of the work item. Where that fails, the
    //    answer is saved, and we return a warning. With an error the reader would
    //    send its answer again.

    // 1. check the task
    let cx = load_command_context(i).map_err(wrap_other)?;
    let unit = WorkUnitKey {
        repository_folder_name: repository_folder_name(&cx.repository.main_worktree),
        number: work_unit_number,
    };
    let checks = checks_folder(&work_unit_folder(i.paths.data_folder(), &unit));
    let task = read_task_in(&checks, task)
        .map_err(wrap_other)?
        .ok_or_else(|| CheckCommandError::NotATask {
            path: task.to_path_buf(),
            work_unit_number,
        })?;

    // 2. read the answer
    let answer = parse_check_answer(answer).map_err(CheckCommandError::InvalidAnswer)?;

    // 3. ask for the holder
    check_session_holds_unit(&cx, work_unit_number)
        .map_err(CheckCommandError::SubmissionRefused)?;

    // 4. add the answer under the lock
    let answer_file = task.answer_path();
    let locked = lock_for_edit(&answer_file).map_err(wrap_other)?;
    let text = add_answer(locked.bytes().unwrap_or_default(), &answer);
    locked.replace(&text).map_err(wrap_other)?;

    // 5. report the event
    let warning = report_answer(&cx, i.folder, work_unit_number, &checks, task.header)
        .err()
        .map(|e| format!("the answer is saved, but `katai status` does not show it: {e}"));
    Ok(SubmitAnswerOutput {
        answer_file,
        warning,
    })
}
