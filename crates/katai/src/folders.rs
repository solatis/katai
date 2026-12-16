//! Where katai keeps its files: the data folder and the settings file of
//! each system or below a home folder, the folder of a repository and of a
//! thread, the read of a file from an offset to its end and the write that
//! replaces a file whole, the change of a file under a lock, for a file
//! that another process may change too, and a lock that is taken without
//! waiting, as the server's.

use std::env;
use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write};
use std::path::{self, Path, PathBuf};

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

#[cfg(test)]
mod tests;

/// The name of katai's folder inside each system folder, which is the
/// program's name.
const KATAI_FOLDER: &str = "katai";
/// The settings file's name, which ADR-7 gives, in the system's folder and
/// below a home.
const SETTINGS_FILE: &str = "config.yaml";
/// The data's own folder below a home, so that the settings file beside it
/// lies outside the folder that the coding agents' sessions may write
/// (ADR-12).
const DATA_FOLDER: &str = "data";
/// The name of the folder of a checkout whose resolved path has no last
/// component, as `/` or `C:\`, where a session can run too.
const ROOT_NAME: &str = "root";

/// What failed while katai found or wrote one of its places.
#[derive(Debug)]
pub enum FoldersError {
    /// The system named no home folder and no home was given, so no system
    /// folder can be found.
    NoUserHomeFolder,
    SettingsInsideData {
        settings_file: PathBuf,
        data_folder: PathBuf,
    },
    CurrentFolderUnreadable {
        given: PathBuf,
        source: io::Error,
    },
    CheckoutUnreadable {
        path: PathBuf,
        source: io::Error,
    },
    PathNotUtf8 {
        path: PathBuf,
    },
    FolderNotMade {
        path: PathBuf,
        source: io::Error,
    },
    /// A folder was made, and the folder that holds it could not be
    /// flushed after it, so the new folder stays and may not survive a
    /// crash. Where the new folder is a thread's, a later call of
    /// `claim_thread_folder` skips its number.
    FolderNotFlushed {
        path: PathBuf,
        source: io::Error,
    },
    /// Every number from the one asked for up to `u32::MAX` has a folder.
    NoThreadNumberLeft {
        threads: PathBuf,
    },
    Write {
        place: PathBuf,
        source: io::Error,
    },
    /// The lock file beside a file could not be opened or locked.
    LockNotTaken {
        lock_file: PathBuf,
        source: io::Error,
    },
    /// A file or a folder is there and could not be read.
    Unreadable {
        place: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for FoldersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoUserHomeFolder => write!(
                f,
                "the system names no home folder, so katai cannot find its folders; give --home or KATAI_HOME"
            ),
            Self::SettingsInsideData {
                settings_file,
                data_folder,
            } => write!(
                f,
                "the settings file {} lies inside the data folder {}, which sessions may write",
                settings_file.display(),
                data_folder.display()
            ),
            Self::CurrentFolderUnreadable { given, source } => write!(
                f,
                "cannot make {} absolute, because the current folder cannot be read: {source}",
                given.display()
            ),
            Self::CheckoutUnreadable { path, source } => {
                write!(
                    f,
                    "cannot resolve the checkout {}: {source}",
                    path.display()
                )
            }
            Self::PathNotUtf8 { path } => {
                write!(f, "the path {} is not UTF-8", path.display())
            }
            Self::FolderNotMade { path, source } => {
                write!(f, "cannot make the folder {}: {source}", path.display())
            }
            Self::FolderNotFlushed { path, source } => write!(
                f,
                "made the folder {} and cannot flush its parent folder: {source}",
                path.display()
            ),
            Self::NoThreadNumberLeft { threads } => {
                write!(f, "no thread number is left in {}", threads.display())
            }
            Self::Write { place, source } => {
                write!(f, "cannot write {}: {source}", place.display())
            }
            Self::LockNotTaken { lock_file, source } => {
                write!(f, "cannot take the lock {}: {source}", lock_file.display())
            }
            Self::Unreadable { place, source } => {
                write!(f, "cannot read {}: {source}", place.display())
            }
        }
    }
}

