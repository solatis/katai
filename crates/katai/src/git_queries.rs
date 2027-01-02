//! Reads of commits, diffs and worktrees through git. None of them changes a
//! branch, a worktree or a setting of the repository.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::commit_id::CommitId;
use crate::programs::{Git, GitQueryError, ProgramExecutionError};
use crate::repository_location::{
    ORIGIN_BRANCH_PREFIX, WORKTREE_LIST_ARGUMENTS, parse_worktree_list, read_worktree_list,
};
use crate::repository_state::BranchName;
use crate::typed_key::TextSerializable as _;

#[cfg(test)]
pub(crate) mod tests;

/// The exit status of a query that git understood and whose answer is that
/// there is no such commit. Another failure has another status.
const NO_SUCH_COMMIT: i32 = 1;
/// The exit status of a search of git that found no line. Another failure has another
/// status.
const NO_MATCHING_LINE: i32 = 1;
/// The exit status of a comparison of two files that differ.
const FILES_DIFFER: i32 = 1;
/// The exit status of a merge of two commits that conflict. Another failure has another status.
const MERGE_CONFLICTS: i32 = 1;
/// The start of the full reference of a local branch.
const LOCAL_BRANCH_PREFIX: &str = "refs/heads/";

/// The options that each diff of git gets. The owner's own settings of git can otherwise
/// replace the diff by the output of another program, and color it.
const PLAIN_DIFF_OPTIONS: [&str; 3] = ["--no-ext-diff", "--no-textconv", "--no-color"];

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

/// Says whether git still has the commit `commit`. Some time after a rebase it removes
/// those that no branch has any more.
pub fn has_commit(git: &Git, folder: &Path, commit: &CommitId) -> Result<bool, GitQueryError> {
    find_commit(git, folder, commit.as_str()).map(|c| c.is_some())
}

/// Returns the full name that git has for the branch `name` of `origin`.
pub fn origin_branch_reference(name: &BranchName) -> String {
    format!("{ORIGIN_BRANCH_PREFIX}{}", name.to_text())
}

/// Returns the full name that git has for the local branch `name`.
pub fn local_branch_reference(name: &BranchName) -> String {
    format!("{LOCAL_BRANCH_PREFIX}{}", name.to_text())
}

/// Returns the refspec by which a fetch moves `origin/<name>` to the branch `name` of `origin`.
pub fn compose_fetch_refspec(name: &BranchName) -> String {
    // On the remote the branch has the full name that a local one has here.
    let source = local_branch_reference(name);
    let target = origin_branch_reference(name);
    // With the `+`, git moves the target also where the branch of `origin` was rewritten.
    format!("+{source}:{target}")
}

/// Returns the words after `git -C <folder>` that fetch the branch `name` of `origin`. The
/// start and the push of a work item run them, and the list of the work items prints them.
pub fn compose_fetch_arguments(name: &BranchName) -> [String; 3] {
    // A clone of a single branch fetches the commits of another one and leaves its
    // `origin/<name>` where it was, unless the call names the whole target.
    ["fetch", "origin", &compose_fetch_refspec(name)].map(str::to_owned)
}

/// Returns the name by which a command line of git takes the branch `reference`, as
/// `origin/main` for `refs/remotes/origin/main`.
pub fn shorten_reference(reference: &str) -> String {
    if let Some(name) = reference.strip_prefix(ORIGIN_BRANCH_PREFIX) {
        return format!("origin/{name}");
    }
    let name = reference.strip_prefix(LOCAL_BRANCH_PREFIX);
    name.unwrap_or(reference).to_owned()
}

/// Returns the commit of the branch `name` of `origin` as of the last fetch, or
/// `None` where `origin` has no such branch.
pub fn find_origin_branch_commit(
    git: &Git,
    folder: &Path,
    name: &BranchName,
) -> Result<Option<CommitId>, GitQueryError> {
    find_commit(git, folder, &origin_branch_reference(name))
}

/// Returns the commit of the local branch `name`, or `None` where there is no
/// such branch.
pub fn find_local_branch_commit(
    git: &Git,
    folder: &Path,
    name: &BranchName,
) -> Result<Option<CommitId>, GitQueryError> {
    find_commit(git, folder, &local_branch_reference(name))
}

/// The branch that the whole unit goes into, such as `main`, and its commit. The
/// plan of a work item can name another base in its header, which is the branch of a
/// work item of the same unit that has to be merged first.
#[derive(Clone)]
pub struct WorkUnitBaseBranch {
    pub name: BranchName,
    /// The full name of the branch of `origin`, or of the local branch where the remote
    /// has none. git keeps its record of the commits at which a branch once was, the reflog,
    /// under this name, and `find_fork_point` reads that record.
    pub reference: String,
    /// The commit of `reference`.
    pub commit: CommitId,
}

/// Returns the newest commit that both `a` and `b` hold, or `None` where they
/// share none. Where there are several, as after each was merged into the other, it
/// is one of them, and git does not say which. A diff from it to `b` can then also
/// have changes that `a` holds already.
pub fn find_merge_base(
    git: &Git,
    folder: &Path,
    a: &CommitId,
    b: &CommitId,
) -> Result<Option<CommitId>, GitQueryError> {
    read_commit_id(git, folder, &["merge-base", a.as_str(), b.as_str()])
}

