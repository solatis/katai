//! What the command `katai work-item push` does between the command line and its output.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use super::{
    BranchFetchError, PlanNotApproved, check_plan_approved, fetch_branch, find_work_item_and_plan,
    read_report_input_from_host,
};
use crate::checks::{CheckDefinition, count_findings};
use crate::command_context::{
    CommandContext, CommandInput, check_session_holds_unit, format_operation_in_progress,
    load_command_context, report_activity,
};
use crate::commit_id::CommitId;
use crate::event::{WorkItem, WorkItemActivity};
use crate::git_queries::{
    OperationInProgress, find_local_branch_commit, find_origin_branch_commit,
    list_commits_never_on_branch, local_branch_reference, origin_branch_reference,
};
use crate::plan_header::PlanHeader;
use crate::programs::{Git, ProgramExecutionError, escape_control_characters};
use crate::repository_state::{BranchName, PullRequestState};
use crate::slug::Slug;
use crate::work_item_report::{WorkItemReportInput, format_commits, read_work_item_report};

#[cfg(test)]
mod tests;

/// Why `katai work-item push` pushes nothing. The fields of a case are what its message names.
#[derive(Debug, PartialEq, Eq)]
pub enum PushWorkItemRefusal {
    PlanNotApproved(PlanNotApproved),
    /// Its status or its pull request says so.
    WorkItemMerged {
        work_item: Slug,
    },
    PullRequestClosed {
        branch: BranchName,
    },
    /// The repository has no local branch of that name.
    NoBranch {
        branch: BranchName,
    },
    /// The branch of `origin` has `commits`, which the local one never had, by git's record.
    UnknownRemoteCommits {
        branch: BranchName,
        commits: Vec<CommitId>,
    },
    /// The branch holds only a part of the work until the operation is finished.
    OperationInProgress {
        operation: OperationInProgress,
        worktree: PathBuf,
    },
}

impl fmt::Display for PushWorkItemRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::PlanNotApproved(e) => e.to_string(),
            Self::WorkItemMerged { work_item } => {
                format!("`{work_item}` is merged, so a push would change nothing")
            }
            Self::PullRequestClosed { branch } => format!(
                "the pull request of `{branch}` was closed without a merge. To go on with it, open it again on the host"
            ),
            Self::NoBranch { branch } => format!(
                "this repository has no local branch `{branch}`. `katai work-item start` makes it"
            ),
            Self::UnknownRemoteCommits { branch, commits } => format!(
                "`origin/{branch}` has commits that the local branch never had: {}. Put the commits of the local branch on top of `origin/{branch}` first, so that none of these is lost",
                format_commits(commits)
            ),
            Self::OperationInProgress {
                operation,
                worktree,
            } => format!(
                "{}. The worktree is {}",
                format_operation_in_progress(*operation),
                worktree.display()
            ),
        };
        f.write_str(&escape_control_characters(&text))
    }
}

/// How many lines of the error output of a push the reason has at most.
const PUSH_FAILURE_LINES: usize = 5;

/// Returns why git did not push, on one line, from `e`, the failure of `git push`.
fn format_push_failure(e: &ProgramExecutionError) -> String {
    let ProgramExecutionError::UnsuccessfulExit { stderr, .. } = e else {
        return e.reason();
    };
    let lines = || stderr.lines().map(str::trim_end).filter(|l| !l.is_empty());
    // git names the reason on the lines that start with ` ! [`, and passes on those of the host
    // after `remote:`. Its line with `error:` says only that the push failed.
    let is_reason = |l: &&str| {
        let of_host = l.strip_prefix("remote:");
        l.starts_with(" ! [") || of_host.is_some_and(|text| !text.trim().is_empty())
    };
    let mut reasons: Vec<&str> = lines().filter(is_reason).collect();
    if reasons.is_empty() {
        // Where a hook on this machine refused, or git did not reach the host, there is no such
        // line, and everything else that was printed is the reason.
        reasons = lines()
            .filter(|l| !l.contains("failed to push some refs"))
            .collect();
    }
    if reasons.is_empty() {
        return e.reason();
    }
    // A hook can print the whole output of a build, and the end of it says what failed.
    let last = &reasons[reasons.len().saturating_sub(PUSH_FAILURE_LINES)..];
    let last: Vec<&str> = last.iter().map(|l| l.trim()).collect();
    escape_control_characters(&last.join("; "))
}

