//! Where the branch of a work item left the branches below it, what of the other work
//! items it has, and which work items were merged into the base branch of the unit. git
//! answers these questions, and the plans say which branch goes onto which. The line
//! `Base:` in the header of a plan names the branch that the work item is merged into.
//!
//! The checks use the answers to say what a reader has below the change that it reads. A
//! reader is a subagent that reads a change for a check. The commands `list` and `start` of
//! `katai work-item` use them to say where a branch has to lie. Its command `push` uses them to
//! say what a branch lost and what its pull request would show.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jiff::Timestamp;

use crate::commit_id::CommitId;
use crate::event::{WorkItem, WorkItemStatus};
use crate::files::plan_path;
use crate::git_queries::{
    CommitPatch, DiffTarget, WorkUnitBaseBranch, count_commits, find_commit, find_fork_point,
    find_local_branch_commit, find_merge_base, find_origin_branch_commit, has_commit, is_ancestor,
    list_changed_files, list_commit_patches, list_commits_never_on_branch, local_branch_reference,
    origin_branch_reference, select_unmatched_commits,
};
use crate::plan_header::{PlanHeader, PlanReadError, read_plan_header};
use crate::programs::{Git, GitQueryError};
use crate::repository_state::{BranchName, PullRequest, PullRequestState};
use crate::slug::Slug;

#[cfg(test)]
mod tests;

/// Reads the header of the plan of each of `work_items` from the folder of their unit. A
/// work item without a plan is missing in the answer. Fails for a plan that is there and
/// cannot be read.
pub fn read_plan_headers<'a>(
    work_unit_folder: &Path,
    work_items: impl IntoIterator<Item = &'a Slug>,
) -> Result<BTreeMap<Slug, PlanHeader>, PlanReadError> {
    let mut headers = BTreeMap::new();
    for slug in work_items {
        match read_plan_header(&plan_path(work_unit_folder, slug.as_str())) {
            Ok(header) => {
                headers.insert(slug.clone(), header);
            }
            Err(PlanReadError::MissingFile { .. }) => {}
            // A plan with a wrong header may name a branch. Without that branch, the pull
            // request of the work item would look missing, so this is an error.
            Err(e) => return Err(e),
        }
    }
    Ok(headers)
}

/// The work items of a unit, and what is known of the branches that they go into.
#[derive(Clone)]
pub struct WorkItemStack {
    /// All work items of the unit, each with its latest status.
    pub work_items: Vec<WorkItem>,
    /// A work item without a plan is missing here.
    pub plan_headers: BTreeMap<Slug, PlanHeader>,
    /// The work items that `find_work_items_merged_into_unit_base` returned.
    pub merged_into_unit_base: BTreeSet<Slug>,
    pub unit_base_branch: WorkUnitBaseBranch,
}

impl WorkItemStack {
    /// Returns a copy in which the plan of `work_item` names `base` in the line `Base:`. With it
    /// a caller can ask where the commits of the work item start if it lies on `base`, such as
    /// before a change of the order. The work item has a plan.
    pub fn with_base_branch(&self, work_item: &Slug, base: BranchName) -> Self {
        let mut stack = self.clone();
        let header = stack.plan_headers.get_mut(work_item);
        header
            .expect("the caller found the plan of the work item")
            .base_branch = base;
        stack
    }
}

/// Returns the work items that the lines `Base:` put above `work_item`, directly or
/// through others.
pub fn list_work_items_above(
    plan_headers: &BTreeMap<Slug, PlanHeader>,
    work_item: &Slug,
) -> BTreeSet<Slug> {
    let mut above = BTreeSet::new();
    let mut to_visit = vec![work_item];
    while let Some(lower) = to_visit.pop() {
        let Some(branch) = plan_headers.get(lower).map(|h| &h.branch) else {
            continue;
        };
        for (slug, header) in plan_headers {
            // Between two edits the lines can form a cycle. A work item that was found
            // before is not visited again, so the search ends.
            if header.base_branch == *branch && slug != work_item && above.insert(slug.clone()) {
                to_visit.push(slug);
            }
        }
    }
    above
}

