//! What the command `katai work-item push` does between the command line and its output.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use super::{
    BranchFetchError, OWNER_KEY_TEXT, PlanNotApproved, check_plan_approved, fetch_branch,
    find_work_item_and_plan, read_report_input_from_host,
};
use crate::branch_points::find_branch_tip;
use crate::checks::{CheckDefinition, count_findings};
use crate::code_host::{
    NewPullRequest, PullRequestReadError, is_pull_request_number, open_pull_request,
    read_pull_request_url, update_pull_request,
};
use crate::command_context::{
    CommandContext, CommandInput, check_session_holds_unit, format_operation_in_progress,
    load_command_context, report_activity,
};
use crate::commit_id::CommitId;
use crate::event::{WorkItem, WorkItemActivity};
use crate::git_queries::{
    OperationInProgress, compose_fetch_refspec, find_local_branch_commit, find_merge_base,
    find_origin_branch_commit, has_merge_conflict, is_ancestor, list_commits_never_on_branch,
    local_branch_reference, origin_branch_reference,
};
use crate::plan_header::PlanHeader;
use crate::programs::{Gh, Git, GitQueryError, ProgramExecutionError, escape_control_characters};
use crate::repository_state::{BranchName, PullRequestState};
use crate::slug::Slug;
use crate::stage_settings::{FreeText, PULL_REQUEST_BODY_FORMAT, PULL_REQUEST_SKILL, SkillName};
use crate::typed_key::TextSerializable as _;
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
    /// The option `--body-file` names `file`, and no file is there.
    MissingBodyFile {
        file: PathBuf,
    },
    /// The line `Base:` of the plan names `base`, which is neither the unit's base nor the
    /// branch of a work item.
    UnknownBase {
        work_item: Slug,
        base: BranchName,
    },
    /// Its status or its pull request says so, or it is reviewed and the unit's base has its
    /// commits.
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
    /// The branch of `origin` has `commits`. The reflog, which is git's record of where a branch
    /// pointed, says that the local one never had them.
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
    /// `lower`, the work item directly below, has to be pushed first.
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
    /// The pull request would show `commits`. With each stands the work item that it may be of.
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
            Self::MissingBodyFile { file } => {
                format!(
                    "`--body-file` names {}, and no file is there",
                    file.display()
                )
            }
            Self::UnknownBase { work_item, base } => format!(
                "the plan of `{work_item}` has the line `Base: {base}`, which names neither the unit's base nor the branch of a work item. Correct that line first"
            ),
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
    /// git did not push, for example because the host refused. The message gives what
    /// `format_push_failure` returns.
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

/// Returns why the plan `h` of the work item `slug` or the state of its pull request refuses the
/// push, or `None` where neither does.
fn find_state_refusal(
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
) -> Option<PushWorkItemRefusal> {
    let s = &i.stack;
    let state = i.pull_requests.get(slug).map(|p| p.state);
    if s.merged_into_unit_base.contains(slug) || state == Some(PullRequestState::Merged) {
        let work_item = slug.clone();
        return Some(PushWorkItemRefusal::WorkItemMerged { work_item });
    }
    if state == Some(PullRequestState::Closed) {
        let branch = h.branch.clone();
        return Some(PushWorkItemRefusal::PullRequestClosed { branch });
    }
    // The branch of a merged work item is a known base here, although the merge order reports
    // it as an error. `choose_pull_request_base` takes the unit's base in its place.
    let base = &h.base_branch;
    let is_known =
        *base == s.unit_base_branch.name || s.plan_headers.values().any(|p| p.branch == *base);
    (!is_known).then(|| PushWorkItemRefusal::UnknownBase {
        work_item: slug.clone(),
        base: base.clone(),
    })
}