impl Error for FoldersError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CurrentFolderUnreadable { source, .. }
            | Self::CheckoutUnreadable { source, .. }
            | Self::FolderNotMade { source, .. }
            | Self::FolderNotFlushed { source, .. }
            | Self::Write { source, .. }
            | Self::LockNotTaken { source, .. }
            | Self::Unreadable { source, .. } => Some(source),
            Self::NoUserHomeFolder
            | Self::SettingsInsideData { .. }
            | Self::PathNotUtf8 { .. }
            | Self::NoThreadNumberLeft { .. } => None,
        }
    }
}

/// The values of `--home` and `--config`, or of `KATAI_HOME` and
/// `KATAI_CONFIG`, as they were given.
#[derive(Debug)]
pub struct GivenPaths {
    pub home: Option<PathBuf>,
    pub settings_file: Option<PathBuf>,
}

/// The folders that a user, or a build from a clone, moved katai to, each
/// path non-empty and absolute. Only this module builds one, from
/// `GivenPaths`.
#[derive(Debug)]
pub struct Overrides {
    /// The data moves below this folder into `data/`, and the settings file
    /// to `config.yaml` beside it unless `settings_file` names one.
    home: Option<PathBuf>,
    /// The settings file, wherever the data lies.
    settings_file: Option<PathBuf>,
}

/// Drops an empty value, which is how a shell unsets a variable for one
/// command.
fn without_empty(g: GivenPaths) -> GivenPaths {
    let set = |p: Option<PathBuf>| p.filter(|p| !p.as_os_str().is_empty());
    GivenPaths {
        home: set(g.home),
        settings_file: set(g.settings_file),
    }
}

/// Combines the values of `--home` and `--config` with those of `KATAI_HOME`
/// and `KATAI_CONFIG`. An option beats its own variable, `--home` also beats
/// `KATAI_CONFIG`, and an empty value counts as unset. `--config` with
/// `KATAI_HOME` keeps both, so the data lies below the home and the
/// settings file is the one that `--config` names.
fn combine(options: GivenPaths, variables: GivenPaths) -> GivenPaths {
    let o = without_empty(options);
    let v = without_empty(variables);
    // A build started with `--home` must not read the settings file that the
    // user's shell exports, so `KATAI_CONFIG` counts only without `--home`.
    let settings_variable = if o.home.is_some() {
        None
    } else {
        v.settings_file
    };
    GivenPaths {
        home: o.home.or(v.home),
        settings_file: o.settings_file.or(settings_variable),
    }
}

/// Makes a given path absolute against the current folder, without touching
/// the disk, because the folder may not exist yet. Fixing it once lets the
/// process find the same files after it changes its folder. Fails with
/// `CurrentFolderUnreadable` where the current folder cannot be read.
fn make_absolute(p: PathBuf) -> Result<PathBuf, FoldersError> {
    path::absolute(&p).map_err(|source| FoldersError::CurrentFolderUnreadable { given: p, source })
}

/// Reads `KATAI_HOME` and `KATAI_CONFIG`, combines them with the values of
/// `--home` and `--config`, and makes each absolute against the current
/// folder. Fails with `CurrentFolderUnreadable` where the current folder
/// cannot be read.
pub fn read_overrides(options: GivenPaths) -> Result<Overrides, FoldersError> {
    let variables = GivenPaths {
        home: env::var_os("KATAI_HOME").map(PathBuf::from),
        settings_file: env::var_os("KATAI_CONFIG").map(PathBuf::from),
    };
    let g = combine(options, variables);
    // A path that was not given stays unset, and a given one fails the call
    // where it cannot be made absolute.
    Ok(Overrides {
        home: g.home.map(make_absolute).transpose()?,
        settings_file: g.settings_file.map(make_absolute).transpose()?,
    })
}

