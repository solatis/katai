//! Where katai keeps its files: the data folder and the owner's settings file,
//! which lie where each system puts such files or below a home folder, the
//! settings file of a repository, and the folder of a repository and of a
//! unit.
//!
//! It also resolves the links of a path, and it has the reads, the atomic
//! writes and the locks of a file, and the removal of a file with the folders
//! that it leaves empty.

use std::env;
use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write};
use std::path::{self, Path, PathBuf};
use std::time::SystemTime;

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

#[cfg(test)]
mod tests;

/// The name of katai's folder inside each base folder, which is the
/// program's name.
const KATAI_FOLDER: &str = "katai";
/// The name of a settings file: the owner's (ADR-7), in the account's base
/// folder for settings and below a home, and a repository's (ADR-19), in its
/// main worktree.
const SETTINGS_FILE: &str = "config.yaml";
/// The name of katai's folder in a main worktree (ADR-19).
const WORKTREE_KATAI_FOLDER: &str = ".katai";
/// The data's own folder below a home, so that the settings file beside it
/// lies outside the folder that the coding agents' sessions may write
/// (ADR-12).
const DATA_FOLDER: &str = "data";
/// The name of the folder of a unit's artifacts in the unit's folder. Beside the
/// artifacts only lock files lie in it, such as those of the answers in `checks/`.
/// katai's own files of the unit lie outside it.
const ARTIFACTS_FOLDER: &str = "artifacts";
/// The name of the folder of the checks, in the folder of a unit's artifacts.
const CHECKS_FOLDER: &str = "checks";
/// The name of the folder of a worktree whose resolved path has no last
/// component, as `/` or `C:\`, where a session can run too.
const ROOT_NAME: &str = "root";

/// What katai was doing with a path when the system refused it.
#[derive(Clone, Copy, Debug)]
pub enum FileOperation {
    /// Making a given path absolute, for which the system reads the current
    /// folder.
    MakeAbsolute,
    /// Resolving the path of a folder through each link.
    ResolveFolder,
    MakeFolder,
    /// Syncing the folder that holds a folder that was just made. The path
    /// is the new folder's. Windows logs a new folder by itself, so katai does
    /// not sync there.
    #[cfg(unix)]
    SyncParentFolder,
    /// Opening or locking the lock file beside a file. The path is the lock
    /// file's.
    TakeLock,
    /// Reading a file or a folder that is there.
    Read,
    /// Writing a file, by a temporary file beside it that is renamed onto it.
    Write,
    /// Removing a file.
    Remove,
}

/// What failed while katai found a path, or read, wrote, removed or locked a file
/// or a folder.
#[derive(Debug)]
pub enum FileError {
    /// The system named no home folder and no home was given, so no base
    /// folder can be found.
    NoUserHomeFolder,
    SettingsInsideData {
        owner_settings_file: PathBuf,
        data_folder: PathBuf,
    },
    PathNotUtf8 {
        path: PathBuf,
    },
    /// The system refused what katai was `doing` with `path`.
    Io {
        doing: FileOperation,
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoUserHomeFolder => write!(
                f,
                "the system names no home folder, so katai cannot find its folders; give --home or KATAI_HOME"
            ),
            Self::SettingsInsideData {
                owner_settings_file,
                data_folder,
            } => write!(
                f,
                "the settings file {} lies inside the data folder {}, which sessions may write",
                owner_settings_file.display(),
                data_folder.display()
            ),
            Self::PathNotUtf8 { path } => {
                write!(f, "the path {} is not UTF-8", path.display())
            }
            Self::Io {
                doing,
                path,
                source,
            } => {
                let p = path.display();
                match doing {
                    FileOperation::MakeAbsolute => write!(
                        f,
                        "cannot make {p} absolute, because the current folder cannot be read"
                    ),
                    FileOperation::ResolveFolder => write!(f, "cannot resolve the folder {p}"),
                    FileOperation::MakeFolder => write!(f, "cannot make the folder {p}"),
                    #[cfg(unix)]
                    FileOperation::SyncParentFolder => {
                        write!(f, "made the folder {p} and cannot sync its parent folder")
                    }
                    FileOperation::TakeLock => write!(f, "cannot take the lock {p}"),
                    FileOperation::Read => write!(f, "cannot read {p}"),
                    FileOperation::Write => write!(f, "cannot write {p}"),
                    FileOperation::Remove => write!(f, "cannot remove {p}"),
                }?;
                write!(f, ": {source}")
            }
        }
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::NoUserHomeFolder | Self::SettingsInsideData { .. } | Self::PathNotUtf8 { .. } => {
                None
            }
        }
    }
}

/// Wraps a system error of `doing` with `path` as `FileError::Io`.
fn io_error(doing: FileOperation, path: &Path) -> impl FnOnce(io::Error) -> FileError + '_ {
    move |source| FileError::Io {
        doing,
        path: path.to_path_buf(),
        source,
    }
}