/// Returns the other work items of the unit that the lines `Base:` do not put above
/// `work_item`.
fn select_others_not_above<'a>(s: &'a WorkItemStack, work_item: &Slug) -> Vec<&'a WorkItem> {
    let above = list_work_items_above(&s.plan_headers, work_item);
    s.work_items
        .iter()
        .filter(|w| w.slug != *work_item && !above.contains(&w.slug))
        .collect()
}

/// Returns the branches that the lines `Base:` put below `work_item`, the nearest first,
/// without the base branch of the unit.
fn list_base_branches(s: &WorkItemStack, work_item: &Slug) -> Vec<BranchName> {
    let header_of = |branch: &BranchName| s.plan_headers.values().find(|h| h.branch == *branch);
    let mut branches: Vec<BranchName> = Vec::new();
    let own = s.plan_headers.get(work_item);
    let mut next = own.map(|h| &h.base_branch);
    while let Some(branch) = next {
        // Between two edits the lines can form a cycle, and the walk ends where it comes
        // back.
        let is_end = *branch == s.unit_base_branch.name
            || branches.contains(branch)
            || own.is_some_and(|h| h.branch == *branch);
        if is_end {
            break;
        }
        branches.push(branch.clone());
        next = header_of(branch).map(|h| &h.base_branch);
    }
    branches
}

/// Returns the full name that git has for the branch `branch` of a work item, or `None`
/// where git has no branch of that name.
pub fn find_branch_reference(
    git: &Git,
    folder: &Path,
    branch: &BranchName,
) -> Result<Option<String>, GitQueryError> {
    let local = find_local_branch_commit(git, folder, branch)?;
    let of_origin = find_origin_branch_commit(git, folder, branch)?;
    // The local branch counts, because the worktree of the work item moves it before any
    // push. The one of `origin` counts where it holds the local one and more, as after a
    // commit that somebody added on the host.
    let is_origin_ahead = match (&local, &of_origin) {
        (None, Some(_)) => true,
        (Some(local), Some(of_origin)) if local != of_origin => {
            // A commit that the local branch once had was taken back by the session, as with
            // `git reset`, so it does not make the one of `origin` newer.
            let reference = local_branch_reference(branch);
            is_ancestor(git, folder, local, of_origin)?
                && !list_commits_never_on_branch(git, folder, &reference, local, of_origin)?
                    .is_empty()
        }
        _ => false,
    };
    Ok(if is_origin_ahead {
        Some(origin_branch_reference(branch))
    } else {
        local.map(|_| local_branch_reference(branch))
    })
}

/// The commit at which a work item left the branch below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchPoint {
    pub commit: CommitId,
    /// Whether katai is not sure that `commit` is the right one. It can then be too old or
    /// too new.
    pub is_guess: bool,
}

/// Which commits of a branch count where katai looks for the point at which another one
/// left it.
#[derive(Clone, Copy)]
enum BranchHistory {
    /// Also the earlier commits that the branch no longer has, from git's record of them,
    /// the reflog. So the point is found after the branch was rewritten.
    WithReflog,
    /// Only the commits that the branch has now. Take a branch that once lay on top of the
    /// other one and was moved away since. Its reflog still has the commits of the other
    /// one, so the point would be too late, and the diff would lack those commits.
    AsItIs,
}

/// A branch with its full name in git and its commit.
pub struct BranchTip {
    name: BranchName,
    pub reference: String,
    pub commit: CommitId,
}

impl BranchTip {
    fn of_unit_base(b: &WorkUnitBaseBranch) -> Self {
        Self {
            name: b.name.clone(),
            reference: b.reference.clone(),
            commit: b.commit.clone(),
        }
    }
}

/// Returns the branch `name` of a work item with its commit, or `None` where git has no
/// branch of that name.
pub fn find_branch_tip(
    git: &Git,
    folder: &Path,
    name: &BranchName,
) -> Result<Option<BranchTip>, GitQueryError> {
    let Some(reference) = find_branch_reference(git, folder, name)? else {
        return Ok(None);
    };
    let commit = find_commit(git, folder, &reference)?;
    Ok(commit.map(|commit| BranchTip {
        name: name.clone(),
        reference,
        commit,
    }))
}

