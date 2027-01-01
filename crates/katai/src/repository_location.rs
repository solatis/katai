//! Reads through git which worktree a folder lies in: the worktree itself,
//! the main worktree, by which katai knows the repository (ADR-23), the git
//! folder that all worktrees share, and the remote repository. It also reads the
//! default branch that the clone recorded.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use url::{Position, Url};

use crate::files::{FileError, MainWorktreePath, ResolvedPath, resolve_folder};
use crate::programs::{Git, GitQueryError, ProgramExecutionError, escape_control_characters};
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

/// Where a repository lies, as git answers for a folder in one of its
/// worktrees.
#[derive(Debug, PartialEq)]
pub struct RepositoryLocation {
    /// The top folder of the worktree around the folder. The worktree may be a
    /// linked one.
    pub worktree: ResolvedPath,
    /// The folder of the main worktree. It is the same folder as `worktree` in
    /// the main worktree itself. `git init --separate-git-dir` can put the git
    /// folder at `/store/.git`, apart from the main worktree. git then takes
    /// `/store` for the main worktree when it is asked from a linked worktree. This
    /// field then has `/store` too, because git does not tell there where the real one
    /// lies (ADR-23).
    pub main_worktree: MainWorktreePath,
    /// The git folder that all worktrees of the repository share. A commit from any
    /// of them writes there. A submodule and `git init --separate-git-dir` have it
    /// elsewhere than at `.git` in the main worktree.
    pub common_git_folder: ResolvedPath,
    /// The repository on its code host, from the URL of the remote `origin`
    /// after git applied its `insteadOf` rules, which rewrite the start of a
    /// URL. It is `None` where there is no such remote, where its URL leads to
    /// no code host, as the path of a folder does, and where katai cannot read
    /// the URL.
    pub remote_repository: Option<RemoteRepository>,
}

impl RepositoryLocation {
    /// Returns the name of the repository for a coding agent to read: its full name
    /// on the code host, or the name of the main worktree's folder where it has
    /// no remote repository.
    pub fn repository_display_name(&self) -> &str {
        self.remote_repository.as_ref().map_or_else(
            || self.main_worktree.worktree_name(),
            RemoteRepository::full_name,
        )
    }
}

/// Why katai cannot say which worktree a folder lies in.
#[derive(Debug)]
pub enum RepositoryLocationError {
    Query(GitQueryError),
    File(FileError),
    /// The repository has no main worktree, as a bare clone, or git does not
    /// know it, as for a git folder that was split off to another name than
    /// `.git`. `folder` is the one that katai asked about.
    NoMainWorktree {
        folder: PathBuf,
    },
    /// The folder lies inside git's own folder, such as `.git/hooks`.
    InsideGitFolder {
        folder: PathBuf,
    },
}

impl fmt::Display for RepositoryLocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |folder: &Path| escape_control_characters(&folder.display().to_string());
        match self {
            Self::Query(e) => e.fmt(f),
            Self::File(e) => e.fmt(f),
            Self::NoMainWorktree { folder } => write!(
                f,
                "katai knows a repository by its main worktree, and git names none for {}",
                show(folder)
            ),
            Self::InsideGitFolder { folder } => write!(
                f,
                "{} lies inside git's own folder and in no worktree",
                show(folder)
            ),
        }
    }
}

impl Error for RepositoryLocationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Query(e) => Some(e),
            Self::File(e) => Some(e),
            Self::NoMainWorktree { .. } | Self::InsideGitFolder { .. } => None,
        }
    }
}

/// Where a folder of a repository lies, as git sees it. `top` is the top
/// folder of the worktree, and `common_git_folder` the git folder that all
/// worktrees of the repository share, both in git's own spelling.
enum FolderLocation {
    /// Inside a bare clone or inside `.git`, where no files are checked out.
    GitFolder,
    MainWorktree {
        top: String,
        common_git_folder: String,
    },
    LinkedWorktree {
        top: String,
        common_git_folder: String,
    },
}