/// Returns the commit at which the history of `commit` left the branch `reference`, also
/// where that branch was rewritten since. It is the latest commit of that history that the
/// branch once pointed to. `reference` is the full name of a branch that exists. Returns
/// `None` where git's record of where the branch pointed, its reflog, does not have that
/// commit.
pub fn find_fork_point(
    git: &Git,
    folder: &Path,
    reference: &str,
    commit: &CommitId,
) -> Result<Option<CommitId>, GitQueryError> {
    let arguments = ["merge-base", "--fork-point", reference, commit.as_str()];
    read_commit_id(git, folder, &arguments)
}

/// Reads the reflog of the branch `reference`, git's record of what moved the branch, the latest
/// first: the commit that each action left the branch on, and the action. `reference` is the
/// full name of a branch that exists.
fn read_reflog(
    git: &Git,
    folder: &Path,
    reference: &str,
) -> Result<Vec<(CommitId, String)>, GitQueryError> {
    let arguments = ["reflog", "show", "--format=%H %gs", reference];
    let output = git.read_text(folder, &arguments)?;
    output
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(id, action)| {
            let commit = CommitId::try_from(id.to_owned())
                .map_err(|e| GitQueryError::unexpected_output(folder, &arguments, &e.text))?;
            Ok((commit, action.to_owned()))
        })
        .collect()
}

/// What stands in the action of a finished rebase, as in
/// `rebase (finish): refs/heads/cursor onto 9e01d4a...`.
const FINISHED_REBASE_KEY: &str = "(finish): ";

/// Says whether the action `action` of git made the commit `commit` that it left a branch on,
/// as `commit: read the cursor` and a finished rebase do. Other actions put a branch on a
/// commit that was there before.
fn makes_commit(action: &str, commit: &CommitId) -> bool {
    // A rebase of a branch without a commit of its own ends on the commit that it goes onto.
    let is_rebase = action.contains(FINISHED_REBASE_KEY) && !action.ends_with(commit.as_str());
    // A merge that only moves the branch forward says `Fast-forward` in this place.
    let is_merge = action.contains(": Merge made by ");
    let makers = ["commit", "cherry-pick", "revert", "am: "];
    is_rebase || is_merge || makers.iter().any(|maker| action.starts_with(maker))
}

/// Lists the commits that were made on the branch `reference`, the latest first, by git's
/// record of what moved the branch. `reference` is the full name of a branch that exists. A
/// commit is missing where git lost that part of the record, and where it was made without a
/// branch and the branch was put on it later. Of the commits that one rebase made only the
/// last is there.
pub fn list_commits_made_on_branch(
    git: &Git,
    folder: &Path,
    reference: &str,
) -> Result<Vec<CommitId>, GitQueryError> {
    let record = read_reflog(git, folder, reference)?;
    Ok(record
        .into_iter()
        .filter(|(commit, action)| makes_commit(action, commit))
        .map(|(commit, _)| commit)
        .collect())
}

/// Lists the commits that the rebases of the branch `reference` put on their new base, by
/// git's record of what moved the branch. It has all commits of each rebase, and so also those
/// of another branch that a rebase carried along.
pub fn list_rebased_commits(
    git: &Git,
    folder: &Path,
    reference: &str,
) -> Result<Vec<CommitId>, GitQueryError> {
    let mut rebased = Vec::new();
    for (commit, action) in read_reflog(git, folder, reference)? {
        let Some((_, onto)) = action.rsplit_once(" onto ") else {
            continue;
        };
        if !action.contains(FINISHED_REBASE_KEY) {
            continue;
        }
        // The record keeps `commit` alive and not the base, which git can have removed.
        if let Some(onto) = find_commit(git, folder, onto)? {
            let of_rebase = list_commits(git, folder, &commit, &onto)?;
            rebased.extend(of_rebase.into_iter().map(|c| c.id));
        }
    }
    Ok(rebased)
}

/// Says whether `descendant` is `ancestor` or has it in its history.
pub fn is_ancestor(
    git: &Git,
    folder: &Path,
    ancestor: &CommitId,
    descendant: &CommitId,
) -> Result<bool, GitQueryError> {
    let base = find_merge_base(git, folder, ancestor, descendant)?;
    Ok(base.as_ref() == Some(ancestor))
}

/// Says whether git finds a conflict where it merges `a` and `b`. It changes no branch and no
/// worktree, and leaves the merged files in git's store, which git cleans up later. A git
/// before 2.38 cannot answer, which is an error.
pub fn has_merge_conflict(
    git: &Git,
    folder: &Path,
    a: &CommitId,
    b: &CommitId,
) -> Result<bool, GitQueryError> {
    let arguments = [
        "merge-tree",
        "--write-tree",
        "--no-messages",
        a.as_str(),
        b.as_str(),
    ];
    match git.run(folder, &arguments) {
        Ok(_) => Ok(false),
        Err(ProgramExecutionError::UnsuccessfulExit { status, .. })
            if status.code() == Some(MERGE_CONFLICTS) =>
        {
            Ok(true)
        }
        Err(e) => Err(GitQueryError::Git(e)),
    }
}

/// A commit of the repository.
pub struct Commit {
    pub id: CommitId,
    pub is_merge: bool,
}

/// Lists the commits that `to` has in its history, `to` among them, and `without` has not,
/// the oldest first.
pub fn list_commits(
    git: &Git,
    folder: &Path,
    to: &CommitId,
    without: &CommitId,
) -> Result<Vec<Commit>, GitQueryError> {
    let excluded = format!("^{}", without.as_str());
    let arguments = ["rev-list", "--reverse", "--parents", to.as_str(), &excluded];
    let output = git.read_text(folder, &arguments)?;
    output
        .lines()
        .map(|line| {
            let mut ids = line.split(' ').map(str::to_owned);
            let id = CommitId::try_from(ids.next().unwrap_or_default())
                .map_err(|e| GitQueryError::unexpected_output(folder, &arguments, &e.text))?;
            // The rest of the line is the parents.
            let is_merge = ids.count() > 1;
            Ok(Commit { id, is_merge })
        })
        .collect()
}