/// Why `katai work-item push` failed.
#[derive(Debug)]
pub enum PushWorkItemError {
    /// Nothing was pushed.
    Refused(PushWorkItemRefusal),
    /// The branch of the work item was not fetched, so nothing was pushed.
    Fetch(BranchFetchError),
    /// git or the host refused the push. The message gives what `format_push_failure` returns.
    Push { source: Box<ProgramExecutionError> },
    /// What a function that the command called returned, such as the error of a plan that
    /// cannot be read.
    Other(Box<dyn Error>),
}

impl fmt::Display for PushWorkItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(r) => r.fmt(f),
            Self::Fetch(e) => e.fmt(f),
            Self::Push { source } => write!(f, "git did not push: {}", format_push_failure(source)),
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl Error for PushWorkItemError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Refused(_) => None,
            Self::Fetch(e) => Some(e),
            Self::Push { source } => Some(&**source),
            Self::Other(e) => Some(&**e),
        }
    }
}

/// Wraps `e`, which a function that the command called returned.
fn wrap_other(e: impl Into<Box<dyn Error>>) -> PushWorkItemError {
    PushWorkItemError::Other(e.into())
}

/// Refuses the push for a reason that is known without the network, and returns the commit of
/// the local branch of the work item `slug` with the plan `h`.
fn check_local_state(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
) -> Result<CommitId, PushWorkItemError> {
    let state = i.pull_requests.get(slug).map(|p| p.state);
    if i.stack.merged_into_unit_base.contains(slug) || state == Some(PullRequestState::Merged) {
        let work_item = slug.clone();
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::WorkItemMerged { work_item },
        ));
    }
    let branch = h.branch.clone();
    if state == Some(PullRequestState::Closed) {
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::PullRequestClosed { branch },
        ));
    }
    find_local_branch_commit(git, &i.main_worktree, &branch)
        .map_err(wrap_other)?
        .ok_or(PushWorkItemError::Refused(PushWorkItemRefusal::NoBranch {
            branch,
        }))
}

/// Refuses the push where the branch of `origin`, whose commit is `remote`, has a commit that the
/// local one with the head `head` never had.
fn check_remote_commits(
    git: &Git,
    folder: &Path,
    branch: &BranchName,
    head: &CommitId,
    remote: &CommitId,
) -> Result<(), PushWorkItemError> {
    // A commit that the local branch had before is the session's own, or one that it took from
    // the remote, and then rewrote or took back. Where git lost its record of the branch, such a
    // commit is refused too. git itself refuses that push as well.
    let reference = local_branch_reference(branch);
    let commits =
        list_commits_never_on_branch(git, folder, &reference, head, remote).map_err(wrap_other)?;
    if commits.is_empty() {
        return Ok(());
    }
    let branch = branch.clone();
    Err(PushWorkItemError::Refused(
        PushWorkItemRefusal::UnknownRemoteCommits { branch, commits },
    ))
}

/// Pushes `branch` to `origin`, also where it was rewritten.
fn push_branch(git: &Git, folder: &Path, branch: &BranchName) -> Result<(), PushWorkItemError> {
    let local = local_branch_reference(branch);
    // A clone of one branch does not move `origin/<branch>` with the push of another one,
    // unless the call names the target.
    let target = origin_branch_reference(branch);
    let setting = format!("remote.origin.fetch=+{local}:{target}");
    let refspec = format!("{local}:{local}");
    let arguments = [
        "-c",
        &setting,
        "push",
        // git then refuses to overwrite a commit that the branch never had, also one that
        // another worktree fetched since the last look at the branch. With a value the first
        // option would turn the second one off.
        "--force-with-lease",
        "--force-if-includes",
        "origin",
        &refspec,
    ];
    git.run(folder, &arguments)
        .map(|_| ())
        .map_err(|source| PushWorkItemError::Push {
            source: Box::new(source),
        })
}

/// The call of `katai work-item push`.
pub struct PushWorkItemCall {
    pub work_unit_number: u32,
    pub work_item: Slug,
}

/// What happened to the branch.
#[derive(Debug)]
struct BranchPushOutcome {
    commit: CommitId,
    /// Whether this call pushed it. Otherwise it was there.
    was_pushed: bool,
    warnings: Vec<String>,
}