/// Refuses the push for a reason that is known before the fetch of the branch, and returns the
/// commit of the local branch of the work item `slug` with the plan `h`. `body_file` has the
/// text of its pull request.
fn check_local_state(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
    body_file: Option<&Path>,
) -> Result<CommitId, PushWorkItemError> {
    let missing = body_file.filter(|f| !f.is_file()).map(Path::to_path_buf);
    let refusal = missing
        .map(|file| PushWorkItemRefusal::MissingBodyFile { file })
        .or_else(|| find_state_refusal(i, slug, h));
    if let Some(refusal) = refusal {
        return Err(PushWorkItemError::Refused(refusal));
    }
    let branch = h.branch.clone();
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
    // On a fork the read of each pull request fails with this error, also the one of the work
    // item that is pushed.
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

/// Returns the commit with which the host compares the branch of a pull request that goes into
/// `base`.
fn find_base_commit(
    git: &Git,
    i: &WorkItemReportInput,
    base: &BranchName,
) -> Result<CommitId, GitQueryError> {
    // The host compares with the branch that it has, and a lower one can have newer commits
    // here. Only the unit's base can be missing on `origin`, because `check_lower_work_item`
    // refuses a lower branch that is not there.
    let commit = find_origin_branch_commit(git, &i.main_worktree, base)?;
    Ok(commit.unwrap_or_else(|| i.stack.unit_base_branch.commit.clone()))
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
    // `tip` can have commits that `pushed` lacks, because it is the local branch, except where
    // there is none or where the one of `origin` is ahead.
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
    // Where the order changed, the pull request of the lower one can still go into the branch of
    // this one. Once that branch has all commits of the lower one, GitHub closes that pull
    // request, and a closed one takes no new base. Where katai could not read it, the push goes
    // on. `format_session_request` then names it, but only where katai cannot reach the pull
    // request of this work item either.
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
/// and that they are all of this work item. Except on a fork, the caller of this function has
/// checked the work item below.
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
    let base_commit = find_base_commit(git, i, &base).map_err(wrap_other)?;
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

/// Pushes `commit`, the head of `branch`, to the branch of that name on `origin`, also where
/// the branch was rewritten.
fn push_commit(
    git: &Git,
    folder: &Path,
    branch: &BranchName,
    commit: &CommitId,
) -> Result<(), PushWorkItemError> {
    let local = local_branch_reference(branch);
    // In a clone that was made with `--single-branch`, git moves `origin/<branch>` after a push
    // only where the call names that target. The next push would otherwise compare the remote
    // with an old commit.
    let setting = format!("remote.origin.fetch={}", compose_fetch_refspec(branch));
    // An agent can commit to the branch while git waits for the owner's key. The push names the
    // commit, so that nothing reaches the remote that was not checked.
    let refspec = format!("{}:{local}", commit.as_str());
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

/// What has to happen to the pull request after the push.
#[derive(Debug, PartialEq, Eq)]
enum PullRequestAction {
    Open {
        base: BranchName,
    },
    /// Each field is `None` where the pull request keeps what it has.
    Update {
        base: Option<BranchName>,
        body_file: Option<PathBuf>,
    },
    /// The open pull request has everything.
    Keep,
    /// katai cannot reach the pull request. `reason` says why, on one line.
    AskSession {
        base: BranchName,
        reason: String,
    },
}

/// Decides what has to happen to the pull request of the work item `slug` with the plan `h`,
/// whose text is in `body_file`. The caller has refused a merged one and a closed one.
fn choose_pull_request_action(
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
    body_file: Option<&Path>,
) -> PullRequestAction {
    let base = choose_pull_request_base(i, h);
    if let Some(e) = i.unreadable_pull_requests.get(slug) {
        let reason = e.to_string();
        return PullRequestAction::AskSession { base, reason };
    }
    let Some(open) = i.pull_requests.get(slug) else {
        return PullRequestAction::Open { base };
    };
    // A new pull request gets the name by an option that takes only a branch, so the name is a
    // problem only from here on.
    if is_pull_request_number(&h.branch) {
        let reason = format!(
            "gh takes the name `{}` for the number of a pull request",
            h.branch
        );
        return PullRequestAction::AskSession { base, reason };
    }
    let base = (open.base_branch != base).then_some(base);
    if base.is_none() && body_file.is_none() {
        return PullRequestAction::Keep;
    }
    let body_file = body_file.map(Path::to_path_buf);
    PullRequestAction::Update { base, body_file }
}

/// The call of `katai work-item push`.
pub struct PushWorkItemCall {
    pub work_unit_number: u32,
    pub work_item: Slug,
    /// The file with the text of the pull request, by its full path.
    pub body_file: Option<PathBuf>,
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
    /// Whether the branch conflicts with the base of its pull request.
    has_conflict: bool,
    pull_request: PullRequestAction,
    warnings: Vec<String>,
}

/// Checks the work item `w` with the plan `h`, pushes its branch and says what has to happen to
/// its pull request, which it does not change itself. `working_folder` is the folder that the
/// command was typed in. `input` has the unit as it was read for this call. `report_line` gets
/// a line before each wait for git, and one on the commits that are gone.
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
    // 1. We refuse what is known before the fetch: a file of a text that is not there, a merged
    //    work item, a closed pull request, a base that the unit does not have and a missing
    //    branch.
    // 2. We fetch the branch, and refuse a push over a commit of somebody else. Only then do we
    //    read the report on the work item. Where the branch of `origin` is ahead of the local
    //    one, the report would take its commit for the head.
    // 3. We read that report, and refuse a branch in the middle of an operation, a merge on the
    //    host that the clone does not have, a lower work item that has to go first, commits of
    //    another work item, and a branch without a commit of its own. The check of the lower
    //    one comes before that of the empty branch. Where two work items changed places, the
    //    upper one can look empty until the lower one is rebased, and the caller has to hear
    //    that the lower one goes first. On a fork each pull request goes into the unit's base, so
    //    nothing there depends on the lower one.
    // 4. We compare the branch with what was pushed before, and name the commits that are gone
    //    at once. The push moves `origin/<branch>`, so a second call after a lost output would
    //    find nothing.
    // 5. We push where the branch of the remote is not at the head, and report it to the server.
    //    The push went through by then, so a failed report is a warning.
    // 6. We say what has to happen to the pull request. It gets a new base only after the push.
    //    With the new base first, and where the push then fails, the pull request of a work item
    //    that moved down would show the commits of the one that is now above it.

    // 1. refuse what is known before the fetch
    let (git, folder, branch) = (&cx.git, &input.main_worktree, &h.branch);
    let head = check_local_state(git, input, &w.slug, h, c.body_file.as_deref())?;

    // 2. fetch the branch, and look for commits of somebody else
    let is_on_origin =
        fetch_branch(git, folder, branch, &report_line).map_err(PushWorkItemError::Fetch)?;
    // Where somebody deleted the branch on the remote, git still has its last commit, which is
    // `last_pushed`. `pushed` is what the remote has now.
    let last_pushed = find_origin_branch_commit(git, folder, branch).map_err(wrap_other)?;
    let pushed = last_pushed.as_ref().filter(|_| is_on_origin);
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
        if !is_on_origin && last_pushed.is_some() {
            // Somebody deleted the branch on the remote. git refuses every push while it still
            // has the old commit for `origin/<branch>`. A call that is refused before this line
            // keeps that commit, so that a later call can still name what is gone.
            let reference = origin_branch_reference(branch);
            git.run(folder, &["update-ref", "-d", &reference])
                .map_err(wrap_other)?;
        }
        report_line(&format!(
            "git pushes `{branch}` to `origin`. {OWNER_KEY_TEXT}"
        ));
        push_commit(git, folder, branch, &head)?;
        let activity = WorkItemActivity::Pushed {
            commit: head.clone(),
            // No count means that no check was prepared. A count of 0 means that no check found
            // anything.
            findings: (!tasks.is_empty()).then(|| count_findings(tasks)),
        };
        let reported = report_activity(cx, working_folder, c.work_unit_number, &w.slug, activity);
        warnings.extend(reported.err().map(|e| {
            format!("the branch was pushed, and the log of the unit does not say so: {e}")
        }));
    }

    // 6. say what has to happen to the pull request
    // Where git cannot answer, as before 2.38, nothing is said of a conflict, because the branch
    // is pushed and the line is only a hint.
    let has_conflict = find_base_commit(git, input, &choose_pull_request_base(input, h))
        .and_then(|base| has_merge_conflict(git, folder, &head, &base))
        .unwrap_or(false);
    Ok(BranchPushOutcome {
        commit: head,
        was_pushed,
        has_conflict,
        pull_request: choose_pull_request_action(input, &w.slug, h, c.body_file.as_deref()),
        warnings,
    })
}

/// What `katai work-item push` prints.
#[derive(Debug)]
pub struct PushWorkItemOutput {
    pub text: String,
    /// What went wrong although the branch was pushed.
    pub warnings: Vec<String>,
    /// Why the pull request was neither opened nor changed. The command prints the text and the
    /// warnings first, because the caller has to know that the branch was pushed.
    pub pull_request_error: Option<String>,
}

/// Returns the lines on the branch `branch`: its commit, and a conflict with `base`, the base
/// of its pull request.
fn format_branch_outcome(
    o: &BranchPushOutcome,
    branch: &BranchName,
    base: &BranchName,
) -> Vec<String> {
    let commit = o.commit.abbreviated();
    let first = if o.was_pushed {
        format!("Pushed `{branch}` at {commit}.")
    } else {
        format!("`{branch}` is on `origin` at {commit} already.")
    };
    let conflict = o.has_conflict.then(|| {
        format!(
            "`{branch}` conflicts with `{base}`. The host may start no CI for it until the conflict is solved."
        )
    });
    std::iter::once(first).chain(conflict).collect()
}

/// Returns what the pull request of the plan `h` gets: its branch, its base `base`, its title,
/// and the file with its text where `body_file` names one.
fn format_pull_request_values(
    h: &PlanHeader,
    base: &BranchName,
    body_file: Option<&Path>,
) -> String {
    let (branch, title) = (&h.branch, h.pr_title.to_text());
    let end = body_file.map_or_else(
        || format!(" and the title \"{title}\""),
        |f| format!(", the title \"{title}\" and the text in {}", f.display()),
    );
    format!("the branch `{branch}`, the base `{base}`{end}")
}

/// Returns what a session needs where the skill `skill` takes the steps on pull requests. It
/// names the same values as `format_session_request`.
fn format_skill_handover(
    skill: SkillName,
    h: &PlanHeader,
    base: &BranchName,
    body_file: Option<&Path>,
) -> String {
    let values = format_pull_request_values(h, base, body_file);
    escape_control_characters(&format!(
        "katai pushed nothing, because the skill `{}` takes the steps on pull requests. Load it, and let it push the branch and open a draft, or change the open one: {values}.",
        Some(skill).to_text()
    ))
}

/// Returns the text that asks the session to open the pull request of the plan `h`, or to
/// change the open one, because katai cannot for `reason`. `base` is its base, and `body_file`
/// has its text.
fn format_session_request(
    i: &WorkItemReportInput,
    h: &PlanHeader,
    base: &BranchName,
    reason: &str,
    body_file: Option<&Path>,
) -> String {
    // `check_lower_work_item` says why the lower pull request needs its new base first, and it
    // passes over one that katai could not read. On a fork each pull request goes into the
    // unit's base, so the lower one does not matter.
    let lower = find_lower_work_item(i, h)
        .filter(|(slug, _)| !is_origin_fork(i) && i.unreadable_pull_requests.contains_key(*slug))
        .map(|(slug, lower)| {
            let base = choose_pull_request_base(i, lower);
            format!(" First see that the pull request of `{slug}` goes into `{base}`.")
        });
    let values = format_pull_request_values(h, base, body_file);
    escape_control_characters(&format!(
        "katai cannot reach the pull request: {reason}.{} Open it as a draft, or change the open one: {values}. Ask no reviewer.",
        lower.unwrap_or_default()
    ))
}

/// What `gh` did not do with the pull request of a pushed branch.
#[derive(Debug)]
enum PullRequestActionError {
    Open { source: ProgramExecutionError },
    Update { source: ProgramExecutionError },
    ReadUrl { source: ProgramExecutionError },
}

impl fmt::Display for PullRequestActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (text, source) = match self {
            Self::Open { source } => ("the pull request was not opened", source),
            Self::Update { source } => ("the pull request was not changed", source),
            Self::ReadUrl { source } => (
                "the pull request needs no change, and its URL was not read",
                source,
            ),
        };
        write!(f, "{text}: {}", source.reason())
    }
}