/// The values of `--home` and `--config`, or of `KATAI_HOME` and
/// `KATAI_CONFIG`, as they were given.
#[derive(Clone, Debug)]
pub struct RawPathOverrides {
    pub home: Option<PathBuf>,
    pub owner_settings_file: Option<PathBuf>,
}

/// The home and the settings file that an owner, or a build from a clone,
/// named, each path non-empty and absolute. Only this module builds one, from
/// `RawPathOverrides`.
#[derive(Debug)]
pub struct PathOverrides {
    /// The data moves below this folder into `data/`, and the settings file
    /// to `config.yaml` beside it unless `owner_settings_file` names one.
    home: Option<PathBuf>,
    /// The settings file, wherever the data lies.
    owner_settings_file: Option<PathBuf>,
}

impl PathOverrides {
    /// Returns the home that an option or a variable names, or `None` where
    /// katai uses the folders of the account.
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }
}

/// Drops an empty value, which is how a shell unsets a variable for one
/// command.
pub(crate) fn filter_non_empty(p: Option<PathBuf>) -> Option<PathBuf> {
    p.filter(|p| !p.as_os_str().is_empty())
}

/// Drops each value of `g` that is empty.
fn without_empty(g: RawPathOverrides) -> RawPathOverrides {
    RawPathOverrides {
        home: filter_non_empty(g.home),
        owner_settings_file: filter_non_empty(g.owner_settings_file),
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
    // owner's shell exports, so `KATAI_CONFIG` counts only without `--home`.
    let settings_variable = if o.home.is_some() {
        None
    } else {
        v.owner_settings_file
    };
    RawPathOverrides {
        home: o.home.or(v.home),
        owner_settings_file: o.owner_settings_file.or(settings_variable),
    }
}

/// Makes a given path absolute against the current folder, without touching
/// the disk, because the folder may not exist yet. Fixing it once lets the
/// process find the same files after it changes its folder. Fails with `Io`
/// where the current folder cannot be read.
pub(crate) fn make_absolute(p: &Path) -> Result<PathBuf, FileError> {
    path::absolute(p).map_err(io_error(FileOperation::MakeAbsolute, p))
}

/// Reads `KATAI_HOME` and `KATAI_CONFIG`, combines them with the values of
/// `--home` and `--config`, and makes each absolute against the current
/// folder. Fails with `Io` where the current folder cannot be read.
pub fn path_overrides_from_options_and_variables(
    options: RawPathOverrides,
) -> Result<PathOverrides, FileError> {
    let variables = RawPathOverrides {
        home: env::var_os("KATAI_HOME").map(PathBuf::from),
        owner_settings_file: env::var_os("KATAI_CONFIG").map(PathBuf::from),
    };
    let g = combine(options, variables);
    // A path that was not given stays unset, and a given one fails the call
    // where it cannot be made absolute.
    let absolute = |p: Option<PathBuf>| p.as_deref().map(make_absolute).transpose();
    Ok(PathOverrides {
        home: absolute(g.home)?,
        owner_settings_file: absolute(g.owner_settings_file)?,
    })
}

/// The home folder of the account, and the two base folders of the account that
/// katai's own folders go into.
#[expect(
    clippy::struct_field_names,
    reason = "`KataiPaths` calls the data folder by the same name"
)]
pub struct UserBaseFolders {
    /// `$HOME` on Linux and macOS, and the account's profile folder on Windows.
    /// The coding agents keep their files below it.
    pub home_folder: PathBuf,
    /// `$XDG_DATA_HOME` on Linux, `~/Library/Application Support` on macOS
    /// and `%LOCALAPPDATA%` on Windows.
    pub data_folder: PathBuf,
    /// `$XDG_CONFIG_HOME` on Linux, `~/Library/Preferences` on macOS and
    /// `%APPDATA%` on Windows. It lies outside the data folder, which
    /// sessions may write (ADR-12), unless the two XDG folders of Linux are
    /// one, which `katai_paths` refuses.
    pub settings_folder: PathBuf,
}

/// Asks the system for the account's base folders, or `None` where it
/// names no home folder.
pub fn find_user_base_folders() -> Option<UserBaseFolders> {
    // `ProjectDirs` would add a `data` and a `config` level below `katai` on
    // Windows, so katai joins its own folder to the folders of `BaseDirs`.
    BaseDirs::new().map(|b| UserBaseFolders {
        home_folder: b.home_dir().to_path_buf(),
        data_folder: b.data_local_dir().to_path_buf(),
        settings_folder: b.preference_dir().to_path_buf(),
    })
}

/// katai's data folder and its settings file, which lies outside the data
/// folder.
/// Only `katai_paths` builds one, and `data_folder()` and
/// `owner_settings_file()` read it.
#[derive(Debug)]
pub struct KataiPaths {
    data_folder: PathBuf,
    owner_settings_file: PathBuf,
}

impl KataiPaths {
    pub fn data_folder(&self) -> &PathBuf {
        &self.data_folder
    }

    pub fn owner_settings_file(&self) -> &PathBuf {
        &self.owner_settings_file
    }
}

