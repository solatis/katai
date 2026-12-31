//! Reads through git which checkout a folder lies in: the checkout itself,
//! the main checkout, by which katai knows the repository (ADR-23), the git
//! folder that all checkouts share, and the remote repository. It also reads the
//! default branch that the clone recorded.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use url::{Position, Url};

use crate::files::{FileError, MainCheckoutPath, ResolvedPath, resolve_folder};
use crate::programs::{Git, ProgramExecutionError, escape_control_characters};
use crate::url_host::{UrlHost, parse_url_host};

#[cfg(test)]
pub(crate) mod tests;

/// The repository on a code host that the remote `origin` leads to, from the
/// URL of that remote. It holds no user and no password, so it can be printed
/// and stored. Only `parse` builds one, so the fields are private.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRepository {
    host: UrlHost,
    full_name: String,
}

impl RemoteRepository {
    /// Returns the host that git connects to, such as `github.com`. It can be
    /// an alias from the settings of ssh, which only ssh can resolve, or a
    /// second name of a host, such as `ssh.github.com`. The port is dropped:
    /// that of an ssh URL is not the port of the host's web address, and `gh`,
    /// the command line tool of GitHub, takes a host without one.
    pub fn host(&self) -> &UrlHost {
        &self.host
    }

    /// Returns the path of the repository on the host, such as
    /// `octocat/hello-world`, without a slash at either end and without
    /// `.git`. A host with groups can give it more parts. The case is that of
    /// the URL, because each host decides whether the case of a path counts. A
    /// letter outside ASCII, such as `\u{e9}`, comes back as `%C3%A9` from the
    /// form of a URL and unchanged from ssh's short form.
    pub fn full_name(&self) -> &str {
        &self.full_name
    }

    /// Parses the URL of a remote, in the form of a URL or in ssh's short form
    /// `git@github.com:octocat/hello-world.git`. Returns `None` for the path of
    /// a folder and for a host without a repository. It also returns `None` for
    /// a few rare URLs that git can use: a short form with an IPv6 address or
    /// with a host of one letter, and a path with an `@` or a colon.
    fn parse(url: &str) -> Option<Self> {
        let (host, path) = if url.contains("://") {
            // A `file` URL can name a host, and it still leads to a folder.
            let u = Url::parse(url).ok().filter(|u| u.scheme() != "file")?;
            // `Url` lowers the case of a host only for the schemes that it
            // knows, such as `https`. `parse_url_host` does so for `ssh` too.
            let host = parse_url_host(u.host_str()?)?;
            // git gives `?` and `#` no meaning of their own, so what follows
            // one belongs to the path.
            (host, u[Position::BeforePath..].to_owned())
        } else {
            // git reads this form only where a colon comes before the first
            // slash, so `../a:b` is a path.
            let (address, path) = url.split_once(':').filter(|(a, _)| !a.contains('/'))?;
            let host = address.rsplit_once('@').map_or(address, |(_, host)| host);
            // `C:/feed` is a path on Windows. We take one letter for a drive on
            // every system, so that one URL reads the same on each. For
            // `git@[::1]:feed` the split above leaves the host `[`, which
            // `parse_url_host` refuses.
            (
                parse_url_host(host).filter(|h| h.as_str().len() > 1)?,
                path.to_owned(),
            )
        };
        // The colon or the slash of a password can end the host too early, as
        // in `user:secret@host:feed` or `https://user:12/34@host/feed`. The
        // rest of the password then stands in the path, before an `@`. A colon
        // also comes from a remote helper, as in `hg::/srv/feed`. The name of a
        // repository on GitHub or GitLab holds neither sign.
        if path.contains(['@', ':']) {
            return None;
        }
        // `/feed`, `feed.git` and `feed/.git` are other spellings of `feed`.
        let path = path.trim_matches('/');
        let full_name = path
            .strip_suffix(".git")
            .unwrap_or(path)
            .trim_end_matches('/');
        // A host alone names no repository.
        (!full_name.is_empty()).then(|| Self {
            host,
            full_name: full_name.to_owned(),
        })
    }
}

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
    /// The git folder that all checkouts of the repository share. A commit from any
    /// of them writes there. A submodule and `git init --separate-git-dir` have it
    /// elsewhere than at `.git` in the main checkout.
    pub common_git_folder: ResolvedPath,
    /// The repository on its code host, from the URL of the remote `origin`
    /// after git applied its `insteadOf` rules, which rewrite the start of a
    /// URL. It is `None` where there is no such remote, where its URL leads to
    /// no code host, as the path of a folder does, and where katai cannot read
    /// the URL.
    pub remote_repository: Option<RemoteRepository>,
}