/// How many commits one run of git gets by their ids. Windows takes no command line of more
/// than 32767 characters, and an id has 40 or 64.
const COMMITS_PER_RUN: usize = 400;

/// Lists the commits that `to` has in its history and that the branch `reference` neither has
/// nor ever had, the oldest first. What it had before is known from its reflog, git's record of
/// the commits to which it pointed. `reference` is the full name of a branch that exists, and
/// `head` is its commit. Where git lost that record, only the commits that the branch has now
/// count as its own.
pub fn list_commits_never_on_branch(
    git: &Git,
    folder: &Path,
    reference: &str,
    head: &CommitId,
    to: &CommitId,
) -> Result<Vec<CommitId>, GitQueryError> {
    let mut unknown: Vec<CommitId> = list_commits(git, folder, to, head)?
        .into_iter()
        .map(|c| c.id)
        .collect();
    if unknown.is_empty() {
        return Ok(unknown);
    }
    // Each entry of the record has the commit before the move of the branch and the one after
    // it. `git reflog` prints only the one after, so the first commit of all is missing there.
    // The search for the fork point reads both. It returns the latest commit of the history of
    // `to` that the branch once pointed to.
    let fork_point = find_fork_point(git, folder, reference, to)?;
    let record: BTreeSet<String> = read_reflog(git, folder, reference)?
        .into_iter()
        .map(|(commit, _)| commit)
        .chain(fork_point)
        .map(|commit| format!("^{}", commit.as_str()))
        .collect();
    let record: Vec<String> = record.into_iter().collect();
    // Each run leaves out the history of some commits of the record. A commit that every run
    // still lists is in the history of none of them.
    for excluded in record.chunks(COMMITS_PER_RUN) {
        let arguments: Vec<&str> = ["rev-list", to.as_str()]
            .into_iter()
            .chain(excluded.iter().map(String::as_str))
            .collect();
        let output = git.read_text(folder, &arguments)?;
        let left: BTreeSet<&str> = output.lines().collect();
        unknown.retain(|c| left.contains(c.as_str()));
    }
    Ok(unknown)
}

/// Counts the commits that `to` has in its history, `to` among them, and `without` has
/// not. Where `without` is `None` it counts all of them.
pub fn count_commits(
    git: &Git,
    folder: &Path,
    to: &CommitId,
    without: Option<&CommitId>,
) -> Result<u64, GitQueryError> {
    let excluded = without.map(|c| format!("^{}", c.as_str()));
    let arguments: Vec<&str> = ["rev-list", "--count", to.as_str()]
        .into_iter()
        .chain(excluded.as_deref())
        .collect();
    let output = git.read_text(folder, &arguments)?;
    output
        .parse()
        .map_err(|_| GitQueryError::unexpected_output(folder, &arguments, &output))
}

/// Returns when `commit` was made. A rebase makes its commits anew, so it is the time of the
/// rebase for them.
pub fn read_commit_time(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
) -> Result<Timestamp, GitQueryError> {
    let arguments = ["log", "--max-count=1", "--format=%ct", commit.as_str()];
    let output = git.read_text(folder, &arguments)?;
    let seconds = output.parse().ok();
    seconds
        .and_then(|s| Timestamp::from_second(s).ok())
        .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, &output))
}

/// Splits what git printed with `-z`, where a zero byte ends each field.
fn split_fields(output: &str) -> impl Iterator<Item = &str> {
    output.split_terminator('\0')
}

/// Lists what is on the disk in `folder` and below it, without what git ignores. `sets` says
/// which part. `--cached` is what git tracks, and `--others` is the rest. Most of it is files.
/// git also lists a submodule, a link to a folder and a repository inside this one. Each path
/// is relative to `folder`.
fn list_entries_on_disk(
    git: &Git,
    folder: &Path,
    sets: &[&str],
) -> Result<Vec<String>, GitQueryError> {
    let arguments: Vec<&str> = [
        "ls-files",
        // Without it git quotes a path with a letter beyond ASCII.
        "-z",
        "--exclude-standard",
        // During a merge git otherwise lists a file with a conflict once for each side.
        "--deduplicate",
    ]
    .into_iter()
    .chain(sets.iter().copied())
    .collect();
    let output = git.read_text(folder, &arguments)?;
    Ok(split_fields(&output)
        // git also lists a file that was deleted and not yet staged.
        .filter(|path| folder.join(path).exists())
        .map(str::to_owned)
        .collect())
}