impl Error for PullRequestActionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Open { source } | Self::Update { source } | Self::ReadUrl { source } => {
                Some(source)
            }
        }
    }
}

/// Does what `a` says to the pull request of the plan `h`, whose text is in `body_file`, and
/// returns the line on it. Where katai cannot reach the pull request, the line asks the session.
/// `report_line` gets a line before `gh` opens or changes it.
fn apply_pull_request_action(
    cx: &CommandContext,
    i: &WorkItemReportInput,
    h: &PlanHeader,
    a: &PullRequestAction,
    body_file: Option<&Path>,
    report_line: impl Fn(&str),
) -> Result<String, PullRequestActionError> {
    let (folder, branch) = (&i.main_worktree, &h.branch);
    let repository = || {
        let repository = cx.repository.remote_repository.as_ref();
        repository.expect("a read of the pull request without an error had a repository to ask")
    };
    match a {
        PullRequestAction::Open { base } => {
            let new = NewPullRequest {
                branch,
                base,
                title: &h.pr_title.to_text(),
                body_file,
            };
            report_line(&format!("gh opens the pull request of `{branch}`."));
            let opened = Gh::find()
                .and_then(|gh| open_pull_request(&gh, folder, repository(), &new))
                .map_err(|source| PullRequestActionError::Open { source })?;
            Ok(if opened.is_draft {
                format!("Draft pull request: {}", opened.url)
            } else {
                format!(
                    "Pull request, no draft, because the host has none: {}",
                    opened.url
                )
            })
        }
        PullRequestAction::Update { base, body_file } => {
            // This is the same file as the argument `body_file`.
            let (base, body_file) = (base.as_ref(), body_file.as_deref());
            report_line(&format!("gh changes the pull request of `{branch}`."));
            let url = Gh::find()
                .and_then(|gh| {
                    update_pull_request(&gh, folder, repository(), branch, base, body_file)
                })
                .map_err(|source| PullRequestActionError::Update { source })?;
            let base = base.map(|b| format!("New base of the pull request: `{b}`. "));
            let text = body_file.map(|_| "New text of the pull request. ");
            Ok(format!(
                "{}{}{url}",
                base.unwrap_or_default(),
                text.unwrap_or_default()
            ))
        }
        PullRequestAction::Keep => Gh::find()
            .and_then(|gh| read_pull_request_url(&gh, folder, repository(), branch))
            .map(|url| format!("Pull request: {url}"))
            .map_err(|source| PullRequestActionError::ReadUrl { source }),
        PullRequestAction::AskSession { base, reason } => {
            Ok(format_session_request(i, h, base, reason, body_file))
        }
    }
}