impl Checkout {
    /// Returns the name of the repository for a session to read: its full name
    /// on the code host, or the name of the main checkout's folder where it has
    /// no remote repository.
    pub fn repository_display_name(&self) -> &str {
        self.remote_repository.as_ref().map_or_else(
            || self.main_checkout.checkout_name(),
            RemoteRepository::full_name,
        )
    }
}

/// Why katai cannot say which checkout a folder lies in.
#[derive(Debug)]
pub enum CheckoutError {
    Git(ProgramExecutionError),
    File(FileError),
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
            Self::File(e) => e.fmt(f),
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
            Self::File(e) => Some(e),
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
    let bytes = git.run(folder, arguments).map_err(CheckoutError::Git)?;
    // katai stores a path as UTF-8, so output that is not UTF-8 is an error.
    let text = String::from_utf8(bytes).map_err(|e| {
        unexpected_output(folder, arguments, &String::from_utf8_lossy(e.as_bytes()))
    })?;
    Ok(text.strip_suffix('\n').unwrap_or(&text).to_owned())
}

/// Where a folder of a repository lies, as git sees it. `top` is the top
/// folder of the checkout, and `common_git_folder` the git folder that all
/// checkouts of the repository share, both in git's own spelling.
enum Location {
    /// Inside a bare clone or inside `.git`, where no files are checked out.
    GitFolder,
    MainCheckout {
        top: String,
        common_git_folder: String,
    },
    LinkedWorktree {
        top: String,
        common_git_folder: String,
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
        // fault, so only the message tells them apart. A warning can stand
        // on a line before it. `Git` keeps the message in English.
        Err(CheckoutError::Git(ProgramExecutionError::UnsuccessfulExit { stderr, .. }))
            if stderr.lines().any(|l| l.starts_with(NOT_A_REPOSITORY)) =>
        {
            return Ok(None);
        }
        Err(CheckoutError::Git(ProgramExecutionError::UnsuccessfulExit { stderr, .. }))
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
    // A linked worktree has a git folder of its own inside the common one.
    let is_main_checkout = git_folder == common_git_folder;
    let (top, common_git_folder) = (top.to_owned(), common_git_folder.to_owned());
    Ok(Some(if is_main_checkout {
        Location::MainCheckout {
            top,
            common_git_folder,
        }
    } else {
        Location::LinkedWorktree {
            top,
            common_git_folder,
        }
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
    let bytes = git.run(folder, &arguments).map_err(CheckoutError::Git)?;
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
        Some(Location::MainCheckout { top, .. }) => Ok(Some(top)),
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

/// Reads the remote repository from the URL of the remote `origin`, or none
/// where there is no such remote, where it has no URL, where the URL leads to
/// no code host and where katai cannot read the URL.
fn read_remote_repository(
    git: &Git,
    folder: &Path,
) -> Result<Option<RemoteRepository>, CheckoutError> {
    match read_git(git, folder, &["remote", "get-url", "origin"]) {
        // For a remote without a URL git prints its name, `origin`. That names
        // no host, so the parse gives none.
        Ok(url) => Ok(RemoteRepository::parse(&url)),
        // The URL is not UTF-8. The error holds the whole URL, which can have a
        // password in it, so we drop the error.
        Err(CheckoutError::UnexpectedOutput { .. }) => Ok(None),
        Err(CheckoutError::Git(ProgramExecutionError::UnsuccessfulExit { status, .. }))
            if status.code() == Some(NO_SUCH_REMOTE) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// The start of the full reference of a branch of the remote `origin`.
const ORIGIN_BRANCH_PREFIX: &str = "refs/remotes/origin/";
/// The exit status of `git symbolic-ref --quiet` for a reference that is
/// missing or names no other reference.
const NO_SYMBOLIC_REF: i32 = 1;

/// Reads the default branch of the remote `origin`, such as `main`, as the
/// clone recorded it, or none where the clone recorded none. It asks no
/// network, so it does not see that the host changed its default branch later.
/// Fails with `UnexpectedOutput` where the clone's record names no branch of
/// `origin`.
pub fn read_default_branch(git: &Git, folder: &Path) -> Result<Option<String>, CheckoutError> {
    let arguments = ["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"];
    match read_git(git, folder, &arguments) {
        // Someone can point the reference outside the branches of `origin` by
        // hand. It then names no branch of the remote, so that is an error.
        Ok(reference) => reference
            .strip_prefix(ORIGIN_BRANCH_PREFIX)
            .map(|branch| Some(branch.to_owned()))
            .ok_or_else(|| unexpected_output(folder, &arguments, &reference)),
        Err(CheckoutError::Git(ProgramExecutionError::UnsuccessfulExit { status, .. }))
            if status.code() == Some(NO_SYMBOLIC_REF) =>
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
    // We ask git where the folder lies, and find from there the main checkout
    // and the remote repository.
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
    //    resolved form by which katai knows a folder, and read the remote
    //    repository.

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
    let (top, main_top, common_git_folder) = match location {
        Location::MainCheckout {
            top,
            common_git_folder,
        } => (top.clone(), top, common_git_folder),
        Location::LinkedWorktree {
            top,
            common_git_folder,
        } => {
            let main_top = read_main_checkout(git, &first)?.ok_or_else(no_main_checkout)?;
            (top, main_top, common_git_folder)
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

    // 4. resolve the paths, read the remote repository
    let resolve = |p: &str| resolve_folder(Path::new(p)).map_err(CheckoutError::File);
    Ok(Some(Checkout {
        path: resolve(&top)?,
        main_checkout: MainCheckoutPath::from_resolved(resolve(&main_top)?),
        common_git_folder: resolve(&common_git_folder)?,
        remote_repository: read_remote_repository(git, folder)?,
    }))
}

/// Finds git and reads the checkout around `folder`, or returns `None` where git
/// finds no repository around it, as also for a repository whose `HEAD` is
/// damaged. Fails where git is not found, and as `read_checkout` does.
pub fn read_checkout_around(folder: &Path) -> Result<Option<Checkout>, Box<dyn Error>> {
    Ok(read_checkout(&Git::find()?, folder)?)
}

/// No repository is around `folder`.
#[derive(Debug)]
pub struct NotARepository {
    pub folder: PathBuf,
}

impl fmt::Display for NotARepository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} lies in no git repository, and this command works on the repository around its folder",
            // A folder's name can hold a line feed, and the message has to
            // stay on one line.
            escape_control_characters(&self.folder.to_string_lossy())
        )
    }
}

impl Error for NotARepository {}

/// Returns the checkout around `folder`. Fails as `read_checkout_around` does,
/// and with `NotARepository` where it returns `None`.
pub fn find_checkout_around(folder: &Path) -> Result<Checkout, Box<dyn Error>> {
    read_checkout_around(folder)?.ok_or_else(|| {
        NotARepository {
            folder: folder.to_path_buf(),
        }
        .into()
    })
}
