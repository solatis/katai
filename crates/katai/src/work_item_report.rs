//! Where one work item of a unit stands, and the text that says so: how its branch lies to the
//! branch below it, what its worktree holds that no commit does, its checks, its pull request
//! and the owner's review. It is read at each call from git, the plans, the disk, the code
//! host and the server and never stored, so it cannot be out of date after a session ended in
//! the middle of its work.
//!
//! The file also finds two kinds of commits for `katai work-item push`: those that are gone since
//! the last push, and those of other work items that a pull request would show.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::branch_points::{
    BranchPoint, WorkItemStack, find_base_branch_tip, find_branch_point, find_branch_tip,
    list_work_items_above,
};
use crate::checks::{CheckDefinition, CheckTarget, CheckTask, StackSnapshot, count_findings};
use crate::checks_report::{
    CheckToRun, ChecksReport, ChecksReportError, compute_checks_report, format_age,
    format_unanswered_task, read_checks_report_input, read_unread_changes,
};
use crate::code_host::PullRequestReadError;
use crate::commit_id::CommitId;
use crate::event::{WorkItem, WorkItemStatus, is_plan_approved};
use crate::files::{FileError, read_modification_time};
use crate::git_queries::{
    CommitPatch, OperationInProgress, Worktree, compose_fetch_arguments, count_commits,
    find_fork_point, find_origin_branch_commit, has_commit, is_ancestor,
    list_author_dates_and_emails, list_commit_patches, list_commits, list_commits_made_on_branch,
    list_rebased_commits, origin_branch_reference, read_commit_time, read_worktree_status,
    select_unmatched_commits, select_worktree_of_branch, shorten_reference,
};
use crate::merge_order::MergeOrder;
use crate::plan_header::PlanHeader;
use crate::programs::{Git, GitQueryError, escape_control_characters};
use crate::pull_request_lookup::CiSettings;
use crate::read_model::WorkItemReview;
use crate::repository_state::{BranchName, ChecksState, PullRequest, PullRequestState};
use crate::slug::Slug;
use crate::stage_settings::CiProvider;
use crate::word_enum::WordEnum as _;

#[cfg(test)]
mod tests;

/// Why katai cannot say where a work item stands.
#[derive(Debug)]
pub enum WorkItemReportError {
    Git(GitQueryError),
    /// The time of an uncommitted file could not be read.
    File(FileError),
    /// The tasks and the answers of its checks, or what of its change is new, could not be
    /// read.
    Checks(ChecksReportError),
    /// The branch has no commit in common with the unit's base or the branch of another
    /// work item.
    NoMergeBase {
        branch: BranchName,
    },
}

impl fmt::Display for WorkItemReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(e) => e.fmt(f),
            Self::File(e) => e.fmt(f),
            Self::Checks(e) => e.fmt(f),
            Self::NoMergeBase { branch } => write!(
                f,
                "the branch `{branch}` has no commit in common with the base branch of the unit"
            ),
        }
    }
}

impl Error for WorkItemReportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::File(e) => Some(e),
            Self::Checks(e) => Some(e),
            Self::NoMergeBase { .. } => None,
        }
    }
}

/// What was read once for the reports on all work items of a unit.
pub struct WorkItemReportInput {
    pub main_worktree: PathBuf,
    pub stack: WorkItemStack,
    /// What `compute_merge_order` returned for `stack`.
    pub merge_order: MergeOrder,
    /// A work item is missing here where it has no pull request, and where katai could not
    /// read it.
    pub pull_requests: BTreeMap<Slug, PullRequest>,
    /// Why katai could not read a pull request, by its work item.
    pub unreadable_pull_requests: BTreeMap<Slug, PullRequestReadError>,
    /// The owner's review of each work item of `stack`, as the server gave it.
    pub reviews: BTreeMap<Slug, WorkItemReview>,
    pub ci: CiSettings,
    /// The worktrees of the repository, as `list_worktrees` returns them.
    pub worktrees: Vec<Worktree>,
    /// The folder of the unit's own worktrees, with its links resolved as in `worktrees`.
    pub worktrees_folder: PathBuf,
    pub work_unit_folder: PathBuf,
    /// The checks that katai has.
    pub definitions: &'static [CheckDefinition],
}

/// What a session has to look at where katai is not sure which rebase is right. Each list has
/// the oldest commit first.
#[derive(Debug, PartialEq, Eq)]
pub struct RebaseRisks {
    /// The commits after the branch point.
    pub moved: Vec<CommitId>,
    /// Those of them that are merges. A rebase leaves out what was changed in the merge
    /// itself, as where somebody solved a conflict.
    pub merges: Vec<CommitId>,
    /// The commits that the rebase would carry along although another work item has them.
    /// Empty where the branch point is no guess, and so is the next list.
    pub foreign: Vec<(CommitId, Slug)>,
    /// The commits below the branch point that the unit's base lacks. The rebase leaves them
    /// out, which is right only where they belong to another work item.
    pub dropped: Vec<CommitId>,
}

/// How the branch of a work item stands to its base branch, which is the branch of the work
/// item below it, or the unit's base branch for the lowest one.
#[derive(Debug, PartialEq, Eq)]
pub enum BranchStatus {
    /// The branch does not exist. The work item was not started, or its branch was deleted.
    NoBranch,
    /// The branch holds the newest commit of its base branch. As far as katai knows, it holds
    /// no commit of a work item that is not below it.
    NoRebaseNeeded {
        commit_count: u64,
        branch_point: BranchPoint,
        /// The branch that `branch_point` is on.
        branch_below: BranchName,
        /// The commits whose changed lines another work item has too, the oldest first. They
        /// can be old copies of that one's, and the branch then needs a rebase after all.
        /// Empty where the branch point is no guess.
        foreign_commits: Vec<(CommitId, Slug)>,
    },
    /// A rebase has to move the own commits of the work item, which start after
    /// `branch_point`.
    NeedsRebase {
        commit_count: u64,
        /// The base branch as git names it: `origin/<base>` for the unit's base branch, and
        /// else the branch of the work item below.
        onto: String,
        branch_point: BranchPoint,
        /// The branch that `branch_point` is on, or was on before that branch was rewritten.
        branch_below: BranchName,
        /// `None` where the rebase from `branch_point` is right. The list prints its command
        /// only then, because a session runs a finished command without looking.
        risks: Option<RebaseRisks>,
    },
    /// The host merged a work item below, and the clone does not have that merge yet. A
    /// rebase now would lose the code of that one.
    BaseNotFetched { base: BranchName },
    /// The code is on the unit's base branch, whether or not the work item's own branch is
    /// still there.
    MergedIntoUnitBase,
    /// The pull request was merged into `branch`, the branch of another work item, and the
    /// code is not on the unit's base branch.
    MergedIntoOtherBranch { branch: BranchName },
}

/// The work item that is asked about, with its branch.
struct StartedWorkItem<'a> {
    slug: &'a Slug,
    header: &'a PlanHeader,
    /// The full name of its branch, which is that of `origin` where no local one exists.
    reference: String,
    head: CommitId,
    /// What `list_commits_made_on_branch` returned for the branch.
    made_commits: Vec<CommitId>,
}

/// Returns the newest of `tasks` that hands out the change of a work item, with what it says of
/// the stack, or `None` where there is none. Only such a task says what the branch lay on.
fn find_newest_task_for_change<'a>(
    tasks: impl Iterator<Item = &'a CheckTask>,
) -> Option<(&'a CheckTask, &'a StackSnapshot)> {
    tasks
        .filter_map(|t| Some((t, t.header.stack_snapshot.as_ref()?)))
        .max_by_key(|(t, _)| t.header.prepared_at)
}