/// Finds katai's data folder and settings file from the overrides and the
/// account's base folders. Fails with `NoUserHomeFolder` where a path needs the
/// base folders and the system named none, and with
/// `SettingsInsideData` where the settings file's path, as given, lies
/// inside the data folder.
pub fn katai_paths(
    o: &PathOverrides,
    base_folders: Option<&UserBaseFolders>,
) -> Result<KataiPaths, FileError> {
    // Only a path that needs the base folders fails where the system
    // named none, so a home alone works without them.
    let base_folders = || base_folders.ok_or(FileError::NoUserHomeFolder);
    // A home folder moves the data below it, and the system is not asked.
    let data_folder = match &o.home {
        Some(h) => h.join(DATA_FOLDER),
        None => base_folders()?.data_folder.join(KATAI_FOLDER),
    };
    // A named settings file wins over the one of the home and the one in
    // the account's base folder for settings.
    let owner_settings_file = match (&o.owner_settings_file, &o.home) {
        (Some(f), _) => f.clone(),
        (None, Some(h)) => h.join(SETTINGS_FILE),
        (None, None) => base_folders()?
            .settings_folder
            .join(KATAI_FOLDER)
            .join(SETTINGS_FILE),
    };
    // Sessions may write the data folder. On Linux the two XDG folders can
    // be one, and `--config` can name a file inside the data folder. The
    // check compares the texts of the paths and reads no disk. So it misses
    // a link into the data folder, and on Linux and macOS a `..`, which
    // stays there in a given path that is made absolute. Only the owner who
    // names the path can cause that, and they start the server that
    // reads the settings (ADR-7).
    if owner_settings_file.starts_with(&data_folder) {
        return Err(FileError::SettingsInsideData {
            owner_settings_file,
            data_folder,
        });
    }
    Ok(KataiPaths {
        data_folder,
        owner_settings_file,
    })
}