/// Lists what git tracks or would add in `folder` and below it, without what is gone from the
/// disk. A submodule, a link to a folder and a repository inside this one are one path each.
/// Each path is relative to `folder`.
pub fn list_working_tree_entries(git: &Git, folder: &Path) -> Result<Vec<String>, GitQueryError> {
    list_entries_on_disk(git, folder, &["--cached", "--others"])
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

/// Returns the bytes of the file `path` at `commit`, or `None` where the commit has no file
/// there. `path` is relative to the top folder.
pub fn read_file_at_commit(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
    path: &str,
) -> Result<Option<Vec<u8>>, GitQueryError> {
    // `git show` exits with 128 for a path that is not there and for every other failure,
    // so we ask first whether the path is there.
    let arguments = ["ls-tree", "-z", "--full-tree", commit.as_str(), "--", path];
    let output = git.read_text(folder, &arguments)?;
    let Some(entry) = split_fields(&output).next() else {
        return Ok(None);
    };
    // An entry is `100644 blob <id>`, a tab and the path.
    let mut fields = entry.split([' ', '\t']);
    let (Some(mode), Some(_type), Some(id)) = (fields.next(), fields.next(), fields.next()) else {
        return Err(GitQueryError::unexpected_output(
            folder, &arguments, &output,
        ));
    };
    // A folder, a submodule and a link have an entry too, each with a mode of its own.
    if !mode.starts_with("100") {
        return Ok(None);
    }
    git.run(folder, &["cat-file", "blob", id])
        .map(Some)
        .map_err(GitQueryError::Git)
}

/// Returns for each line that the file `path` has at `to` and had not at `from` the commit
/// that wrote it. A line that was written before is left out. The commit `to` has to have
/// the file.
pub fn list_line_commits(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &CommitId,
    path: &str,
) -> Result<Vec<CommitId>, GitQueryError> {
    let range = format!("{}..{}", from.as_str(), to.as_str());
    let arguments = [
        // The owner's settings can name commits that git passes over, and a line of such a
        // commit would count for an older one.
        "-c",
        "blame.ignoreRevsFile=",
        "blame",
        "--line-porcelain",
        "--no-textconv",
        &range,
        "--",
        path,
    ];
    // The lines of the file can have any encoding.
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    let output = String::from_utf8_lossy(&bytes);
    let mut commits = Vec::new();
    // Each line of the file has a block. It starts with the commit, and ends with the line
    // itself after a tab. Only a line that was there at `from` has the word `boundary`. The
    // empty text after the last line feed starts a block that never ends, so it adds nothing.
    let mut block: Option<(&str, bool)> = None;
    for line in output.split('\n') {
        match &mut block {
            None => block = line.split(' ').next().map(|id| (id, false)),
            Some((_, is_older)) if line == "boundary" => *is_older = true,
            Some((id, is_older)) if line.starts_with('\t') => {
                if !*is_older {
                    let commit = CommitId::try_from((*id).to_owned()).map_err(|e| {
                        GitQueryError::unexpected_output(folder, &arguments, &e.text)
                    })?;
                    commits.push(commit);
                }
                block = None;
            }
            Some(_) => {}
        }
    }
    Ok(commits)
}

/// What a commit is compared with.
pub enum DiffTarget {
    Commit(CommitId),
    /// The files on the disk, with the new ones that git does not ignore.
    WorkingTree,
}

/// A file that differs between a commit and what it is compared with. Each path is relative
/// to the top folder.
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

impl ChangedFile {
    /// Returns each path that the file has or had: two for a renamed file, and one for any
    /// other.
    pub fn into_paths(self) -> Vec<String> {
        match self {
            Self::Added { path } | Self::Deleted { path } | Self::Modified { path } => vec![path],
            Self::Renamed { old_path, path } => vec![old_path, path],
        }
    }
}

/// Reads the changed file that has the status `status`, such as `M` or `R087`, and
/// takes its path or its two paths from `fields`. Returns `None` for a status that
/// katai does not know and where a path is missing.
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

/// Lists the files that differ between `from` and `to`, in the order of git. A renamed file is
/// one entry with both paths. In the working tree that holds only once git knows the new path,
/// and before that the file is one that was deleted and one that was added. `folder` is the top
/// folder of a worktree.
pub fn list_changed_files(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &DiffTarget,
) -> Result<Vec<ChangedFile>, GitQueryError> {
    let to = match to {
        DiffTarget::Commit(c) => Some(c.as_str()),
        DiffTarget::WorkingTree => None,
    };
    let arguments: Vec<&str> = [
        "diff",
        "--name-status",
        // Without it git quotes a path with a letter beyond ASCII.
        "-z",
        // The owner's settings can turn renames off or copies on, and this
        // option settles both.
        "--find-renames",
        from.as_str(),
    ]
    .into_iter()
    .chain(to)
    .collect();
    let output = git.read_text(folder, &arguments)?;
    let mut fields = split_fields(&output);
    let mut files = Vec::new();
    while let Some(status) = fields.next() {
        let file = parse_changed_file(status, &mut fields)
            .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, &output))?;
        files.push(file);
    }
    if to.is_none() {
        // The diff has no file that was never added to git. git lists a repository inside this
        // one among them, which is no file.
        let untracked = list_entries_on_disk(git, folder, &["--others"])?;
        let added = untracked
            .into_iter()
            .filter(|path| folder.join(path).is_file())
            .map(|path| ChangedFile::Added { path });
        files.extend(added);
    }
    Ok(files)
}

/// The lines of a file on the disk that differ from those of a commit.
#[derive(Debug, Default)]
pub struct ChangedLines {
    /// The added and the rewritten lines of the file, from 1.
    pub added: Vec<Range<usize>>,
    /// The text of each line that is gone, with the line of the file before which it stood.
    pub removed: Vec<(usize, String)>,
}