/// The two folders of the system that katai's own folders go into.
pub struct SystemFolders {
    /// `$XDG_DATA_HOME` on Linux, `~/Library/Application Support` on macOS
    /// and `%LOCALAPPDATA%` on Windows.
    pub data_folder: PathBuf,
    /// `$XDG_CONFIG_HOME` on Linux, `~/Library/Preferences` on macOS and
    /// `%APPDATA%` on Windows. It lies outside the data folder, which
    /// sessions may write (ADR-12), unless the two XDG folders of Linux are
    /// one, which `katai_folders` refuses.
    pub settings_folder: PathBuf,
}

/// Asks the system for its data and settings folders, or `None` where it
/// names no home folder.
pub fn find_system_folders() -> Option<SystemFolders> {
    // `ProjectDirs` would add a `data` and a `config` level below `katai` on
    // Windows, so katai joins its own folder to the folders of `BaseDirs`.
    BaseDirs::new().map(|b| SystemFolders {
        data_folder: b.data_local_dir().to_path_buf(),
        settings_folder: b.preference_dir().to_path_buf(),
    })
}

/// katai's data folder and its settings file, which lies outside the data
/// folder.
/// Only `katai_folders` builds one, and `data_folder()` and
/// `settings_file()` read it.
#[derive(Debug)]
pub struct KataiFolders {
    data_folder: PathBuf,
    settings_file: PathBuf,
}

impl KataiFolders {
    pub fn data_folder(&self) -> &PathBuf {
        &self.data_folder
    }

    pub fn settings_file(&self) -> &PathBuf {
        &self.settings_file
    }
}

/// Finds katai's data folder and settings file from the overrides and the
/// system's folders. Fails with `NoUserHomeFolder` where a path needs the
/// system's folders and the system named none, and with
/// `SettingsInsideData` where the settings file's path, as given, lies
/// inside the data folder.
pub fn katai_folders(
    o: &Overrides,
    system: Option<&SystemFolders>,
) -> Result<KataiFolders, FoldersError> {
    // Only a path that needs the system's folders fails where the system
    // named none, so a home alone works without them.
    let system = || system.ok_or(FoldersError::NoUserHomeFolder);
    // A home folder moves the data below it, and the system is not asked.
    let data_folder = match &o.home {
        Some(h) => h.join(DATA_FOLDER),
        None => system()?.data_folder.join(KATAI_FOLDER),
    };
    // A named settings file wins over the one of the home and the one of
    // the system.
    let settings_file = match (&o.settings_file, &o.home) {
        (Some(f), _) => f.clone(),
        (None, Some(h)) => h.join(SETTINGS_FILE),
        (None, None) => system()?
            .settings_folder
            .join(KATAI_FOLDER)
            .join(SETTINGS_FILE),
    };
    // Sessions may write the data folder. On Linux the two XDG folders can
    // be one, as `~/.x/katai/config.yaml` inside `~/.x/katai`, and
    // `--config` can name a file inside it. The check reads no disk, so a
    // link into the data folder passes it, as does a `..` on Linux and
    // macOS, where `read_overrides` keeps it. Only whoever names the path
    // can cause that, and the user starts the server that reads the
    // settings (ADR-7).
    if settings_file.starts_with(&data_folder) {
        return Err(FoldersError::SettingsInsideData {
            settings_file,
            data_folder,
        });
    }
    Ok(KataiFolders {
        data_folder,
        settings_file,
    })
}

/// The path of a repository's main checkout, the folder that `git clone`
/// made and not a linked worktree, resolved through every link to its full
/// form, as UTF-8 with forward slashes. The read of a log takes any text
/// as one and does not check its form, because only katai writes a log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CheckoutPath(String);

/// Spells a resolved path as a `CheckoutPath`: UTF-8, with forward slashes.
/// Fails with `PathNotUtf8` where the path is not UTF-8.
fn checkout_path_from(resolved: &Path) -> Result<CheckoutPath, FoldersError> {
    let s = resolved.to_str().ok_or_else(|| FoldersError::PathNotUtf8 {
        path: resolved.to_path_buf(),
    })?;
    // An event in katai's logs names a path with forward slashes (ADR-5).
    // The text that `repository_folder_name` hashes is spelled the same way,
    // so `C:\work\feed` becomes `C:/work/feed`. On Linux and macOS `\` is a
    // character of a name and stays.
    let s = if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.to_owned()
    };
    Ok(CheckoutPath(s))
}

