//! Reads through git which checkout a folder lies in: the checkout itself,
//! the main checkout, by which katai knows the repository, the linked
//! worktrees and the origin (ADR-23).

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::folders::{FoldersError, MainCheckoutPath, ResolvedPath, resolve_folder};
use crate::programs::{Git, ProgramError, escape_control_characters};

#[cfg(test)]
pub(crate) mod tests;

/// How long one read of git may take. Every read here is local and normally
/// takes milliseconds, so the limit only ends a git that hangs.
const READ_TIMEOUT: Duration = Duration::from_secs(20);

/// A checkout of a repository, and what git knows of the repository around
/// it.
#[derive(Debug, PartialEq)]
#[expect(
    clippy::struct_field_names,
    reason = "main checkout is git's own word for the thing"
)]
pub struct Checkout {
    /// The top folder of the checkout, which may be a linked worktree.
    pub path: ResolvedPath,
    /// The folder of the main checkout. It is the same folder as `path` in
    /// the main checkout itself. `git init --separate-git-dir` can put the git
    /// folder at `/store/.git`, apart from the main checkout. git then takes
    /// `/store` for the main checkout when it is asked from a linked worktree,
    /// and so does this field (ADR-23).
    pub main_checkout: MainCheckoutPath,
    /// The linked worktrees that git lists and whose folder katai can resolve.
    /// One whose folder is gone, or whose path is not UTF-8, is left out. One
    /// that was moved by hand is missing until `git worktree repair`, also
    /// when katai runs in it. A folder that took the place of a worktree is
    /// still listed where git does not see the change, as for a locked
    /// worktree.
    pub linked_worktrees: Vec<ResolvedPath>,
    /// The URL of the remote `origin`, after git applied the `insteadOf` rules
    /// of the user's settings. It can hold a password, from the repository or
    /// from such a rule, so a caller removes it before it stores or prints the
    /// URL.
    pub remote: Option<String>,
}

/// Why katai cannot say which checkout a folder lies in.
#[derive(Debug)]
pub enum CheckoutError {
    Git(ProgramError),
    Folders(FoldersError),
    /// The repository has no main checkout, as a bare clone, or git does not
    /// know it, as for a git folder that was split off to another name than
    /// `.git`. `folder` is the one that katai asked about.
    NoMainCheckout {
        folder: PathBuf,
    },
    /// The folder lies inside git's own folder, such as `.git/hooks`.
    InsideGitFolder {
        folder: PathBuf,
    },
    /// git succeeded and printed something that katai cannot read.
    UnexpectedOutput {
        folder: PathBuf,
        arguments: String,
        output: String,
    },
}

impl fmt::Display for CheckoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |folder: &Path| escape_control_characters(&folder.display().to_string());
        match self {
            Self::Git(e) => e.fmt(f),
            Self::Folders(e) => e.fmt(f),
            Self::NoMainCheckout { folder } => write!(
                f,
                "katai knows a repository by its main checkout, and git names none for {}",
                show(folder)
            ),
            Self::InsideGitFolder { folder } => write!(
                f,
                "{} lies inside git's own folder and in no checkout",
                show(folder)
            ),
            Self::UnexpectedOutput {
                folder,
                arguments,
                output,
            } => write!(
                f,
                "cannot read what `git {arguments}` printed in {}: {output:?}",
                show(folder)
            ),
        }
    }
}

impl Error for CheckoutError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::Folders(e) => Some(e),
            Self::NoMainCheckout { .. }
            | Self::InsideGitFolder { .. }
            | Self::UnexpectedOutput { .. } => None,
        }
    }
}

/// Builds the error for an output of git that katai cannot read.
fn unexpected_output(folder: &Path, arguments: &[&str], output: &str) -> CheckoutError {
    CheckoutError::UnexpectedOutput {
        folder: folder.to_path_buf(),
        arguments: arguments.join(" "),
        output: output.to_owned(),
    }
}

/// Runs git in `folder` and returns what it printed as text, without the
/// last line end.
fn read_git(git: &Git, folder: &Path, arguments: &[&str]) -> Result<String, CheckoutError> {
    let bytes = git
        .run(folder, arguments, READ_TIMEOUT)
        .map_err(CheckoutError::Git)?;
    // katai stores a path as UTF-8, so output that is not UTF-8 is an error.
    let text = String::from_utf8(bytes).map_err(|e| {
        unexpected_output(folder, arguments, &String::from_utf8_lossy(e.as_bytes()))
    })?;
    Ok(text.strip_suffix('\n').unwrap_or(&text).to_owned())
}

/// Where a folder of a repository lies, as git sees it. `top` is the top
/// folder of the checkout, in git's own spelling.
enum Location {
    /// Inside a bare clone or inside `.git`, where no files are checked out.
    GitFolder,
    MainCheckout {
        top: String,
    },
    LinkedWorktree {
        top: String,
    },
}