/// Reads a hunk header, as `@@ -3,2 +4 @@`. Returns how many lines it takes out, the line at
/// which it puts others in, and how many those are. A count of one is left out.
fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize)> {
    let ranges = line.strip_prefix("@@ -")?;
    let (old, rest) = ranges.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let parse_range = |range: &str| {
        let (start, count) = range.split_once(',').unwrap_or((range, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let (_, removed): (usize, usize) = parse_range(old)?;
    let (start, added) = parse_range(new)?;
    Some((removed, start, added))
}

/// Reads which lines of the file `path` on the disk differ from those that it had at
/// `commit`, where its path was `old_path`. `folder` is the top folder of the worktree.
pub fn read_changed_lines(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
    old_path: &str,
    path: &str,
) -> Result<ChangedLines, GitQueryError> {
    let arguments: Vec<&str> = [
        // git otherwise takes a `*` in a path for any text.
        "--literal-pathspecs",
        "diff",
        "--find-renames",
        // Without the unchanged lines around it, the header of each hunk gives the changed
        // lines themselves. The owner's settings can join two hunks over the lines between.
        "-U0",
        "--inter-hunk-context=0",
        // A file that git takes for binary otherwise has no lines.
        "--text",
    ]
    .into_iter()
    .chain(PLAIN_DIFF_OPTIONS)
    .chain([commit.as_str(), "--", old_path, path])
    .collect();
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    // A replaced byte moves no line, so bytes that are no UTF-8 are replaced.
    let output = String::from_utf8_lossy(&bytes);

    let mut changed = ChangedLines::default();
    let mut lines = output.lines();
    while let Some(line) = lines.next() {
        let Some((removed, start, added)) = parse_hunk_header(line) else {
            continue;
        };
        // Where a hunk adds nothing, git names the line above it.
        let at = if added == 0 { start + 1 } else { start };
        // A hunk lists the lines that it takes out first, each behind a `-`.
        let gone = lines.by_ref().take(removed);
        changed
            .removed
            .extend(gone.map(|l| (at, l[1..].to_owned())));
        if added > 0 {
            changed.added.push(start..start + added);
        }
    }
    Ok(changed)
}

/// Returns the diff from `from` to `to` as text, with renames found. Bytes that
/// are no UTF-8 are replaced, because a changed file can have any encoding and the
/// diff is only for reading.
pub fn read_diff(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &CommitId,
) -> Result<String, GitQueryError> {
    read_diff_of_paths(git, folder, from, to, &[])
}

/// Returns the diff as `read_diff` does, of the files at `paths` alone. `folder` is the top
/// folder of a worktree. An empty list of paths means every file.
fn read_diff_of_paths(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &CommitId,
    paths: &[String],
) -> Result<String, GitQueryError> {
    let arguments: Vec<&str> = [
        // git otherwise takes a `*` in a path for any text.
        "--literal-pathspecs",
        // git otherwise writes a letter beyond ASCII in a path as an escape.
        "-c",
        "core.quotePath=false",
        "diff",
        "--find-renames",
    ]
    .into_iter()
    .chain(PLAIN_DIFF_OPTIONS)
    .chain([from.as_str(), to.as_str(), "--"])
    .chain(paths.iter().map(String::as_str))
    .collect();
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// How many files one run of git gets by their paths. Windows takes no command line of more
/// than 32767 characters. With two paths for each file this leaves room for paths of about
/// 300 characters.
const FILES_PER_RUN: usize = 50;

/// Returns the diff as `read_diff` does, of those files alone that changed and have or had
/// one of `paths`. `folder` is the top folder of a worktree.
pub fn read_diff_of_files(
    git: &Git,
    folder: &Path,
    from: &CommitId,
    to: &CommitId,
    paths: &BTreeSet<String>,
) -> Result<String, GitQueryError> {
    // git finds a rename only where it gets both paths of the file. With one of them it shows
    // the whole file as added or as deleted.
    let target = DiffTarget::Commit(to.clone());
    let files: Vec<Vec<String>> = list_changed_files(git, folder, from, &target)?
        .into_iter()
        .map(ChangedFile::into_paths)
        .filter(|of_file| of_file.iter().any(|path| paths.contains(path)))
        .collect();
    files
        .chunks(FILES_PER_RUN)
        .map(|chunk| read_diff_of_paths(git, folder, from, to, &chunk.concat()))
        .collect()
}

/// Returns git's comparison of the commits after `old.0` up to `old.1` with those after
/// `new.0` up to `new.1`, which pairs each commit with the one that it became in a rebase.
pub fn read_range_diff(
    git: &Git,
    folder: &Path,
    old: (&CommitId, &CommitId),
    new: (&CommitId, &CommitId),
) -> Result<String, GitQueryError> {
    let [old, new] = [old, new].map(|(from, to)| format!("{}..{}", from.as_str(), to.as_str()));
    let arguments: Vec<&str> = ["-c", "core.quotePath=false", "range-diff"]
        .into_iter()
        .chain(PLAIN_DIFF_OPTIONS)
        .chain([old.as_str(), new.as_str()])
        .collect();
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Returns the diff from the file `old` to the file `new`, which no repository has to have.
/// It is empty where they are equal. Where `old` is `None`, each line counts as added.
/// Bytes that are no UTF-8 are replaced, as in `read_diff`. git runs in `folder`.
pub fn read_file_diff(
    git: &Git,
    folder: &Path,
    old: Option<&Path>,
    new: &Path,
) -> Result<String, GitQueryError> {
    let path_text = |path: &Path| path.display().to_string();
    // git knows this name for an empty file on every system.
    let old = old.map_or_else(|| "/dev/null".to_owned(), path_text);
    let new = path_text(new);
    let arguments: Vec<&str> = ["diff", "--no-index"]
        .into_iter()
        .chain(PLAIN_DIFF_OPTIONS)
        .chain(["--", &old, &new])
        .collect();
    let bytes = match git.run(folder, &arguments) {
        Ok(bytes) => bytes,
        // git also exits with this status where it cannot open one of the files, and then
        // it prints no diff.
        Err(ProgramExecutionError::UnsuccessfulExit { status, stdout, .. })
            if status.code() == Some(FILES_DIFFER) && !stdout.is_empty() =>
        {
            stdout.into_vec()
        }
        Err(e) => return Err(GitQueryError::Git(e)),
    };
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The message of a commit and its diff, as text for a reader.
pub struct CommitText {
    pub message: String,
    pub diff: String,
}

/// Returns the message and the diff of `commit`, with renames found. Bytes that are no
/// UTF-8 are replaced, as in `read_diff`.
pub fn read_commit_text(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
) -> Result<CommitText, GitQueryError> {
    let arguments: Vec<&str> = [
        // git otherwise writes a letter beyond ASCII in a path as an escape.
        "-c",
        "core.quotePath=false",
        "show",
        // The zero byte ends the message, which has none itself. The diff comes after it, so
        // a zero byte in the diff does not matter.
        "--format=%B%x00",
        "--patch",
        "--no-show-signature",
        "--find-renames",
    ]
    .into_iter()
    .chain(PLAIN_DIFF_OPTIONS)
    .chain([commit.as_str()])
    .collect();
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    let output = String::from_utf8_lossy(&bytes);
    let (message, diff) = output
        .split_once('\0')
        .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, &output))?;
    Ok(CommitText {
        message: message.trim_end().to_owned(),
        // git puts an empty line between the message and the diff.
        diff: diff.trim_start_matches('\n').to_owned(),
    })
}

/// A line of a file, without its number.
pub struct FileLine {
    /// Relative to the top folder.
    pub path: String,
    pub text: String,
}

/// Lists the lines of the text files at `commit` that match the extended regular expression
/// `pattern`, in the order of git. `folder` is the top folder of a worktree.
pub fn search_lines_at_commit(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
    pattern: &str,
) -> Result<Vec<FileLine>, GitQueryError> {
    let arguments = [
        "grep",
        // It passes over the binary files.
        "-I",
        // A zero byte ends the path.
        "-z",
        "--extended-regexp",
        // The owner's own settings of git can turn on each of these.
        "--no-line-number",
        "--no-column",
        "--no-color",
        "--no-recurse-submodules",
        "-e",
        pattern,
        commit.as_str(),
    ];
    let bytes = match git.run(folder, &arguments) {
        Ok(bytes) => bytes,
        Err(ProgramExecutionError::UnsuccessfulExit { status, .. })
            if status.code() == Some(NO_MATCHING_LINE) =>
        {
            return Ok(Vec::new());
        }
        Err(e) => return Err(GitQueryError::Git(e)),
    };
    let output = String::from_utf8_lossy(&bytes);
    let parse_line = |line: &str| {
        // The commit stands before the path, as `9e01d4a:src/main.rs` with the full id.
        let (path, text) = line.split_once('\0')?;
        let path = path.strip_prefix(commit.as_str())?.strip_prefix(':')?;
        Some(FileLine {
            path: path.to_owned(),
            text: text.to_owned(),
        })
    };
    output
        .split_terminator('\n')
        .map(|line| {
            parse_line(line)
                .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, line))
        })
        .collect()
}

/// A commit with the lines that it takes out and adds, under the paths of their files. It
/// has no context and no line numbers, so it stays the same when the commit is rebased
/// without a conflict. There is one exception. Where the commit takes out one of several
/// equal lines that follow each other, git can name another of them after the rebase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitPatch {
    pub commit: CommitId,
    /// For comparison alone. `git apply` cannot read it. It is no text, because two lines
    /// in an encoding other than UTF-8 would look the same as text.
    pub normalized_diff: Vec<u8>,
}

/// What stands before the id of each commit in the list of patches. No line of a diff
/// starts with it.
const PATCH_COMMIT_KEY: &str = "commit ";

/// Returns the diff of one commit without those of its lines that a rebase over other work
/// changes.
fn normalize_diff(diff: &[u8]) -> Vec<u8> {
    let mut normalized = Vec::new();
    let mut index_line: &[u8] = b"";
    for line in diff.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b"index ") {
            // The line has the hashes of the whole file, before and after.
            index_line = line;
        } else if line.starts_with(b"Binary files ") {
            // git prints nothing else of the content of such a file, so without the
            // hashes two versions of it would look the same.
            normalized.extend([index_line, line].concat());
        } else if !line.starts_with(b"@@") && !line.starts_with(b"similarity index ") {
            // The line `@@` has line numbers. The similarity of a renamed file is a part
            // of the whole file, so other work on that file changes it.
            normalized.extend(line);
        }
    }
    normalized
}

