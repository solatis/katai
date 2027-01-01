//! What a command that acts for a session reads before its own work: the
//! session, the repository, the server, the settings and git. Also the base
//! branch of the unit, which several of these commands need.

use std::error::Error;
use std::fmt;
use std::path::Path;

use crate::client::{DiscoveredServer, REQUEST_TIMEOUT, discover_server};
use crate::files::KataiPaths;
use crate::git_queries::{
    WorkUnitBaseBranch, find_local_branch_commit, find_origin_branch_commit,
    local_branch_reference, origin_branch_reference,
};
use crate::programs::{Git, GitQueryError};
use crate::repository_location::{RepositoryLocation, find_repository_around, read_default_branch};
use crate::repository_state::{BranchName, NotABranchName};
use crate::session::CallingSession;
use crate::setting_sources::{SettingSources, load_layered_settings};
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

/// Why katai cannot say which branch a unit goes into, or at which commit.
#[derive(Debug)]
pub enum WorkUnitBaseBranchError {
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
pub fn find_work_unit_base_branch(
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