/// Resolves a main checkout's path, through each link and to its full form,
/// and spells it as `checkout_path_from` does. The caller finds the main
/// checkout first, because a linked worktree's path would give another
/// folder name. Fails with
/// `CheckoutUnreadable` where the folder cannot be read, and with
/// `PathNotUtf8` where its resolved path is not UTF-8.
pub fn resolve_checkout(p: &Path) -> Result<CheckoutPath, FoldersError> {
    // dunce strips Windows' `\\?\` prefix from a local path shorter than 260
    // characters. A path that keeps it, as on a network share, still gives
    // the same text at every call, and the repository's folder name comes
    // from that text.
    let resolved = dunce::canonicalize(p).map_err(|source| FoldersError::CheckoutUnreadable {
        path: p.to_path_buf(),
        source,
    })?;
    checkout_path_from(&resolved)
}

/// The path of a folder, resolved through every link to its full form, as
/// UTF-8 with forward slashes. An event holds the folder that a session
/// worked in as a `ResolvedPath`, and that folder may be a linked worktree
/// (ADR-5). Only the read of a log builds one. It takes any text and does
/// not check its form, because only katai writes a log. No function
/// resolves a folder on the disk into one, so no caller of the log passes
/// a session's folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ResolvedPath(String);

/// Names a repository's folder by the checkout's folder name and the first
/// six hex characters of the SHA-256 of its resolved path, as `feed-887c83`
/// for `/Users/a/feed`.
pub fn repository_folder_name(c: &CheckoutPath) -> String {
    // `/` and `C:/` have no last component.
    let name =
        c.0.rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(ROOT_NAME);
    let d = Sha256::digest(c.0.as_bytes());
    // The first three bytes give six hex characters, short enough to type
    // into a search, which two repositories of one user share with a chance
    // of one in sixteen million (ADR-5).
    format!("{name}-{:02x}{:02x}{:02x}", d[0], d[1], d[2])
}

/// Names a thread's folder by its number in at least four digits, as `0041`.
pub fn thread_folder_name(n: u32) -> String {
    // Four digits make the names sort as their numbers below 10000, so a
    // person who lists `threads/` sees the threads in order. No code reads
    // that order, and from thread 10000 on a name has five digits and sorts
    // apart in a plain listing.
    format!("{n:04}")
}

/// Names one thread: the name of its repository's folder in the data
/// folder, as `feed-518cce`, and its number in that repository. A line of
/// a thread's log holds one (ADR-5). The repository's name is taken as it
/// is given or read, and is not checked.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadKey {
    pub repository: String,
    pub number: u32,
}

impl fmt::Display for ThreadKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "thread {} of {}", self.number, self.repository)
    }
}

/// The name of the folder of all repositories in the data folder (ADR-5).
const REPOSITORIES_FOLDER: &str = "repos";
/// The name of the folder of all threads in a repository's folder (ADR-5).
const THREADS_FOLDER: &str = "threads";

/// Returns the folder that holds the threads of the repository whose
/// folder is named `repository`, as `repos/feed-518cce/threads/`.
pub fn threads_folder(data_folder: &Path, repository: &str) -> PathBuf {
    data_folder
        .join(REPOSITORIES_FOLDER)
        .join(repository)
        .join(THREADS_FOLDER)
}

/// Returns the folder of the thread `t`, as
/// `repos/feed-518cce/threads/0041/`.
pub fn thread_folder(data_folder: &Path, t: &ThreadKey) -> PathBuf {
    threads_folder(data_folder, &t.repository).join(thread_folder_name(t.number))
}

/// The name of a log's file, in a thread's folder and in the data folder
/// (ADR-5).
const LOG_FILE: &str = "events.jsonl";

/// Returns the place of the root log, `events.jsonl` in the
/// data folder.
pub fn root_log_place(data_folder: &Path) -> PathBuf {
    data_folder.join(LOG_FILE)
}