/// Lists the commits that `to` has in its history and none of `without` has, the oldest
/// first. A merge commit is passed over, and so is one that changes nothing.
pub fn list_commit_patches(
    git: &Git,
    folder: &Path,
    to: &CommitId,
    without: &[&CommitId],
) -> Result<Vec<CommitPatch>, GitQueryError> {
    let excluded: Vec<String> = without.iter().map(|c| format!("^{}", c.as_str())).collect();
    let format = format!("--format={PATCH_COMMIT_KEY}%H");
    let arguments: Vec<&str> = [
        "log",
        "--reverse",
        "--no-merges",
        &format,
        "--patch",
        // git's own comparison of commits, `--cherry-pick`, counts the lines around a
        // change, so other work near it would make the commit look rewritten. `git patch-id`
        // gives one id to a commit that adds the same bytes as `a.png` and `b.png` and to one
        // that adds them as `a.png` and `c.png`. Without `--verbatim` it also passes over
        // spaces.
        "--unified=0",
        "--inter-hunk-context=0",
        // The length of an abbreviated hash grows with the repository, and the hashes of a
        // binary file are compared.
        "--full-index",
        "--find-renames",
        "--no-show-signature",
    ]
    .into_iter()
    .chain(PLAIN_DIFF_OPTIONS)
    .chain([to.as_str()])
    .chain(excluded.iter().map(String::as_str))
    .collect();
    let output = git.run(folder, &arguments).map_err(GitQueryError::Git)?;

    let mut patches: Vec<(CommitId, Vec<u8>)> = Vec::new();
    for line in output.split_inclusive(|b| *b == b'\n') {
        if let Some(id) = line.strip_prefix(PATCH_COMMIT_KEY.as_bytes()) {
            let id = String::from_utf8_lossy(id).trim_end().to_owned();
            let commit = CommitId::try_from(id)
                .map_err(|e| GitQueryError::unexpected_output(folder, &arguments, &e.text))?;
            patches.push((commit, Vec::new()));
        // git prints nothing before the first commit.
        } else if let Some((_, diff)) = patches.last_mut() {
            diff.extend(line);
        }
    }
    Ok(patches
        .into_iter()
        .filter(|(_, diff)| !diff.trim_ascii().is_empty())
        .map(|(commit, mut diff)| {
            // An empty line separates two commits, and the last one has none after it. A
            // space at the end stays, because it can be all that a commit changes.
            while diff.ends_with(b"\n") {
                diff.pop();
            }
            CommitPatch {
                commit,
                normalized_diff: normalize_diff(&diff),
            }
        })
        .collect())
}

