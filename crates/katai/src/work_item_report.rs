//! Where one work item of a unit stands: how its branch lies to the branch below it. It is
//! read from git and the plans at each call and never stored, so it cannot be out of date
//! after a session ended in the middle of its work.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use crate::branch_points::{
    BranchPoint, WorkItemStack, find_base_branch_tip, find_branch_point, find_branch_tip,
};
use crate::event::WorkItem;
use crate::git_queries::count_commits;
use crate::programs::{Git, GitQueryError};
use crate::repository_state::BranchName;

/// Why katai cannot say where a work item stands.
#[derive(Debug)]
pub enum WorkItemReportError {
    Git(GitQueryError),
    /// The branch has no commit in common with the unit's base or the branch of another
    /// work item.
    UnrelatedBranch {
        branch: BranchName,
    },
}

impl fmt::Display for WorkItemReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(e) => e.fmt(f),
            Self::UnrelatedBranch { branch } => write!(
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
            Self::UnrelatedBranch { .. } => None,
        }
    }
}

/// What was read once for the reports on all work items of a unit.
pub struct WorkItemReportInput {
    pub main_worktree: PathBuf,
    pub stack: WorkItemStack,
}

/// How the branch of a work item stands to its base branch, which is the branch of the work
/// item below it, or the unit's base branch for the lowest one.
#[derive(Debug, PartialEq, Eq)]
pub enum BranchStatus {
    /// The branch does not exist. The work item was not started, or its branch was deleted.
    NoBranch,
    /// The own commits of the work item start at the newest commit of its base branch.
    NoRebaseNeeded {
        commit_count: u64,
        branch_point: BranchPoint,
    },
    /// A rebase has to move the own commits of the work item, which start after
    /// `branch_point`.
    NeedsRebase {
        commit_count: u64,
        /// The base branch as git names it: `origin/<base>` for the unit's base branch, and
        /// else the branch of the work item below.
        onto: String,
        branch_point: BranchPoint,
    },
    /// The code is on the unit's base branch, whether or not the work item's own branch is
    /// still there.
    MergedIntoUnitBase,
}

/// Returns the name by which a command line of git takes the branch `reference`, as
/// `origin/main` for `refs/remotes/origin/main`.
fn shorten_reference(reference: &str) -> &str {
    ["refs/heads/", "refs/remotes/"]
        .iter()
        .find_map(|prefix| reference.strip_prefix(prefix))
        .unwrap_or(reference)
}

/// Finds how the branch of the work item `w` stands to its base branch, and the rebase that
/// it needs.
fn read_branch_status(
    git: &Git,
    i: &WorkItemReportInput,
    w: &WorkItem,
) -> Result<BranchStatus, WorkItemReportError> {
    // The branch of a merged work item stays until the whole unit is merged, and after a
    // squash it would look like one that has to move.
    if i.stack.merged_into_unit_base.contains(&w.slug) {
        return Ok(BranchStatus::MergedIntoUnitBase);
    }
    let (folder, s) = (&i.main_worktree, &i.stack);
    let Some(header) = s.plan_headers.get(&w.slug) else {
        return Ok(BranchStatus::NoBranch);
    };
    let tip = find_branch_tip(git, folder, &header.branch).map_err(WorkItemReportError::Git)?;
    let Some(head) = tip.map(|t| t.commit) else {
        return Ok(BranchStatus::NoBranch);
    };
    let (branch_point, _) = find_branch_point(git, folder, s, &w.slug, &head)
        .map_err(WorkItemReportError::Git)?
        .ok_or_else(|| WorkItemReportError::UnrelatedBranch {
            branch: header.branch.clone(),
        })?;
    let commit_count = count_commits(git, folder, &head, Some(&branch_point.commit))
        .map_err(WorkItemReportError::Git)?;
    let base = find_base_branch_tip(git, folder, s, &w.slug).map_err(WorkItemReportError::Git)?;
    // The branch can hold the newest commit of its base and also the commits of a work item
    // that it passed in the merge order. So it is compared with the branch point, which lies
    // after those.
    Ok(if branch_point.commit == base.commit {
        BranchStatus::NoRebaseNeeded {
            commit_count,
            branch_point,
        }
    } else {
        BranchStatus::NeedsRebase {
            commit_count,
            onto: shorten_reference(&base.reference).to_owned(),
            branch_point,
        }
    })
}
