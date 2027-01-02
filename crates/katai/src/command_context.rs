//! What a command that acts for a session reads before its own work: the
//! session, the repository, the server, the settings and git. Also what several of
//! these commands need: the question whether the session holds the unit, the report of
//! what happened to a work item, the sentence on an operation of git that is not finished,
//! and the work items with the base branch of the unit.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::Path;

use crate::branch_points::{
    WorkItemStack, find_work_items_merged_into_unit_base, read_plan_headers,
};
use crate::client::{
    ClientError, DiscoveredServer, REQUEST_TIMEOUT, discover_server, report_work_item_activity,
    request_work_item_list, request_work_unit_holder_check,
};
use crate::event::{WorkItem, WorkItemActivity, WorkItemActivityRecorded};
use crate::files::KataiPaths;
use crate::git_queries::{
    OperationInProgress, WorkUnitBaseBranch, find_local_branch_commit, find_origin_branch_commit,
    local_branch_reference, origin_branch_reference,
};
use crate::plan_header::PlanHeader;
use crate::programs::{Git, GitQueryError};
use crate::repository_location::{RepositoryLocation, find_repository_around, read_default_branch};
use crate::repository_state::{BranchName, NotABranchName, PullRequest};
use crate::server::{WorkItemActivityRequest, WorkItemListResponse, WorkUnitRequestQuery};
use crate::session::CallingSession;
use crate::setting_sources::{SettingSources, load_layered_settings};
use crate::slug::Slug;
use crate::stage_settings::{BASE_BRANCH, LayeredSettings};
use crate::typed_key::TextSerializable as _;

/// What a command that acts for a session gets from the command line and from
/// the system.
pub struct CommandInput<'a> {
    pub paths: &'a KataiPaths,
    /// The folder that the command was typed in, which can lie deep in a worktree.
    pub folder: &'a Path,
    pub caller: Option<CallingSession>,
}

/// What such a command is given before its own work. It is read once and does
/// not change.
pub struct CommandContext {
    pub caller: CallingSession,
    pub repository: RepositoryLocation,
    pub server: DiscoveredServer,
    pub settings: LayeredSettings,
    pub git: Git,
}

/// The command was typed outside a session of a coding agent.
#[derive(Debug)]
pub struct NoCallingSession;

impl fmt::Display for NoCallingSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "this command runs only in a session of a coding agent, because it acts for that session"
        )
    }
}

impl Error for NoCallingSession {}

/// Finds the session, the repository, the server and the settings, in this order,
/// and fails with the first that is missing. A missing git is an error of the
/// repository, which is read through it. The settings are those of the owner and of
/// the repository.
pub fn load_command_context(i: &CommandInput) -> Result<CommandContext, Box<dyn Error>> {
    let caller = i.caller.clone().ok_or(NoCallingSession)?;
    let repository = find_repository_around(i.folder)?;
    let server = discover_server(i.paths, REQUEST_TIMEOUT)?;
    let settings = load_layered_settings(SettingSources {
        coding_agent: caller.agent,
        owner_settings_file: i.paths.owner_settings_file(),
        main_worktree: &repository.main_worktree,
        // Temporary: a unit may have a value of its own, such as its base branch, and
        // no command stores one yet. The command that does passes its values here.
        work_unit_settings: LayeredSettings::default(),
        plan_file: None,
    })?;
    let git = Git::find()?;
    Ok(CommandContext {
        caller,
        repository,
        server,
        settings,
        git,
    })
}

/// Asks the server whether the session of `cx` holds the unit `work_unit_number`, and
/// fails where it does not.
pub fn check_session_holds_unit(
    cx: &CommandContext,
    work_unit_number: u32,
) -> Result<(), ClientError> {
    let q = WorkUnitRequestQuery {
        main_worktree: cx.repository.main_worktree.clone(),
        work_unit_number,
    };
    request_work_unit_holder_check(&cx.server, &q, &cx.caller)
}

