//! Reads of commits and diffs through git. None of them changes the
//! repository.

use std::path::Path;

use crate::event::CommitId;
use crate::programs::{Git, GitQueryError, ProgramExecutionError};

#[cfg(test)]
mod tests;

/// The exit status of a query that git understood and whose answer is that
/// there is no such commit. Another failure has another status.
const NO_SUCH_COMMIT: i32 = 1;

/// Runs a query of git that prints the id of one commit, or ends with
/// `NO_SUCH_COMMIT`.
fn read_commit_id(
    git: &Git,
    folder: &Path,
    arguments: &[&str],
) -> Result<Option<CommitId>, GitQueryError> {
    match git.read_text(folder, arguments) {
        Ok(text) => CommitId::try_from(text)
            .map(Some)
            .map_err(|e| GitQueryError::unexpected_output(folder, arguments, &e.text)),
        Err(GitQueryError::Git(ProgramExecutionError::UnsuccessfulExit { status, .. }))
            if status.code() == Some(NO_SUCH_COMMIT) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Returns the commit that `revision` names in the repository of `folder`, or
/// `None` where it names none, or one whose object is gone.
pub fn find_commit(
    git: &Git,
    folder: &Path,
    revision: &str,
) -> Result<Option<CommitId>, GitQueryError> {
    let commit = format!("{revision}^{{commit}}");
    // With `--quiet` git exits with 1 and no message for a name that does not
    // exist, and with 128 for a failure.
    let arguments = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &commit,
    ];
    read_commit_id(git, folder, &arguments)
}

/// Returns the newest commit that both `a` and `b` hold, or `None` where they
/// share none.
pub fn find_merge_base(
    git: &Git,
    folder: &Path,
    a: &CommitId,
    b: &CommitId,
) -> Result<Option<CommitId>, GitQueryError> {
    read_commit_id(git, folder, &["merge-base", a.as_str(), b.as_str()])
}

/// Splits what git printed with `-z`, where a zero byte ends each field.
fn split_fields(output: &str) -> impl Iterator<Item = &str> {
    output.split_terminator('\0')
}

/// Lists the paths of the files at `commit`, relative to the top folder.
pub fn list_files_at_commit(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
) -> Result<Vec<String>, GitQueryError> {
    let arguments = [
        "ls-tree",
        "-r",
        "--name-only",
        // Without it git quotes a path with a letter beyond ASCII.
        "-z",
        // Without it git lists only the part below `folder`.
        "--full-tree",
        commit.as_str(),
    ];
    let output = git.read_text(folder, &arguments)?;
    Ok(split_fields(&output).map(str::to_owned).collect())
}

/// A file that differs between two commits. Each path is relative to the top
/// folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangedFile {
    Added {
        path: String,
    },
    Deleted {
        path: String,
    },
    /// Its text or its mode differs, or its type, such as a file that became a
    /// link, for which git has the letter T.
    Modified {
        path: String,
    },
    Renamed {
        old_path: String,
        path: String,
    },
}

/// Reads the next changed file from `fields`, which start with the letter of a
/// status. Returns `None` for a status that katai does not know and where a
/// path is missing.
fn parse_changed_file<'a>(
    status: &str,
    fields: &mut impl Iterator<Item = &'a str>,
) -> Option<ChangedFile> {
    let path = fields.next()?.to_owned();
    match status.chars().next()? {
        'A' => Some(ChangedFile::Added { path }),
        'D' => Some(ChangedFile::Deleted { path }),
        'M' | 'T' => Some(ChangedFile::Modified { path }),
        // A rename has two paths, and every other status has one. A number
        // after the letter says how alike the two files are.
        'R' => Some(ChangedFile::Renamed {
            old_path: path,
            path: fields.next()?.to_owned(),
        }),
        _ => None,
    }
}

/// Lists the files that differ between `from` and `to`, in the order of git. A
/// renamed file is one entry with both paths.
pub fn list_changed_files(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &CommitId,
) -> Result<Vec<ChangedFile>, GitQueryError> {
    let arguments = [
        "diff",
        "--name-status",
        // Without it git quotes a path with a letter beyond ASCII.
        "-z",
        // The owner's settings can turn renames off or copies on, and this
        // option settles both.
        "--find-renames",
        from.as_str(),
        to.as_str(),
    ];
    let output = git.read_text(folder, &arguments)?;
    let mut fields = split_fields(&output);
    let mut files = Vec::new();
    while let Some(status) = fields.next() {
        let file = parse_changed_file(status, &mut fields)
            .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, &output))?;
        files.push(file);
    }
    Ok(files)
}

/// Returns the diff from `from` to `to` as text, with renames found. Bytes that
/// are no UTF-8 are replaced.
pub fn read_diff(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &CommitId,
) -> Result<String, GitQueryError> {
    let arguments = [
        // git otherwise writes a letter beyond ASCII in a path as an escape.
        "-c",
        "core.quotePath=false",
        "diff",
        // The owner's own settings of git can replace the diff by the output of
        // another program, and color it.
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--find-renames",
        from.as_str(),
        to.as_str(),
    ];
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
