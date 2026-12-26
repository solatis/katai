//! Where katai keeps its files: the data folder and the user's settings file,
//! which lie where each system puts such files or below a home folder, the
//! settings file of a repository, and the folder of a repository and of a
//! unit. It also holds the read of a file from an offset to its end, the
//! write that replaces a file whole, the change of a file under a lock, for a
//! file that another process may change too, and a lock that is taken without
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
/// The name of a settings file: the user's (ADR-7), in the system's folder
/// and below a home, and a repository's (ADR-19), in its main checkout.
const SETTINGS_FILE: &str = "config.yaml";
/// The name of katai's folder in a main checkout (ADR-19).
const CHECKOUT_KATAI_FOLDER: &str = ".katai";
/// The data's own folder below a home, so that the settings file beside it
/// lies outside the folder that the coding agents' sessions may write
/// (ADR-12).
const DATA_FOLDER: &str = "data";
/// The name of the folder of a unit's artifacts in the unit's folder. Only
/// artifacts lie in it, and katai's own files of the unit lie beside it.
const ARTIFACTS_FOLDER: &str = "artifacts";
/// The name of the folder of a checkout whose resolved path has no last
/// component, as `/` or `C:\`, where a session can run too.
const ROOT_NAME: &str = "root";

/// What failed while katai found or wrote one of its paths.
#[derive(Debug)]
pub enum FoldersError {
    /// The system named no home folder and no home was given, so no system
    /// folder can be found.
    NoUserHomeFolder,
    SettingsInsideData {
        user_settings_file: PathBuf,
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
    /// synced after it, so the new folder stays and may not survive a
    /// crash. Where the new folder is a unit's, a later call of
    /// `claim_work_unit_folder` skips its number.
    FolderNotSynced {
        path: PathBuf,
        source: io::Error,
    },
    /// Every number from the one asked for up to `u32::MAX` has a folder.
    NoWorkUnitNumberLeft {
        work_units: PathBuf,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
    /// The lock file beside a file could not be opened or locked.
    LockNotTaken {
        lock_file: PathBuf,
        source: io::Error,
    },
    /// A file or a folder is there and could not be read.
    Unreadable {
        path: PathBuf,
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
                user_settings_file,
                data_folder,
            } => write!(
                f,
                "the settings file {} lies inside the data folder {}, which sessions may write",
                user_settings_file.display(),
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
            Self::FolderNotSynced { path, source } => write!(
                f,
                "made the folder {} and cannot sync its parent folder: {source}",
                path.display()
            ),
            Self::NoWorkUnitNumberLeft { work_units } => {
                write!(f, "no unit number is left in {}", work_units.display())
            }
            Self::Write { path, source } => {
                write!(f, "cannot write {}: {source}", path.display())
            }
            Self::LockNotTaken { lock_file, source } => {
                write!(f, "cannot take the lock {}: {source}", lock_file.display())
            }
            Self::Unreadable { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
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
            | Self::FolderNotSynced { source, .. }
            | Self::Write { source, .. }
            | Self::LockNotTaken { source, .. }
            | Self::Unreadable { source, .. } => Some(source),
            Self::NoUserHomeFolder
            | Self::SettingsInsideData { .. }
            | Self::PathNotUtf8 { .. }
            | Self::NoWorkUnitNumberLeft { .. } => None,
        }
    }
}

/// The values of `--home` and `--config`, or of `KATAI_HOME` and
/// `KATAI_CONFIG`, as they were given.
#[derive(Debug)]
pub struct RawPathOverrides {
    pub home: Option<PathBuf>,
    pub user_settings_file: Option<PathBuf>,
}

/// The folders that a user, or a build from a clone, moved katai to, each
/// path non-empty and absolute. Only this module builds one, from
/// `RawPathOverrides`.
#[derive(Debug)]
pub struct PathOverrides {
    /// The data moves below this folder into `data/`, and the settings file
    /// to `config.yaml` beside it unless `user_settings_file` names one.
    home: Option<PathBuf>,
    /// The settings file, wherever the data lies.
    user_settings_file: Option<PathBuf>,
}

/// Drops an empty value, which is how a shell unsets a variable for one
/// command.
fn without_empty(g: RawPathOverrides) -> RawPathOverrides {
    let non_empty = |p: Option<PathBuf>| p.filter(|p| !p.as_os_str().is_empty());
    RawPathOverrides {
        home: non_empty(g.home),
        user_settings_file: non_empty(g.user_settings_file),
    }
}

/// Combines the values of `--home` and `--config` with those of `KATAI_HOME`
/// and `KATAI_CONFIG`. An option beats its own variable, `--home` also beats
/// `KATAI_CONFIG`, and an empty value counts as unset. `--config` with
/// `KATAI_HOME` keeps both, so the data lies below the home and the
/// settings file is the one that `--config` names.
fn combine(options: RawPathOverrides, variables: RawPathOverrides) -> RawPathOverrides {
    let o = without_empty(options);
    let v = without_empty(variables);
    // A build started with `--home` must not read the settings file that the
    // user's shell exports, so `KATAI_CONFIG` counts only without `--home`.
    let settings_variable = if o.home.is_some() {
        None
    } else {
        v.user_settings_file
    };
    RawPathOverrides {
        home: o.home.or(v.home),
        user_settings_file: o.user_settings_file.or(settings_variable),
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
pub fn read_overrides(options: RawPathOverrides) -> Result<PathOverrides, FoldersError> {
    let variables = RawPathOverrides {
        home: env::var_os("KATAI_HOME").map(PathBuf::from),
        user_settings_file: env::var_os("KATAI_CONFIG").map(PathBuf::from),
    };
    let g = combine(options, variables);
    // A path that was not given stays unset, and a given one fails the call
    // where it cannot be made absolute.
    Ok(PathOverrides {
        home: g.home.map(make_absolute).transpose()?,
        user_settings_file: g.user_settings_file.map(make_absolute).transpose()?,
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
    /// one, which `katai_paths` refuses.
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
/// Only `katai_paths` builds one, and `data_folder()` and
/// `user_settings_file()` read it.
#[derive(Debug)]
pub struct KataiPaths {
    data_folder: PathBuf,
    user_settings_file: PathBuf,
}

impl KataiPaths {
    pub fn data_folder(&self) -> &PathBuf {
        &self.data_folder
    }

    pub fn user_settings_file(&self) -> &PathBuf {
        &self.user_settings_file
    }
}

/// Finds katai's data folder and settings file from the overrides and the
/// system's folders. Fails with `NoUserHomeFolder` where a path needs the
/// system's folders and the system named none, and with
/// `SettingsInsideData` where the settings file's path, as given, lies
/// inside the data folder.
pub fn katai_paths(
    o: &PathOverrides,
    system: Option<&SystemFolders>,
) -> Result<KataiPaths, FoldersError> {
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
    let user_settings_file = match (&o.user_settings_file, &o.home) {
        (Some(f), _) => f.clone(),
        (None, Some(h)) => h.join(SETTINGS_FILE),
        (None, None) => system()?
            .settings_folder
            .join(KATAI_FOLDER)
            .join(SETTINGS_FILE),
    };
    // Sessions may write the data folder. On Linux the two XDG folders can
    // be one, as `~/.x/katai/config.yaml` inside `~/.x/katai`, and
    // `--config` can name a file inside it. The check compares the texts of
    // the paths and reads no disk. So it misses a link into the data
    // folder, and on Linux and macOS a `..`, which `read_overrides` keeps.
    // Only the user who names the path can cause that, and the user starts
    // the server that reads the settings (ADR-7).
    if user_settings_file.starts_with(&data_folder) {
        return Err(FoldersError::SettingsInsideData {
            user_settings_file,
            data_folder,
        });
    }
    Ok(KataiPaths {
        data_folder,
        user_settings_file,
    })
}

/// Spells a resolved path as katai stores it: UTF-8, with forward slashes.
/// Fails with `PathNotUtf8` where the path is not UTF-8.
fn to_slash(resolved: &Path) -> Result<String, FoldersError> {
    let s = resolved.to_str().ok_or_else(|| FoldersError::PathNotUtf8 {
        path: resolved.to_path_buf(),
    })?;
    // An event in katai's logs names a path with forward slashes (ADR-5).
    // The text that `repository_folder_name` hashes is spelled the same way,
    // so `C:\work\feed` becomes `C:/work/feed`. On Linux and macOS `\` is a
    // character of a name and stays.
    Ok(if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.to_owned()
    })
}

/// The path of a folder, resolved through every link to its full form, as
/// UTF-8 with forward slashes. An event holds the folder that a session
/// worked in as a `ResolvedPath`, and that folder may be a linked worktree
/// (ADR-5). `resolve_folder` builds one from a folder on the disk. The read
/// of a log takes any text as one and does not check its form, because only
/// katai writes a log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ResolvedPath(String);

impl ResolvedPath {
    /// Returns the path as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Resolves the path of a folder, through each link and to its full form.
/// Fails with `CheckoutUnreadable` where the path does not resolve, as for a
/// folder that is gone, and with `PathNotUtf8` where its resolved path is not
/// UTF-8. The first error speaks of a checkout, because every caller passes
/// one.
pub fn resolve_folder(p: &Path) -> Result<ResolvedPath, FoldersError> {
    // dunce strips Windows' `\\?\` prefix from a local path shorter than 260
    // characters. A path that keeps it, as on a network share, still gives
    // the same text at every call, and the repository's folder name comes
    // from that text.
    let resolved = dunce::canonicalize(p).map_err(|source| FoldersError::CheckoutUnreadable {
        path: p.to_path_buf(),
        source,
    })?;
    to_slash(&resolved).map(ResolvedPath)
}

/// The path of the folder that git takes for a repository's main checkout. It
/// has the form of a `ResolvedPath` and is never the path of a linked
/// worktree. The read of a log takes any text as one and does not check its
/// form, because only katai writes a log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MainCheckoutPath(String);

impl MainCheckoutPath {
    /// Takes the resolved path of a main checkout. The caller has found the
    /// main checkout, because a linked worktree's path would give the
    /// repository another folder name.
    pub fn from_resolved(r: ResolvedPath) -> Self {
        Self(r.0)
    }

    /// Returns the path.
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }
}

/// Returns the path of the settings file of the repository with the main
/// checkout `c`, `.katai/config.yaml` in it. A linked worktree has the same
/// one, because a repository has one set of settings (ADR-19). One layout is
/// an exception: `git init --separate-git-dir` can put the git folder at
/// `/store/.git`, and git then takes `/store` for the main checkout of a
/// linked worktree (ADR-23). The path lies in `/store` there, so the settings
/// of the main checkout are not found, and a change writes the file there.
pub fn repository_settings_path(c: &MainCheckoutPath) -> PathBuf {
    c.as_path().join(CHECKOUT_KATAI_FOLDER).join(SETTINGS_FILE)
}

/// Names a repository's folder by the checkout's folder name and the first
/// six hex characters of the SHA-256 of its resolved path, as `feed-887c83`
/// for `/Users/a/feed`.
pub fn repository_folder_name(c: &MainCheckoutPath) -> String {
    // `/` and `C:/` have no last component.
    let name =
        c.0.rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(ROOT_NAME);
    let d = Sha256::digest(c.0.as_bytes());
    // The first three bytes give six hex characters. A person can type them
    // into a search, and two repositories share them with a chance of one in
    // sixteen million (ADR-23).
    format!("{name}-{:02x}{:02x}{:02x}", d[0], d[1], d[2])
}

/// Names a unit's folder by its number in at least four digits, as `0041`.
pub fn work_unit_folder_name(n: u32) -> String {
    // Four digits make the names sort as their numbers below 10000, so a
    // person who lists `work_units/` sees the units in order. No code reads
    // that order, and from unit 10000 on a name has five digits and sorts
    // apart in a plain listing.
    format!("{n:04}")
}

/// Names one unit: the name of its repository's folder in the data
/// folder, as `feed-518cce`, and its number in that repository. A line of
/// a unit's log holds one (ADR-5). The repository's name is taken as it
/// is given or read, and is not checked.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitKey {
    pub repository: String,
    pub number: u32,
}

impl fmt::Display for WorkUnitKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unit {} of {}", self.number, self.repository)
    }
}

/// The name of the folder of all repositories in the data folder (ADR-23).
const REPOSITORIES_FOLDER: &str = "repos";
/// The folder of the work units of one repository, `work_units/` in its folder.
const WORK_UNITS_FOLDER: &str = "work_units";

/// Returns the folder that holds the units of the repository whose
/// folder is named `repository`, as `repos/feed-518cce/work_units/`.
pub fn work_units_folder(data_folder: &Path, repository: &str) -> PathBuf {
    data_folder
        .join(REPOSITORIES_FOLDER)
        .join(repository)
        .join(WORK_UNITS_FOLDER)
}

/// Returns the folder of the unit `u`, as
/// `repos/feed-518cce/work_units/0041/`.
pub fn work_unit_folder(data_folder: &Path, u: &WorkUnitKey) -> PathBuf {
    work_units_folder(data_folder, &u.repository).join(work_unit_folder_name(u.number))
}

/// The name of a log's file, in a unit's folder and in the data folder
/// (ADR-5).
const LOG_FILE: &str = "events.jsonl";

/// Returns the path of the root log, `events.jsonl` in the
/// data folder.
pub fn root_log_path(data_folder: &Path) -> PathBuf {
    data_folder.join(LOG_FILE)
}

/// The name of the server's record in the data folder (ADR-7).
const SERVER_RECORD_FILE: &str = "server.json";

/// Returns the path of the server's record, `server.json` in the data
/// folder.
pub fn server_record_path(data_folder: &Path) -> PathBuf {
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
/// case. katai counts two such canonical paths as one folder on every
/// system, also where the system tells two cases apart, so that a path
/// typed in another case is no mistake and katai behaves the same on every
/// system.
pub fn paths_eq_ignore_case(a: &Path, b: &Path) -> bool {
    // A capital sigma at the end of a word becomes `\u{3c2}` in lower case,
    // and anywhere else `\u{3c3}`. Both are forms of one letter, so the final
    // form is brought into the other one.
    let fold = |p: &Path| {
        p.to_string_lossy()
            .to_lowercase()
            .replace('\u{3c2}', "\u{3c3}")
    };
    fold(a) == fold(b)
}

/// Returns the path of the log of the unit `u`, `events.jsonl` in the
/// unit's folder.
pub fn work_unit_log_path(data_folder: &Path, u: &WorkUnitKey) -> PathBuf {
    work_unit_folder(data_folder, u).join(LOG_FILE)
}

/// Returns the number of the unit whose folder has the name `name`, or
/// `None` for a name that is no unit's folder, as `41` or `0041x`.
fn work_unit_number_of(name: &str) -> Option<u32> {
    // Only a name that `work_unit_folder_name` writes for its number counts,
    // as `0041`, so that one unit has one folder.
    name.parse()
        .ok()
        .filter(|n| work_unit_folder_name(*n) == name)
}

/// Wraps a system error of the read of `path` as `FoldersError::Unreadable`.
fn unreadable(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::Unreadable {
        path: path.to_path_buf(),
        source,
    }
}

/// Returns the entries of `folder` in the order that the system gives, or
/// `None` where `folder` is not there. Fails with `Unreadable` where
/// `folder` is there and cannot be listed, such as when it is a file.
fn folder_entries(folder: &Path) -> Result<Option<Vec<fs::DirEntry>>, FoldersError> {
    match fs::read_dir(folder) {
        Ok(entries) => entries
            .collect::<Result<_, _>>()
            .map(Some)
            .map_err(unreadable(folder)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(unreadable(folder)(source)),
    }
}

/// Lists the names of the folders that `folder` holds, or returns `None`
/// where `folder` is not there. Fails with `Unreadable` where `folder` is
/// there and cannot be listed, such as when it is a file, or where an entry
/// cannot be looked at.
fn subfolder_names(folder: &Path) -> Result<Option<Vec<String>>, FoldersError> {
    let Some(entries) = folder_entries(folder)? else {
        return Ok(None);
    };
    let mut names = Vec::new();
    for entry in entries {
        // An entry counts as a folder where it is a folder or a link to
        // one, because a link is followed here as `resolve_folder` follows
        // it.
        let path = entry.path();
        let is_folder = match fs::metadata(&path) {
            Ok(m) => m.is_dir(),
            // An entry that is gone, as a link that points at nothing, is
            // no folder.
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            // The listing fails where the disk cannot say what an entry
            // is, so that no unit goes missing without a word.
            Err(source) => return Err(unreadable(&path)(source)),
        };
        // An entry whose name is not UTF-8 is passed over, because katai
        // writes no such name.
        if let (true, Ok(name)) = (is_folder, entry.file_name().into_string()) {
            names.push(name);
        }
    }
    Ok(Some(names))
}

/// Lists every unit whose folder the data folder holds, in the order of
/// the repositories' names and the units' numbers. A data folder
/// without `repos/` and a repository without `work_units/` have none. Fails
/// with `Unreadable` where a folder is there and cannot be listed.
pub fn list_work_units(data_folder: &Path) -> Result<Vec<WorkUnitKey>, FoldersError> {
    // A data folder without `repos/` has no unit yet, which is how a
    // first start finds it. Only a folder in `repos/` is a repository, so
    // a file that a file browser leaves there, such as `.DS_Store`, is
    // passed over.
    let repositories = subfolder_names(&data_folder.join(REPOSITORIES_FOLDER))?.unwrap_or_default();
    let mut work_units = Vec::new();
    for repository in repositories {
        // A repository has no `work_units/` until its first unit is
        // claimed, so only a missing one counts as none. Anything else
        // that cannot be listed fails the listing, because the units
        // behind it could not be shown.
        let names =
            subfolder_names(&work_units_folder(data_folder, &repository))?.unwrap_or_default();
        // Only a folder whose name `work_unit_number_of` takes is a unit's,
        // so a file and any other folder are passed over.
        work_units.extend(
            names
                .iter()
                .filter_map(|n| work_unit_number_of(n))
                .map(|number| WorkUnitKey {
                    repository: repository.clone(),
                    number,
                }),
        );
    }
    // The system lists a folder in any order, and a caller gets one order
    // at every call. The units sort by their numbers and not by their
    // names, which differ from unit 10000 on.
    work_units.sort();
    Ok(work_units)
}

/// Returns the folder of the artifacts of the unit whose folder is
/// `work_unit_folder`. An artifact is a file that a stage writes for the
/// unit, such as a plan.
pub fn artifacts_folder(work_unit_folder: &Path) -> PathBuf {
    work_unit_folder.join(ARTIFACTS_FOLDER)
}

/// Adds the path of each file below `folder`, at every depth, to `found`.
/// Each path is relative to `folder`, with `prefix` before it, which is
/// empty or ends with a slash. Fails with `Unreadable` or `PathNotUtf8`.
fn collect_file_paths(
    folder: &Path,
    prefix: &str,
    found: &mut Vec<String>,
) -> Result<(), FoldersError> {
    // A folder that is not there has no files. A unit has no folder of
    // artifacts before its first artifact, and a folder may be deleted
    // while the folder that holds it is listed.
    for entry in folder_entries(folder)?.unwrap_or_default() {
        let path = entry.path();
        // This type does not follow a link, so a link is neither a file nor
        // a folder here. It is passed over without an error, because its
        // case is not worth the code of one (ADR-24).
        let entry_type = entry.file_type().map_err(unreadable(&path))?;
        if !entry_type.is_file() && !entry_type.is_dir() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| FoldersError::PathNotUtf8 { path: path.clone() })?;
        if entry_type.is_dir() {
            collect_file_paths(&path, &format!("{prefix}{name}/"), found)?;
        } else {
            found.push(format!("{prefix}{name}"));
        }
    }
    Ok(())
}

/// Lists the artifacts of the unit whose folder is `work_unit_folder`: the
/// path of each file in its folder `artifacts`, at every depth and also
/// where a name starts with a dot. The paths are relative to that folder,
/// have forward slashes, as `checks/a.md`, and are sorted. They are the
/// names as the disk has them, also one that an `ArtifactPath` refuses, such
/// as one with a colon, so that the caller can name that file. Fails with
/// `Unreadable`, and with `PathNotUtf8` for a name that is not UTF-8,
/// because a log holds paths as text.
pub fn list_artifacts(work_unit_folder: &Path) -> Result<Vec<String>, FoldersError> {
    let mut paths = Vec::new();
    collect_file_paths(&artifacts_folder(work_unit_folder), "", &mut paths)?;
    // The system lists a folder in any order, and the sort gives an event
    // its files in one order at every call.
    paths.sort();
    Ok(paths)
}

/// Syncs a folder's entries to the disk, so that a file renamed into it,
/// or a folder made in it, survives a crash. Windows has no such sync in
/// the standard library, and NTFS logs a rename and a new folder by itself,
/// so only Linux and macOS call it.
#[cfg(unix)]
pub fn sync_folder(f: &Path) -> io::Result<()> {
    fs::File::open(f)?.sync_all()
}

/// Wraps a system error of making `path` as `FoldersError::FolderNotMade`.
fn not_made(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::FolderNotMade {
        path: path.to_path_buf(),
        source,
    }
}

/// Wraps a system error of the sync after `path` was made as
/// `FoldersError::FolderNotSynced`.
#[cfg(unix)]
fn not_synced(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::FolderNotSynced {
        path: path.to_path_buf(),
        source,
    }
}

/// Makes `folder` with each parent that is missing, so that the folders
/// that this call makes survive a crash once it returns. A folder that is
/// already there is not synced again, also where an earlier call made it
/// and was killed before its sync. Fails with `FolderNotMade` where a
/// folder cannot be made, and on Linux and macOS with `FolderNotSynced`
/// where the folder that holds a new one cannot be synced.
pub fn make_folder(folder: &Path) -> Result<(), FoldersError> {
    // A folder survives a crash once the folder that holds it is synced.
    //
    // 1. We list the folders that are missing, from `folder` up to the
    //    first parent that exists.
    // 2. We make them all.
    // 3. On Linux and macOS we sync the parent of each folder that we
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

    // 3. sync each parent
    #[cfg(unix)]
    for m in missing {
        sync_folder(folder_of(m)).map_err(not_synced(m))?;
    }
    Ok(())
}

/// Takes the first free unit number from `from` on, by making its folder
/// below `work_units`, which it makes first where it is missing, and returns
/// the number and the folder. A caller passes the number after the highest
/// it knows (ADR-24). A folder can still exist from that number on, where an
/// earlier claim made it and the caller did not learn of it, as after a
/// crash, so the claim steps past each folder that exists.
///
/// Fails with `FolderNotMade` where `work_units` or the unit's folder
/// cannot be made, other than because the folder exists. Fails with
/// `NoWorkUnitNumberLeft` where every number from `from` on is taken. Fails
/// with `FolderNotSynced` where a folder that holds a new one cannot be
/// synced after it.
pub fn claim_work_unit_folder(
    work_units: &Path,
    from: u32,
) -> Result<(u32, PathBuf), FoldersError> {
    // The first unit of a repository finds no `work_units/` and no folder
    // of the repository. The unit's first event rests on both, so they
    // must survive a crash with it.
    make_folder(work_units)?;
    let mut n = from;
    loop {
        let folder = work_units.join(work_unit_folder_name(n));
        match fs::create_dir(&folder) {
            Ok(()) => {
                // An event that names the unit is written after this, and
                // the folder must survive a crash with it.
                #[cfg(unix)]
                sync_folder(work_units).map_err(not_synced(&folder))?;
                return Ok((n, folder));
            }
            // A folder that exists means its number is taken. `create_dir`
            // fails for the second of two writers that make the same folder,
            // so only one of them takes the number.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                n = n
                    .checked_add(1)
                    .ok_or_else(|| FoldersError::NoWorkUnitNumberLeft {
                        work_units: work_units.to_path_buf(),
                    })?;
            }
            Err(source) => return Err(not_made(&folder)(source)),
        }
    }
}

/// Returns the folder that holds `path`, or the current folder `.` where
/// `path` names no folder, as for a bare file name.
pub fn folder_of(path: &Path) -> &Path {
    // `Path::parent` gives an empty path for a bare file name, and
    // `NamedTempFile::new_in` needs a folder.
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Wraps a system error of a write of `path` as `FoldersError::Write`.
fn write_error(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::Write {
        path: path.to_path_buf(),
        source,
    }
}

/// Replaces the file at `path` with `bytes`, so that a reader sees the old
/// file or the new one and never a part, also after a crash once it
/// returns. A link at `path` is replaced by a file, and on Linux and macOS
/// the new file can be read only by its owner, as the temporary file was.
/// Fails with `Write`, and
/// leaves no temporary file, where the temporary file cannot be written or
/// the rename fails, as on Windows when another program holds the file
/// open. Also
/// fails with `Write` where the folder cannot be synced after the rename,
/// and then the new bytes lie at `path` but may not survive a crash.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FoldersError> {
    // We write the bytes into a temporary file beside the target path and
    // rename it onto that path (ADR-25).
    //
    // 1. We create the temporary file in the folder of the path, because a
    //    rename moves a file only within one filesystem.
    // 2. We write the bytes and flush them to the disk before the rename, so
    //    that a crash after the rename cannot leave the file empty on a
    //    filesystem that delays writes, such as ext4.
    // 3. We rename the temporary file onto the path.
    // 4. On Linux and macOS we sync the folder, so that the rename itself
    //    survives a crash before an event names the file.

    // 1. create beside the path
    let mut t = NamedTempFile::new_in(folder_of(path)).map_err(write_error(path))?;

    // 2. write and flush
    t.write_all(bytes).map_err(write_error(path))?;
    t.as_file().sync_all().map_err(write_error(path))?;

    // 3. rename onto the path
    // The error holds the temporary file, which is dropped here and so
    // removed.
    t.persist(path).map_err(|e| write_error(path)(e.error))?;

    // 4. sync the folder
    #[cfg(unix)]
    sync_folder(folder_of(path)).map_err(write_error(path))?;
    Ok(())
}

/// The byte offset at the start of a file, from which `read_from` reads the
/// whole file.
pub const FROM_THE_START: u64 = 0;

/// Reads the file at `path` from the byte `offset` to its end, or returns
/// `None` where no file is there. Fails with `Unreadable`.
pub fn read_from(path: &Path, offset: u64) -> Result<Option<Vec<u8>>, FoldersError> {
    // A read takes no lock. `write_atomic` replaces a file by a rename, so a
    // reader of a file that katai wrote sees the old file or the new one
    // (ADR-25).
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(unreadable(path)(source)),
    };
    f.seek(SeekFrom::Start(offset)).map_err(unreadable(path))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).map_err(unreadable(path))?;
    Ok(Some(bytes))
}

/// The suffix of a lock file's name, as `config.yaml.lock` beside
/// `config.yaml`.
const LOCK_SUFFIX: &str = ".lock";

/// A lock that this process holds on the lock file of a path. Dropping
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
    path: PathBuf,
    lock: HeldLock,
    bytes: Option<Vec<u8>>,
}