/// Spells a resolved path as katai stores it: UTF-8, with forward slashes.
/// Fails with `PathNotUtf8` where the path is not UTF-8.
pub(crate) fn to_slash(resolved: &Path) -> Result<String, FileError> {
    let s = resolved.to_str().ok_or_else(|| FileError::PathNotUtf8 {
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
/// UTF-8 with forward slashes. `resolve_folder` builds one from a folder on
/// the disk. The read of a log takes any text as one and does not check its
/// form, because only katai writes a log.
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
/// Fails with `Io` where the path does not resolve, as for a folder that is
/// gone (`doing` is `ResolveFolder`), and with `PathNotUtf8` where its
/// resolved path is not UTF-8.
pub fn resolve_folder(p: &Path) -> Result<ResolvedPath, FileError> {
    // dunce strips Windows' `\\?\` prefix from a local path shorter than 260
    // characters. A path that keeps it, as on a network share, still gives
    // the same text at every call, and the repository's folder name comes
    // from that text.
    let resolved = dunce::canonicalize(p).map_err(io_error(FileOperation::ResolveFolder, p))?;
    to_slash(&resolved).map(ResolvedPath)
}

/// Finds the longest part of the path `p` that has an entry on the disk, and returns it with
/// what the system knows of that entry. A link counts as there, also one that points at
/// nothing. Returns `None` for a relative path whose first name is missing. `doing` is what
/// the error says that katai was doing.
fn find_existing_part(
    p: &Path,
    doing: FileOperation,
) -> Result<Option<(&Path, fs::Metadata)>, FileError> {
    p.ancestors()
        .find_map(|part| match fs::symlink_metadata(part) {
            Ok(metadata) => Some(Ok((part, metadata))),
            // Linux and macOS answer `NotADirectory` for a path below a file, and Windows
            // answers `NotFound`.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                None
            }
            Err(source) => Some(Err(io_error(doing, part)(source))),
        })
        .transpose()
}

/// Returns when what is at `path` was last modified. A file that was deleted has no time, so
/// the time of the nearest folder above it that is there counts, which its removal changed.
/// Fails with `Io` whose `doing` is `Read`.
pub fn read_modification_time(path: &Path) -> Result<SystemTime, FileError> {
    let (part, metadata) = find_existing_part(path, FileOperation::Read)?
        .expect("katai reads the time of a file only by its absolute path");
    metadata
        .modified()
        .map_err(io_error(FileOperation::Read, part))
}

/// Returns the path `p` with every symbolic link in it followed: the canonical
/// form of the longest prefix that exists, with the rest joined on as it is.
/// Nothing need exist at `p` itself. Fails with `Io` whose `doing` is
/// `ResolveFolder` and whose `path` is the part of `p` that cannot be resolved,
/// as a link that points at nothing.
pub fn canonicalize_existing_prefix(p: &Path) -> Result<PathBuf, FileError> {
    // We resolve the part of the path that exists, and keep the rest as it is.
    //
    // 1. We walk from the end of the path up to the first part that has an
    //    entry on the disk. The owner can have linked a whole folder to one that
    //    does not have the file yet, and the path of the file then has no entry.
    // 2. We resolve that part, which fails for a link that points at
    //    nothing.
    // 3. We join the names below that part to the resolved path.

    // 1. find the part that exists
    // Where no part exists, there is no link to resolve either.
    let Some((existing, _)) = find_existing_part(p, FileOperation::ResolveFolder)? else {
        return Ok(p.to_path_buf());
    };

    // 2. resolve it
    let resolved =
        dunce::canonicalize(existing).map_err(io_error(FileOperation::ResolveFolder, existing))?;

    // 3. join the rest
    let below = p.components().skip(existing.components().count());
    Ok(below.fold(resolved, |path, name| path.join(name)))
}

/// Returns the path `p` of a file as text, with the links in its folder
/// followed. A link at `p` itself is not followed, so that the caller can find
/// it there. Fails with `PathNotUtf8`, and as `canonicalize_existing_prefix` does
/// for the folder.
pub fn canonicalize_parent(p: &Path) -> Result<String, FileError> {
    // A path such as `/` has no last name, so it cannot be the path of a file. It
    // can stand in an `install.json` that somebody edited. The install then finds a folder there
    // and names it as a conflict.
    let Some(name) = p.file_name() else {
        return to_slash(p);
    };
    to_slash(&canonicalize_existing_prefix(parent_folder(p))?.join(name))
}

/// The path of the folder that git takes for a repository's main worktree. It
/// has the form of a `ResolvedPath` and is never the path of a linked
/// worktree. The read of a log takes any text as one and does not check its
/// form, because only katai writes a log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MainWorktreePath(String);

impl MainWorktreePath {
    /// Takes the resolved path of a main worktree. The caller has found the
    /// main worktree, because a linked worktree's path would give the
    /// repository another folder name.
    pub fn from_resolved(r: ResolvedPath) -> Self {
        Self(r.0)
    }

    /// Returns the path.
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }

    /// Returns the name of the worktree's folder, such as `feed`, or `root`
    /// for `/` and `C:/`, which have no last component. The repository's folder
    /// in the data folder has another name, that of `repository_folder_name`.
    pub fn worktree_name(&self) -> &str {
        self.0
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(ROOT_NAME)
    }
}

/// Returns the path of the settings file of the repository with the main
/// worktree `main_worktree`, `.katai/config.yaml` in it. A linked worktree has the same
/// one, because a repository has one set of settings (ADR-19).
/// There is one exception. In a repository that `git init --separate-git-dir` made, git
/// tells a linked worktree that another folder is the main worktree (ADR-23). A command
/// that runs in the linked worktree then looks for the settings in that folder, finds
/// none, and writes changed ones there.
pub fn repository_settings_path(main_worktree: &MainWorktreePath) -> PathBuf {
    main_worktree
        .as_path()
        .join(WORKTREE_KATAI_FOLDER)
        .join(SETTINGS_FILE)
}

/// Names a repository's folder by the name of its main worktree and the first
/// six hex characters of the SHA-256 of the worktree's resolved path, as
/// `feed-887c83` for `/Users/a/feed`.
pub fn repository_folder_name(main_worktree: &MainWorktreePath) -> String {
    let name = main_worktree.worktree_name();
    let d = Sha256::digest(main_worktree.0.as_bytes());
    // The first three bytes give six hex characters. The owner can type them
    // into a search, and two repositories share them with a chance of one in
    // sixteen million (ADR-23).
    format!("{name}-{:02x}{:02x}{:02x}", d[0], d[1], d[2])
}

/// Names a unit's folder by its number in at least four digits, as `0041`.
pub fn work_unit_folder_name(n: u32) -> String {
    // Four digits make the names sort as their numbers below 10000, so an
    // owner who lists `work_units/` sees the units in order.
    format!("{n:04}")
}

/// Names one unit: the name of its repository's folder in the data
/// folder, as `feed-518cce`, and its number in that repository. A line of
/// a unit's log holds one (ADR-5). The repository's folder name is taken as
/// it is given or read, and is not checked.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitKey {
    pub repository_folder_name: String,
    pub number: u32,
}

impl fmt::Display for WorkUnitKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unit {} of {}", self.number, self.repository_folder_name)
    }
}

/// The name of the folder of all repositories in the data folder (ADR-23).
const REPOSITORIES_FOLDER: &str = "repos";
/// The name of the folder of a repository's units, in the repository's folder.
const WORK_UNITS_FOLDER: &str = "work_units";
/// The name of the file with the local note, in the repository's folder.
const LOCAL_NOTE_FILE: &str = "note.md";

/// Returns the path of the local note of the repository whose folder is named
/// `repository_folder_name`, as `repos/feed-518cce/note.md`. The note says how
/// work goes in the repository, and the file may not exist.
pub fn local_note_path(data_folder: &Path, repository_folder_name: &str) -> PathBuf {
    data_folder
        .join(REPOSITORIES_FOLDER)
        .join(repository_folder_name)
        .join(LOCAL_NOTE_FILE)
}