/// Returns the branch that `work_item` has to lie on now: that of the nearest work item below
/// it, by the lines `Base:`, or the unit's base branch where there is none. A work item
/// without a branch is passed over, because nobody has started it.
pub fn find_base_branch_tip(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    work_item: &Slug,
) -> Result<BranchTip, GitQueryError> {
    for name in list_base_branches(s, work_item) {
        // The line `Base:` can still name a branch that was merged. Its code is on the
        // unit's base then, and so is that of each one below it.
        let is_merged = |slug: &Slug| s.plan_headers.get(slug).is_some_and(|h| h.branch == name);
        if s.merged_into_unit_base.iter().any(is_merged) {
            break;
        }
        if let Some(tip) = find_branch_tip(git, folder, &name)? {
            return Ok(tip);
        }
    }
    Ok(BranchTip::of_unit_base(&s.unit_base_branch))
}

/// Returns the commit at which `head` left the branch `b`, or `None` where the two have no
/// commit in common.
fn find_point_on_branch(
    git: &Git,
    folder: &Path,
    b: &BranchTip,
    history: BranchHistory,
    head: &CommitId,
) -> Result<Option<BranchPoint>, GitQueryError> {
    let is_guess = match history {
        BranchHistory::WithReflog => {
            if let Some(commit) = find_fork_point(git, folder, &b.reference, head)? {
                let is_guess = false;
                return Ok(Some(BranchPoint { commit, is_guess }));
            }
            true
        }
        BranchHistory::AsItIs => false,
    };
    let base = find_merge_base(git, folder, &b.commit, head)?;
    Ok(base.map(|commit| BranchPoint { commit, is_guess }))
}

/// Returns which commits count of `branch`, the branch of the work item `slug`, for a work
/// item that has the branches `below` below it by the lines `Base:`.
fn choose_branch_history(
    s: &WorkItemStack,
    below: &[BranchName],
    slug: &Slug,
    branch: &BranchName,
) -> BranchHistory {
    // When a work item is merged, the line `Base:` of the one above it changes to the unit's
    // base. The branch above can still lie on the old commits then, so a merged branch
    // counts with its reflog, as one below does.
    if below.contains(branch) || s.merged_into_unit_base.contains(slug) {
        BranchHistory::WithReflog
    } else {
        BranchHistory::AsItIs
    }
}

/// Returns the branches, beside the unit's base, that `work_item` can have been cut from,
/// each with the commits of it that count: those that the lines `Base:` put below it, and
/// then those of the other work items that do not lie above it. Of two branches with equal
/// answers `find_branch_point` takes the first, so one below goes before the others.
fn list_branches_to_ask(s: &WorkItemStack, work_item: &Slug) -> Vec<(BranchName, BranchHistory)> {
    let below = list_base_branches(s, work_item);
    let others: Vec<_> = select_others_not_above(s, work_item)
        .into_iter()
        .filter_map(|w| {
            let branch = &s.plan_headers.get(&w.slug)?.branch;
            let history = choose_branch_history(s, &below, &w.slug, branch);
            (!below.contains(branch)).then(|| (branch.clone(), history))
        })
        .collect();
    below
        .into_iter()
        .map(|branch| (branch, BranchHistory::WithReflog))
        .chain(others)
        .collect()
}