/// Returns those of `commits` that have no partner in `others`. A partner has the same id,
/// or else the same changed lines, and is the partner of one commit at most.
pub fn select_unmatched_commits(commits: &[CommitPatch], others: &[CommitPatch]) -> Vec<CommitId> {
    let has = |list: &[CommitPatch], commit: &CommitId| list.iter().any(|c| c.commit == *commit);
    // The ids come first. A commit with the same lines at another place would otherwise
    // take the partner away from the commit itself.
    let mut free: Vec<&CommitPatch> = others.iter().filter(|o| !has(commits, &o.commit)).collect();
    let mut unmatched = Vec::new();
    for c in commits.iter().filter(|c| !has(others, &c.commit)) {
        let partner = free
            .iter()
            .position(|o| o.normalized_diff == c.normalized_diff);
        match partner {
            Some(i) => {
                free.remove(i);
            }
            None => unmatched.push(c.commit.clone()),
        }
    }
    unmatched
}

/// Lists the commits that `to` has in its history and none of `without` has, each with the time
/// and the address of its author as one text. git keeps both when a commit is amended, rebased
/// or picked.
pub fn list_author_dates_and_emails(
    git: &Git,
    folder: &Path,
    to: &CommitId,
    without: &[&CommitId],
) -> Result<Vec<(CommitId, String)>, GitQueryError> {
    let excluded: Vec<String> = without.iter().map(|c| format!("^{}", c.as_str())).collect();
    let arguments: Vec<&str> = [
        "log",
        "--format=%H %at %ae",
        // The setting `log.showSignature` of a user would add lines.
        "--no-show-signature",
        to.as_str(),
    ]
    .into_iter()
    .chain(excluded.iter().map(String::as_str))
    .collect();
    // The address of an author can have any encoding.
    let bytes = git.run(folder, &arguments).map_err(GitQueryError::Git)?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(|line| {
            let (id, author) = line
                .split_once(' ')
                .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, line))?;
            let commit = CommitId::try_from(id.to_owned())
                .map_err(|e| GitQueryError::unexpected_output(folder, &arguments, &e.text))?;
            Ok((commit, author.to_owned()))
        })
        .collect()
}

/// An action of git in a worktree that stopped and waits to be finished or
/// taken back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationInProgress {
    Rebase,
    Merge,
    CherryPick,
    Revert,
}

impl OperationInProgress {
    /// Returns the command of git that finishes it with `--continue` and takes it back with
    /// `--abort`. After a stopped `git am`, which counts as a rebase here, git refuses both
    /// and says that `git am` is in progress.
    pub fn git_subcommand(self) -> &'static str {
        match self {
            Self::Rebase => "rebase",
            Self::Merge => "merge",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }
}

/// What a worktree holds that no commit does.
#[derive(Debug, PartialEq, Eq)]
pub struct WorktreeStatus {
    /// The paths of the changed files and of the new ones that git does not
    /// ignore.
    pub uncommitted_files: Vec<String>,
    pub operation_in_progress: Option<OperationInProgress>,
}

/// Returns git's folder of the worktree `worktree`, in which git keeps the
/// state of an operation. A linked worktree has one of its own.
fn find_git_folder(git: &Git, worktree: &Path) -> Result<PathBuf, GitQueryError> {
    let arguments = ["rev-parse", "--path-format=absolute", "--git-dir"];
    git.read_text(worktree, &arguments).map(PathBuf::from)
}

/// The folders in which git keeps a rebase that stopped. `git rebase --apply`
/// makes the second one, and so does `git am`, which applies patches from mails. A
/// stopped `git am` therefore counts as a rebase here.
const REBASE_FOLDERS: [&str; 2] = ["rebase-merge", "rebase-apply"];

/// Reads the file `path` in which git keeps the state of an operation, or returns
/// `None` where it is not there.
fn read_state_file(path: PathBuf) -> Result<Option<String>, GitQueryError> {
    match fs::read(&path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(GitQueryError::UnreadableStateFile { path, source }),
    }
}

