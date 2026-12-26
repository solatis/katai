//! Reads through git which checkout a folder lies in: the checkout itself,
//! the main checkout, by which katai knows the repository, and the origin
//! (ADR-23).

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
    /// The URL of the remote `origin`, after git applied the `insteadOf` rules
    /// of the user's settings. It can hold a password, from the repository or
    /// from such a rule, so a caller removes it before it stores or prints the
    /// URL.
    pub origin_url: Option<String>,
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
/// message without `(or any`, and git 2.98 prints one that starts with
/// `fatal: gitfile does not point to a valid repository`. Neither matches,
/// so the caller gets git's error and not the answer that there is no
/// repository. A repository with a damaged `HEAD` gives the matching message,
/// so it reads as no repository.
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
        Err(CheckoutError::Git(ProgramError::UnsuccessfulExit { stderr, .. }))
            if stderr.lines().any(|l| l.starts_with(NOT_A_REPOSITORY)) =>
        {
            return Ok(None);
        }
        Err(CheckoutError::Git(ProgramError::UnsuccessfulExit { stderr, .. }))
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

/// Reads the path of the first entry in the output of `git worktree list
/// --porcelain`, or none where the entry has another form.
fn parse_first_worktree(s: &str) -> Option<&str> {
    // An entry starts with the line of its path. git prints a path as it is,
    // so a path with a line end is cut there.
    s.split('\n').next()?.strip_prefix("worktree ")
}

/// Asks git for its list of the worktrees of the repository that `folder`
/// lies in, and returns the path of the first entry. That entry is the main
/// checkout, or a git folder where git knows no checkout or where the
/// repository is a submodule. For a bare clone in a folder `.git` it is the
/// folder around that one.
fn read_first_worktree(git: &Git, folder: &Path) -> Result<String, CheckoutError> {
    let arguments = ["worktree", "list", "--porcelain"];
    let bytes = git
        .run(folder, &arguments, READ_TIMEOUT)
        .map_err(CheckoutError::Git)?;
    // A byte that is not UTF-8 becomes a replacement character, so a linked
    // worktree with such a path does not stop the read of this checkout.
    let output = String::from_utf8_lossy(&bytes);
    parse_first_worktree(&output)
        .map(str::to_owned)
        .ok_or_else(|| unexpected_output(folder, &arguments, &output))
}

/// Asks git which checkout lies at `first`, the path of the first entry of
/// its list, and returns its top folder, or none where git names no checkout
/// there.
fn read_main_checkout(git: &Git, first: &str) -> Result<Option<String>, CheckoutError> {
    // git lists the main checkout first. For a submodule it lists the git
    // folder instead, and asked there it names the submodule's checkout.
    // Only a read from inside a git folder meets a first path that is not
    // UTF-8. It ends with an error, because the path has a replacement
    // character here and names no folder.
    match read_location(git, Path::new(first))? {
        Some(Location::MainCheckout { top }) => Ok(Some(top)),
        // `GitFolder` means that git names no main checkout, and `None` that
        // the `HEAD` at the first entry is damaged. `LinkedWorktree` does
        // not happen: the first entry is or holds the common git folder.
        // A first path that was cut at a line end can name another folder,
        // and there git can answer `None` or `LinkedWorktree` too.
        Some(Location::GitFolder | Location::LinkedWorktree { .. }) | None => Ok(None),
    }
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
        Err(CheckoutError::Git(ProgramError::UnsuccessfulExit { status, .. }))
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
    // 2. We read the first entry of git's list of the worktrees, because it
    //    leads to the main checkout. From a main checkout the entry is not
    //    used, and a failure of this read still fails the read of the
    //    checkout.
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

    // 2. read the first entry of git's list
    let first = read_first_worktree(git, folder)?;

    // 3. find the main checkout
    let no_main_checkout = || CheckoutError::NoMainCheckout {
        folder: folder.to_path_buf(),
    };
    let (top, main_top) = match location {
        Location::MainCheckout { top } => (top.clone(), top),
        Location::LinkedWorktree { top } => {
            let main_top = read_main_checkout(git, &first)?.ok_or_else(no_main_checkout)?;
            (top, main_top)
        }
        // Where git names a main checkout, the folder lies in its `.git`.
        // Where git names none, it lies in a bare clone or in a git folder
        // that was split off.
        Location::GitFolder => {
            read_main_checkout(git, &first)?.ok_or_else(no_main_checkout)?;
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
        origin_url: read_origin(git, folder)?,
    }))
}