/// Returns the branch that `w` lay on when it was last pushed or last given to a reader.
/// Returns `None` where neither happened, where its branch was rewritten since, and where the
/// reader's task names the same branch as the line `Base:`. `tasks` are the tasks of its
/// checks.
fn find_last_base_branch(
    git: &Git,
    i: &WorkItemReportInput,
    w: &StartedWorkItem,
    tasks: &[CheckTask],
) -> Result<Option<BranchName>, GitQueryError> {
    // The base branch of the pull request changes only after the rebase that puts the work
    // item there. After that rebase and before the push it names where the work item lay
    // before, and the branch then no longer holds what was pushed.
    let folder = &i.main_worktree;
    let open = i.pull_requests.get(w.slug);
    if let Some(p) = open.filter(|p| p.state == PullRequestState::Open)
        && let Some(pushed) = find_origin_branch_commit(git, folder, &w.header.branch)?
        && is_ancestor(git, folder, &pushed, &w.head)?
    {
        return Ok(Some(p.base_branch.clone()));
    }
    // A branch without a commit of its own can be moved and still hold what was read, so the
    // commit has to be one that was made there. A reader can also read between a change of the
    // order and the rebase. Its task then names the branch in the line `Base:`, and says
    // nothing that the line does not.
    if let Some((task, snapshot)) = find_newest_task_for_change(tasks.iter())
        && snapshot.branch_below != w.header.base_branch
        && w.made_commits.contains(&task.header.commit)
        && has_commit(git, folder, &task.header.commit)?
        && is_ancestor(git, folder, &task.header.commit, &w.head)?
    {
        return Ok(Some(snapshot.branch_below.clone()));
    }
    Ok(None)
}

/// Says whether other work items come before `slug` in the merge order than in the events,
/// or the same ones in another order. The events have the order that held when a step last
/// wrote it.
fn has_order_below_changed(i: &WorkItemReportInput, slug: &Slug) -> bool {
    // A work item without a plan goes last in the merge order, wherever the events have it.
    let list_before = |slugs: &mut dyn Iterator<Item = &Slug>| -> Vec<Slug> {
        slugs
            .take_while(|s| *s != slug)
            .filter(|s| i.stack.plan_headers.contains_key(*s))
            .cloned()
            .collect()
    };
    let in_events = list_before(&mut i.stack.work_items.iter().map(|w| &w.slug));
    in_events != list_before(&mut i.merge_order.work_items.iter())
}

/// What git's record of the branches says of the commits of a work item after some commit.
#[derive(Default)]
struct CommitAttribution {
    /// The latest of these commits that was made on the branch of another work item, or that
    /// is its head, with that work item. What comes before it is not of this one either.
    last_of_other: Option<(CommitId, Slug)>,
    /// The other work item that the head may belong to. Its branch once pointed to the head
    /// too, or lies below and holds it. No record says on which of the two branches the head
    /// was made.
    possible_work_item: Option<Slug>,
    /// Whether the record says of each of these commits that it was made on the branch of the
    /// work item itself. After a rebase of several commits it says so only of the last. Merges
    /// and commits that change nothing are not looked at.
    are_all_own: bool,
}

/// Reads to which work item each of the commits belongs that `w` has after `start`.
fn read_commit_attribution(
    git: &Git,
    i: &WorkItemReportInput,
    w: &StartedWorkItem,
    start: &CommitId,
) -> Result<CommitAttribution, GitQueryError> {
    let folder = &i.main_worktree;
    let mut commits = list_commit_patches(git, folder, &w.head, &[start])?;
    commits.retain(|c| !w.made_commits.contains(&c.commit));
    let is_head_unclear = commits.iter().any(|c| c.commit == w.head);

    let mut attribution = CommitAttribution {
        are_all_own: commits.is_empty(),
        ..CommitAttribution::default()
    };
    let mut last_index = None;
    for (slug, header) in &i.stack.plan_headers {
        if slug == w.slug {
            continue;
        }
        let Some(tip) = find_branch_tip(git, folder, &header.branch)? else {
            continue;
        };
        let mut others = list_commits_made_on_branch(git, folder, &tip.reference)?;
        // The head of the other one counts also where its record is lost. Where it is the
        // head of this one too, nothing says whose it is.
        others.extend((tip.commit != w.head).then(|| tip.commit.clone()));
        let index = commits.iter().rposition(|c| others.contains(&c.commit));
        if let Some(index) = index.filter(|index| Some(*index) > last_index) {
            last_index = Some(index);
            attribution.last_of_other = Some((commits[index].commit.clone(), slug.clone()));
        }
        if !is_head_unclear {
            continue;
        }
        // Each branch above this one holds its head, which says nothing. A branch that the
        // plans put below and that holds the head may be the one where it was made.
        let is_below = list_work_items_above(&i.stack.plan_headers, slug).contains(w.slug);
        let fork_point = find_fork_point(git, folder, &tip.reference, &w.head)?;
        if fork_point.as_ref() == Some(&w.head)
            || (is_below && is_ancestor(git, folder, &w.head, &tip.commit)?)
        {
            attribution.possible_work_item = Some(slug.clone());
        }
    }
    Ok(attribution)
}