/// Returns what the repository asks of the text of a pull request, which is `format`, where the
/// call gave none and the pull request has none after `a`, or may have none.
fn format_missing_text(a: &PullRequestAction, format: &FreeText) -> Option<String> {
    let first = match a {
        PullRequestAction::Open { .. } => {
            "The pull request needs a text. Write it into a file, and call this command again with `--body-file <path>`."
        }
        PullRequestAction::AskSession { .. } => "Write its text where it has none.",
        // The call that opened the pull request asked for the text, and katai does not read
        // whether it has one by now.
        PullRequestAction::Update { .. } | PullRequestAction::Keep => return None,
    };
    // The setting stands last, because it can have several lines and need not end in a full stop.
    let format = format.to_text();
    Some(format!("{first} The repository asks for this: {format}"))
}

/// Runs `katai work-item push`: pushes the branch of a work item, and opens its draft pull
/// request or changes the open one. Where a skill takes the steps on pull requests it pushes
/// nothing, and the output says what the skill needs. `definitions` are the checks that katai
/// has. `report_line` gets a line before each wait for git, because git can need the owner's
/// key. It also gets a line before `gh` opens or changes a pull request, and a line that names
/// the commits that are gone since the last push. Fails with `Refused` where nothing may be
/// pushed. A fetch or a push that fails is an error too. A failure on the pull request is none,
/// and `pull_request_error` of the output has it.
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
    let (base, body_file) = (choose_pull_request_base(&input, &h), c.body_file.as_deref());
    // This comes after the check of the approval, because the skill would otherwise push a plan
    // that is not approved. A setting that says `none` counts like a missing one, and katai
    // pushes itself.
    if let Some(skill) = cx.settings.resolve(&PULL_REQUEST_SKILL).cloned().flatten() {
        // The checks that need a fetch are not made here, because the skill fetches and pushes
        // at a later moment.
        check_local_state(&cx.git, &input, &w.slug, &h, body_file)?;
        return Ok(PushWorkItemOutput {
            text: format_skill_handover(skill, &h, &base, body_file),
            warnings: Vec::new(),
            pull_request_error: None,
        });
    }
    let outcome = check_and_push_branch(&cx, i.folder, &input, (&w, &h), c, &report_line)?;
    let action = &outcome.pull_request;
    let mut lines = format_branch_outcome(&outcome, &h.branch, &base);
    let applied = apply_pull_request_action(&cx, &input, &h, action, body_file, report_line);
    let pull_request_error = match applied {
        Ok(line) => {
            lines.push(line);
            let format = cx.settings.resolve(&PULL_REQUEST_BODY_FORMAT);
            let format = format.filter(|_| body_file.is_none());
            lines.extend(format.and_then(|f| format_missing_text(action, f)));
            None
        }
        Err(error) => Some(format!(
            "the branch is on `origin`, and {error}. Call the command again once the reason is gone"
        )),
    };
    Ok(PushWorkItemOutput {
        text: lines.join("\n"),
        warnings: outcome.warnings,
        pull_request_error,
    })
}
