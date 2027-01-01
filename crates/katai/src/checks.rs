//! The checks that readers make of a plan or of a change: what a check is, and
//! the list of those that katai has. A reader is a subagent that reads and
//! changes no file of the repository (ADR-39).

use std::path::Path;

use crate::event::CommitId;
use crate::settings::SubagentRole;
use crate::slug::Slug;

/// The kind of thing that a check reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckTarget {
    Plan,
    Change,
}

/// The values that the task of a check is filled with.
pub struct CheckTaskContext<'a> {
    pub work_item: &'a Slug,
    /// The saved text that the reader reads first.
    pub input: &'a Path,
    /// Where the reader opens the code: the reader worktree, or for a plan the
    /// main worktree, whose files the reader reads at `commit`.
    pub worktree: &'a Path,
    pub commit: &'a CommitId,
    /// The files that tell an agent how to work in the repository, by their path
    /// in it, in the order in which the reader opens them. A reader of a change
    /// opens them below `worktree`, and one of a plan reads them at `commit`.
    pub instruction_files: &'a [String],
    /// The owner's local note, which no commit holds, or `None` where there is
    /// none.
    pub local_note: Option<&'a Path>,
}

/// A check that a reader makes. The commands get the checks as a value, so a
/// check belongs to no stage.
pub struct CheckDefinition {
    /// The name in `--check`, in the names of the files and in the events. It has
    /// the form of a `Slug`.
    pub name: &'static str,
    pub target: CheckTarget,
    /// The name by which a coding agent knows the subagent.
    pub subagent: &'static str,
    /// The role, whose setting gives the model and the effort.
    pub role: SubagentRole,
    /// Returns the task without its header and without the part on the answer.
    pub task: fn(&CheckTaskContext) -> String,
}

/// The checks that katai has.
pub const CHECKS: &[CheckDefinition] = &[];