/// Says whether `commit`, which the branch of `w` holds, can be one of its own commits.
fn can_be_own_commit(
    git: &Git,
    i: &WorkItemReportInput,
    w: &StartedWorkItem,
    commit: &CommitId,
) -> Result<bool, GitQueryError> {
    // Another branch can once have pointed to a commit of `w`, as where it was started there
    // and then moved away without a commit. Asked where `w` left that branch, git names this
    // commit, and a rebase from it would leave out the commits of `w` up to there.
    if w.made_commits.contains(commit) {
        return Ok(true);
    }
    let folder = &i.main_worktree;
    if is_ancestor(git, folder, commit, &i.stack.unit_base_branch.commit)? {
        return Ok(false);
    }
    // The record of `w` can be lost, so only the record of another branch shows that the
    // commit was made there.
    for (slug, header) in &i.stack.plan_headers {
        if slug != w.slug
            && let Some(tip) = find_branch_tip(git, folder, &header.branch)?
            && list_commits_made_on_branch(git, folder, &tip.reference)?.contains(commit)
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Where a work item left the branch that it lay on last, which is where its own commits start.
struct LastBranchPoint {
    point: BranchPoint,
    /// The branch that `point` is on, or was on before that branch was rewritten.
    branch_below: BranchName,
    /// The other work item that all commits after `point` may belong to.
    possible_work_item: Option<Slug>,
}

/// Finds the commit at which the own commits of `w` start. Returns `None` where its branch
/// has no commit in common with any branch that it can lie on.
fn find_last_branch_point(
    git: &Git,
    i: &WorkItemReportInput,
    w: &StartedWorkItem,
    tasks: &[CheckTask],
) -> Result<Option<LastBranchPoint>, GitQueryError> {
    // `find_branch_point` starts at the branch in the line `Base:`. After a change of the
    // merge order this line names the branch that the work item has to lie on, and the
    // rebase needs the one that it lay on. Asked where the work item left the new one, git
    // gives a wrong commit. For the work item that goes ahead this commit is too old, and the
    // rebase would carry the commits of the passed one along. For the passed one it can be its
    // own head, and the rebase would drop all of its commits (ADR-40).
    //
    // 1. We ask for the branch that the work item lay on last, and take the line `Base:`
    //    only where nothing says it.
    // 2. We go up to the last commit that was made on another branch. `find_branch_point`
    //    does not see it where the order changed or that branch was rewritten. In a work
    //    item without a commit of its own it is the head.
    // 3. We call the answer a guess where git lost its record of a branch. We do the same
    //    where the answer rests on the line `Base:` alone and the order below the work item
    //    changed, where the record of the branches disagrees with the order, where the head
    //    may belong to another work item, and where the commit that we found can be one of its
    //    own. None of this matters for a work item that was started from the unit's base,
    //    beside the others, and whose commits were all made on its own branch.

    // 1. find where it lay
    let folder = &i.main_worktree;
    let last_base = find_last_base_branch(git, i, w, tasks)?;
    let rests_on_plan = last_base.is_none();
    let stack = match last_base {
        Some(base) => i.stack.with_base_branch(w.slug, base),
        None => i.stack.clone(),
    };
    let found = find_branch_point(git, folder, &stack, w.slug, &w.head)?;
    let Some((mut point, mut branch_below)) = found else {
        return Ok(None);
    };

    // 2. go up to the last commit of another one
    let mut attribution = read_commit_attribution(git, i, w, &point.commit)?;
    let mut is_other_expected = true;
    if let Some((commit, other)) = attribution.last_of_other {
        // The commits of the other one are expected where it was below this one before the
        // order changed. `stack` has the base that this one lay on, and `i.stack` has the one
        // that it has to lie on.
        is_other_expected = stack.merged_into_unit_base.contains(&other)
            || list_work_items_above(&stack.plan_headers, &other).contains(w.slug);
        // The record says whose the head is, so the work item has no commit of its own, and no
        // older part of the record matters.
        if commit == w.head {
            attribution.possible_work_item = None;
            point.is_guess = false;
        }
        point.commit = commit;
        branch_below = i.stack.plan_headers[&other].branch.clone();
    }

    // 3. say whether it is a guess
    let unit_base = &i.stack.unit_base_branch.commit;
    let is_certain = attribution.are_all_own && is_ancestor(git, folder, &point.commit, unit_base)?;
    point.is_guess = !is_certain
        && (point.is_guess
            || attribution.possible_work_item.is_some()
            || !is_other_expected
            || (rests_on_plan && has_order_below_changed(i, w.slug))
            || can_be_own_commit(git, i, w, &point.commit)?);
    Ok(Some(LastBranchPoint {
        point,
        branch_below,
        possible_work_item: attribution.possible_work_item,
    }))
}

/// Returns the commit whose history is left out where the commits of the work item `slug` are
/// listed to compare them with those of another one, or `None` where nothing is left out.
fn find_excluded_commit<'a>(s: &'a WorkItemStack, slug: &Slug) -> Option<&'a CommitId> {
    // After a merge by fast-forward the unit's base holds the commits of this one, and the
    // other one can still have a copy from before a rebase.
    let is_merged = s.merged_into_unit_base.contains(slug);
    (!is_merged).then_some(&s.unit_base_branch.commit)
}

/// Finds which of `counted`, commits that count as those of `w`, another work item has too,
/// and returns each with the first such one. `rebased_commits` has the commits that stay those
/// of `w` where only a work item above it has them too, because that one can hold an old copy.
fn find_shared_commits(
    git: &Git,
    i: &WorkItemReportInput,
    w: &StartedWorkItem,
    counted: &[CommitPatch],
    rebased_commits: &[CommitId],
) -> Result<Vec<(CommitId, Slug)>, GitQueryError> {
    let (folder, s) = (&i.main_worktree, &i.stack);
    let above = list_work_items_above(&s.plan_headers, w.slug);
    let mut others: BTreeMap<&str, &Slug> = BTreeMap::new();
    for (slug, header) in s.plan_headers.iter().filter(|(slug, _)| *slug != w.slug) {
        let Some(tip) = find_branch_tip(git, folder, &header.branch)? else {
            continue;
        };
        // Where the head of `w` was made on its own branch, another branch that holds it was
        // started from `w` or moved onto it. It then has all commits of `w` without owning one.
        let is_head_own = w.made_commits.contains(&w.head);
        if is_head_own && is_ancestor(git, folder, &w.head, &tip.commit)? {
            continue;
        }
        let without = find_excluded_commit(s, slug);
        let theirs = list_commit_patches(git, folder, &tip.commit, without.as_slice())?;
        let unmatched = select_unmatched_commits(counted, &theirs);
        for c in counted.iter().filter(|c| !unmatched.contains(&c.commit)) {
            if !(above.contains(slug) && rebased_commits.contains(&c.commit)) {
                others.entry(c.commit.as_str()).or_insert(slug);
            }
        }
    }
    Ok(counted
        .iter()
        .filter_map(|c| {
            let other = others.get(c.commit.as_str())?;
            Some((c.commit.clone(), (*other).clone()))
        })
        .collect())
}

/// Finds which of the commits of `w` after its branch point may belong to another work item,
/// and returns each with that one. Where the branch point is no guess, such a commit shows
/// that it has to be one.
fn find_foreign_commits(
    git: &Git,
    i: &WorkItemReportInput,
    w: &StartedWorkItem,
    last_point: &LastBranchPoint,
) -> Result<Vec<(CommitId, Slug)>, GitQueryError> {
    let start = &last_point.point.commit;
    let mut counted = list_commit_patches(git, &i.main_worktree, &w.head, &[start])?;
    if let Some(other) = &last_point.possible_work_item {
        let all = counted.iter().map(|c| (c.commit.clone(), other.clone()));
        return Ok(all.collect());
    }
    if last_point.point.is_guess {
        return find_shared_commits(git, i, w, &counted, &[]);
    }
    // git's record of a branch can be lost, and of the commits of a rebase it names only the
    // last. A commit that no record gives to `w` can therefore belong to another work item
    // whose branch has it, although nothing else speaks against the branch point.
    counted.retain(|c| !w.made_commits.contains(&c.commit));
    if counted.is_empty() {
        return Ok(Vec::new());
    }
    // After a rebase of `w`, a branch above it still has the old copies of its commits. Such
    // copies are no sign of a mistake. Copies in a branch below are one, because a rebase of
    // `w` can have carried the commits of that branch along.
    let rebased = list_rebased_commits(git, &i.main_worktree, &w.reference)?;
    find_shared_commits(git, i, w, &counted, &rebased)
}

/// Commits with what tells whether another commit is an edited copy of one of them. Merges and
/// commits that change nothing are not among them.
struct ComparableCommits {
    patches: Vec<CommitPatch>,
    /// What `list_author_dates_and_emails` returned for these commits and maybe for more.
    authors: Vec<(CommitId, String)>,
}

/// Reads the commits that `to` has in its history and none of `without` has.
fn read_comparable_commits(
    git: &Git,
    folder: &Path,
    to: &CommitId,
    without: &[&CommitId],
) -> Result<ComparableCommits, GitQueryError> {
    Ok(ComparableCommits {
        patches: list_commit_patches(git, folder, to, without)?,
        authors: list_author_dates_and_emails(git, folder, to, without)?,
    })
}

