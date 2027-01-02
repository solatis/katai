//! What the command `katai work-item push` does between the command line and its output.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use super::{
    BranchFetchError, PlanNotApproved, check_plan_approved, fetch_branch, find_work_item_and_plan,
    read_report_input_from_host,
};
use crate::branch_points::find_branch_tip;
use crate::checks::{CheckDefinition, count_findings};
use crate::code_host::PullRequestReadError;
use crate::command_context::{
    CommandContext, CommandInput, check_session_holds_unit, format_operation_in_progress,
    load_command_context, report_activity,
};
use crate::commit_id::CommitId;
use crate::event::{WorkItem, WorkItemActivity};
use crate::git_queries::{
    OperationInProgress, find_local_branch_commit, find_merge_base, find_origin_branch_commit,
    is_ancestor, list_commits_never_on_branch, local_branch_reference, origin_branch_reference,
};
use crate::plan_header::PlanHeader;
use crate::programs::{Git, ProgramExecutionError, escape_control_characters};
use crate::repository_state::{BranchName, PullRequestState};
use crate::slug::Slug;
use crate::work_item_report::{
    BranchStatus, WorkItemReportInput, find_dropped_commits, find_other_work_item_commits,
    format_commits, read_work_item_report,
};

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
    /// The host merged a work item into `base`, and the clone does not have that merge.
    BaseNotFetched {
        base: BranchName,
    },
    /// `lower` has to be pushed first.
    LowerWorkItemNotPushed {
        lower: Slug,
    },
    /// The pull request of `lower` has to get the base `base` first.
    LowerPullRequestHasOldBase {
        lower: Slug,
        base: BranchName,
    },
    /// The branch holds commits of `other`, which is merged or not below it.
    OtherWorkItemInBranch {
        other: Slug,
    },
    /// The pull request would show `commits`, and each may be of the work item beside it.
    PossibleOtherWorkItemCommits {
        commits: Vec<(CommitId, Slug)>,
    },
    /// The branch has no commit that `base`, the base of its pull request, has not.
    NoOwnCommits {
        branch: BranchName,
        base: BranchName,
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
            Self::BaseNotFetched { base } => format!(
                "the host merged a work item into `{base}`, and this clone does not have that merge yet. `katai work-item list` prints how to fetch it"
            ),
            Self::LowerWorkItemNotPushed { lower } => format!(
                "`{lower}` lies below it, and `origin` does not have the commits of that one yet. Push `{lower}` first"
            ),
            Self::LowerPullRequestHasOldBase { lower, base } => format!(
                "the pull request of `{lower}`, which lies below it, does not go into `{base}` yet. Push `{lower}` first"
            ),
            Self::OtherWorkItemInBranch { other } => format!(
                "the pull request would show commits of `{other}`, which the branch still holds. `katai work-item list` says where the branch has to lie"
            ),
            Self::PossibleOtherWorkItemCommits { commits } => {
                let commits: Vec<String> = commits
                    .iter()
                    .map(|(c, other)| format!("{} can be of `{other}`", c.abbreviated()))
                    .collect();
                format!(
                    "the pull request would show commits that may be of another work item: {}. Look at each. If all are of the one that you push, run the command again with `--confirm`",
                    commits.join(", ")
                )
            }
            Self::NoOwnCommits { branch, base } => format!(
                "`{branch}` has no commit that `{base}` lacks. A host opens no pull request for it, and GitHub closes an open one"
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

/// Says whether the repository of `origin` is a fork of the one that takes the pull requests.
fn is_origin_fork(i: &WorkItemReportInput) -> bool {
    i.unreadable_pull_requests
        .values()
        .any(|e| matches!(e, PullRequestReadError::OriginIsFork { .. }))
}

/// Returns the work item whose branch the line `Base:` of `h` names, where that one is not
/// merged into the unit's base.
fn find_lower_work_item<'a>(
    i: &'a WorkItemReportInput,
    h: &PlanHeader,
) -> Option<(&'a Slug, &'a PlanHeader)> {
    let s = &i.stack;
    s.plan_headers
        .iter()
        .find(|(_, lower)| lower.branch == h.base_branch)
        // The line can still name a branch that was merged. Its code is on the unit's base then.
        .filter(|(slug, _)| !s.merged_into_unit_base.contains(*slug))
}

/// Returns the branch into which the pull request of the plan `h` goes.
fn choose_pull_request_base(i: &WorkItemReportInput, h: &PlanHeader) -> BranchName {
    // On a fork the branch of a lower work item is not in the repository that takes the pull
    // request.
    let lower = find_lower_work_item(i, h).filter(|_| !is_origin_fork(i));
    lower.map_or_else(
        || i.stack.unit_base_branch.name.clone(),
        |(_, lower)| lower.branch.clone(),
    )
}

/// Refuses the push while the work item directly below has to be pushed first. `head` is the
/// head of the branch of the plan `h`.
fn check_lower_work_item(
    git: &Git,
    i: &WorkItemReportInput,
    h: &PlanHeader,
    head: &CommitId,
) -> Result<(), PushWorkItemError> {
    let Some((slug, lower)) = find_lower_work_item(i, h) else {
        return Ok(());
    };
    let folder = &i.main_worktree;
    let refuse = |r| Err(PushWorkItemError::Refused(r));
    let tip = find_branch_tip(git, folder, &lower.branch).map_err(wrap_other)?;
    let pushed = find_origin_branch_commit(git, folder, &lower.branch).map_err(wrap_other)?;
    let (Some(tip), Some(pushed)) = (tip, pushed) else {
        let lower = slug.clone();
        return refuse(PushWorkItemRefusal::LowerWorkItemNotPushed { lower });
    };
    // The newest commit that both branches have has to be on the remote. Otherwise this push
    // would bring commits of the lower work item there before its own push does.
    let common = find_merge_base(git, folder, &tip.commit, head).map_err(wrap_other)?;
    if let Some(common) = common
        && !is_ancestor(git, folder, &common, &pushed).map_err(wrap_other)?
    {
        let lower = slug.clone();
        return refuse(PushWorkItemRefusal::LowerWorkItemNotPushed { lower });
    }
    // After a change of the order the lower one can still go into the branch of this one. Once
    // that branch has all of its commits, GitHub closes its pull request, and a closed one
    // takes no new base. Where katai could not read the pull request, the push goes on.
    let base = choose_pull_request_base(i, lower);
    let is_base_old = i
        .pull_requests
        .get(slug)
        .is_some_and(|p| p.state == PullRequestState::Open && p.base_branch != base);
    if is_base_old {
        let lower = slug.clone();
        return refuse(PushWorkItemRefusal::LowerPullRequestHasOldBase { lower, base });
    }
    Ok(())
}

/// Refuses the push where the pull request of the work item `slug` with the plan `h` would show
/// commits of another work item, or none at all. `head` is the head of its branch.
/// `are_commits_confirmed` says that somebody looked at the commits that an earlier call named,
/// and that they are all of this work item. The caller of this function has checked the work
/// item below.
fn check_shown_commits(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
    head: &CommitId,
    are_commits_confirmed: bool,
) -> Result<(), PushWorkItemError> {
    let folder = &i.main_worktree;
    let base = choose_pull_request_base(i, h);
    // The host compares with the branch that it has, and a lower one can have newer commits
    // here.
    let base_commit = find_origin_branch_commit(git, folder, &base)
        .map_err(wrap_other)?
        .unwrap_or_else(|| i.stack.unit_base_branch.commit.clone());
    let others =
        find_other_work_item_commits(git, i, slug, head, &base_commit).map_err(wrap_other)?;
    // git's record is a proof, so the word of the caller does not count here.
    if let Some((_, other)) = others.certain.into_iter().next() {
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::OtherWorkItemInBranch { other },
        ));
    }
    if !others.possible.is_empty() && !are_commits_confirmed {
        let commits = others.possible;
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::PossibleOtherWorkItemCommits { commits },
        ));
    }
    if is_ancestor(git, folder, head, &base_commit).map_err(wrap_other)? {
        let branch = h.branch.clone();
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::NoOwnCommits { branch, base },
        ));
    }
    Ok(())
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
    /// The caller looked at the commits that an earlier call named, and they are all of this
    /// work item.
    pub are_commits_confirmed: bool,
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
/// `report_line` gets a line before each wait for git, and one on the commits that are gone.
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
    // 3. We read that report, and refuse a branch in the middle of an operation, a merge on the
    //    host that the clone does not have, a lower work item that has to go first, commits of
    //    another work item, and a branch without a commit of its own. The lower one comes
    //    before the empty branch. After a change of the order the passed work item can look
    //    empty only because the one that went ahead has not moved yet. On a fork each pull
    //    request goes into the unit's base, so nothing there depends on the lower one.
    // 4. We compare the branch with what was pushed before, and name the commits that are gone
    //    at once. The push moves `origin/<branch>`, so a second call after a lost output would
    //    find nothing.
    // 5. We push where the remote lacks the head, and report it to the server. The push went
    //    through by then, so a failed report is a warning.

    // 1. refuse what needs no network
    let (git, folder, branch) = (&cx.git, &input.main_worktree, &h.branch);
    let head = check_local_state(git, input, &w.slug, h)?;

    // 2. fetch the branch, and look for commits of somebody else
    let is_on_origin =
        fetch_branch(git, folder, branch, &report_line).map_err(PushWorkItemError::Fetch)?;
    let last_pushed = find_origin_branch_commit(git, folder, branch).map_err(wrap_other)?;
    let pushed = last_pushed.as_ref().filter(|_| is_on_origin);
    if !is_on_origin && last_pushed.is_some() {
        // Somebody deleted the branch on the remote. git refuses every push while it still has
        // the old commit for `origin/<branch>`.
        let reference = origin_branch_reference(branch);
        git.run(folder, &["update-ref", "-d", &reference])
            .map_err(wrap_other)?;
    }
    if let Some(remote) = pushed {
        check_remote_commits(git, folder, branch, &head, remote)?;
    }

    // 3. read the report, and check the stack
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
    if let BranchStatus::BaseNotFetched { base } = planned.branch_status {
        return Err(PushWorkItemError::Refused(
            PushWorkItemRefusal::BaseNotFetched { base },
        ));
    }
    if !is_origin_fork(input) {
        check_lower_work_item(git, input, h, &head)?;
    }
    check_shown_commits(git, input, &w.slug, h, &head, c.are_commits_confirmed)?;

    // 4. look for commits that are gone
    let tasks = &planned.checks.tasks;
    let dropped = find_dropped_commits(git, input, &w.slug, last_pushed.as_ref(), tasks, &head)
        .map_err(wrap_other)?;
    if !dropped.is_empty() {
        report_line(&format!(
            "`{branch}` no longer has these commits: {}. If you did not take them out, look at the last rebase. git pushes all the same.",
            format_commits(&dropped)
        ));
    }

    // 5. push and report
    let was_pushed = pushed != Some(&head);
    let mut warnings = Vec::new();
    if was_pushed {
        report_line(&format!(
            "git pushes `{branch}` to `origin`. It may need the owner's key, such as the touch of a security key."
        ));
        push_branch(git, folder, branch)?;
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
/// the owner, and one on the commits that are gone since the last push.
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