/// The arguments that ask git for the top folder of a checkout, its git
/// folder and the git folder that all checkouts of the repository share.
const LOCATION_ARGUMENTS: &[&str] = &[
    "rev-parse",
    "--path-format=absolute",
    "--show-toplevel",
    "--git-dir",
    "--git-common-dir",
];
/// The start of git's message for a folder of no repository. git goes on
/// with the parent folders that it searched. For a linked worktree whose main
/// checkout was moved, some versions of git, such as 2.54, print a shorter
/// message without `(or any`. It does not match, so the caller gets git's
/// error and not the answer that there is no repository. A repository with a
/// damaged `HEAD` gives the matching message, so it reads as no repository.
const NOT_A_REPOSITORY: &str = "fatal: not a git repository (or any";
/// git's message for a command that needs checked out files, inside a git
/// folder.
const NOT_IN_A_WORK_TREE: &str = "fatal: this operation must be run in a work tree";

/// Decides from git's answer to `LOCATION_ARGUMENTS` where `folder` lies, or
/// none where it lies in no repository.
fn parse_location(
    folder: &Path,
    answer: Result<String, CheckoutError>,
) -> Result<Option<Location>, CheckoutError> {
    let output = match answer {
        Ok(output) => output,
        // git exits with 128 for the two cases below and for every other
        // fault, so only the message tells them apart. `Git` keeps the
        // message in English.
        Err(CheckoutError::Git(ProgramError::Exited { stderr, .. }))
            if stderr.lines().any(|l| l.starts_with(NOT_A_REPOSITORY)) =>
        {
            return Ok(None);
        }
        Err(CheckoutError::Git(ProgramError::Exited { stderr, .. }))
            if stderr.lines().any(|l| l.starts_with(NOT_IN_A_WORK_TREE)) =>
        {
            return Ok(Some(Location::GitFolder));
        }
        Err(e) => return Err(e),
    };
    let lines: Vec<&str> = output.split('\n').collect();
    // Another number of lines comes from a path with a line end, or from a
    // git before 2.31, which does not know `--path-format` and prints it back.
    let [top, git_folder, common_git_folder] = lines[..] else {
        return Err(unexpected_output(folder, LOCATION_ARGUMENTS, &output));
    };
    let top = top.to_owned();
    // A linked worktree has a git folder of its own inside the common one.
    Ok(Some(if git_folder == common_git_folder {
        Location::MainCheckout { top }
    } else {
        Location::LinkedWorktree { top }
    }))
}

/// Asks git where `folder` lies, or none where it lies in no repository.
fn read_location(git: &Git, folder: &Path) -> Result<Option<Location>, CheckoutError> {
    parse_location(folder, read_git(git, folder, LOCATION_ARGUMENTS))
}

/// One entry of `git worktree list --porcelain`.
#[derive(Clone, Debug, PartialEq)]
struct WorktreeEntry {
    path: String,
    /// git found no worktree in the folder. It does not look at the folder of
    /// a locked worktree. Where another repository lies in the folder, git
    /// takes it for the worktree.
    prunable: bool,
}

/// The output of `git worktree list --porcelain`.
#[derive(Debug, PartialEq)]
struct WorktreeList {
    /// The main checkout, or a git folder where git knows no checkout or
    /// where the repository is a submodule. For a bare clone in a folder
    /// `.git` it is the folder around that one.
    first: WorktreeEntry,
    linked: Vec<WorktreeEntry>,
}

/// Reads one entry of the list, or none where it has another form.
fn parse_worktree_entry(s: &str) -> Option<WorktreeEntry> {
    let mut lines = s.split('\n');
    // git prints a path as it is, so a path with a line end is cut there. The
    // worktree is then left out, or the folder at the cut path is listed
    // where there is one.
    let path = lines.next()?.strip_prefix("worktree ")?.to_owned();
    // The line goes on with the reason, as `prunable gitdir file points to
    // non-existent location`.
    let prunable = lines.any(|l| l.starts_with("prunable"));
    Some(WorktreeEntry { path, prunable })
}

/// Reads the output of `git worktree list --porcelain`, or none where its
/// first entry has another form.
fn parse_worktree_list(s: &str) -> Option<WorktreeList> {
    // An empty line ends each entry, also the last one.
    let mut entries = s.split("\n\n").map(parse_worktree_entry);
    Some(WorktreeList {
        first: entries.next()??,
        // A path with an empty line falls apart into an entry with the start
        // of the path and a rest that is no entry. The rest is passed over,
        // so that one such worktree does not stop the read of this checkout.
        linked: entries.flatten().collect(),
    })
}

/// Asks git for the worktrees of the repository that `folder` lies in.
fn read_worktree_list(git: &Git, folder: &Path) -> Result<WorktreeList, CheckoutError> {
    let arguments = ["worktree", "list", "--porcelain"];
    let bytes = git
        .run(folder, &arguments, READ_TIMEOUT)
        .map_err(CheckoutError::Git)?;
    // A byte that is not UTF-8 becomes a replacement character. A linked
    // worktree with such a path then does not resolve and is left out, and
    // it does not stop the read of this checkout.
    let output = String::from_utf8_lossy(&bytes);
    parse_worktree_list(&output).ok_or_else(|| unexpected_output(folder, &arguments, &output))
}

