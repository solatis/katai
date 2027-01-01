//! The worktrees in which the readers of a change read: how katai makes one. Such
//! a worktree is at one commit and on no branch, and nobody works in it, so what a
//! reader reads stays as it is while the work goes on (ADR-41).

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::event::CommitId;
use crate::files::{FileError, make_folder, resolve_folder};
use crate::git_queries::{list_worktrees, read_worktree_status};
use crate::programs::{Git, GitQueryError, ProgramExecutionError, escape_control_characters};
use crate::slug::Slug;

/// Why there is no reader worktree for a commit.
#[derive(Debug)]
pub enum ReaderWorktreeError {
    /// git did not make the worktree.
    Git(ProgramExecutionError),
    /// git did not say which worktrees there are or what one of them holds.
    Query(GitQueryError),
    /// The folder of the worktrees could not be made or resolved.
    File(FileError),
    /// The reader worktree `worktree` is there, and its files are not those of its
    /// commit.
    UncommittedChanges {
        worktree: PathBuf,
        files: Vec<String>,
    },
}

impl fmt::Display for ReaderWorktreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(e) => e.fmt(f),
            Self::Query(e) => e.fmt(f),
            Self::File(e) => e.fmt(f),
            Self::UncommittedChanges { worktree, files } => {
                let path = worktree.display().to_string();
                let quoted =
                    shlex::try_quote(&path).expect("the path of a folder holds no NUL byte");
                // git locks a worktree while it writes the files, and the lock
                // stays where the call is killed. Only a second `--force` removes
                // a locked one.
                write!(
                    f,
                    "the reader worktree {} does not hold the files of its commit: {}. If nobody needs these changes, remove it with `git worktree remove --force --force {}` and run this command again",
                    escape_control_characters(&path),
                    escape_control_characters(&files.join(", ")),
                    escape_control_characters(&quoted)
                )
            }
        }
    }
}

impl Error for ReaderWorktreeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::Query(e) => Some(e),
            Self::File(e) => Some(e),
            Self::UncommittedChanges { .. } => None,
        }
    }
}

/// Returns the path of the worktree in which readers read `work_item` at
/// `commit`, as `page-cursor@9e01d4a`.
fn reader_worktree_path(worktrees: &Path, work_item: &Slug, commit: &CommitId) -> PathBuf {
    // A slug holds no `@`, so no worktree of a work item has such a name.
    worktrees.join(format!("{work_item}@{}", commit.abbreviated()))
}

/// Makes the reader worktree of `work_item` at `commit` in the folder `worktrees`,
/// or finds the one that is there, and returns its path. The caller holds the lock
/// of the work item. Fails with `UncommittedChanges` where the one that is there
/// holds other files than its commit.
pub fn make_reader_worktree(
    git: &Git,
    main_worktree: &Path,
    worktrees: &Path,
    work_item: &Slug,
    commit: &CommitId,
) -> Result<PathBuf, ReaderWorktreeError> {
    make_folder(worktrees).map_err(ReaderWorktreeError::File)?;
    // git lists resolved paths, and the data folder can be reached through a
    // link, as below `/tmp` on macOS. Without this the reader worktree that is
    // there would not be found.
    let worktrees = resolve_folder(worktrees).map_err(ReaderWorktreeError::File)?;
    let path = reader_worktree_path(Path::new(worktrees.as_str()), work_item, commit);

    // A call that broke off can leave a reader worktree without a task, and it is
    // used as it is.
    let is_there = list_worktrees(git, main_worktree)
        .map_err(ReaderWorktreeError::Query)?
        .iter()
        .any(|w| w.path == path && w.head == *commit);
    if is_there {
        let status = read_worktree_status(git, &path).map_err(ReaderWorktreeError::Query)?;
        // A call that was killed while git wrote the files leaves only a part of
        // them, and a reader would take the others for deleted.
        return if status.uncommitted_files.is_empty() {
            Ok(path)
        } else {
            Err(ReaderWorktreeError::UncommittedChanges {
                worktree: path,
                files: status.uncommitted_files,
            })
        };
    }

    let path_text = path.display().to_string();
    let arguments = [
        "worktree",
        "add",
        "--quiet",
        // git refuses a path whose folder somebody removed by hand, because it
        // still lists a worktree there. With this option it makes the worktree,
        // and it still refuses a folder that is there.
        "--force",
        // A branch can be checked out in one worktree only, and that of the work
        // item has it.
        "--detach",
        &path_text,
        commit.as_str(),
    ];
    git.run(main_worktree, &arguments)
        .map_err(ReaderWorktreeError::Git)?;
    Ok(path)
}