/// Checks the work item `w` with the plan `h` and pushes its branch. `working_folder` is the
/// folder that the command was typed in. `input` has the unit as it was read for this call.
/// `report_line` gets a line before each wait for git.
fn check_and_push_branch(
    cx: &CommandContext,
    working_folder: &Path,
    input: &WorkItemReportInput,
    (w, h): (&WorkItem, &PlanHeader),
    c: &PushWorkItemCall,
    report_line: impl Fn(&str),
) -> Result<BranchPushOutcome, PushWorkItemError> {
    // We refuse everything that can be refused, and push only then. So a refused call changes
    // nothing on the remote and writes no event.
    //
    // 1. We refuse what needs no network: a merged work item, a closed pull request and a
    //    missing branch.
    // 2. We fetch the branch, and refuse a push over a commit of somebody else. This comes
    //    before the report on the work item, which takes the branch of `origin` for the head
    //    where that one is ahead.
    // 3. We read that report, and refuse a branch in the middle of an operation.
    // 4. We push where the remote lacks the head, and report it to the server. The push went
    //    through by then, so a failed report is a warning.

    // 1. refuse what needs no network
    let (git, folder, branch) = (&cx.git, &input.main_worktree, &h.branch);
    let head = check_local_state(git, input, &w.slug, h)?;

    // 2. fetch the branch, and look for commits of somebody else
    let is_on_origin =
        fetch_branch(git, folder, branch, &report_line).map_err(PushWorkItemError::Fetch)?;
    let mut pushed = find_origin_branch_commit(git, folder, branch).map_err(wrap_other)?;
    if !is_on_origin && pushed.is_some() {
        // Somebody deleted the branch on the remote. git refuses every push while it still has
        // the old commit for `origin/<branch>`.
        let reference = origin_branch_reference(branch);
        git.run(folder, &["update-ref", "-d", &reference])
            .map_err(wrap_other)?;
        pushed = None;
    }
    if let Some(remote) = &pushed {
        check_remote_commits(git, folder, branch, &head, remote)?;
    }

    // 3. read the report
    let report = read_work_item_report(git, input, w).map_err(wrap_other)?;
    let planned = report
        .planned
        .expect("the caller found the plan of the work item");
    if let Some(t) = &planned.worktree
        && let Some(operation) = t.operation_in_progress
    {
        let worktree = t.path.clone();
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::OperationInProgress {
                operation,
                worktree,
            },
        ));
    }

    // 4. push and report
    let was_pushed = pushed.as_ref() != Some(&head);
    let mut warnings = Vec::new();
    if was_pushed {
        report_line(&format!(
            "git pushes `{branch}` to `origin`. It may need the owner's key, such as the touch of a security key."
        ));
        push_branch(git, folder, branch)?;
        let tasks = &planned.checks.tasks;
        let activity = WorkItemActivity::Pushed {
            commit: head.clone(),
            findings: (!tasks.is_empty()).then(|| count_findings(tasks)),
        };
        let reported = report_activity(cx, working_folder, c.work_unit_number, &w.slug, activity);
        warnings.extend(reported.err().map(|e| {
            format!("the branch was pushed, and the log of the unit does not say so: {e}")
        }));
    }
    Ok(BranchPushOutcome {
        commit: head,
        was_pushed,
        warnings,
    })
}

/// What `katai work-item push` prints.
#[derive(Debug)]
pub struct PushWorkItemOutput {
    pub text: String,
    /// What went wrong although the branch was pushed.
    pub warnings: Vec<String>,
}

/// Returns the line on the branch `branch` after the push.
fn format_branch_outcome(o: &BranchPushOutcome, branch: &BranchName) -> String {
    let commit = o.commit.abbreviated();
    if o.was_pushed {
        format!("Pushed `{branch}` at {commit}.")
    } else {
        format!("`{branch}` is on `origin` at {commit} already.")
    }
}

/// Runs `katai work-item push`: pushes the branch of a work item. `definitions` are the checks
/// that katai has. `report_line` gets a line before each wait for git, because git can wait for
/// the owner.
pub fn push_work_item(
    i: &CommandInput,
    definitions: &'static [CheckDefinition],
    c: &PushWorkItemCall,
    report_line: impl Fn(&str),
) -> Result<PushWorkItemOutput, PushWorkItemError> {
    let cx = load_command_context(i).map_err(wrap_other)?;
    // The server would refuse the report of any other session, and by then the branch would be
    // on the remote.
    check_session_holds_unit(&cx, c.work_unit_number).map_err(wrap_other)?;
    let data_folder = i.paths.data_folder();
    let input = read_report_input_from_host(&cx, data_folder, definitions, c.work_unit_number)
        .map_err(wrap_other)?;
    let (w, h) =
        find_work_item_and_plan(&input, c.work_unit_number, &c.work_item).map_err(wrap_other)?;
    check_plan_approved(&w)
        .map_err(|e| PushWorkItemError::Refused(PushWorkItemRefusal::PlanNotApproved(e)))?;
    let outcome = check_and_push_branch(&cx, i.folder, &input, (&w, &h), c, report_line)?;
    Ok(PushWorkItemOutput {
        text: format_branch_outcome(&outcome, &h.branch),
        warnings: outcome.warnings,
    })
}