/// Returns the path of the lock file of the file at `path`.
pub fn lock_file_of(path: &Path) -> PathBuf {
    // The suffix follows the whole name, so `config.yaml` and `config.json`
    // in one folder have two locks.
    let mut lock_file = path.as_os_str().to_owned();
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

/// Makes the folder of `path` and opens the lock file beside it, and
/// returns the lock file's path and its open handle, which holds no lock
/// yet. Fails with `FolderNotMade`, `FolderNotSynced` or `LockNotTaken`.
fn open_lock_file(path: &Path) -> Result<(PathBuf, File), FoldersError> {
    // The lock file lies in the folder of the path, which may not exist
    // yet, as on a first start. The folder must survive a crash, because
    // later writes put files into it.
    make_folder(folder_of(path))?;
    let lock_file = lock_file_of(path);
    // The lock is a file of its own, because the file at the path is replaced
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

/// Takes the lock of the file at `path` where no other process holds it,
/// and returns `None` where one does. It does not wait and reads nothing.
/// Fails with `FolderNotMade`, `FolderNotSynced` or `LockNotTaken`.
pub fn try_lock(path: &Path) -> Result<Option<HeldLock>, FoldersError> {
    let (lock_file, f) = open_lock_file(path)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(HeldLock { _file: f })),
        // Another process holds the lock, which is an answer and no
        // failure.
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(source)) => Err(lock_not_taken(&lock_file)(source)),
    }
}

/// Takes the lock of the file at `path` and reads the file, to change a
/// file that another process may change too. The file need not exist. The
/// caller decides on the returned bytes and then replaces the file or
/// drops the value. `path` must hold no link, because the write would
/// replace the link by a file. Fails with `FolderNotMade`,
/// `FolderNotSynced`, `LockNotTaken` or `Unreadable`.
pub fn lock_for_edit(path: &Path) -> Result<LockedFile, FoldersError> {
    // We take the lock and read the file under it.
    //
    // 1. We open the lock file beside the path and wait for its lock. A
    //    thread that still holds the lock of this path would wait for
    //    itself here.
    // 2. We read the file under the lock, so that the caller decides on
    //    what the last writer left.

    // 1. open and lock the lock file
    let (lock_file, f) = open_lock_file(path)?;
    f.lock().map_err(lock_not_taken(&lock_file))?;
    let lock = HeldLock { _file: f };

    // 2. read under the lock
    let bytes = read_from(path, FROM_THE_START)?;
    Ok(LockedFile {
        path: path.to_path_buf(),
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
        let written = write_atomic(&self.path, bytes);
        // The lock is given back only after the rename, so the next holder
        // of the lock reads the new file.
        drop(self.lock);
        written
    }
}