/// Returns the folder that holds the units of the repository whose
/// folder is named `repository_folder_name`, as
/// `repos/feed-518cce/work_units/`.
pub fn work_units_folder(data_folder: &Path, repository_folder_name: &str) -> PathBuf {
    data_folder
        .join(REPOSITORIES_FOLDER)
        .join(repository_folder_name)
        .join(WORK_UNITS_FOLDER)
}

/// Returns the folder of the unit `u`, as
/// `repos/feed-518cce/work_units/0041/`.
pub fn work_unit_folder(data_folder: &Path, u: &WorkUnitKey) -> PathBuf {
    work_units_folder(data_folder, &u.repository_folder_name).join(work_unit_folder_name(u.number))
}

/// The name of the folder of the worktrees of a repository's units, in the
/// repository's folder.
const WORKTREES_FOLDER: &str = "worktrees";

/// Returns the folder of the worktrees of the unit `u`, as
/// `repos/feed-518cce/worktrees/unit-0041/`. It lies outside the unit's own
/// folder, which is for the records of the unit, such as its log and its artifacts
/// (ADR-41).
pub fn worktrees_folder(data_folder: &Path, u: &WorkUnitKey) -> PathBuf {
    data_folder
        .join(REPOSITORIES_FOLDER)
        .join(&u.repository_folder_name)
        .join(WORKTREES_FOLDER)
        .join(format!("unit-{}", work_unit_folder_name(u.number)))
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

/// The name of the manifest in the data folder, in which `katai install` records
/// the files that it wrote into the agents (ADR-12).
const INSTALL_MANIFEST_FILE: &str = "install.json";

/// Returns the path of the manifest of `katai install`, `install.json` in the
/// data folder.
pub fn install_manifest_path(data_folder: &Path) -> PathBuf {
    data_folder.join(INSTALL_MANIFEST_FILE)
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
/// system. The case is that of `str::to_lowercase`, which gives the small
/// Greek sigma two forms, so the root `AGENTS.md` names the two spellings
/// that count as two folders.
pub fn paths_eq_ignore_case(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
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

/// Returns the entries of `folder` in the order that the system gives, or
/// `None` where `folder` is not there. Fails with `Io` whose `doing` is
/// `Read` where `folder` is there and cannot be listed, such as when it is a
/// file.
fn folder_entries(folder: &Path) -> Result<Option<Vec<fs::DirEntry>>, FileError> {
    match fs::read_dir(folder) {
        Ok(entries) => entries
            .collect::<Result<_, _>>()
            .map(Some)
            .map_err(io_error(FileOperation::Read, folder)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(io_error(FileOperation::Read, folder)(source)),
    }
}

/// Lists the names of the folders that `folder` holds, or returns `None`
/// where `folder` is not there. Fails with `Io` whose `doing` is `Read`
/// where `folder` is there and cannot be listed, such as when it is a file,
/// or where an entry cannot be looked at.
fn subfolder_names(folder: &Path) -> Result<Option<Vec<String>>, FileError> {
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
            Err(source) => return Err(io_error(FileOperation::Read, &path)(source)),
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
/// with `Io` whose `doing` is `Read` where a folder is there and cannot be
/// listed.
pub fn list_work_unit_folders(data_folder: &Path) -> Result<Vec<WorkUnitKey>, FileError> {
    // Only a folder in `repos/` is a repository, so a file that a file
    // browser leaves there, such as `.DS_Store`, is passed over.
    let repositories = subfolder_names(&data_folder.join(REPOSITORIES_FOLDER))?.unwrap_or_default();
    let mut work_units = Vec::new();
    for repository in repositories {
        // A repository has no `work_units/` until its first unit is
        // claimed. One that is there and cannot be listed fails the
        // listing, because the units behind it could not be shown.
        let names =
            subfolder_names(&work_units_folder(data_folder, &repository))?.unwrap_or_default();
        // Only a folder whose name `work_unit_number_of` takes is a unit's,
        // so a file and any other folder are passed over.
        work_units.extend(
            names
                .iter()
                .filter_map(|n| work_unit_number_of(n))
                .map(|number| WorkUnitKey {
                    repository_folder_name: repository.clone(),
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

/// Returns the folder of the tasks and the answers of the checks of the unit
/// whose folder is `work_unit_folder`.
pub fn checks_folder(work_unit_folder: &Path) -> PathBuf {
    artifacts_folder(work_unit_folder).join(CHECKS_FOLDER)
}

/// How the name of each plan ends. The slug of its work item stands before it.
const PLAN_NAME_ENDING: &str = "-plan.md";

/// Returns the path of the plan of the work item with the slug `work_item`, as
/// `artifacts/katai-step-plan.md` in the unit's folder `work_unit_folder`. The
/// file may not exist.
pub fn plan_path(work_unit_folder: &Path, work_item: &str) -> PathBuf {
    artifacts_folder(work_unit_folder).join(format!("{work_item}{PLAN_NAME_ENDING}"))
}

/// Says whether `path` has the form that `plan_path` gives a plan: a name that ends in
/// `-plan.md`, in a folder `artifacts`. In another folder such a file is a document, as
/// `doc/test-plan.md`.
pub fn is_plan_path(path: &Path) -> bool {
    let has_ending = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(PLAN_NAME_ENDING));
    let folder_name = path.parent().and_then(Path::file_name);
    has_ending && folder_name.is_some_and(|name| name == ARTIFACTS_FOLDER)
}

/// Adds the path of each file below `folder`, at every depth, to `found`.
/// Each path is relative to `folder`, with `prefix` before it, which is
/// empty or ends with a slash. Fails with `Io` whose `doing` is `Read`, or
/// with `PathNotUtf8`.
pub(crate) fn collect_file_paths(
    folder: &Path,
    prefix: &str,
    found: &mut Vec<String>,
) -> Result<(), FileError> {
    // A folder that is not there has no files. A unit has no folder of
    // artifacts before its first artifact, and a folder may be deleted
    // while the folder that holds it is listed.
    for entry in folder_entries(folder)?.unwrap_or_default() {
        let path = entry.path();
        // This type does not follow a link, so a link is neither a file nor
        // a folder here. It is passed over without an error, because its
        // case is not worth the code of one (ADR-24).
        let entry_type = entry
            .file_type()
            .map_err(io_error(FileOperation::Read, &path))?;
        if !entry_type.is_file() && !entry_type.is_dir() {
            continue;
        }
        // A name that is not UTF-8 fails the listing, because the listed
        // paths go into an event, and a log holds paths as text.
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| FileError::PathNotUtf8 { path: path.clone() })?;
        if entry_type.is_dir() {
            collect_file_paths(&path, &format!("{prefix}{name}/"), found)?;
        } else {
            found.push(format!("{prefix}{name}"));
        }
    }
    Ok(())
}

/// Says whether the file at `path`, one of the sorted `paths` of the folder
/// `artifacts`, is a lock file of katai.
fn is_lock_file(path: &str, paths: &[String]) -> bool {
    // An answer in `checks/` is changed under a lock whose file lies beside it
    // (ADR-25). That file is there before the first answer, so in `checks/` each
    // `.lock` counts. Elsewhere a `.lock` with no such file beside it is a file
    // that a stage saved, such as a `Cargo.lock`.
    path.strip_suffix(LOCK_SUFFIX).is_some_and(|locked| {
        Path::new(path).starts_with(CHECKS_FOLDER)
            || paths.binary_search_by(|p| p.as_str().cmp(locked)).is_ok()
    })
}

/// Lists the artifacts of the unit whose folder is `work_unit_folder`: the
/// path of each file in its folder `artifacts`, at every depth and also
/// where a name starts with a dot. A lock file of katai is passed over. The
/// paths are relative to that folder, have forward slashes, as `checks/a.md`,
/// and are sorted. They are the names as the disk has them, also one that an
/// `ArtifactPath` refuses, such as one with a colon, so that the caller can
/// name that file. Fails with `Io` whose `doing` is `Read`, and with
/// `PathNotUtf8` for a name that is not UTF-8.
pub fn list_artifacts(work_unit_folder: &Path) -> Result<Vec<String>, FileError> {
    let mut paths = Vec::new();
    collect_file_paths(&artifacts_folder(work_unit_folder), "", &mut paths)?;
    // The system lists a folder in any order, and the sort gives an event
    // its files in one order at every call.
    paths.sort();
    Ok(paths
        .iter()
        .filter(|p| !is_lock_file(p, &paths))
        .cloned()
        .collect())
}

/// Syncs a folder's entries to the disk, so that a file renamed into it,
/// or a folder made in it, survives a crash. Windows has no such sync in
/// the standard library, and NTFS logs a rename and a new folder by itself,
/// so only Linux and macOS call it.
#[cfg(unix)]
pub fn sync_folder(f: &Path) -> io::Result<()> {
    fs::File::open(f)?.sync_all()
}

/// Makes `folder` with each parent that is missing, so that the folders
/// that this call makes survive a crash once it returns. A folder that is
/// already there is not synced again, also where an earlier call made it
/// and was killed before its sync. Fails with `Io` where a folder cannot be
/// made, and on Linux and macOS where the folder that holds a new one
/// cannot be synced. After a failed sync the new folder stays and may not
/// survive a crash.
pub fn make_folder(folder: &Path) -> Result<(), FileError> {
    // 1. We list the folders that are missing.
    // 2. We make them all.
    // 3. On Linux and macOS we sync the parent of each folder that we
    //    made, because a folder survives a crash once the folder that
    //    holds it is synced. Windows logs a new folder by itself.

    // 1. list the missing folders
    // Only Linux and macOS use the list, so Windows does not build it.
    // The parents of a relative path such as `a/b` end with the empty
    // path, which stands for the current folder and is not missing.
    #[cfg(unix)]
    let missing: Vec<&Path> = folder
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty() && !a.exists())
        .collect();

    // 2. make them
    fs::create_dir_all(folder).map_err(io_error(FileOperation::MakeFolder, folder))?;

    // 3. sync each parent
    #[cfg(unix)]
    for m in missing {
        sync_folder(parent_folder(m)).map_err(io_error(FileOperation::SyncParentFolder, m))?;
    }
    Ok(())
}

/// Takes the first free unit number from `from` on, by making its folder
/// below `work_units`, which it makes first where it is missing, and returns
/// the number. The folder has the name that `work_unit_folder_name` gives
/// the number. A caller passes the number after the highest it knows
/// (ADR-24).
///
/// Fails with `Io` where `work_units` or the unit's folder cannot be made,
/// other than because the folder exists (`doing` is `MakeFolder`), and
/// where a folder that holds a new one cannot be synced after it
/// (`SyncParentFolder`). After a failed sync the new folder stays and may
/// not survive a crash, and where it is the unit's, a later call skips its
/// number.
///
/// # Panics
///
/// Panics where every number from `from` up to `u32::MAX` has a folder. The
/// numbers start at 1, and no repository holds four billion units.
pub fn claim_work_unit_folder(work_units: &Path, from: u32) -> Result<u32, FileError> {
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
                sync_folder(work_units)
                    .map_err(io_error(FileOperation::SyncParentFolder, &folder))?;
                return Ok(n);
            }
            // A folder with the number `from` or a higher one can exist where
            // an earlier claim made it and the caller did not learn of it, as
            // after a crash. A folder that exists means its number is taken.
            // `create_dir` fails for the second of two writers that make the
            // same folder, so only one of them takes the number.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // A release build does not check a plain `+` and would go on
                // from number 0 after the highest one.
                n = n
                    .checked_add(1)
                    .expect("no unit's folder has the highest number there is");
            }
            Err(source) => return Err(io_error(FileOperation::MakeFolder, &folder)(source)),
        }
    }
}

/// Returns the folder that holds `path`, or the current folder `.` where
/// `path` names no folder, as for a bare file name.
pub fn parent_folder(path: &Path) -> &Path {
    // `Path::parent` gives an empty path for a bare file name, and
    // `NamedTempFile::new_in` needs a folder.
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Replaces the file at `path` with `bytes`, so that a reader sees the old
/// file or the new one and never a part, also after a crash once it
/// returns. A link at `path` is replaced by a file, and on Linux and macOS
/// the new file can be read only by its owner, as the temporary file was.
///
/// Fails with `Io` whose `doing` is `Write`, and leaves no temporary file,
/// where the temporary file cannot be written or cannot be renamed onto
/// `path`, as on Windows when another program holds the old file open. Also
/// fails with it where the folder cannot be synced after the rename, and then
/// the new bytes lie at `path` but may not survive a crash.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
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
    let mut t =
        NamedTempFile::new_in(parent_folder(path)).map_err(io_error(FileOperation::Write, path))?;

    // 2. write and flush
    t.write_all(bytes)
        .map_err(io_error(FileOperation::Write, path))?;
    t.as_file()
        .sync_all()
        .map_err(io_error(FileOperation::Write, path))?;

    // 3. rename onto the path
    // The error holds the temporary file, which is dropped here and so
    // removed.
    t.persist(path)
        .map_err(|e| io_error(FileOperation::Write, path)(e.error))?;

    // 4. sync the folder
    #[cfg(unix)]
    sync_folder(parent_folder(path)).map_err(io_error(FileOperation::Write, path))?;
    Ok(())
}

/// Reads the file at `path` from the byte `offset` to its end, or returns
/// `None` where no file is there. Fails with `Io` whose `doing` is `Read`.
pub fn read_from_offset(path: &Path, offset: u64) -> Result<Option<Vec<u8>>, FileError> {
    // A read takes no lock. `write_atomic` replaces a file by a rename, so a
    // reader of a file that katai wrote sees the old file or the new one
    // (ADR-25).
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(io_error(FileOperation::Read, path)(source)),
    };
    f.seek(SeekFrom::Start(offset))
        .map_err(io_error(FileOperation::Read, path))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)
        .map_err(io_error(FileOperation::Read, path))?;
    Ok(Some(bytes))
}

/// Reads the whole file at `path`, or returns `None` where no file is there.
/// Fails with `Io` whose `doing` is `Read`.
pub fn read_file(path: &Path) -> Result<Option<Vec<u8>>, FileError> {
    read_from_offset(path, 0)
}

/// What is at a path where katai puts a file.
#[derive(Clone, Debug)]
pub enum DiskEntry {
    Missing,
    /// A plain file with these bytes.
    File(Vec<u8>),
    /// A folder, a link, or anything else that is no plain file. On Linux and
    /// macOS it also stands for a path that cannot exist, because one of the
    /// folders above it is a file.
    Other,
}

/// Reads what is at `path`. Fails with `Io` whose `doing` is `Read`.
pub fn read_disk_entry(path: &Path) -> Result<DiskEntry, FileError> {
    // A link counts as `Other`, also one that leads to a file, because
    // `write_atomic` would replace the link and leave its target.
    match fs::symlink_metadata(path) {
        // The file can be removed between the two calls, and it is then missing.
        Ok(m) if m.is_file() => Ok(read_file(path)?.map_or(DiskEntry::Missing, DiskEntry::File)),
        Ok(_) => Ok(DiskEntry::Other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DiskEntry::Missing),
        // A file stands in the place of a folder above the path. The owner has
        // to move it away, as they move a folder at the path itself. Windows
        // answers `NotFound` here, and the write then fails.
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => Ok(DiskEntry::Other),
        Err(source) => Err(io_error(FileOperation::Read, path)(source)),
    }
}

/// Removes the file at `path`, and then each folder above it that is empty, up
/// to the first that is not. A folder that the owner made goes too where it is
/// empty (ADR-12). A missing file is no error. Fails with `Io` whose `doing` is
/// `Remove`.
pub fn remove_file_and_empty_folders(path: &Path) -> Result<(), FileError> {
    match fs::remove_file(path) {
        Ok(()) => {}
        // The owner may have removed the file already, and nothing is left to do
        // for it then.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(source) => return Err(io_error(FileOperation::Remove, path)(source)),
    }
    for folder in path.ancestors().skip(1) {
        match fs::remove_dir(folder) {
            Ok(()) => {}
            // The owner may have removed the folder with the file.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            // The system refuses to remove a folder that holds something, and the
            // walk ends there. It ends without a word at every other error too,
            // because an empty folder that stays does no harm.
            Err(_) => break,
        }
    }
    Ok(())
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
pub fn lock_file_path(path: &Path) -> PathBuf {
    // The suffix follows the whole name, so `config.yaml` and `config.json`
    // in one folder have two locks.
    let mut lock_file = path.as_os_str().to_owned();
    lock_file.push(LOCK_SUFFIX);
    PathBuf::from(lock_file)
}

/// Makes the folder of `path` and opens the lock file beside it, and
/// returns the lock file's path and its open handle, which holds no lock
/// yet. Fails with `Io` where the folder cannot be made or synced, or the
/// lock file cannot be opened.
fn open_lock_file(path: &Path) -> Result<(PathBuf, File), FileError> {
    // The lock file lies in the folder of the path, which may not exist
    // yet, as on a first start. The folder must survive a crash, because
    // later writes put files into it.
    make_folder(parent_folder(path))?;
    let lock_file = lock_file_path(path);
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
        .map_err(io_error(FileOperation::TakeLock, &lock_file))?;
    Ok((lock_file, f))
}

/// Takes the lock of the file at `path` where nobody holds it, and returns
/// `None` where another process, or another `HeldLock` of this one, does. It
/// does not wait and reads nothing.
/// Fails with `Io` where the folder of `path` cannot be made or synced, or
/// the lock file cannot be opened or locked.
pub fn try_lock(path: &Path) -> Result<Option<HeldLock>, FileError> {
    let (lock_file, f) = open_lock_file(path)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(HeldLock { _file: f })),
        // Somebody holds the lock, which is an answer and no failure.
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(source)) => {
            Err(io_error(FileOperation::TakeLock, &lock_file)(source))
        }
    }
}