/// Finds where `head`, which is a commit of the branch of `work_item`, left the branches
/// below it, and returns the point with the branch that it is on. Returns `None` where
/// `head` has no commit in common with any of them.
pub fn find_branch_point(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    work_item: &Slug,
    head: &CommitId,
) -> Result<Option<(BranchPoint, BranchName)>, GitQueryError> {
    // We ask git about each branch and take the answer that is nearest to the head. One
    // branch alone gives a wrong commit: the unit's base after a merge by squash, and the
    // branch in the line `Base:` where the work item was started from the unit's base and
    // is not yet on the one below.
    //
    // 1. We list the unit's base and the branch of each other work item that does not lie
    //    above this one by the lines `Base:`. These lines can have changed while the
    //    branches still lie as they did, so the ones that they put below are not enough.
    // 2. We ask for the fork point, which git finds by the reflog. Where the reflog does
    //    not reach so far we take the merge base, which can be older, and the result is a
    //    guess. Of a branch that the lines do not put below and that was not merged, only
    //    the commits that it has now count. One gap is left. Where the order changed, and
    //    a work item that lay below is above now and was not rebased yet, its new commits
    //    are all that its diff shows, without a word that it is a guess (ADR-18).
    // 3. We take the answer with the fewest commits up to the head. Any other one is
    //    older, and would count commits of a work item below, or of the unit's base, as
    //    those of this one.

    // 1. list the branches
    let unit_base = BranchTip::of_unit_base(&s.unit_base_branch);
    // The unit's base stays in the list also where it holds the whole head, as after a merge
    // by fast-forward. The point is the head then, and the change is empty.
    let mut branches = vec![(unit_base, BranchHistory::WithReflog)];
    for (name, history) in list_branches_to_ask(s, work_item) {
        // A work item that nobody has started has a plan and no branch.
        let Some(b) = find_branch_tip(git, folder, &name)? else {
            continue;
        };
        // A branch that holds the whole head and more lies above this work item in git, and
        // its answer would be the head itself. One with the same commit as the head does not
        // lie above it. This work item has no commit of its own then, and the head is the
        // right answer.
        if b.commit == *head || !is_ancestor(git, folder, head, &b.commit)? {
            branches.push((b, history));
        }
    }

    // 2. ask about each branch
    let mut points = Vec::new();
    for (b, history) in branches {
        let mut point = find_point_on_branch(git, folder, &b, history, head)?;
        // A branch whose reflog has the head itself once lay above this work item and was
        // moved since. With the head as the answer the diff would be empty, so only the
        // commits that the branch has now count.
        if point.as_ref().is_some_and(|p| p.commit == *head) {
            point = find_point_on_branch(git, folder, &b, BranchHistory::AsItIs, head)?;
        }
        if let Some(point) = point {
            let distance = count_commits(git, folder, head, Some(&point.commit))?;
            points.push((distance, point, b.name));
        }
    }

    // 3. take the nearest
    // A point that is a guess can be too old, and the right one for that branch could be
    // nearer than the nearest one here. So a guess for any branch makes the result one.
    let is_guess = points.iter().any(|(_, point, _)| point.is_guess);
    // Of two equal answers the first one counts, so a work item that was cut from the unit's
    // base does not seem to lie on another one that was cut there too.
    let nearest = points.into_iter().min_by_key(|(distance, ..)| *distance);
    Ok(nearest.map(|(_, point, name)| {
        let commit = point.commit;
        (BranchPoint { commit, is_guess }, name)
    }))
}

/// Says whether the code of a work item with the status `status` is on the base branch
/// `unit_base` of its unit. `is_head_on_unit_base` says whether the unit's base holds the
/// head of its branch.
fn is_merged_into_unit_base(
    status: Option<WorkItemStatus>,
    pull_request: Option<&PullRequest>,
    is_head_on_unit_base: bool,
    unit_base: &BranchName,
) -> bool {
    // A pull request that was merged into the branch of another work item does not count here.
    // `add_merged_through_others` finds out whether its code came to the unit's base later.
    let is_pull_request_merged = pull_request
        .is_some_and(|p| p.state == PullRequestState::Merged && p.base_branch == *unit_base);
    match status {
        Some(WorkItemStatus::Merged) => true,
        // After a merge by fast-forward the status is this one until the merge stage has
        // done what follows. The head of a work item without a commit of its own is on the
        // unit's base too, and such a work item does not reach this status.
        Some(WorkItemStatus::Reviewed) if is_head_on_unit_base => true,
        _ => is_pull_request_merged,
    }
}

