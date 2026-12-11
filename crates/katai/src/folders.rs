//! Where katai keeps its files: the data folder and the settings file of
//! each system or below a home folder, the folder of a repository and of a
//! thread, the read of a file whole and the write that replaces it whole,
//! and the change of a file under a lock, for a file that another process
//! may change too.

use std::env;
use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{self, Path, PathBuf};

use directories::BaseDirs;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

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
    /// The thread's folder was made, and `threads/` could not be flushed
    /// after it, so the folder stays and a later call of
    /// `claim_thread_folder` skips its number.
    ThreadFolderNotFlushed {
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
    /// A file is there and could not be read.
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
            Self::ThreadFolderNotFlushed { path, source } => write!(
                f,
                "made the thread's folder {} and cannot flush its parent folder: {source}",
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
            | Self::ThreadFolderNotFlushed { source, .. }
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
/// form, as UTF-8 with forward slashes.
#[derive(Debug, PartialEq)]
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

/// Flushes a folder's entries to the disk, so that a file renamed into it,
/// or a folder made in it, survives a crash. Windows has no such flush in
/// the standard library, and NTFS logs a rename and a new folder by itself,
/// so only Linux and macOS call it.
#[cfg(unix)]
fn flush_folder(f: &Path) -> io::Result<()> {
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
/// `FoldersError::ThreadFolderNotFlushed`.
#[cfg(unix)]
fn not_flushed(path: &Path) -> impl FnOnce(io::Error) -> FoldersError + '_ {
    move |source| FoldersError::ThreadFolderNotFlushed {
        path: path.to_path_buf(),
        source,
    }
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
/// with `ThreadFolderNotFlushed` where `threads/` cannot be flushed after
/// the new folder.
pub fn claim_thread_folder(threads: &Path, from: u32) -> Result<(u32, PathBuf), FoldersError> {
    // The first thread of a repository finds no `threads/`.
    fs::create_dir_all(threads).map_err(not_made(threads))?;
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
fn folder_of(place: &Path) -> &Path {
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
/// open. The caller then writes the file again with its next change. Also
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

/// Reads the file at `place` whole. Returns `None` where no file is there,
/// and fails with `Unreadable` for any other fault. It takes no lock and
/// looks at none, because a file is replaced by a rename and a reader so
/// sees the old file or the new one (ADR-5).
pub fn read_whole(place: &Path) -> Result<Option<Vec<u8>>, FoldersError> {
    match fs::read(place) {
        Ok(bytes) => Ok(Some(bytes)),
        // A missing file is an answer and no fault, because a caller such as
        // the settings has defaults for it.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(FoldersError::Unreadable {
            place: place.to_path_buf(),
            source,
        }),
    }
}

/// The suffix that names the lock file of a file, as `config.yaml.lock`
/// beside `config.yaml`.
const LOCK_SUFFIX: &str = ".lock";

/// A file that this process holds the lock of, with the bytes that it held
/// when the lock was taken. Only `lock_for_edit` builds one. Dropping it
/// gives the lock back and writes nothing.
#[derive(Debug)]
pub struct LockedFile {
    place: PathBuf,
    /// The open lock file. The system gives the lock back when this handle
    /// closes, also where the process ends without dropping it. The lock
    /// file itself stays on the disk, one beside each file that was ever
    /// changed this way. Were a holder to remove it, a process that
    /// already waits would get the lock of the removed file, and a process
    /// that comes later would make a new lock file and lock that, so both
    /// would change the file at once.
    lock: File,
    bytes: Option<Vec<u8>>,
}

/// Returns the path of the lock file of the file at `place`, which lies
/// beside the file.
fn lock_file_of(place: &Path) -> PathBuf {
    // The suffix is added to the file's whole name, so that `config.yaml`
    // and `config.json` in one folder have two locks.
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

/// Takes the lock of the file at `place` and reads the file, for a change
/// that reads, decides and writes back. This is the way to change a file
/// that another process may change too: no other process that takes the
/// same lock can read or write the file until the returned value is
/// replaced or dropped. Waits while another holder has the lock, in another
/// process or in another thread of this one. A thread that still holds the
/// returned value of a file must not call this for the same file, because
/// the call would wait for itself. Makes the file's folder where it is
/// missing. A link at `place` is replaced by a file, as `write_whole` does,
/// and its lock lies beside the link, so a caller that changes a file
/// through a link resolves the link first. Fails with `FolderNotMade`,
/// `LockNotTaken` or `Unreadable`.
pub fn lock_for_edit(place: &Path) -> Result<LockedFile, FoldersError> {
    // We take a lock that lives in a file of its own beside the place, and
    // read the place only once we hold it.
    //
    // 1. We make the folder of the place, because the lock file lies in it
    //    and the first change of a file finds no folder.
    // 2. We open the lock file, create it where it is missing, and take its
    //    lock. The lock is a file of its own, because the place itself is
    //    replaced by a rename, and a lock on the old file would not hold for
    //    the new one.
    // 3. We read the place under the lock, so that what the caller decides
    //    on is what the last writer left.

    // 1. make the folder
    let folder = folder_of(place);
    fs::create_dir_all(folder).map_err(not_made(folder))?;

    // 2. open and lock the lock file
    let lock_file = lock_file_of(place);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_file)
        .map_err(lock_not_taken(&lock_file))?;
    lock.lock().map_err(lock_not_taken(&lock_file))?;

    // 3. read under the lock
    let bytes = read_whole(place)?;
    Ok(LockedFile {
        place: place.to_path_buf(),
        lock,
        bytes,
    })
}

impl LockedFile {
    /// Returns the bytes that the file held when the lock was taken, or
    /// `None` where no file was there.
    pub fn bytes(&self) -> Option<&[u8]> {
        self.bytes.as_deref()
    }

    /// Replaces the file with `bytes` and gives the lock back. Fails with
    /// `Write` as `write_whole` does, and the lock is given back then too.
    pub fn replace(self, bytes: &[u8]) -> Result<(), FoldersError> {
        let written = write_whole(&self.place, bytes);
        // The lock is given back only after the rename, so the next holder
        // of the lock reads the new file.
        drop(self.lock);
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::Strategy;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    /// What a row of a table expects of `katai_folders`.
    enum Expected {
        Folders(&'static str, &'static str),
        NoUserHomeFolder,
        SettingsInsideData,
    }

    fn system(data: &str, settings: &str) -> SystemFolders {
        SystemFolders {
            data_folder: PathBuf::from(data),
            settings_folder: PathBuf::from(settings),
        }
    }

    fn assert_katai_folders(
        name: &str,
        got: Result<KataiFolders, FoldersError>,
        expected: &Expected,
    ) {
        match (got, expected) {
            (Ok(f), Expected::Folders(data, settings)) => {
                assert_eq!(f.data_folder(), &PathBuf::from(data), "{name}");
                assert_eq!(f.settings_file(), &PathBuf::from(settings), "{name}");
            }
            (Err(FoldersError::NoUserHomeFolder), Expected::NoUserHomeFolder)
            | (Err(FoldersError::SettingsInsideData { .. }), Expected::SettingsInsideData) => {}
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }

    fn overrides(home: Option<&str>, settings_file: Option<&str>) -> Overrides {
        Overrides {
            home: home.map(PathBuf::from),
            settings_file: settings_file.map(PathBuf::from),
        }
    }

    fn given(home: Option<&str>, settings_file: Option<&str>) -> GivenPaths {
        GivenPaths {
            home: home.map(PathBuf::from),
            settings_file: settings_file.map(PathBuf::from),
        }
    }

    #[test]
    fn katai_folders_place_data_and_settings_by_home_config_and_system() {
        let sys = || Some(system("/sys/data", "/sys/prefs"));
        let rows = [
            (
                "system folders only",
                overrides(None, None),
                sys(),
                Expected::Folders("/sys/data/katai", "/sys/prefs/katai/config.yaml"),
            ),
            (
                "home only",
                overrides(Some("/h"), None),
                sys(),
                Expected::Folders("/h/data", "/h/config.yaml"),
            ),
            (
                "config only",
                overrides(None, Some("/c/k.yaml")),
                sys(),
                Expected::Folders("/sys/data/katai", "/c/k.yaml"),
            ),
            (
                "home and config",
                overrides(Some("/h"), Some("/c/k.yaml")),
                sys(),
                Expected::Folders("/h/data", "/c/k.yaml"),
            ),
            (
                "home only without system folders",
                overrides(Some("/h"), None),
                None,
                Expected::Folders("/h/data", "/h/config.yaml"),
            ),
            (
                "home and config without system folders",
                overrides(Some("/h"), Some("/c/k.yaml")),
                None,
                Expected::Folders("/h/data", "/c/k.yaml"),
            ),
            (
                "config only without system folders",
                overrides(None, Some("/c/k.yaml")),
                None,
                Expected::NoUserHomeFolder,
            ),
            (
                "neither without system folders",
                overrides(None, None),
                None,
                Expected::NoUserHomeFolder,
            ),
            (
                "the system's two folders one",
                overrides(None, None),
                Some(system("/sys/x", "/sys/x")),
                Expected::SettingsInsideData,
            ),
            (
                "config inside the home's data",
                overrides(Some("/h"), Some("/h/data/k.yaml")),
                sys(),
                Expected::SettingsInsideData,
            ),
        ];
        for (name, o, s, expected) in rows {
            assert_katai_folders(name, katai_folders(&o, s.as_ref()), &expected);
        }
    }

    #[test]
    fn combine_prefers_each_option_over_its_variable_and_home_over_katai_config() {
        let rows = [
            (
                "options only",
                given(Some("/oh"), Some("/oc")),
                given(None, None),
                given(Some("/oh"), Some("/oc")),
            ),
            (
                "variables only",
                given(None, None),
                given(Some("/vh"), Some("/vc")),
                given(Some("/vh"), Some("/vc")),
            ),
            (
                "--home with KATAI_HOME",
                given(Some("/oh"), None),
                given(Some("/vh"), None),
                given(Some("/oh"), None),
            ),
            (
                "--config with KATAI_CONFIG",
                given(None, Some("/oc")),
                given(None, Some("/vc")),
                given(None, Some("/oc")),
            ),
            // The user's shell exports KATAI_CONFIG, and a build from a
            // clone must not read that file.
            (
                "--home with KATAI_CONFIG",
                given(Some("/oh"), None),
                given(None, Some("/vc")),
                given(Some("/oh"), None),
            ),
            (
                "--config with KATAI_HOME",
                given(None, Some("/oc")),
                given(Some("/vh"), None),
                given(Some("/vh"), Some("/oc")),
            ),
            (
                "KATAI_HOME with KATAI_CONFIG",
                given(None, None),
                given(Some("/vh"), Some("/vc")),
                given(Some("/vh"), Some("/vc")),
            ),
            (
                "an empty variable",
                given(None, None),
                given(Some(""), Some("")),
                given(None, None),
            ),
            // An empty `--home` is unset, so it lets `KATAI_CONFIG` count.
            (
                "an empty option",
                given(Some(""), Some("")),
                given(Some("/vh"), Some("/vc")),
                given(Some("/vh"), Some("/vc")),
            ),
        ];
        for (name, options, variables, expected) in rows {
            let got = combine(options, variables);
            assert_eq!(
                (got.home, got.settings_file),
                (expected.home, expected.settings_file),
                "{name}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn checkout_path_from_refuses_a_path_not_utf8() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let p = Path::new(OsStr::from_bytes(b"/a/\xff"));
        assert!(matches!(
            checkout_path_from(p),
            Err(FoldersError::PathNotUtf8 { .. })
        ));
    }

    #[test]
    fn repository_folder_name_of_known_paths() {
        // Each hash is the start of `printf '<path>' | shasum -a 256`.
        let mut rows = vec![
            ("a checkout", "/Users/a/feed", "feed-887c83"),
            ("the root", "/", "root-8a5eda"),
        ];
        // On Linux and macOS `\` belongs to the name `a\b`, so the hash is
        // that of `/srv/a\b/feed` as written, and no `\` turns into `/`.
        if cfg!(unix) {
            rows.push(("a backslash in a name", r"/srv/a\b/feed", "feed-618f15"));
        }
        for (name, path, expected) in rows {
            let c = checkout_path_from(Path::new(path)).unwrap();
            assert_eq!(repository_folder_name(&c), expected, "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn checkout_path_from_spells_a_windows_path_with_forward_slashes() {
        let c = checkout_path_from(Path::new(r"C:\work\feed")).unwrap();
        assert_eq!(c, CheckoutPath("C:/work/feed".to_owned()));
        // The start of `printf 'C:/work/feed' | shasum -a 256`.
        assert_eq!(repository_folder_name(&c), "feed-15f489");
    }

    proptest::proptest! {
        #[test]
        fn repository_folder_name_has_its_form(
            // A resolved path holds no `.` and no `..`.
            components in proptest::collection::vec(
                "[A-Za-z0-9._-]{1,8}".prop_filter("not . or ..", |c| c != "." && c != ".."),
                1..=5,
            )
        ) {
            let path = format!("/{}", components.join("/"));
            let c = checkout_path_from(Path::new(&path)).unwrap();
            let folder = repository_folder_name(&c);
            let (name, hash) = folder.rsplit_once('-').unwrap();
            proptest::prop_assert_eq!(name, components.last().unwrap().as_str());
            proptest::prop_assert!(
                hash.len() == 6 && hash.chars().all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
            );
        }
    }

    #[test]
    fn resolve_checkout_gives_one_path_for_two_spellings_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let feed = tmp.path().join("feed");
        fs::create_dir(&feed).unwrap();
        let other = tmp.path().join("feed").join("..").join("feed");
        assert_eq!(
            resolve_checkout(&other).unwrap(),
            resolve_checkout(&feed).unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn resolve_checkout_follows_a_link_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let feed = tmp.path().join("feed");
        fs::create_dir(&feed).unwrap();
        let alias = tmp.path().join("alias");
        std::os::unix::fs::symlink(&feed, &alias).unwrap();
        assert_eq!(
            resolve_checkout(&alias).unwrap(),
            resolve_checkout(&feed).unwrap()
        );
    }

    proptest::proptest! {
        #[test]
        fn thread_folder_names_below_10000_sort_as_their_numbers(a in 0u32..10000, b in 0u32..10000) {
            let (na, nb) = (thread_folder_name(a), thread_folder_name(b));
            proptest::prop_assert_eq!(na.cmp(&nb), a.cmp(&b));
            proptest::prop_assert_eq!(na.parse::<u32>().unwrap(), a);
        }
    }

    #[test]
    fn thread_folder_name_of_10000_has_five_digits() {
        assert_eq!(thread_folder_name(10000), "10000");
    }

    #[test]
    fn claim_thread_folder_makes_threads_and_skips_a_taken_number_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let threads = tmp.path().join("threads");
        let (n, folder) = claim_thread_folder(&threads, 1).unwrap();
        assert_eq!((n, folder.clone()), (1, threads.join("0001")));
        assert!(folder.is_dir());
        // Thread 1 is taken now, so a claim from 1 takes 2.
        let (n, folder) = claim_thread_folder(&threads, 1).unwrap();
        assert_eq!((n, folder), (2, threads.join("0002")));
    }

    #[test]
    fn claim_thread_folder_fails_when_no_number_is_left_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let threads = tmp.path().join("threads");
        fs::create_dir_all(threads.join(thread_folder_name(u32::MAX))).unwrap();
        assert!(matches!(
            claim_thread_folder(&threads, u32::MAX),
            Err(FoldersError::NoThreadNumberLeft { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn write_whole_replaces_a_link_by_a_file_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target.json");
        fs::write(&target, b"old").unwrap();
        let place = tmp.path().join("summary.json");
        std::os::unix::fs::symlink(&target, &place).unwrap();
        write_whole(&place, b"new").unwrap();
        assert!(!fs::symlink_metadata(&place).unwrap().is_symlink());
        assert_eq!(fs::read(&place).unwrap(), b"new");
        // The file that the link named keeps its bytes.
        assert_eq!(fs::read(&target).unwrap(), b"old");
    }

    #[test]
    fn write_whole_replaces_the_file_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let place = tmp.path().join("summary.json");
        fs::write(&place, b"old").unwrap();
        write_whole(&place, b"new").unwrap();
        assert_eq!(fs::read(&place).unwrap(), b"new");
        // No temporary file stays beside the place.
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn write_whole_fails_cleanly_when_the_place_is_held_on_disk() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let place = tmp.path().join("summary.json");
        fs::write(&place, b"old").unwrap();
        // Opening the file with a share mode of 0 keeps every other handle
        // from deleting or replacing it while this one is open, as another
        // program on Windows can hold a file.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&place)
            .unwrap();
        assert!(matches!(
            write_whole(&place, b"new"),
            Err(FoldersError::Write { .. })
        ));
        drop(held);
        assert_eq!(fs::read(&place).unwrap(), b"old");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn read_whole_gives_the_bytes_or_none() {
        let tmp = tempfile::tempdir().unwrap();
        let rows: [(&str, Option<&[u8]>); 2] =
            [("a file", Some(b"kept")), ("a missing file", None)];
        for (name, bytes) in rows {
            let place = tmp.path().join(name);
            if let Some(b) = bytes {
                fs::write(&place, b).unwrap();
            }
            assert_eq!(read_whole(&place).unwrap().as_deref(), bytes, "{name}");
        }
    }

    #[test]
    fn lock_file_of_gives_two_files_of_one_folder_two_locks() {
        let yaml = lock_file_of(Path::new("/k/config.yaml"));
        assert_eq!(yaml, Path::new("/k/config.yaml.lock"));
        assert_ne!(yaml, lock_file_of(Path::new("/k/config.json")));
    }

    #[test]
    fn lock_for_edit_reads_the_file_and_replace_writes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("settings");
        let place = folder.join("config.yaml");

        // The first change finds no folder and no file.
        let locked = lock_for_edit(&place).unwrap();
        assert_eq!(locked.bytes(), None);
        assert!(folder.is_dir());
        locked.replace(b"a").unwrap();
        assert_eq!(fs::read(&place).unwrap(), b"a");

        // A holder that decides to write nothing drops the value.
        let locked = lock_for_edit(&place).unwrap();
        assert_eq!(locked.bytes(), Some(b"a".as_slice()));
        drop(locked);
        assert_eq!(fs::read(&place).unwrap(), b"a");
    }

    #[test]
    fn a_second_lock_for_edit_waits_and_reads_what_the_first_wrote() {
        // Two holders meet at one lock, and the second one must read what
        // the first one wrote.
        //
        // 1. The main thread takes the lock of a file that holds "a".
        // 2. A second thread calls `lock_for_edit` on the same file and
        //    sends the bytes that it read over a channel.
        // 3. The main thread waits a short time, finds the channel still
        //    empty, and replaces the file with "b", which gives the lock
        //    back.
        // 4. The second thread's bytes arrive and are "b". Without the lock
        //    it would have read "a" during the wait of step 3.
        let tmp = tempfile::tempdir().unwrap();
        let place = tmp.path().join("config.yaml");
        fs::write(&place, b"a").unwrap();

        // 1. take the lock
        let first = lock_for_edit(&place).unwrap();

        // 2. start the second holder
        let (sent, received) = mpsc::channel();
        let second = thread::spawn({
            let place = place.clone();
            move || {
                let locked = lock_for_edit(&place).unwrap();
                sent.send(locked.bytes().map(<[u8]>::to_vec)).unwrap();
            }
        });

        // 3. wait, then write
        // Where the second thread starts late, the test passes without
        // having shown the wait, and it never fails for that reason.
        assert!(received.recv_timeout(Duration::from_millis(100)).is_err());
        first.replace(b"b").unwrap();

        // 4. read what the second holder got
        let bytes = received.recv().unwrap();
        assert_eq!(bytes.as_deref(), Some(b"b".as_slice()));
        second.join().unwrap();
    }
}