/// The name of the server's record in the data folder (ADR-7).
const SERVER_RECORD_FILE: &str = "server.json";

/// Returns the place of the server's record, `server.json` in the data
/// folder.
pub fn server_record_place(data_folder: &Path) -> PathBuf {
    data_folder.join(SERVER_RECORD_FILE)
}

/// Returns the canonical form of the path `p`, with its links and `..`
/// resolved, or `p` as given where it cannot be resolved, as where no
/// folder is there.
pub fn canonical_or_given(p: &Path) -> PathBuf {
    // A path that cannot be resolved, for any cause, is compared by its
    // text. Where that makes one folder look like two, a command does not
    // take its own server for its own, and stops with one of its lines.
    dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Returns whether the texts of the paths `a` and `b` differ at most in
/// case, so that they name one folder where both are canonical. katai
/// compares a folder's path without case on every system, also where the
/// system tells two cases apart, so that a path typed in another case is
/// no mistake and katai behaves the same on every system.
pub fn same_path_text(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Returns the place of the log of the thread `t`, `events.jsonl` in the
/// thread's folder.
pub fn thread_log_place(data_folder: &Path, t: &ThreadKey) -> PathBuf {
    thread_folder(data_folder, t).join(LOG_FILE)
}

/// Returns the number of the thread whose folder has the name `name`, or
/// `None` for a name that is no thread's folder, as `41` or `0041x`.
fn thread_number_of(name: &str) -> Option<u32> {
    // Only a name that `thread_folder_name` writes for its number counts,
    // as `0041`, so that one thread has one folder.
    name.parse().ok().filter(|n| thread_folder_name(*n) == name)
}

/// Lists the names of the folders that `folder` holds, or returns `None`
/// where `folder` is not there. Fails with `Unreadable` where `folder` is
/// there and cannot be listed, as a file of that name, or where an entry
/// cannot be looked at.
fn subfolder_names(folder: &Path) -> Result<Option<Vec<String>>, FoldersError> {
    let unreadable = |place: &Path, source| FoldersError::Unreadable {
        place: place.to_path_buf(),
        source,
    };
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(unreadable(folder, source)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| unreadable(folder, source))?;
        // An entry counts as a folder where it is a folder or a link to
        // one. The folders code follows a link wherever it reads a path,
        // as `resolve_checkout` does, and the listing does the same.
        let place = entry.path();
        let is_folder = match fs::metadata(&place) {
            Ok(m) => m.is_dir(),
            // An entry that is gone, as a link that points at nothing, is
            // no folder.
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            // The listing fails where the disk cannot say what an entry
            // is, so that no thread goes missing without a word.
            Err(source) => return Err(unreadable(&place, source)),
        };
        // An entry whose name is not UTF-8 is passed over, because katai
        // writes no such name.
        if let (true, Ok(name)) = (is_folder, entry.file_name().into_string()) {
            names.push(name);
        }
    }
    Ok(Some(names))
}

/// Lists every thread whose folder the data folder holds, in the order of
/// the repositories' names and the threads' numbers. A data folder
/// without `repos/` and a repository without `threads/` have none. Fails
/// with `Unreadable` where a folder is there and cannot be listed.
pub fn list_threads(data_folder: &Path) -> Result<Vec<ThreadKey>, FoldersError> {
    // A data folder without `repos/` has no thread yet, which is how a
    // first start finds it. Only a folder in `repos/` is a repository, so
    // a file that a file browser leaves there, such as `.DS_Store`, is
    // passed over.
    let repositories = subfolder_names(&data_folder.join(REPOSITORIES_FOLDER))?.unwrap_or_default();
    let mut threads = Vec::new();
    for repository in repositories {
        // A repository has no `threads/` until its first thread is
        // claimed, so only a missing one counts as none. Anything else
        // that cannot be listed fails the listing, because the threads
        // behind it could not be shown.
        let names = subfolder_names(&threads_folder(data_folder, &repository))?.unwrap_or_default();
        // Only a folder whose name `thread_number_of` takes is a thread's,
        // so a file and any other folder are passed over.
        threads.extend(
            names
                .iter()
                .filter_map(|n| thread_number_of(n))
                .map(|number| ThreadKey {
                    repository: repository.clone(),
                    number,
                }),
        );
    }
    // The system lists a folder in any order, and a caller gets one order
    // at every call. The threads sort by their numbers and not by their
    // names, which differ from thread 10000 on.
    threads.sort();
    Ok(threads)
}

/// Flushes a folder's entries to the disk, so that a file renamed into it,
/// or a folder made in it, survives a crash. Windows has no such flush in
/// the standard library, and NTFS logs a rename and a new folder by itself,
/// so only Linux and macOS call it.
#[cfg(unix)]
pub fn flush_folder(f: &Path) -> io::Result<()> {
    fs::File::open(f)?.sync_all()
}

/// Wraps a system error of making `path` as `FoldersError::FolderNotMade`.
fn not_made(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::FolderNotMade {
        path: path.to_path_buf(),
        source,
    }
}

/// Wraps a system error of the flush after `path` was made as
/// `FoldersError::FolderNotFlushed`.
#[cfg(unix)]
fn not_flushed(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::FolderNotFlushed {
        path: path.to_path_buf(),
        source,
    }
}

/// Makes `folder` with each parent that is missing, so that the folders
/// that this call makes survive a crash once it returns. A folder that is
/// already there is not flushed again, also where an earlier call made it
/// and was killed before its flush. Fails with `FolderNotMade` where a
/// folder cannot be made, and on Linux and macOS with `FolderNotFlushed`
/// where the folder that holds a new one cannot be flushed.
pub fn make_folder(folder: &Path) -> Result<(), FoldersError> {
    // A folder survives a crash once the folder that holds it is flushed.
    //
    // 1. We list the folders that are missing, from `folder` up to the
    //    first parent that exists.
    // 2. We make them all.
    // 3. On Linux and macOS we flush the parent of each folder that we
    //    made. Windows logs a new folder by itself.

    // 1. list the missing folders
    // Only Linux and macOS use the list, so Windows does not build it, and
    // no variable goes unused there.
    // The parents of a relative path such as `a/b` end with the empty
    // path, which stands for the current folder and is not missing.
    #[cfg(unix)]
    let missing: Vec<&Path> = folder
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty() && !a.exists())
        .collect();

    // 2. make them
    fs::create_dir_all(folder).map_err(not_made(folder))?;

    // 3. flush each parent
    #[cfg(unix)]
    for m in missing {
        flush_folder(folder_of(m)).map_err(not_flushed(m))?;
    }
    Ok(())
}

