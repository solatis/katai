//! Where the branch of a work item left the branches below it, what of the other work
//! items it has, and which work items were merged into the base branch of the unit. git
//! answers these questions, and the plans say which branch goes onto which.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::event::{CommitId, WorkItem, WorkItemStatus};
use crate::files::plan_path;
use crate::git_queries::{
    WorkUnitBaseBranch, count_commits, find_commit, find_fork_point, find_local_branch_commit,
    find_merge_base, find_origin_branch_commit, is_ancestor, local_branch_reference,
    origin_branch_reference,
};
use crate::plan_header::{PlanHeader, PlanReadError, read_plan_header};
use crate::programs::{Git, GitQueryError};
use crate::repository_state::{BranchName, PullRequest, PullRequestState};
use crate::slug::Slug;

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
pub struct WorkUnitStack {
    /// All work items of the unit, each with its latest status.
    pub work_items: Vec<WorkItem>,
    /// A work item without a plan is missing here.
    pub plan_headers: BTreeMap<Slug, PlanHeader>,
    /// The work items that `find_work_items_merged_into_unit_base` returned.
    pub merged_into_unit_base: BTreeSet<Slug>,
    pub unit_base_branch: WorkUnitBaseBranch,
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
fn select_others_not_above<'a>(s: &'a WorkUnitStack, work_item: &Slug) -> Vec<&'a WorkItem> {
    let above = list_work_items_above(&s.plan_headers, work_item);
    s.work_items
        .iter()
        .filter(|w| w.slug != *work_item && !above.contains(&w.slug))
        .collect()
}

/// Returns the branches that the lines `Base:` put below `work_item`, the nearest first,
/// without the base branch of the unit.
fn list_base_branches(s: &WorkUnitStack, work_item: &Slug) -> Vec<BranchName> {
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
            is_ancestor(git, folder, local, of_origin)?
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
    /// Whether git had no record of the earlier commits of one of the branches, so that
    /// `commit` can be too old.
    pub is_guess: bool,
}

/// Which commits of a branch count where katai looks for the point at which another one
/// left it.
#[derive(Clone, Copy)]
enum BranchHistory {
    /// Also the earlier commits that the branch no longer has, from git's record of them,
    /// the reflog. So the point is found after the branch was rewritten.
    WithReflog,
    /// Only the commits that the branch has now. A branch that once lay on the other one
    /// and was moved away has commits of the other one in its reflog, and with them the
    /// point would be too late: the diff would lack those commits.
    AsItIs,
}

/// A branch with its full name in git and its commit.
struct BranchTip {
    name: BranchName,
    reference: String,
    commit: CommitId,
}

/// Returns the branch `name` of a work item with its commit, or `None` where git has no
/// branch of that name.
fn find_branch_tip(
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

/// Returns the branches, beside the unit's base, that `work_item` can have been cut from,
/// each with the commits of it that count: those that the lines `Base:` put below it, and
/// those of the other work items that do not lie above it.
fn list_branches_to_ask(s: &WorkUnitStack, work_item: &Slug) -> Vec<(BranchName, BranchHistory)> {
    let below = list_base_branches(s, work_item);
    let others: Vec<_> = select_others_not_above(s, work_item)
        .into_iter()
        .filter_map(|w| {
            let branch = &s.plan_headers.get(&w.slug)?.branch;
            // The line `Base:` names the unit's base as soon as the work item below is
            // merged, and this one can still lie on its old commits.
            let history = if s.merged_into_unit_base.contains(&w.slug) {
                BranchHistory::WithReflog
            } else {
                BranchHistory::AsItIs
            };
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
    s: &WorkUnitStack,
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
    //    We pass over a branch that does not exist, because a work item that nobody has
    //    started has a plan and no branch. We also pass over one that holds the whole head
    //    and more. It lies above this work item in git, and its answer would be the head
    //    itself.
    // 2. We ask for the fork point, which git finds by the reflog. Where the reflog does
    //    not reach so far we take the merge base, which can be older, and the result is a
    //    guess. Of a branch that the lines do not put below, and that was not merged, only
    //    the commits that it has now count.
    // 3. We take the answer with the fewest commits up to the head. Any other one is
    //    older, and would count commits of a work item below, or of the unit's base, as
    //    those of this one. Of two equal answers the first one counts, so a work item that
    //    was cut from the unit's base does not seem to lie on another one that was cut
    //    there too.

    // 1. list the branches
    let unit_base = BranchTip {
        name: s.unit_base_branch.name.clone(),
        reference: s.unit_base_branch.reference.clone(),
        commit: s.unit_base_branch.commit.clone(),
    };
    let mut branches = vec![(unit_base, BranchHistory::WithReflog)];
    for (name, history) in list_branches_to_ask(s, work_item) {
        let Some(b) = find_branch_tip(git, folder, &name)? else {
            continue;
        };
        if b.commit == *head || !is_ancestor(git, folder, head, &b.commit)? {
            branches.push((b, history));
        }
    }

    // 2. ask about each branch
    let mut points = Vec::new();
    for (b, history) in branches {
        if let Some(point) = find_point_on_branch(git, folder, &b, history, head)? {
            let distance = count_commits(git, folder, head, Some(&point.commit))?;
            points.push((distance, point, b.name));
        }
    }

    // 3. take the nearest
    let is_guess = points.iter().any(|(_, point, _)| point.is_guess);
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
    // A pull request that was merged into the branch of another work item has its code
    // there and not on the unit's base.
    let is_pull_request_merged = pull_request
        .is_some_and(|p| p.state == PullRequestState::Merged && p.base_branch == *unit_base);
    match status {
        Some(WorkItemStatus::Merged) => true,
        // After a merge by fast-forward the status is this one until the merge stage has
        // done what follows. A work item without a commit of its own has its head on the
        // unit's base too, and it does not come as far as this status.
        Some(WorkItemStatus::Reviewed) if is_head_on_unit_base => true,
        _ => is_pull_request_merged,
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
    Ok(work_items
        .iter()
        .filter(is_merged)
        .map(|w| w.slug.clone())
        .collect())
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
    /// The branch held none of its commits: the two were built side by side, or it was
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
    s: &WorkUnitStack,
    other: &Slug,
    (b, history): (&BranchTip, BranchHistory),
    point: &CommitId,
) -> Result<WorkItemInclusion, GitQueryError> {
    let shared = find_point_on_branch(git, folder, b, history, point)?;
    let Some(BranchPoint { commit: to, .. }) = shared else {
        return Ok(WorkItemInclusion::NotInBranch);
    };
    // Where the unit's base holds that commit, both were only cut from there.
    if is_ancestor(git, folder, &to, &s.unit_base_branch.commit)? {
        return Ok(WorkItemInclusion::NotInBranch);
    }
    // The commit can also be one of a third work item, on which both lie. That one lies
    // below the other one.
    for name in list_base_branches(s, other) {
        let Some(third) = find_branch_tip(git, folder, &name)? else {
            continue;
        };
        let history = BranchHistory::WithReflog;
        let point = find_point_on_branch(git, folder, &third, history, &to)?;
        if point.is_some_and(|p| p.commit == to) {
            return Ok(WorkItemInclusion::NotInBranch);
        }
    }
    let start = find_branch_point(git, folder, s, other, &to)?;
    Ok(match start {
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
    s: &WorkUnitStack,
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
            let history = if below.contains(&header.branch) {
                BranchHistory::WithReflog
            } else {
                BranchHistory::AsItIs
            };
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