/// Finds the operation that stopped in the worktree whose git folder is
/// `git_folder`.
fn find_operation_in_progress(
    git_folder: &Path,
) -> Result<Option<OperationInProgress>, GitQueryError> {
    // `exists` is also false where the folder cannot be read. git has just read the
    // status of the worktree from the same folder, so that does not happen here.
    let has = |name: &str| git_folder.join(name).exists();
    // A cherry-pick that stopped inside a rebase leaves the state of both, and
    // the rebase is not finished until both are. So the rebase comes first.
    let operation = if REBASE_FOLDERS.into_iter().any(has) {
        Some(OperationInProgress::Rebase)
    } else if has("MERGE_HEAD") {
        Some(OperationInProgress::Merge)
    } else if has("CHERRY_PICK_HEAD") {
        Some(OperationInProgress::CherryPick)
    } else if has("REVERT_HEAD") {
        Some(OperationInProgress::Revert)
    } else if has("sequencer") {
        // A cherry-pick or a revert can name several commits. Where it stopped and
        // somebody committed the one at which it stopped, only this folder is left,
        // and no file is changed. Each line of its file `todo` starts with the
        // command that is left to do. Only these two commands make the folder, so
        // what is no revert is a cherry-pick.
        let todo = read_state_file(git_folder.join("sequencer/todo"))?;
        Some(if todo.is_some_and(|t| t.starts_with("revert")) {
            OperationInProgress::Revert
        } else {
            OperationInProgress::CherryPick
        })
    } else {
        None
    };
    Ok(operation)
}

/// Reads what the worktree `worktree` holds that no commit does.
pub fn read_worktree_status(git: &Git, worktree: &Path) -> Result<WorktreeStatus, GitQueryError> {
    let arguments = [
        "status",
        "--porcelain",
        "-z",
        // Without it git names a new folder and not its files, and the owner's
        // settings can turn new files off.
        "--untracked-files=all",
        // With a rename an entry would have two paths.
        "--no-renames",
    ];
    let output = git.read_text(worktree, &arguments)?;
    let uncommitted_files = split_fields(&output)
        .map(|entry| {
            // Two letters of a status and a space stand before the path.
            entry
                .get(3..)
                .map(str::to_owned)
                .ok_or_else(|| GitQueryError::unexpected_output(worktree, &arguments, &output))
        })
        .collect::<Result<_, _>>()?;
    // A rebase that stopped at an `edit` leaves no changed file, so the files
    // alone do not show it.
    let operation_in_progress = find_operation_in_progress(&find_git_folder(git, worktree)?)?;
    Ok(WorktreeStatus {
        uncommitted_files,
        operation_in_progress,
    })
}

/// A worktree of the repository.
#[derive(Debug, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    /// The branch that is checked out or in a rebase there, or `None` where
    /// there is none.
    pub branch: Option<BranchName>,
    pub head: CommitId,
}

/// Takes the name of a branch from its full reference, as `refs/heads/feed`, which can
/// have a line feed at its end, as in a file of git. Returns `None` for a text that is
/// no reference of a local branch.
fn parse_branch_reference(reference: &str) -> Option<BranchName> {
    BranchName::parse(reference.trim_end().strip_prefix(LOCAL_BRANCH_PREFIX)?)
}

/// Returns the branch that is in a rebase in the worktree `worktree`, or `None`
/// where there is none.
fn find_branch_in_rebase(git: &Git, worktree: &Path) -> Result<Option<BranchName>, GitQueryError> {
    let git_folder = find_git_folder(git, worktree)?;
    for folder in REBASE_FOLDERS {
        if let Some(head_name) = read_state_file(git_folder.join(folder).join("head-name"))? {
            // For a rebase that started on no branch the file says `detached HEAD`,
            // and then there is no branch to return.
            return Ok(parse_branch_reference(&head_name));
        }
    }
    Ok(None)
}

/// Lists the worktrees of the repository of `folder`, the main worktree first.
pub fn list_worktrees(git: &Git, folder: &Path) -> Result<Vec<Worktree>, GitQueryError> {
    let output = read_worktree_list(git, folder)?;
    let mut worktrees = Vec::new();
    for entry in parse_worktree_list(&output) {
        // The folder of a prunable entry is gone, and a bare clone has no head
        // and no files.
        let Some(head) = entry.head.filter(|_| !entry.is_prunable) else {
            continue;
        };
        let head = CommitId::try_from(head.to_owned()).map_err(|e| {
            GitQueryError::unexpected_output(folder, WORKTREE_LIST_ARGUMENTS, &e.text)
        })?;
        let path = PathBuf::from(entry.path);
        let branch = match entry.branch {
            Some(reference) => parse_branch_reference(reference),
            // During a rebase git names no branch. Without this read an open
            // rebase would look like a branch that nobody works on.
            None => match find_branch_in_rebase(git, &path) {
                Ok(branch) => branch,
                // Another call of `katai check prepare` can have removed an old
                // worktree, which it made for its readers, since git made the list.
                Err(_) if !path.exists() => continue,
                Err(e) => return Err(e),
            },
        };
        worktrees.push(Worktree { path, branch, head });
    }
    Ok(worktrees)
}

/// Returns the worktree of `worktrees` in which `branch` is checked out or in a rebase, or
/// `None` where there is none.
pub fn select_worktree_of_branch<'a>(
    worktrees: &'a [Worktree],
    branch: &BranchName,
) -> Option<&'a Worktree> {
    worktrees.iter().find(|t| t.branch.as_ref() == Some(branch))
}