/// Adds to `merged` each work item whose pull request was merged into the branch of another
/// one that is in `merged`, where that other one was merged later. `merged` are the work
/// items whose code is on the unit's base. Where the host did not say when the other one was
/// merged, nothing is added.
fn add_merged_through_others(
    merged: &mut BTreeSet<Slug>,
    plan_headers: &BTreeMap<Slug, PlanHeader>,
    pull_requests: &BTreeMap<Slug, PullRequest>,
) {
    let mut by_time: Vec<(Timestamp, &Slug, &BranchName)> = pull_requests
        .iter()
        .filter_map(|(slug, p)| Some((p.merged_at?, slug, &p.base_branch)))
        .collect();
    // The code can go through several branches, each time by a later merge. With the latest
    // merge first, the answer for the other work item is known before it is needed.
    by_time.sort_by_key(|(at, ..)| Reverse(*at));
    for (at, slug, base) in by_time {
        let was_merged_later = |other: &Slug| {
            let other_merge = pull_requests.get(other).and_then(|p| p.merged_at);
            other_merge.is_some_and(|other_at| other_at > at)
        };
        let is_on_unit_base = plan_headers.iter().any(|(other, h)| {
            h.branch == *base && merged.contains(other) && was_merged_later(other)
        });
        if is_on_unit_base {
            merged.insert(slug.clone());
        }
    }
}

/// Returns those of `work_items` whose code is on the base branch of the unit.
/// `pull_requests` is empty where nobody asked the host.
pub fn find_work_items_merged_into_unit_base(
    git: &Git,
    folder: &Path,
    work_items: &[WorkItem],
    plan_headers: &BTreeMap<Slug, PlanHeader>,
    pull_requests: &BTreeMap<Slug, PullRequest>,
    unit_base_branch: &WorkUnitBaseBranch,
) -> Result<BTreeSet<Slug>, GitQueryError> {
    let mut on_unit_base = BTreeSet::new();
    for (slug, header) in plan_headers {
        if let Some(b) = find_branch_tip(git, folder, &header.branch)?
            && is_ancestor(git, folder, &b.commit, &unit_base_branch.commit)?
        {
            on_unit_base.insert(slug);
        }
    }
    let is_merged = |w: &&WorkItem| {
        is_merged_into_unit_base(
            w.status,
            pull_requests.get(&w.slug),
            on_unit_base.contains(&w.slug),
            &unit_base_branch.name,
        )
    };
    let mut merged: BTreeSet<Slug> = work_items
        .iter()
        .filter(is_merged)
        .map(|w| w.slug.clone())
        .collect();
    add_merged_through_others(&mut merged, plan_headers, pull_requests);
    Ok(merged)
}

/// Whether the work of another work item was in the branch that a reader read.
///
/// Work item `a` has the commits 1 and 2, and `b` was cut from `a` at commit 1. For a
/// reader of `b`, `a` is `InBranch` up to commit 1. Where commit 1 is rewritten later and
/// `b` is rebased onto it, `b` has to be read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkItemInclusion {
    /// The branch held its commits after `from` up to `to`.
    InBranch { from: CommitId, to: CommitId },
    /// It was merged into the unit's base branch before. After a squash the branch need not
    /// hold its commits.
    MergedIntoUnitBase,
    /// The branch held none of its commits. The two were built side by side, or it was
    /// merged without katai knowing it.
    NotInBranch,
}

/// Another started work item of the unit, which the lines `Base:` do not put above the one
/// that is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherWorkItem {
    pub work_item: Slug,
    pub inclusion: WorkItemInclusion,
}