/// Returns those of `commits` that have no copy in `others`. A copy has the same changed lines,
/// or else the same author at the same time, and is the copy of one commit at most.
fn select_commits_without_copy(
    commits: &ComparableCommits,
    others: &ComparableCommits,
) -> Vec<CommitId> {
    // The commits with the same changed lines are left out on both sides, so that one commit
    // does not stand for two.
    let mut left = select_unmatched_commits(&commits.patches, &others.patches);
    let free = select_unmatched_commits(&others.patches, &commits.patches);
    let author_of = |list: &[(CommitId, String)], commit: &CommitId| {
        list.iter()
            .find(|(c, _)| c == commit)
            .map(|(_, author)| author.clone())
    };
    let mut free_authors: Vec<String> = free
        .iter()
        .filter_map(|c| author_of(&others.authors, c))
        .collect();
    left.retain(|commit| {
        let author = author_of(&commits.authors, commit);
        let partner = free_authors.iter().position(|a| Some(a) == author.as_ref());
        if let Some(partner) = partner {
            free_authors.remove(partner);
        }
        partner.is_none()
    });
    left
}

/// The commits that a pull request would show although they are, or may be, of another work
/// item that is not below its own or is merged. Each list has the oldest commit first.
#[derive(Debug, PartialEq, Eq)]
pub struct OtherWorkItemCommits {
    /// git's record says that they were made on the branch of the other one.
    pub certain: Vec<(CommitId, Slug)>,
    /// The other one has a commit with the same changed lines, or with the same author at the
    /// same time, or one of its rebases made the commit, or its branch ends at the commit.
    pub possible: Vec<(CommitId, Slug)>,
}

/// Finds the commits of other work items, those that are not below `slug` or are merged, among
/// the commits that its pull request would show. The pull request shows what `head`, the head of
/// `slug`, has and `base`, the head of its base branch, has not.
pub fn find_other_work_item_commits(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    head: &CommitId,
    base: &CommitId,
) -> Result<OtherWorkItemCommits, GitQueryError> {
    // We look at the commits that the pull request would show, and ask for each other work item
    // whether one of them is its own.
    //
    // 1. We list what the pull request would show, without the commits that git's record gives
    //    to this work item. Where its own commits start does not matter here. After a change of
    //    the order that start is a guess also for a correct branch.
    // 2. We pass over each work item below that is not merged, because its commits may be there.
    //    One that is merged counts. After a squash the branch can still have its old commits,
    //    and the pull request would show them again.
    // 3. We ask git's record which commits were made on the other branch, and these are
    //    certain. The record keeps a commit that was edited later, so an old form of a commit of
    //    the other one is certain too.
    // 4. We compare the rest with the head of the other one, with the commits that it has now
    //    and with those that its rebases made. This is no proof. Two commits can look alike, a
    //    rebase can carry a commit of another work item along, and a work item without a commit
    //    of its own has the commit that it was started from as its head. A work item above
    //    starts with the commits of this one. So we pass over it where it holds the head of this
    //    one, and also over the commits that a rebase of this one made, of which the one above
    //    can have an old copy.

    // 1. list what the pull request would show
    let (folder, s) = (&i.main_worktree, &i.stack);
    let mut shown: Vec<CommitId> = list_commits(git, folder, head, base)?
        .into_iter()
        .map(|c| c.id)
        .collect();
    let mut rebased = Vec::new();
    if let Some(own) = find_branch_tip(git, folder, &s.plan_headers[slug].branch)? {
        let made = list_commits_made_on_branch(git, folder, &own.reference)?;
        shown.retain(|c| !made.contains(c));
        rebased = list_rebased_commits(git, folder, &own.reference)?;
    }
    // git reads these for a whole range, so they are all commits of the pull request. Item 4 asks
    // only for those in `shown`.
    let compared = read_comparable_commits(git, folder, head, &[base])?;
    let above = list_work_items_above(&s.plan_headers, slug);
    let mut certain: BTreeMap<&str, &Slug> = BTreeMap::new();
    let mut possible: BTreeMap<&str, &Slug> = BTreeMap::new();
    for (other, header) in s.plan_headers.iter().filter(|(other, _)| *other != slug) {
        // 2. pass over the ones below
        let is_below = list_work_items_above(&s.plan_headers, other).contains(slug);
        if is_below && !s.merged_into_unit_base.contains(other) {
            continue;
        }
        let Some(tip) = find_branch_tip(git, folder, &header.branch)? else {
            continue;
        };
        // 3. ask the record
        let recorded = list_commits_made_on_branch(git, folder, &tip.reference)?;
        for c in shown.iter().filter(|c| recorded.contains(c)) {
            certain.entry(c.as_str()).or_insert(other);
        }
        // 4. compare the rest
        let is_above = above.contains(other);
        if is_above && is_ancestor(git, folder, head, &tip.commit)? {
            continue;
        }
        let without = find_excluded_commit(s, other);
        let theirs = read_comparable_commits(git, folder, &tip.commit, without.as_slice())?;
        let without_copy = select_commits_without_copy(&compared, &theirs);
        let rebased_by_other = list_rebased_commits(git, folder, &tip.reference)?;
        let is_alike = |c: &CommitId| {
            let has_copy =
                compared.patches.iter().any(|p| p.commit == *c) && !without_copy.contains(c);
            has_copy || *c == tip.commit || rebased_by_other.contains(c)
        };
        for c in &shown {
            if is_alike(c) && !(is_above && rebased.contains(c)) {
                possible.entry(c.as_str()).or_insert(other);
            }
        }
    }
    possible.retain(|c, _| !certain.contains_key(c));
    let list_in_order = |owners: &BTreeMap<&str, &Slug>| {
        shown
            .iter()
            .filter_map(|c| Some((c.clone(), (*owners.get(c.as_str())?).clone())))
            .collect()
    };
    Ok(OtherWorkItemCommits {
        certain: list_in_order(&certain),
        possible: list_in_order(&possible),
    })
}

/// The commits of a work item as they were at the last push or reading.
struct EarlierCommits {
    head: CommitId,
    /// The branch on which the work item lay then, where something says it.
    base_branch: Option<BranchName>,
}

/// Returns what the work item `slug` had at its last push, whose commit is `pushed`, or, where
/// nothing was pushed, when a reader was last asked to read its change.
fn find_earlier_commits(
    i: &WorkItemReportInput,
    slug: &Slug,
    pushed: Option<&CommitId>,
    tasks: &[CheckTask],
) -> Option<EarlierCommits> {
    if let Some(pushed) = pushed {
        // The base of the pull request changes only after a push, so it names where the work
        // item lay when `pushed` was pushed, in every state of the pull request. Where that
        // change failed, it names where the work item lay before.
        let base_branch = i.pull_requests.get(slug).map(|p| p.base_branch.clone());
        return Some(EarlierCommits {
            head: pushed.clone(),
            base_branch,
        });
    }
    let (task, snapshot) = find_newest_task_for_change(tasks.iter())?;
    Some(EarlierCommits {
        head: task.header.commit.clone(),
        base_branch: Some(snapshot.branch_below.clone()),
    })
}