/// The arguments that ask git for the top folder of a worktree, its git
/// folder and the git folder that all worktrees of the repository share.
const LOCATION_ARGUMENTS: &[&str] = &[
    "rev-parse",
    "--path-format=absolute",
    "--show-toplevel",
    "--git-dir",
    "--git-common-dir",
];
/// The start of git's message for a folder of no repository. git goes on
/// with the parent folders that it searched. For a linked worktree whose main
/// worktree was moved, some versions of git, such as 2.54, print a shorter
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
fn parse_folder_location(
    folder: &Path,
    answer: Result<String, GitQueryError>,
) -> Result<Option<FolderLocation>, GitQueryError> {
    let output = match answer {
        Ok(output) => output,
        // git exits with 128 for the two cases below and for every other
        // fault, so only the message tells them apart. A warning can stand
        // on a line before it. `Git` keeps the message in English.
        Err(GitQueryError::Git(ProgramExecutionError::UnsuccessfulExit { stderr, .. }))
            if stderr.lines().any(|l| l.starts_with(NOT_A_REPOSITORY)) =>
        {
            return Ok(None);
        }
        Err(GitQueryError::Git(ProgramExecutionError::UnsuccessfulExit { stderr, .. }))
            if stderr.lines().any(|l| l.starts_with(NOT_IN_A_WORK_TREE)) =>
        {
            return Ok(Some(FolderLocation::GitFolder));
        }
        Err(e) => return Err(e),
    };
    let lines: Vec<&str> = output.split('\n').collect();
    // Another number of lines comes from a path with a line end, or from a
    // git before 2.31, which does not know `--path-format` and prints it back.
    let [top, git_folder, common_git_folder] = lines[..] else {
        return Err(GitQueryError::unexpected_output(
            folder,
            LOCATION_ARGUMENTS,
            &output,
        ));
    };
    // A linked worktree has a git folder of its own inside the common one.
    let is_main_worktree = git_folder == common_git_folder;
    let (top, common_git_folder) = (top.to_owned(), common_git_folder.to_owned());
    Ok(Some(if is_main_worktree {
        FolderLocation::MainWorktree {
            top,
            common_git_folder,
        }
    } else {
        FolderLocation::LinkedWorktree {
            top,
            common_git_folder,
        }
    }))
}

/// Asks git where `folder` lies, or none where it lies in no repository.
fn read_folder_location(git: &Git, folder: &Path) -> Result<Option<FolderLocation>, GitQueryError> {
    parse_folder_location(folder, git.read_text(folder, LOCATION_ARGUMENTS))
}

/// An entry in the output of `git worktree list --porcelain`.
#[derive(Debug, PartialEq, Eq)]
pub struct WorktreeEntry<'a> {
    pub path: &'a str,
    /// The id of the commit that is checked out, or `None` for a bare clone.
    pub head: Option<&'a str>,
    /// The full reference of the branch, as `refs/heads/feed`, or `None` where
    /// the worktree is on no branch.
    pub branch: Option<&'a str>,
    /// Whether git would drop the entry, because its folder is gone.
    pub is_prunable: bool,
}

/// Parses the output of `git worktree list --porcelain`. An entry whose first
/// line is no path is passed over.
pub fn parse_worktree_list(s: &str) -> Vec<WorktreeEntry<'_>> {
    // An empty line ends an entry, and an entry starts with the line of its
    // path. git prints a path as it is, so a path with a line end is cut there.
    // Where it has an empty line, the rest of the entry is passed over.
    s.split("\n\n")
        .filter_map(|entry| {
            let (first, rest) = entry.split_once('\n').unwrap_or((entry, ""));
            let value_of = |name: &str| rest.lines().find_map(|l| l.strip_prefix(name));
            Some(WorktreeEntry {
                path: first.strip_prefix("worktree ")?,
                head: value_of("HEAD "),
                branch: value_of("branch "),
                // git can print a reason after this word, and katai does not need it.
                is_prunable: value_of("prunable").is_some(),
            })
        })
        .collect()
}

/// The arguments that ask git for its list of worktrees.
pub const WORKTREE_LIST_ARGUMENTS: &[&str] = &["worktree", "list", "--porcelain"];