/// Takes the first free thread number from `from` on, by making its folder
/// below `threads`, which it makes first where it is missing, and returns
/// the number and the folder. A caller passes the number after the highest
/// it knows (ADR-5). A folder can still exist from that number on, where an
/// earlier claim made it and the caller did not learn of it, as after a
/// crash, so the claim steps past each folder that exists.
///
/// Fails with `FolderNotMade` where `threads` or the thread's folder
/// cannot be made, other than because the folder exists. Fails with
/// `NoThreadNumberLeft` where every number from `from` on is taken. Fails
/// with `FolderNotFlushed` where a folder that holds a new one cannot be
/// flushed after it.
pub fn claim_thread_folder(threads: &Path, from: u32) -> Result<(u32, PathBuf), FoldersError> {
    // The first thread of a repository finds no `threads/` and no folder
    // of the repository. The thread's first event rests on both, so they
    // must survive a crash with it.
    make_folder(threads)?;
    let mut n = from;
    loop {
        let folder = threads.join(thread_folder_name(n));
        match fs::create_dir(&folder) {
            Ok(()) => {
                // An event that names the thread is written after this, and
                // the folder must survive a crash with it.
                #[cfg(unix)]
                flush_folder(threads).map_err(not_flushed(&folder))?;
                return Ok((n, folder));
            }
            // A folder that exists means its number is taken. `create_dir`
            // fails for the second of two writers that make the same folder,
            // so only one of them takes the number.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                n = n
                    .checked_add(1)
                    .ok_or_else(|| FoldersError::NoThreadNumberLeft {
                        threads: threads.to_path_buf(),
                    })?;
            }
            Err(source) => return Err(not_made(&folder)(source)),
        }
    }
}