/// Reports to the server that `activity` happened to `work_item`, for the session of
/// `cx`, which runs its command in `folder`.
pub fn report_activity(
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

/// Returns why a command stops where `operation` is not finished in the worktree of a work
/// item, without a full stop at the end.
pub fn format_operation_in_progress(operation: OperationInProgress) -> String {
    format!(
        "a {} is in progress in the worktree of the work item, so its branch does not hold the finished change. Finish or abort it first",
        operation.git_subcommand()
    )
}

/// Asks the server for the work items of the unit `work_unit_number`, and reads the headers
/// of their plans from the disk of this machine. A work item without a plan is missing among
/// the headers. Fails as `request_work_item_list` and `read_plan_headers` do.
pub fn read_work_items_and_plans(
    cx: &CommandContext,
    work_unit_number: u32,
) -> Result<(WorkItemListResponse, BTreeMap<Slug, PlanHeader>), Box<dyn Error>> {
    let q = WorkUnitRequestQuery {
        main_worktree: cx.repository.main_worktree.clone(),
        work_unit_number,
    };
    let unit = request_work_item_list(&cx.server, &q)?;
    let slugs = unit.work_items.iter().map(|w| &w.slug);
    let plan_headers = read_plan_headers(&unit.work_unit_folder, slugs)?;
    Ok((unit, plan_headers))
}

/// Why katai cannot say which branch a unit goes into, or at which commit.
#[derive(Debug)]
enum WorkUnitBaseBranchError {
    /// The setting `base_branch` is missing, and the clone recorded no default
    /// branch.
    NoBranch,
    /// The default branch has a name that katai does not take.
    InvalidDefaultBranch(NotABranchName),
    /// Neither `origin` nor the repository itself has the branch `name`.
    NoCommit {
        name: BranchName,
    },
    Query(GitQueryError),
}

impl fmt::Display for WorkUnitBaseBranchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBranch => write!(
                f,
                "the unit has no base branch, because the setting `base_branch` is missing and git has no default branch of `origin`. Set it with `katai settings set base_branch=<branch>`"
            ),
            Self::InvalidDefaultBranch(e) => {
                write!(f, "cannot use the default branch of `origin`: {e}")
            }
            Self::NoCommit { name } => {
                let name = name.to_text();
                write!(
                    f,
                    "the base branch `{name}` of the unit is neither a branch of `origin` nor a local one. Fetch it, or correct the setting `base_branch`"
                )
            }
            Self::Query(e) => e.fmt(f),
        }
    }
}

impl Error for WorkUnitBaseBranchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NoBranch | Self::NoCommit { .. } => None,
            Self::InvalidDefaultBranch(e) => Some(e),
            Self::Query(e) => Some(e),
        }
    }
}

/// Finds the base branch of the unit from the settings and the repository of
/// `c`: the setting `base_branch`, or else the default branch of `origin`. Its
/// commit is the one on `origin` as of the last fetch, because this fetches nothing,
/// or that of the local branch where `origin` has none.
fn find_work_unit_base_branch(
    c: &CommandContext,
) -> Result<WorkUnitBaseBranch, WorkUnitBaseBranchError> {
    let folder = c.repository.main_worktree.as_path();
    let name = match c.settings.resolve(&BASE_BRANCH) {
        Some(name) => name.clone(),
        None => read_default_branch(&c.git, folder)
            .map_err(WorkUnitBaseBranchError::Query)?
            .ok_or(WorkUnitBaseBranchError::NoBranch)?
            .try_into()
            .map_err(WorkUnitBaseBranchError::InvalidDefaultBranch)?,
    };
    // A fetch moves the branch of `origin` and leaves the local one where it
    // was, so the local one can be older than what the work items are cut from.
    let of_origin =
        find_origin_branch_commit(&c.git, folder, &name).map_err(WorkUnitBaseBranchError::Query)?;
    let found = match of_origin {
        Some(commit) => Some((origin_branch_reference(&name), commit)),
        None => find_local_branch_commit(&c.git, folder, &name)
            .map_err(WorkUnitBaseBranchError::Query)?
            .map(|commit| (local_branch_reference(&name), commit)),
    };
    match found {
        Some((reference, commit)) => Ok(WorkUnitBaseBranch {
            name,
            reference,
            commit,
        }),
        None => Err(WorkUnitBaseBranchError::NoCommit { name }),
    }
}

/// Finds the base branch of the unit and which of its work items are merged into it, and
/// returns both with `work_items`, which are all work items of the unit, and `plan_headers`,
/// the headers of their plans. `pull_requests` has the pull requests that the host gave, and
/// is empty for a command that does not ask the host. Fails where the unit has no base
/// branch.
pub fn read_work_item_stack(
    cx: &CommandContext,
    work_items: Vec<WorkItem>,
    plan_headers: BTreeMap<Slug, PlanHeader>,
    pull_requests: &BTreeMap<Slug, PullRequest>,
) -> Result<WorkItemStack, Box<dyn Error>> {
    let unit_base_branch = find_work_unit_base_branch(cx)?;
    let merged_into_unit_base = find_work_items_merged_into_unit_base(
        &cx.git,
        cx.repository.main_worktree.as_path(),
        &work_items,
        &plan_headers,
        pull_requests,
        &unit_base_branch,
    )?;
    Ok(WorkItemStack {
        work_items,
        plan_headers,
        merged_into_unit_base,
        unit_base_branch,
    })
}