/// Finds what the branch of a work item, which left the branches below it at `point`, has
/// of the work item `other`. `other` has not been merged, and of its branch `b` the commits
/// that `history` names count.
fn find_inclusion(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    other: &Slug,
    (b, history): (&BranchTip, BranchHistory),
    point: &CommitId,
) -> Result<WorkItemInclusion, GitQueryError> {
    // We look for the newest commit that the branch has in common with the other work item.
    // That commit ends the range of the other one's commits in the branch. It can also be
    // one on which both only lie, and then the branch has nothing of the other one.
    //
    // 1. We find the common commit. The search starts at the branch point, because the
    //    commits after it are those of the work item itself.
    // 2. We rule out that the commit is one of the unit's base, or of a third work item
    //    that lies below the other one. This comes before step 3, which finds a start also
    //    for a commit that is not the other one's.
    // 3. We find where the other one's commits start.

    // 1. find the common commit
    let shared = find_point_on_branch(git, folder, b, history, point)?;
    let Some(BranchPoint { commit: to, .. }) = shared else {
        return Ok(WorkItemInclusion::NotInBranch);
    };

    // 2. rule out the work on which both lie
    if is_ancestor(git, folder, &to, &s.unit_base_branch.commit)? {
        return Ok(WorkItemInclusion::NotInBranch);
    }
    for name in list_base_branches(s, other) {
        let Some(third) = find_branch_tip(git, folder, &name)? else {
            continue;
        };
        // The third one can have been rewritten while both still lie on its old commits.
        let history = BranchHistory::WithReflog;
        let point = find_point_on_branch(git, folder, &third, history, &to)?;
        if point.is_some_and(|p| p.commit == to) {
            return Ok(WorkItemInclusion::NotInBranch);
        }
    }

    // 3. find where its commits start
    let start = find_branch_point(git, folder, s, other, &to)?;
    Ok(match start {
        // The start is `to` itself where `to` is the last commit of a third work item that
        // the lines `Base:` do not put below the other one. The commit is not the other
        // one's then.
        Some((from, _)) if from.commit != to => WorkItemInclusion::InBranch {
            from: from.commit,
            to,
        },
        _ => WorkItemInclusion::NotInBranch,
    })
}

/// Lists each other started work item that does not lie above `work_item`, and says whether
/// its work is in the branch of `work_item`, which left the branches below it at `point`.
/// The merged ones come first, then those in the branch from the lowest to the highest, and
/// then the rest.
pub fn list_other_work_items(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    work_item: &Slug,
    point: &CommitId,
) -> Result<Vec<OtherWorkItem>, GitQueryError> {
    let below = list_base_branches(s, work_item);
    let mut others = Vec::new();
    for w in select_others_not_above(s, work_item) {
        let slug = &w.slug;
        let inclusion = if s.merged_into_unit_base.contains(slug) {
            // git shows a merge by squash as no merge, so what is known of the work item
            // decides before git is asked.
            WorkItemInclusion::MergedIntoUnitBase
        } else {
            // Nobody has started a work item without a plan or without a branch.
            let Some(header) = s.plan_headers.get(slug) else {
                continue;
            };
            let Some(b) = find_branch_tip(git, folder, &header.branch)? else {
                continue;
            };
            let history = choose_branch_history(s, &below, slug, &header.branch);
            find_inclusion(git, folder, s, slug, (&b, history), point)?
        };
        let order = match &inclusion {
            WorkItemInclusion::MergedIntoUnitBase => (0, 0),
            // One that lies higher has more commits below it.
            WorkItemInclusion::InBranch { to, .. } => (1, count_commits(git, folder, to, None)?),
            WorkItemInclusion::NotInBranch => (2, 0),
        };
        let work_item = slug.clone();
        others.push((
            order,
            OtherWorkItem {
                work_item,
                inclusion,
            },
        ));
    }
    others.sort_by_key(|(order, _)| *order);
    Ok(others.into_iter().map(|(_, other)| other).collect())
}

/// The commits after `from` up to `to`.
struct CommitRange {
    from: CommitId,
    to: CommitId,
}