/// Lists the commits that the work item `slug` had at its last push, whose commit is `pushed`,
/// and that `head`, the head of its branch, has no more, the oldest first. An edited commit is
/// not among them, and neither is a merge, a commit that changes nothing or one that another
/// work item has, other than one above. Where nothing was pushed, the newest of `tasks` that
/// hands out its change says what it had.
pub fn find_dropped_commits(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    pushed: Option<&CommitId>,
    tasks: &[CheckTask],
    head: &CommitId,
) -> Result<Vec<CommitId>, GitQueryError> {
    // We list the commits that the work item had, and take out each one that is still somewhere.
    //
    // 1. We find where its commits started then. The branch below can have been rewritten since,
    //    or passed by this one, so we ask with the branch on which the work item lay then.
    // 2. We take out each commit of which the branch has a copy, also an edited one.
    // 3. We take out what another work item has. Where the start of item 1 is too old, the list
    //    holds commits of the one below. One above does not count. Until its own rebase it lies
    //    on the old commits of this one, and so it still has each commit that is gone.

    // 1. find where they started
    let (folder, s) = (&i.main_worktree, &i.stack);
    let Some(earlier) = find_earlier_commits(i, slug, pushed, tasks) else {
        return Ok(Vec::new());
    };
    // git removes a commit that no branch has any more some time later.
    if earlier.head == *head || !has_commit(git, folder, &earlier.head)? {
        return Ok(Vec::new());
    }
    let stack = match earlier.base_branch {
        Some(base) => s.with_base_branch(slug, base),
        None => s.clone(),
    };
    // Without a commit in common with the branches below, nothing says which commits were its
    // own, so none is named.
    let Some((start, _)) = find_branch_point(git, folder, &stack, slug, &earlier.head)? else {
        return Ok(Vec::new());
    };
    let start = &start.commit;
    // Where `start` is too old, the commits after it include some of the unit's base. They are not
    // of this work item, so `old` leaves them out. `new` may have them, because it only says what
    // is still there.
    let unit_base = &s.unit_base_branch.commit;
    let mut old = read_comparable_commits(git, folder, &earlier.head, &[start, unit_base])?;

    // 2. take out what the branch still has
    let new = read_comparable_commits(git, folder, head, &[start])?;
    let mut left = select_commits_without_copy(&old, &new);

    // 3. take out what another work item has
    let above = list_work_items_above(&s.plan_headers, slug);
    for (other, header) in &s.plan_headers {
        if left.is_empty() {
            break;
        }
        if other == slug || above.contains(other) {
            continue;
        }
        let Some(tip) = find_branch_tip(git, folder, &header.branch)? else {
            continue;
        };
        let without = find_excluded_commit(s, other);
        let theirs = read_comparable_commits(git, folder, &tip.commit, without.as_slice())?;
        old.patches.retain(|p| left.contains(&p.commit));
        left = select_commits_without_copy(&old, &theirs);
    }
    Ok(left)
}