/// Returns the folder that holds `place`, or the current folder `.` where
/// `place` names no folder, as for a bare file name.
pub fn folder_of(place: &Path) -> &Path {
    // `Path::parent` gives an empty path for a bare file name, and
    // `NamedTempFile::new_in` needs a folder.
    match place.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Wraps a system error of a write of `place` as `FoldersError::Write`.
fn write_error(place: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::Write {
        place: place.to_path_buf(),
        source,
    }
}

/// Replaces the file at `place` with `bytes`, so that a reader sees the old
/// file or the new one and never a part, also after a crash once it
/// returns. A link at `place` is replaced by a file, and on Linux and macOS
/// the new file can be read only by its owner, as the temporary file was.
/// Fails with `Write`, and
/// leaves no temporary file, where the temporary file cannot be written or
/// the rename fails, as on Windows when another program holds the file
/// open. Also
/// fails with `Write` where the folder cannot be flushed after the rename,
/// and then the new bytes lie at `place` but may not survive a crash.
pub fn write_whole(place: &Path, bytes: &[u8]) -> Result<(), FoldersError> {
    // We write the bytes into a temporary file beside the place and rename
    // it onto the place (ADR-5).
    //
    // 1. We create the temporary file in the place's own folder, because a
    //    rename moves a file only within one filesystem.
    // 2. We write the bytes and flush them to the disk before the rename, so
    //    that a crash after the rename cannot leave the file empty on a
    //    filesystem that delays writes, such as ext4.
    // 3. We rename the temporary file onto the place.
    // 4. On Linux and macOS we flush the folder, so that the rename itself
    //    survives a crash before an event names the file.

    // 1. create beside the place
    let mut t = NamedTempFile::new_in(folder_of(place)).map_err(write_error(place))?;

    // 2. write and flush
    t.write_all(bytes).map_err(write_error(place))?;
    t.as_file().sync_all().map_err(write_error(place))?;

    // 3. rename onto the place
    // The error holds the temporary file, which is dropped here and so
    // removed.
    t.persist(place).map_err(|e| write_error(place)(e.error))?;

    // 4. flush the folder
    #[cfg(unix)]
    flush_folder(folder_of(place)).map_err(write_error(place))?;
    Ok(())
}

/// Reads the file at `place` from the byte `offset` to its end, or returns
/// `None` where no file is there. Fails with `Unreadable`.
pub fn read_from(place: &Path, offset: u64) -> Result<Option<Vec<u8>>, FoldersError> {
    // A read takes no lock. `write_whole` replaces a file by a rename, so a
    // reader sees the old file or the new one (ADR-5). A log grows at its
    // end, and its reader stops before a line without its line feed. In the
    // server the log's writer task truncates only the bytes past the offset
    // that its projection task may read, and only while no read of the
    // projection runs, because the writer writes and truncates only once
    // the projection has folded what is synced. So a reader never meets a
    // truncation.
    let unreadable = |source| FoldersError::Unreadable {
        place: place.to_path_buf(),
        source,
    };
    let mut f = match File::open(place) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(unreadable(source)),
    };
    f.seek(SeekFrom::Start(offset)).map_err(unreadable)?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).map_err(unreadable)?;
    Ok(Some(bytes))
}

/// The suffix of a lock file's name, as `config.yaml.lock` beside
/// `config.yaml`.
const LOCK_SUFFIX: &str = ".lock";

/// A lock that this process holds on the lock file of a place. Dropping
/// it gives the lock back.
#[derive(Debug)]
pub struct HeldLock {
    /// The open lock file. The system gives the lock back when this handle
    /// closes, also after a crash, and nothing reads the field.
    _file: File,
}

