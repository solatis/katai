//! The worktrees in which the readers of a change read: how katai makes one, and
//! when it removes one. Such a worktree is at one commit and on no branch, and
//! nobody works in it, so what a reader reads stays as it is while the work goes on
//! (ADR-41).

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::checks::CheckTask;
use crate::commit_id::CommitId;
use crate::files::{FileError, make_folder, resolve_folder};
use crate::git_queries::{Worktree, list_worktrees, read_worktree_status};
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

    // The reader worktree can be there from an earlier call at the same commit, or from
    // one that broke off before it wrote a task, which is the file that tells a reader
    // what to check. The path has only seven digits of the commit. Where another commit
    // with the same digits has the path, git refuses below to make a second worktree
    // there.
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

/// Finds the reader worktrees of `work_item` in which nobody reads any more, because
/// each of their tasks has an answer, and returns their paths. `all` are the worktrees
/// of the repository. `worktrees` is the folder in which the reader worktrees lie, as a
/// resolved path, because git lists such paths. `tasks` are all tasks of `work_item`.
/// The caller holds the lock of the work item, and has written its own tasks.
pub fn find_unused_reader_worktrees(
    all: &[Worktree],
    worktrees: &Path,
    work_item: &Slug,
    tasks: &[CheckTask],
) -> Vec<PathBuf> {
    // A worktree without a task is of a call that broke off. No call is about to use
    // it, because that call would hold the lock.
    let is_unused = |w: &&Worktree| {
        w.path == reader_worktree_path(worktrees, work_item, &w.head)
            && tasks
                .iter()
                .filter(|t| t.header.commit == w.head)
                .all(|t| t.answer.is_some())
    };
    all.iter()
        .filter(is_unused)
        .map(|w| w.path.clone())
        .collect()
}

/// Has git remove `worktrees`, and returns the ones that git kept, each with its
/// reason.
pub fn remove_reader_worktrees(
    git: &Git,
    main_worktree: &Path,
    worktrees: &[PathBuf],
) -> Vec<(PathBuf, ProgramExecutionError)> {
    let remove = |path: &PathBuf| {
        let path_text = path.display().to_string();
        // git refuses to remove one in which somebody left a file. The file may be
        // somebody's, so there is no `--force`, and the other ones still go.
        git.run(main_worktree, &["worktree", "remove", &path_text])
            .err()
            .map(|e| (path.clone(), e))
    };
    worktrees.iter().filter_map(remove).collect()
}