/// Says whether the clone lacks a merge into the unit's base that the host names.
fn lacks_merge(git: &Git, i: &WorkItemReportInput) -> Result<bool, GitQueryError> {
    let (folder, base) = (&i.main_worktree, &i.stack.unit_base_branch);
    for p in i.pull_requests.values() {
        let Some(merge) = p
            .merge_commit
            .as_ref()
            .filter(|_| p.base_branch == base.name)
        else {
            continue;
        };
        if !has_commit(git, folder, merge)? || !is_ancestor(git, folder, merge, &base.commit)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Finds how the branch of the work item `w` stands to its base branch, and the rebase that
/// it needs. `tasks` are the tasks of its checks.
fn read_branch_status(
    git: &Git,
    i: &WorkItemReportInput,
    w: &WorkItem,
    tasks: &[CheckTask],
) -> Result<BranchStatus, WorkItemReportError> {
    // We look whether the work item lies where it is merged, and otherwise say which rebase
    // puts it there.
    //
    // 1. We stop at a work item whose pull request is merged, whatever branch it was merged
    //    into. Its branch stays until the whole unit is merged, and after a squash it would
    //    look like one that has to move.
    // 2. We stop at a work item without a branch. We also stop at one that goes onto the
    //    unit's base while this base lacks a merge that the host names, because nobody has
    //    fetched since that merge.
    // 3. We find where its own commits start.
    // 4. We look which other work item has the commits after the start. Where one has, the
    //    start is a guess after all. For a guess we also look what lies before it.
    // 5. We compare the start with the head of the base branch. The branch can hold that head
    //    and also the commits of a work item that it passed in the merge order, so the head
    //    alone does not show that the work item lies there.
    // 6. Where a rebase has to move it, we hand out what may go wrong: what we saw of a guess,
    //    and each merge among the commits. The session gets these facts in place of a command.

    // 1. stop at a merged one
    let (folder, s) = (&i.main_worktree, &i.stack);
    if s.merged_into_unit_base.contains(&w.slug) {
        return Ok(BranchStatus::MergedIntoUnitBase);
    }
    let merged = i.pull_requests.get(&w.slug);
    if let Some(p) = merged.filter(|p| p.state == PullRequestState::Merged) {
        let branch = p.base_branch.clone();
        return Ok(BranchStatus::MergedIntoOtherBranch { branch });
    }

    // 2. stop where there is nothing to compare
    let Some(header) = s.plan_headers.get(&w.slug) else {
        return Ok(BranchStatus::NoBranch);
    };
    let tip = find_branch_tip(git, folder, &header.branch).map_err(WorkItemReportError::Git)?;
    let Some(tip) = tip else {
        return Ok(BranchStatus::NoBranch);
    };
    let base = find_base_branch_tip(git, folder, s, &w.slug).map_err(WorkItemReportError::Git)?;
    let is_lowest = base.reference == s.unit_base_branch.reference;
    if is_lowest && lacks_merge(git, i).map_err(WorkItemReportError::Git)? {
        let base = s.unit_base_branch.name.clone();
        return Ok(BranchStatus::BaseNotFetched { base });
    }

    // 3. find where its commits start
    let started = StartedWorkItem {
        slug: &w.slug,
        header,
        made_commits: list_commits_made_on_branch(git, folder, &tip.reference)
            .map_err(WorkItemReportError::Git)?,
        reference: tip.reference,
        head: tip.commit,
    };
    let last_point = find_last_branch_point(git, i, &started, tasks)
        .map_err(WorkItemReportError::Git)?
        .ok_or_else(|| WorkItemReportError::NoMergeBase {
            branch: header.branch.clone(),
        })?;

    // 4. look for what speaks against that start
    let foreign_commits =
        find_foreign_commits(git, i, &started, &last_point).map_err(WorkItemReportError::Git)?;
    let (mut branch_point, branch_below) = (last_point.point, last_point.branch_below);
    branch_point.is_guess |= !foreign_commits.is_empty();
    let start = &branch_point.commit;
    let commit_count =
        count_commits(git, folder, &started.head, Some(start)).map_err(WorkItemReportError::Git)?;
    let mut dropped_commits = Vec::new();
    if branch_point.is_guess {
        let below = list_commits(git, folder, start, &s.unit_base_branch.commit)
            .map_err(WorkItemReportError::Git)?;
        dropped_commits = below.into_iter().map(|c| c.id).collect();
    }

    // 5. compare it with the head of the base branch
    if *start == base.commit {
        return Ok(BranchStatus::NoRebaseNeeded {
            commit_count,
            branch_point,
            branch_below,
            foreign_commits,
        });
    }

    // 6. hand out what may go wrong in the rebase
    let moved =
        list_commits(git, folder, &started.head, start).map_err(WorkItemReportError::Git)?;
    let has_merge = moved.iter().any(|c| c.is_merge);
    let risks = (branch_point.is_guess || has_merge).then(|| RebaseRisks {
        merges: moved
            .iter()
            .filter(|c| c.is_merge)
            .map(|c| c.id.clone())
            .collect(),
        moved: moved.into_iter().map(|c| c.id).collect(),
        foreign: foreign_commits,
        dropped: dropped_commits,
    });
    Ok(BranchStatus::NeedsRebase {
        commit_count,
        onto: shorten_reference(&base.reference),
        branch_point,
        branch_below,
        risks,
    })
}

/// The worktree in which the branch of a work item is checked out.
#[derive(Debug, PartialEq, Eq)]
pub struct WorktreeReport {
    pub path: PathBuf,
    pub uncommitted_file_count: usize,
    pub operation_in_progress: Option<OperationInProgress>,
    /// Whether the branch of `origin` holds the one that is checked out here and more, as
    /// after a commit that somebody added on the host. `false` while an operation is in
    /// progress.
    pub is_behind_origin: bool,
    /// See `find_last_change`.
    pub changed_at: Timestamp,
}

/// Returns when something in the worktree `t` last changed: the newest time of
/// `uncommitted_files`, or that of the newest commit where there is none. It is what tells a
/// session whether an agent may be at work there. A deleted file counts with the time of the
/// nearest folder above it, also beside edited files.
fn find_last_change(
    git: &Git,
    t: &Worktree,
    uncommitted_files: &[String],
) -> Result<Timestamp, WorkItemReportError> {
    let times = uncommitted_files
        .iter()
        .map(|file| read_modification_time(&t.path.join(file)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(WorkItemReportError::File)?;
    match times.into_iter().max() {
        // A file can have any time that somebody gave it, also one that lies past the last
        // year of a `Timestamp`.
        Some(time) => Ok(Timestamp::try_from(time).unwrap_or(Timestamp::MAX)),
        None => read_commit_time(git, &t.path, &t.head).map_err(WorkItemReportError::Git),
    }
}

/// Reads what the worktree that has `branch` checked out holds that no commit does. `head` is
/// the head of the branch, which is that of `origin` where that one is ahead. Returns `None`
/// where no worktree has the branch.
fn read_worktree_report(
    git: &Git,
    worktrees: &[Worktree],
    branch: &BranchName,
    head: Option<&CommitId>,
) -> Result<Option<WorktreeReport>, WorkItemReportError> {
    let Some(t) = select_worktree_of_branch(worktrees, branch) else {
        return Ok(None);
    };
    let status = read_worktree_status(git, &t.path).map_err(WorkItemReportError::Git)?;
    Ok(Some(WorktreeReport {
        path: t.path.clone(),
        uncommitted_file_count: status.uncommitted_files.len(),
        operation_in_progress: status.operation_in_progress,
        // In a rebase the worktree is at another commit than its branch.
        is_behind_origin: status.operation_in_progress.is_none() && Some(&t.head) != head,
        changed_at: find_last_change(git, t, &status.uncommitted_files)?,
    }))
}

/// What katai can say of the checks of a pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullRequestChecks {
    /// What the host shows, which can be that it has no check.
    OnHost(ChecksState),
    /// They run outside the host, as the setting `ci_provider` or `ci_skill` says, and katai
    /// does not know how they went.
    OutsideHost(CiProvider),
    /// The repository has none.
    NoCi,
}

/// Returns what katai can say of the checks of `p`.
fn select_pull_request_checks(ci: &CiSettings, p: &PullRequest) -> PullRequestChecks {
    match ci.provider {
        Some(provider @ (CiProvider::LocalCommands | CiProvider::Skill)) => {
            PullRequestChecks::OutsideHost(provider)
        }
        // A named skill checks the pull request also where the provider is `none`.
        Some(CiProvider::None) if ci.has_check_service() => {
            PullRequestChecks::OutsideHost(CiProvider::Skill)
        }
        Some(CiProvider::None) => PullRequestChecks::NoCi,
        // The setting can be missing before the stage `setup` recorded it, and what the host
        // shows is then all that is known.
        Some(CiProvider::GitHub) | None => PullRequestChecks::OnHost(p.checks),
    }
}

/// How the pull request of a work item stands. The entry of a merged work item leaves it out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestReport {
    pub state: PullRequestState,
    /// Whether `origin` had the head of the branch at the last push or fetch.
    pub is_pushed: bool,
    pub checks: PullRequestChecks,
}

/// Returns how the pull request of the work item `slug` stands, or `None` where it has none.
/// The error says in one line why katai does not know it. `branch` is the branch of the work
/// item, and `head` is its head.
fn read_pull_request_report(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    branch: &BranchName,
    head: Option<&CommitId>,
) -> Result<Result<Option<PullRequestReport>, String>, GitQueryError> {
    if let Some(e) = i.unreadable_pull_requests.get(slug) {
        return Ok(Err(e.to_string()));
    }
    let Some(p) = i.pull_requests.get(slug) else {
        return Ok(Ok(None));
    };
    let pushed = find_origin_branch_commit(git, &i.main_worktree, branch)?;
    Ok(Ok(Some(PullRequestReport {
        state: p.state,
        is_pushed: pushed.as_ref() == head,
        checks: select_pull_request_checks(&i.ci, p),
    })))
}

/// What a `WorkItemReport` has for a work item with a plan.
pub struct PlannedWorkItemReport {
    pub needs: Vec<Slug>,
    pub branch: BranchName,
    /// The branch in the line `Base:` of the plan.
    pub base_branch: BranchName,
    /// `None` where the branch does not exist.
    pub head: Option<CommitId>,
    pub branch_status: BranchStatus,
    /// `None` where no worktree has the branch checked out.
    pub worktree: Option<WorktreeReport>,
    /// Before the approval what has to run for the plan, and after it what has to run for
    /// the change.
    pub checks: ChecksReport<'static>,
    /// `None` where there is none. The error says in one line why katai does not know it.
    pub pull_request: Result<Option<PullRequestReport>, String>,
}

/// Everything that the list says of one work item.
pub struct WorkItemReport {
    pub work_item: WorkItem,
    /// `None` where the work item has no plan. Its slug and its status are then all that is
    /// known of it.
    pub planned: Option<PlannedWorkItemReport>,
}

/// Says whether a change can have something to read in a branch with the status `s`.
fn has_commits(s: &BranchStatus) -> bool {
    match s {
        BranchStatus::NoBranch => false,
        BranchStatus::NoRebaseNeeded { commit_count, .. }
        | BranchStatus::NeedsRebase { commit_count, .. } => *commit_count > 0,
        // Nobody counted them.
        BranchStatus::BaseNotFetched { .. }
        | BranchStatus::MergedIntoUnitBase
        | BranchStatus::MergedIntoOtherBranch { .. } => true,
    }
}

/// Reads everything that the list says of the work item `w`.
pub fn read_work_item_report(
    git: &Git,
    i: &WorkItemReportInput,
    w: &WorkItem,
) -> Result<WorkItemReport, WorkItemReportError> {
    let Some(header) = i.stack.plan_headers.get(&w.slug) else {
        return Ok(WorkItemReport {
            work_item: w.clone(),
            planned: None,
        });
    };
    let folder = &i.main_worktree;
    let target = if is_plan_approved(w.status) {
        CheckTarget::Change
    } else {
        CheckTarget::Plan
    };
    let of_checks = read_checks_report_input(
        git,
        folder,
        &i.work_unit_folder,
        &w.slug,
        i.stack.clone(),
        target,
        i.definitions,
    )
    .map_err(WorkItemReportError::Checks)?;
    let branch_status = read_branch_status(git, i, w, &of_checks.tasks)?;
    let unread = read_unread_changes(git, folder, &of_checks, i.definitions)
        .map_err(WorkItemReportError::Git)?;
    // The list does not say how many lines are new. To count them git looks at each changed
    // file.
    let mut checks =
        compute_checks_report(&of_checks, unread.as_ref(), None, target, i.definitions);
    if target == CheckTarget::Change && !has_commits(&branch_status) {
        // A check of the change would count as never prepared, and there is no change.
        checks.to_run.clear();
    }
    let head = find_branch_tip(git, folder, &header.branch)
        .map_err(WorkItemReportError::Git)?
        .map(|tip| tip.commit);
    let pull_request = read_pull_request_report(git, i, &w.slug, &header.branch, head.as_ref())
        .map_err(WorkItemReportError::Git)?;
    let worktree = read_worktree_report(git, &i.worktrees, &header.branch, head.as_ref())?;
    Ok(WorkItemReport {
        work_item: w.clone(),
        planned: Some(PlannedWorkItemReport {
            needs: header.needs.clone(),
            branch: header.branch.clone(),
            base_branch: header.base_branch.clone(),
            head,
            branch_status,
            worktree,
            checks,
            pull_request,
        }),
    })
}

/// Returns the command line `git -C <folder> <arguments>`, each word quoted for a shell where
/// it needs it, because whoever reads the line runs it as it is printed.
pub fn format_git_command(folder: &Path, arguments: &[&str]) -> String {
    let folder = folder.display().to_string();
    let words = ["git", "-C", &folder]
        .into_iter()
        .chain(arguments.iter().copied());
    shlex::try_join(words).expect("neither a path nor the name of a branch holds a NUL byte")
}

/// Returns the number of commits `n` with its noun.
fn format_commit_count(n: u64) -> String {
    match n {
        0 => "no commit".to_owned(),
        1 => "1 commit".to_owned(),
        n => format!("{n} commits"),
    }
}

/// Lists commits with the work item that has each, as `` 9e01d4a of `feed-store` ``.
fn format_foreign_commits(commits: &[(CommitId, Slug)]) -> String {
    let texts: Vec<_> = commits
        .iter()
        .map(|(c, slug)| format!("{} of `{slug}`", c.abbreviated()))
        .collect();
    texts.join(", ")
}

/// The sentence on a branch point that is a guess.
const GUESS_TEXT: &str = "That commit is a guess, because git's record of the branches does not say for sure where the commits of this work item start.";

/// Lists commits, as `9e01d4a, 77b0c12`.
pub fn format_commits(commits: &[CommitId]) -> String {
    let texts: Vec<_> = commits.iter().map(CommitId::abbreviated).collect();
    texts.join(", ")
}

/// Returns what the entry of a work item says of a rebase from `branch_point` that may be
/// wrong.
fn format_rebase_risks(branch_point: &BranchPoint, r: &RebaseRisks) -> Vec<String> {
    let mut lines = Vec::new();
    if branch_point.is_guess {
        lines.push(GUESS_TEXT.to_owned());
    }
    lines.push(if r.moved.is_empty() {
        "A rebase from there would move no commit.".to_owned()
    } else {
        let moved = format_commits(&r.moved);
        format!("A rebase from there would move these commits: {moved}.")
    });
    if !r.foreign.is_empty() {
        lines.push(format!(
            "It would carry along commits that another work item has: {}.",
            format_foreign_commits(&r.foreign)
        ));
    }
    if !r.dropped.is_empty() {
        lines.push(format!(
            "It would leave out commits that the unit's base lacks, which is right only where another work item has them: {}.",
            format_commits(&r.dropped)
        ));
    }
    if !r.merges.is_empty() {
        lines.push(format!(
            "It would leave out what was changed in a merge itself, such as a solved conflict. These commits are merges: {}.",
            format_commits(&r.merges)
        ));
    }
    lines
}

/// Returns what the entry of a work item says of the rebase that it needs: the command where
/// katai is sure of it, and else what the session has to look at before it writes its own.
fn format_rebase(
    p: &PlannedWorkItemReport,
    onto: &str,
    branch_point: &BranchPoint,
    risks: Option<&RebaseRisks>,
) -> Vec<String> {
    let mut lines = risks.map_or_else(Vec::new, |r| format_rebase_risks(branch_point, r));
    match (&p.worktree, risks) {
        // git refuses a rebase until the open operation is finished or taken back. In a
        // worktree that is behind `origin` the rebase would leave the newer commits out, and a
        // push would then remove them. The entry says further down how to mend either, and the
        // next run of the command gives the rebase.
        (Some(t), _) if t.operation_in_progress.is_some() || t.is_behind_origin => {}
        (_, Some(_)) => lines.push(format!(
            "So katai gives no command for it. Look at these commits first, and then move exactly those of this work item onto `{onto}`."
        )),
        (None, None) => lines.push(
            "No worktree has the branch checked out. `katai work-item start` makes one and prints the rebase.".to_owned(),
        ),
        (Some(t), None) => {
            let arguments = ["rebase", "--onto", onto, branch_point.commit.as_str()];
            lines.push("To move it:".to_owned());
            lines.push(format_git_command(&t.path, &arguments));
        }
    }
    if risks.is_some() && p.worktree.is_none() {
        lines.push(
            "No worktree has the branch checked out. `katai work-item start` makes one.".to_owned(),
        );
    }
    lines
}

/// Returns the commit at which the change of a work item was last read, or `None` where no
/// reader of it has answered.
fn find_last_read_commit<'a>(r: &'a ChecksReport) -> Option<&'a CommitId> {
    let answered = r.tasks.iter().filter(|t| t.answer.is_some());
    find_newest_task_for_change(answered).map(|(t, _)| &t.header.commit)
}