/// Asks git for its list of the worktrees of the repository that `folder`
/// lies in, as `parse_worktree_list` takes it.
pub fn read_worktree_list(git: &Git, folder: &Path) -> Result<String, GitQueryError> {
    let bytes = git
        .run(folder, WORKTREE_LIST_ARGUMENTS)
        .map_err(GitQueryError::Git)?;
    // A byte that is not UTF-8 becomes a replacement character, so a linked
    // worktree with such a path does not stop the read of the others.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Returns the path of the first entry of git's list of the worktrees of the
/// repository that `folder` lies in. That entry is the main worktree, with two
/// exceptions. For a submodule it is the git folder. For a bare clone, which has no
/// main worktree, it is the git folder too, or the folder around it where the git
/// folder is named `.git`.
fn read_first_worktree(git: &Git, folder: &Path) -> Result<String, GitQueryError> {
    let output = read_worktree_list(git, folder)?;
    parse_worktree_list(&output)
        .first()
        .map(|e| e.path.to_owned())
        .ok_or_else(|| GitQueryError::unexpected_output(folder, WORKTREE_LIST_ARGUMENTS, &output))
}

/// Asks git which worktree lies at `first`, the path of the first entry of
/// its list, and returns its top folder, or none where git names no worktree
/// there.
fn read_main_worktree(git: &Git, first: &str) -> Result<Option<String>, GitQueryError> {
    // git lists the main worktree first. For a submodule it lists the git
    // folder instead, and asked there it names the submodule's worktree.
    // `first` can be a path that is not UTF-8 only where katai was called from inside a
    // git folder. Its bad bytes were replaced, so it names no folder, and this read
    // ends with an error.
    match read_folder_location(git, Path::new(first))? {
        Some(FolderLocation::MainWorktree { top, .. }) => Ok(Some(top)),
        // `GitFolder` means that git names no main worktree, and `None` that
        // the `HEAD` at the first entry is damaged. A whole first path never gives
        // `LinkedWorktree`, because it is or holds the common git folder. A path with a
        // line end in it is cut there, and the rest can name any other folder, so then
        // each of the three can come.
        Some(FolderLocation::GitFolder | FolderLocation::LinkedWorktree { .. }) | None => Ok(None),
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
) -> Result<Option<RemoteRepository>, GitQueryError> {
    match git.read_text(folder, &["remote", "get-url", "origin"]) {
        // For a remote without a URL git prints its name, `origin`. That names
        // no host, so the parse gives none.
        Ok(url) => Ok(RemoteRepository::parse(&url)),
        // The URL is not UTF-8. The error holds the whole URL, which can have a
        // password in it, so we drop the error.
        Err(GitQueryError::UnexpectedOutput { .. }) => Ok(None),
        Err(GitQueryError::Git(ProgramExecutionError::UnsuccessfulExit { status, .. }))
            if status.code() == Some(NO_SUCH_REMOTE) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// The start of the full reference of a branch of the remote `origin`.
pub const ORIGIN_BRANCH_PREFIX: &str = "refs/remotes/origin/";
/// The exit status of `git symbolic-ref --quiet` for a reference that is
/// missing or names no other reference.
const NO_SYMBOLIC_REF: i32 = 1;

/// Reads the default branch of the remote `origin`, such as `main`, as the
/// clone recorded it, or none where the clone recorded none. It asks no
/// network, so it does not see that the host changed its default branch later.
/// Fails with `UnexpectedOutput` where the clone's record names no branch of
/// `origin`.
pub fn read_default_branch(git: &Git, folder: &Path) -> Result<Option<String>, GitQueryError> {
    let arguments = ["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"];
    match git.read_text(folder, &arguments) {
        // Someone can point the reference outside the branches of `origin` by
        // hand. It then names no branch of the remote, so that is an error.
        Ok(reference) => reference
            .strip_prefix(ORIGIN_BRANCH_PREFIX)
            .map(|branch| Some(branch.to_owned()))
            .ok_or_else(|| GitQueryError::unexpected_output(folder, &arguments, &reference)),
        Err(GitQueryError::Git(ProgramExecutionError::UnsuccessfulExit { status, .. }))
            if status.code() == Some(NO_SYMBOLIC_REF) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Reads which worktree `folder` lies in, or none where it lies in no
/// repository. Fails with `NoMainWorktree` where git names no main
/// worktree, and with `InsideGitFolder` inside `.git`. Inside the git folder
/// of a submodule it gives the submodule's worktree, as git does.
pub fn read_repository_location(
    git: &Git,
    folder: &Path,
) -> Result<Option<RepositoryLocation>, RepositoryLocationError> {
    // We ask git where the folder lies, and find from there the main worktree
    // and the remote repository.
    //
    // 1. We ask where the folder lies. A folder of no repository ends the
    //    read here, because git can list nothing for it.
    // 2. We read the first entry of git's list of the worktrees, because it
    //    leads to the main worktree. From a main worktree the entry is not
    //    used, and a failure of this read still fails the read of the
    //    worktree.
    // 3. We find the main worktree, or refuse. A main worktree names itself.
    //    From a linked worktree or a git folder we ask git at the first entry.
    //    We do not trust that entry from a main worktree, because it is a git
    //    folder for a submodule and for a repository whose git folder was
    //    split off.
    // 4. We resolve the paths, because git's spelling can differ from the
    //    resolved form by which katai knows a folder, and read the remote
    //    repository.

    // 1. ask where the folder lies
    let query = RepositoryLocationError::Query;
    let Some(location) = read_folder_location(git, folder).map_err(query)? else {
        return Ok(None);
    };

    // 2. read the first entry of git's list
    let first = read_first_worktree(git, folder).map_err(query)?;

    // 3. find the main worktree
    let no_main_worktree = || RepositoryLocationError::NoMainWorktree {
        folder: folder.to_path_buf(),
    };
    let (top, main_top, common_git_folder) = match location {
        FolderLocation::MainWorktree {
            top,
            common_git_folder,
        } => (top.clone(), top, common_git_folder),
        FolderLocation::LinkedWorktree {
            top,
            common_git_folder,
        } => {
            let main_top = read_main_worktree(git, &first)
                .map_err(query)?
                .ok_or_else(no_main_worktree)?;
            (top, main_top, common_git_folder)
        }
        // Where git names a main worktree, the folder lies in its `.git`.
        // Where git names none, it lies in a bare clone or in a git folder
        // that was split off.
        FolderLocation::GitFolder => {
            read_main_worktree(git, &first)
                .map_err(query)?
                .ok_or_else(no_main_worktree)?;
            return Err(RepositoryLocationError::InsideGitFolder {
                folder: folder.to_path_buf(),
            });
        }
    };

    // 4. resolve the paths, read the remote repository
    let resolve = |p: &str| resolve_folder(Path::new(p)).map_err(RepositoryLocationError::File);
    Ok(Some(RepositoryLocation {
        worktree: resolve(&top)?,
        main_worktree: MainWorktreePath::from_resolved(resolve(&main_top)?),
        common_git_folder: resolve(&common_git_folder)?,
        remote_repository: read_remote_repository(git, folder).map_err(query)?,
    }))
}

/// Finds git and reads the worktree around `folder`, or returns `None` where git
/// finds no repository around it, as also for a repository whose `HEAD` is
/// damaged. Fails where git is not found, and as `read_repository_location` does.
pub fn read_repository_around(folder: &Path) -> Result<Option<RepositoryLocation>, Box<dyn Error>> {
    Ok(read_repository_location(&Git::find()?, folder)?)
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

/// Returns the worktree around `folder`. Fails as `read_repository_around` does,
/// and with `NotARepository` where it returns `None`.
pub fn find_repository_around(folder: &Path) -> Result<RepositoryLocation, Box<dyn Error>> {
    read_repository_around(folder)?.ok_or_else(|| {
        NotARepository {
            folder: folder.to_path_buf(),
        }
        .into()
    })
}