/// Finds the commits that the work item `slug` has, where `inclusion` says what of it a
/// branch has. `earlier_start` is the commit after which its commits started at an earlier
/// reading. Returns `None` where git has the branch or a commit no more, and where nothing
/// says where the commits start.
fn find_commit_range(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    slug: &Slug,
    inclusion: Option<&WorkItemInclusion>,
    earlier_start: Option<&CommitId>,
) -> Result<Option<CommitRange>, GitQueryError> {
    if let Some(WorkItemInclusion::InBranch { from, to }) = inclusion {
        let is_complete = has_commit(git, folder, from)? && has_commit(git, folder, to)?;
        return Ok(is_complete.then(|| CommitRange {
            from: from.clone(),
            to: to.clone(),
        }));
    }
    // The branch that was asked about does not show its commits, so its own branch does. They
    // are those that the unit's base has not. After a merge by squash these are all of them.
    // Where its branch still lies on commits of another work item that the base has not, the
    // range holds those too.
    let Some(header) = s.plan_headers.get(slug) else {
        return Ok(None);
    };
    let Some(b) = find_branch_tip(git, folder, &header.branch)? else {
        return Ok(None);
    };
    let base = find_merge_base(git, folder, &b.commit, &s.unit_base_branch.commit)?;
    let from = if base.as_ref() == Some(&b.commit) {
        // After a fast-forward or a merge commit the unit's base has them all, and git does
        // not say any more where they started.
        match earlier_start {
            Some(start) if has_commit(git, folder, start)? => Some(start.clone()),
            _ => None,
        }
    } else {
        base
    };
    Ok(from.map(|from| CommitRange { from, to: b.commit }))
}

/// A work item whose commits are not the ones that an earlier reader had below the change.
pub struct ChangedWorkItem {
    pub work_item: Slug,
    /// Whether git still has the commits of both sides. Where it has not, the work item
    /// counts as changed, because one reading too many does less harm than one that is
    /// missing.
    pub was_compared: bool,
}

/// Returns the inclusion that `others` has for the work item `slug`.
fn find_inclusion_of<'a>(
    others: &'a [OtherWorkItem],
    slug: &Slug,
) -> Option<&'a WorkItemInclusion> {
    others
        .iter()
        .find(|o| o.work_item == *slug)
        .map(|o| &o.inclusion)
}

/// Says whether the commits `old` and `new` of one work item differ in the lines that they
/// change.
fn have_other_changed_lines(old: &[CommitPatch], new: &[CommitPatch]) -> bool {
    // A commit that was dropped is a change too.
    !select_unmatched_commits(old, new).is_empty() || !select_unmatched_commits(new, old).is_empty()
}

/// Returns those work items that were in the branch in `old` and have commits with other
/// changed lines in `new`. It compares the commits that the branch had of each one with
/// those that it has now, or that the work item's own branch has where this one has none.
pub fn find_changed_work_items(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    old: &[OtherWorkItem],
    new: &[OtherWorkItem],
) -> Result<Vec<ChangedWorkItem>, GitQueryError> {
    let mut changed = Vec::new();
    for o in old {
        let WorkItemInclusion::InBranch { from, .. } = &o.inclusion else {
            continue;
        };
        let slug = &o.work_item;
        // One that the branch does not have any more counts as a merged one. Its status can
        // say so only later, and a merge by squash does not show in git.
        // `has_changed_below` finds by itself whether the order changed.
        let now = find_inclusion_of(new, slug);
        if now == Some(&o.inclusion) {
            continue;
        }
        let old_range = find_commit_range(git, folder, s, slug, Some(&o.inclusion), None)?;
        // After a merge by fast-forward only the old range still says where its commits start.
        let new_range = find_commit_range(git, folder, s, slug, now, Some(from))?;
        let has_changed = match (&old_range, &new_range) {
            (Some(old), Some(new)) => {
                let old = list_commit_patches(git, folder, &old.to, &[&old.from])?;
                let new = list_commit_patches(git, folder, &new.to, &[&new.from])?;
                have_other_changed_lines(&old, &new)
            }
            _ => true,
        };
        if has_changed {
            changed.push(ChangedWorkItem {
                work_item: slug.clone(),
                was_compared: old_range.is_some() && new_range.is_some(),
            });
        }
    }
    Ok(changed)
}