/// Returns what the entry of the work item `needed` says to one that needs it and has no
/// branch yet.
fn format_needed_work_item(needed: &WorkItemReport) -> String {
    let slug = &needed.work_item.slug;
    let Some(p) = &needed.planned else {
        return format!("`{slug}` has no plan yet.");
    };
    match &p.branch_status {
        BranchStatus::NoBranch => format!("`{slug}` has no branch yet."),
        BranchStatus::MergedIntoUnitBase => format!("`{slug}` is merged into the unit's base."),
        BranchStatus::MergedIntoOtherBranch { branch } => {
            format!("`{slug}` is merged into `{branch}`.")
        }
        BranchStatus::BaseNotFetched { .. } => format!("`{slug}` has a branch."),
        BranchStatus::NoRebaseNeeded { commit_count, .. }
        | BranchStatus::NeedsRebase { commit_count, .. } => {
            let count = format_commit_count(*commit_count);
            let reading = match find_last_read_commit(&p.checks) {
                Some(commit) => format!("was read at {}", commit.abbreviated()),
                None => "was not read".to_owned(),
            };
            format!("`{slug}` has {count} and {reading}.")
        }
    }
}

/// Returns what the entry of a work item says of its branch. `needed` are the reports on the
/// work items that it needs.
fn format_branch(
    i: &WorkItemReportInput,
    p: &PlannedWorkItemReport,
    needed: &[&WorkItemReport],
) -> Vec<String> {
    let branch = &p.branch;
    match &p.branch_status {
        BranchStatus::NoBranch => {
            let needed = needed.iter().map(|r| format_needed_work_item(r));
            let first = format!("The branch `{branch}` does not exist yet.");
            vec![
                std::iter::once(first)
                    .chain(needed)
                    .collect::<Vec<_>>()
                    .join(" "),
            ]
        }
        BranchStatus::NoRebaseNeeded {
            commit_count,
            branch_point,
            foreign_commits,
            ..
        } => {
            let count = format_commit_count(*commit_count);
            let start = branch_point.commit.abbreviated();
            let mut lines = vec![format!(
                "The branch `{branch}` has {count} on {start}, the head below it."
            )];
            if branch_point.is_guess {
                lines.push(GUESS_TEXT.to_owned());
            }
            if !foreign_commits.is_empty() {
                lines.push(format!(
                    "Another work item has some of these commits too: {}.",
                    format_foreign_commits(foreign_commits)
                ));
            }
            lines
        }
        BranchStatus::NeedsRebase {
            commit_count,
            onto,
            branch_point,
            risks,
            ..
        } => {
            let count = format_commit_count(*commit_count);
            let start = branch_point.commit.abbreviated();
            let first = format!(
                "The branch `{branch}` has {count} on {start}, which is not the head of `{onto}`."
            );
            let rebase = format_rebase(p, onto, branch_point, risks.as_ref());
            std::iter::once(first).chain(rebase).collect()
        }
        BranchStatus::BaseNotFetched { base } => {
            let arguments = compose_fetch_arguments(base);
            vec![
                format!(
                    "The host merged a work item into `{base}`, and this clone does not have that merge yet. Fetch it, and then list the work items again:"
                ),
                format_git_command(&i.main_worktree, &arguments.each_ref().map(String::as_str)),
            ]
        }
        BranchStatus::MergedIntoUnitBase => vec!["Merged into the unit's base.".to_owned()],
        BranchStatus::MergedIntoOtherBranch { branch } => vec![format!(
            "Its pull request was merged into `{branch}`, and its code is not on the unit's base."
        )],
    }
}