/// A file whose lock this process holds, with the bytes that it held when
/// the lock was taken. Dropping it gives the lock back and writes nothing.
#[derive(Debug)]
pub struct LockedFile {
    place: PathBuf,
    lock: HeldLock,
    bytes: Option<Vec<u8>>,
}

/// Returns the path of the lock file of the file at `place`.
pub fn lock_file_of(place: &Path) -> PathBuf {
    // The suffix follows the whole name, so `config.yaml` and `config.json`
    // in one folder have two locks.
    let mut lock_file = place.as_os_str().to_owned();
    lock_file.push(LOCK_SUFFIX);
    PathBuf::from(lock_file)
}

/// Wraps a system error of opening or locking `lock_file` as
/// `FoldersError::LockNotTaken`.
fn lock_not_taken(lock_file: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::LockNotTaken {
        lock_file: lock_file.to_path_buf(),
        source,
    }
}

/// Makes the folder of `place` and opens the lock file beside it, and
/// returns the lock file's path and its open handle, which holds no lock
/// yet. Fails with `FolderNotMade`, `FolderNotFlushed` or `LockNotTaken`.
fn open_lock_file(place: &Path) -> Result<(PathBuf, File), FoldersError> {
    // The lock file lies in the folder of the place, which may not exist
    // yet, as on a first start. The folder must survive a crash, because
    // later writes put files into it.
    make_folder(folder_of(place))?;
    let lock_file = lock_file_of(place);
    // The lock is a file of its own, because the place itself is replaced
    // by a rename, and a lock on the old file would not hold for the new
    // one.
    let f = OpenOptions::new()
        .create(true)
        // The lock file is never emptied or removed, because a process that
        // already waits would then hold the lock of a removed file while a
        // later one locks a new file.
        .truncate(false)
        .write(true)
        .open(&lock_file)
        .map_err(lock_not_taken(&lock_file))?;
    Ok((lock_file, f))
}

/// Takes the lock of the file at `place` where no other process holds it,
/// and returns `None` where one does. It does not wait and reads nothing.
/// Fails with `FolderNotMade`, `FolderNotFlushed` or `LockNotTaken`.
pub fn lock_without_wait(place: &Path) -> Result<Option<HeldLock>, FoldersError> {
    let (lock_file, f) = open_lock_file(place)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(HeldLock { _file: f })),
        // Another process holds the lock, which is an answer and no
        // failure.
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(source)) => Err(lock_not_taken(&lock_file)(source)),
    }
}

/// Takes the lock of the file at `place` and reads the file, to change a
/// file that another process may change too. The file need not exist. The
/// caller decides on the returned bytes and then replaces the file or
/// drops the value. `place` must hold no link, because the write would
/// replace the link by a file. Fails with `FolderNotMade`,
/// `FolderNotFlushed`, `LockNotTaken` or `Unreadable`.
pub fn lock_for_edit(place: &Path) -> Result<LockedFile, FoldersError> {
    // We take the lock and read the file under it.
    //
    // 1. We open the lock file beside the place and wait for its lock. A
    //    thread that still holds the lock of this place would wait for
    //    itself here.
    // 2. We read the place under the lock, so that the caller decides on
    //    what the last writer left.

    // 1. open and lock the lock file
    let (lock_file, f) = open_lock_file(place)?;
    f.lock().map_err(lock_not_taken(&lock_file))?;
    let lock = HeldLock { _file: f };

    // 2. read under the lock
    let bytes = read_from(place, 0)?;
    Ok(LockedFile {
        place: place.to_path_buf(),
        lock,
        bytes,
    })
}

impl LockedFile {
    /// Returns the bytes of the file, or `None` where no file was there.
    pub fn bytes(&self) -> Option<&[u8]> {
        self.bytes.as_deref()
    }

    /// Replaces the file with `bytes` and gives the lock back. Fails with
    /// `Write`.
    pub fn replace(self, bytes: &[u8]) -> Result<(), FoldersError> {
        let written = write_whole(&self.place, bytes);
        // The lock is given back only after the rename, so the next holder
        // of the lock reads the new file.
        drop(self.lock);
        written
    }
}