/// Waits for the lock of `path` and takes it. It reads nothing, so a folder may
/// lie at `path`. `katai check prepare` passes the path of a work item's worktree, and
/// two such calls for one work item then run one after the other. A thread that still holds this lock would wait for itself.
/// Fails with `Io` where the folder of `path` cannot be made or synced, or the
/// lock file cannot be opened or locked.
pub fn acquire_lock(path: &Path) -> Result<HeldLock, FileError> {
    let (lock_file, f) = open_lock_file(path)?;
    f.lock()
        .map_err(io_error(FileOperation::TakeLock, &lock_file))?;
    Ok(HeldLock { _file: f })
}

/// Takes the lock of the file at `path` and reads the file, to change a
/// file that another process may change too. The file need not exist. The
/// caller decides on the returned bytes and then replaces the file or
/// drops the value. `path` must hold no link, because the write would
/// replace the link by a file. Fails with `Io` where the folder of `path`
/// cannot be made or synced, the lock file cannot be opened or locked, or
/// the file cannot be read.
pub fn lock_for_edit(path: &Path) -> Result<LockedFile, FileError> {
    let lock = acquire_lock(path)?;
    // We read the file under the lock, so that the caller decides on what the
    // last writer left.
    let bytes = read_file(path)?;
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
    /// `Io` whose `doing` is `Write`.
    pub fn replace(self, bytes: &[u8]) -> Result<(), FileError> {
        let written = write_atomic(&self.path, bytes);
        // The lock is given back only after the rename, so the next holder
        // of the lock reads the new file.
        drop(self.lock);
        written
    }

    /// Removes the file and gives the lock back. The lock file stays, because another
    /// process may already wait for its lock. Fails with `Io` whose `doing` is
    /// `Remove`.
    pub fn remove(self) -> Result<(), FileError> {
        let removed =
            fs::remove_file(&self.path).map_err(io_error(FileOperation::Remove, &self.path));
        drop(self.lock);
        removed
    }
}