/// Returns what the entry of a work item says of the worktree `t`, which has `branch` checked
/// out.
fn format_worktree(t: &WorktreeReport, branch: &BranchName, now: Timestamp) -> Vec<String> {
    let count = match t.uncommitted_file_count {
        0 => "nothing is uncommitted".to_owned(),
        1 => "1 file is uncommitted".to_owned(),
        n => format!("{n} files are uncommitted"),
    };
    let age = format_age(t.changed_at, now);
    let path = t.path.display();
    let mut lines = vec![format!(
        "In {path} {count}, and the last change was {age} ago."
    )];
    if let Some(o) = t.operation_in_progress {
        let command = o.git_subcommand();
        lines.push(format!(
            "A {command} is open there. To finish it, or to take it back:"
        ));
        lines.extend(
            ["--continue", "--abort"].map(|end| format_git_command(&t.path, &[command, end])),
        );
    }
    if t.is_behind_origin {
        let of_origin = shorten_reference(&origin_branch_reference(branch));
        lines.push(format!(
            "It lacks commits that `{of_origin}` has. Take them before anything else, and then list the work items again:"
        ));
        let arguments = ["merge", "--ff-only", &of_origin];
        lines.push(format_git_command(&t.path, &arguments));
    }
    lines
}

/// Returns what the entry of a work item with the status `status` says of its checks.
fn format_checks(
    p: &PlannedWorkItemReport,
    status: Option<WorkItemStatus>,
    now: Timestamp,
) -> Vec<String> {
    let r = &p.checks;
    let counts = count_findings(&r.tasks);
    let is_quiet = r.to_run.is_empty() && r.unanswered.is_empty();
    let findings = match counts.open() {
        0 if !is_plan_approved(status) && is_quiet => "nothing to run".to_owned(),
        0 => "no finding open".to_owned(),
        open => format!("{open} of {} findings open", counts.total()),
    };
    let reading = if is_plan_approved(status) {
        match find_last_read_commit(r) {
            None => "Not read yet".to_owned(),
            read if read == p.head.as_ref() => "Read at the head".to_owned(),
            Some(commit) => format!("Read at {}", commit.abbreviated()),
        }
    } else {
        "Plan not approved".to_owned()
    };
    let unanswered = r.unanswered.iter().map(|t| format_unanswered_task(t, now));
    std::iter::once(format!("{reading}, {findings}."))
        .chain(unanswered)
        .chain(r.to_run.iter().filter_map(CheckToRun::describe))
        .collect()
}

/// Returns what the entry of a work item says of its open or closed pull request `p`.
fn format_pull_request(p: &PullRequestReport) -> String {
    if p.state == PullRequestState::Closed {
        return "Its pull request is closed.".to_owned();
    }
    let push = if p.is_pushed {
        "Pushed"
    } else {
        "The newest commits are not pushed"
    };
    let checks = match p.checks {
        PullRequestChecks::OnHost(ChecksState::None) => "the host shows no check".to_owned(),
        PullRequestChecks::OnHost(ChecksState::Pending) => "CI runs".to_owned(),
        PullRequestChecks::OnHost(ChecksState::Passed) => "CI passed".to_owned(),
        PullRequestChecks::OnHost(ChecksState::Failed) => "CI failed".to_owned(),
        PullRequestChecks::OutsideHost(provider) => format!(
            "CI is `{}`, and katai does not know its result",
            provider.word()
        ),
        PullRequestChecks::NoCi => "the repository has no CI".to_owned(),
    };
    format!("{push}, {checks}.")
}

/// Returns what the entry of a work item with the status `status` says of the owner's
/// review `v`.
fn format_review(v: WorkItemReview, status: Option<WorkItemStatus>) -> String {
    let text = match (status, v.approval_withdrawn, v.is_shown) {
        (Some(WorkItemStatus::Reviewed), ..) => "Review done.",
        (_, true, true) => "Approval withdrawn, and shown for review again.",
        (_, true, false) => "Approval withdrawn, and not shown for review again.",
        (_, false, true) => "Shown for review.",
        (_, false, false) => "Not shown for review.",
    };
    text.to_owned()
}

/// Returns the entry of a work item, as the list and the task print it: a line that names it,
/// and below it the lines on what is known. `needed` are the reports on the work items that
/// it needs, and `now` is the present time.
pub fn format_work_item_report(
    i: &WorkItemReportInput,
    r: &WorkItemReport,
    needed: &[&WorkItemReport],
    now: Timestamp,
) -> Vec<String> {
    let WorkItem { slug, status, .. } = &r.work_item;
    let Some(p) = &r.planned else {
        return vec![format!("{slug}: no plan yet")];
    };
    let needs = if p.needs.is_empty() {
        "nothing".to_owned()
    } else {
        p.needs
            .iter()
            .map(Slug::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let first = format!("{slug}: needs {needs}, merges into {}", p.base_branch);
    let mut lines = format_branch(i, p, needed);
    let worktree = p.worktree.iter();
    lines.extend(worktree.flat_map(|t| format_worktree(t, &p.branch, now)));
    let is_merged = matches!(
        p.branch_status,
        BranchStatus::MergedIntoUnitBase | BranchStatus::MergedIntoOtherBranch { .. }
    );
    if !is_merged {
        let checks = format_checks(p, *status, now);
        // Before the approval the state of the plan comes first, because nothing below it
        // matters yet.
        let place = if is_plan_approved(*status) {
            lines.len()
        } else {
            0
        };
        lines.splice(place..place, checks);
        // Without a branch there is nothing to push or to review.
        if p.head.is_some() {
            lines.push(match &p.pull_request {
                Err(reason) => format!("Its pull request is not known: {reason}."),
                Ok(Some(pull_request)) => format_pull_request(pull_request),
                Ok(None) => "It has no pull request yet.".to_owned(),
            });
            lines.push(format_review(i.reviews[slug], *status));
        }
    }
    std::iter::once(first)
        .chain(lines.into_iter().map(|line| format!("  {line}")))
        .map(|line| escape_control_characters(&line))
        .collect()
}