/// Says whether what lies below a work item differs from what its last reader had there.
/// `old` is what that reader had, and `new` is what is there now. `above` are the work items
/// that `list_work_items_above` returns today, and `changed` are those that
/// `find_changed_work_items` returns.
pub fn has_changed_below(
    old: &[OtherWorkItem],
    new: &[OtherWorkItem],
    above: &BTreeSet<Slug>,
    changed: &[ChangedWorkItem],
) -> bool {
    // We compare which work items lie below and in which order, and then the lines of each
    // one. Other work on the unit's base changes none of these, so after a rebase onto it
    // the answer is no. There are two exceptions (ADR-18). Where a work item below was
    // rebased onto such work and then merged by a fast-forward or a merge commit, git says no
    // more where its commits start, and the other work counts as its own. And where a commit
    // took out one of several equal lines, git can name another of them after a rebase.
    //
    // 1. We look for a change of the order: a work item that was below lies above now, one
    //    that `old` does not name is below now, or two that are not merged changed places.
    // 2. We look for a work item that is below now and that `old` names as not in the
    //    branch. This one was then put onto it for the first time.
    // 3. We look for a work item that was in the branch and has other commits now. One that
    //    is in the branch no more counts as merged. So where this one was only taken off
    //    another one that is neither merged nor changed, the answer is no.

    // The code of a merged work item is below too. It has no place in the order, because the
    // order of two merged ones does not change any more.
    let is_below = |i: &WorkItemInclusion| *i != WorkItemInclusion::NotInBranch;
    let list_in_branch = |others: &[OtherWorkItem]| -> Vec<Slug> {
        others
            .iter()
            .filter(|o| matches!(o.inclusion, WorkItemInclusion::InBranch { .. }))
            .map(|o| o.work_item.clone())
            .collect()
    };

    // 1. look for a change of the order
    let (mut old_order, mut new_order) = (list_in_branch(old), list_in_branch(new));
    let is_above_now = old_order.iter().any(|slug| above.contains(slug));
    let is_new_below = new
        .iter()
        .any(|n| is_below(&n.inclusion) && find_inclusion_of(old, &n.work_item).is_none());
    // Only work items that stand in both orders can have changed places. Step 2 finds one
    // that came into the branch, and step 3 compares one that left it.
    let (old_slugs, new_slugs) = (old_order.clone(), new_order.clone());
    old_order.retain(|slug| new_slugs.contains(slug));
    new_order.retain(|slug| old_slugs.contains(slug));
    if is_above_now || is_new_below || old_order != new_order {
        return true;
    }

    // 2. look for a first rebase onto one
    let was_beside = |n: &OtherWorkItem| {
        find_inclusion_of(old, &n.work_item) == Some(&WorkItemInclusion::NotInBranch)
    };
    if new.iter().any(|n| is_below(&n.inclusion) && was_beside(n)) {
        return true;
    }

    // 3. look for one with other commits
    !changed.is_empty()
}

/// Lists the files that the work items below a change touch. `old` says which of them lay
/// below at an earlier reading, and `new` which do now. Both count, because a file that only
/// the old commits touched differs now too. Returns `None` where git cannot say it of one of
/// them.
pub fn list_files_changed_below(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    old: &[OtherWorkItem],
    new: &[OtherWorkItem],
) -> Result<Option<BTreeSet<String>>, GitQueryError> {
    let mut files = BTreeSet::new();
    // A work item that was merged at the earlier reading is left out of `new`, because the
    // earlier reader had its code already, and the code did not change.
    let was_merged =
        |slug: &Slug| find_inclusion_of(old, slug) == Some(&WorkItemInclusion::MergedIntoUnitBase);
    let sides = old
        .iter()
        .filter(|o| matches!(o.inclusion, WorkItemInclusion::InBranch { .. }))
        .chain(new.iter().filter(|n| {
            n.inclusion != WorkItemInclusion::NotInBranch && !was_merged(&n.work_item)
        }));
    for o in sides {
        let earlier_start = match find_inclusion_of(old, &o.work_item) {
            Some(WorkItemInclusion::InBranch { from, .. }) => Some(from),
            _ => None,
        };
        let inclusion = Some(&o.inclusion);
        let range = find_commit_range(git, folder, s, &o.work_item, inclusion, earlier_start)?;
        let Some(CommitRange { from, to }) = range else {
            return Ok(None);
        };
        for file in list_changed_files(git, folder, &from, &DiffTarget::Commit(to))? {
            files.extend(file.into_paths());
        }
    }
    Ok(Some(files))
}