/// Asks git which checkout lies at `first` of its list, and returns its top
/// folder, or none where git names no checkout there.
fn read_main_checkout(git: &Git, first: &WorktreeEntry) -> Result<Option<String>, CheckoutError> {
    // git lists the main checkout first. For a submodule it lists the git
    // folder instead, and asked there it names the submodule's checkout.
    // Only a read from inside a git folder meets a first path that is not
    // UTF-8. It ends with an error, because the path has a replacement
    // character here and names no folder.
    match read_location(git, Path::new(&first.path))? {
        Some(Location::MainCheckout { top }) => Ok(Some(top)),
        // `GitFolder` means that git names no main checkout, as the comment
        // of `NoMainCheckout` says. The other two answers do not happen. The
        // first entry is the git folder that all
        // checkouts share, or the folder that holds it as `.git`, so git
        // always finds a repository there and never a linked worktree.
        Some(Location::GitFolder | Location::LinkedWorktree { .. }) | None => Ok(None),
    }
}

/// Resolves the linked worktrees, and leaves out each one that git marks as
/// `prunable` or whose path does not resolve.
fn resolve_linked_worktrees(linked: &[WorktreeEntry]) -> Vec<ResolvedPath> {
    linked
        .iter()
        // This drops a worktree that a plain folder replaced, whose path still
        // resolves. git lists it until `git worktree prune`.
        .filter(|w| !w.prunable)
        // A path that does not resolve is no place for a session, and it must
        // not stop the read of this checkout.
        .filter_map(|w| resolve_folder(Path::new(&w.path)).ok())
        .collect()
}

/// The exit status of `git remote` for a remote that does not exist.
const NO_SUCH_REMOTE: i32 = 2;

/// Reads the URL of the remote `origin`, or none where there is no such
/// remote or it has no URL.
fn read_origin(git: &Git, folder: &Path) -> Result<Option<String>, CheckoutError> {
    match read_git(git, folder, &["remote", "get-url", "origin"]) {
        // git prints the name of a remote that has no URL. A remote whose URL
        // is the relative path `origin` prints the same and reads as none too.
        Ok(url) => Ok(Some(url).filter(|u| u != "origin")),
        Err(CheckoutError::Git(ProgramError::Exited { status, .. }))
            if status.code() == Some(NO_SUCH_REMOTE) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Reads which checkout `folder` lies in, or none where it lies in no
/// repository. Fails with `NoMainCheckout` where git names no main
/// checkout, and with `InsideGitFolder` inside `.git`. Inside the git folder
/// of a submodule it gives the submodule's checkout, as git does.
pub fn read_checkout(git: &Git, folder: &Path) -> Result<Option<Checkout>, CheckoutError> {
    // We ask git where the folder lies, find the main checkout from there,
    // and read the rest.
    //
    // 1. We ask where the folder lies. A folder of no repository ends the
    //    read here, because git can list nothing for it.
    // 2. We list the worktrees, because the first entry of git's list leads to
    //    the main checkout.
    // 3. We find the main checkout, or refuse. A main checkout names itself.
    //    From a linked worktree or a git folder we ask git at the first entry.
    //    We do not trust that entry from a main checkout, because it is a git
    //    folder for a submodule and for a repository whose git folder was
    //    split off.
    // 4. We resolve the paths, because git's spelling can differ from the
    //    resolved form by which katai knows a folder, and read the origin.

    // 1. ask where the folder lies
    let Some(location) = read_location(git, folder)? else {
        return Ok(None);
    };

    // 2. list the worktrees
    let list = read_worktree_list(git, folder)?;

    // 3. find the main checkout
    let no_main_checkout = || CheckoutError::NoMainCheckout {
        folder: folder.to_path_buf(),
    };
    let (top, main_top) = match location {
        Location::MainCheckout { top } => (top.clone(), top),
        Location::LinkedWorktree { top } => {
            let main_top = read_main_checkout(git, &list.first)?.ok_or_else(no_main_checkout)?;
            (top, main_top)
        }
        // Where git names a main checkout, the folder lies in its `.git`.
        // Where git names none, it lies in a bare clone or in a git folder
        // that was split off.
        Location::GitFolder => {
            read_main_checkout(git, &list.first)?.ok_or_else(no_main_checkout)?;
            return Err(CheckoutError::InsideGitFolder {
                folder: folder.to_path_buf(),
            });
        }
    };

    // 4. resolve the paths, read the origin
    let resolve = |p: &str| resolve_folder(Path::new(p)).map_err(CheckoutError::Folders);
    Ok(Some(Checkout {
        path: resolve(&top)?,
        main_checkout: MainCheckoutPath::from_resolved(resolve(&main_top)?),
        linked_worktrees: resolve_linked_worktrees(&list.linked),
        remote: read_origin(git, folder)?,
    }))
}
