//! Finds the programs of the user's machine that katai runs. `Git` is the
//! one program so far.

use std::env::{self, consts::EXE_SUFFIX};
use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::fs::Metadata;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// Why a program gave no result.
#[derive(Debug)]
pub enum ProgramError {
    /// None of `folders` holds the program.
    NotFound {
        name: &'static str,
        folders: Vec<PathBuf>,
    },
}

impl fmt::Display for ProgramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { name, folders } => {
                let folders: Vec<String> =
                    folders.iter().map(|p| p.display().to_string()).collect();
                write!(f, "cannot find {name} in any of {}", folders.join(", "))
            }
        }
    }
}

impl Error for ProgramError {}

/// The folders that package managers and installers of this system put
/// programs in, in the order in which katai looks.
const USUAL_FOLDERS: &[&str] = if cfg!(target_os = "macos") {
    // Homebrew, MacPorts, a local install and the system.
    &[
        "/opt/homebrew/bin",
        "/opt/local/bin",
        "/usr/local/bin",
        "/usr/bin",
    ]
} else if cfg!(windows) {
    // The installer of Git for Windows, in its 64-bit and its 32-bit form.
    &[
        r"C:\Program Files\Git\cmd",
        r"C:\Program Files (x86)\Git\cmd",
    ]
} else {
    // A local install, the system, Homebrew on Linux and NixOS.
    &[
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/home/linuxbrew/.linuxbrew/bin",
        "/run/current-system/sw/bin",
    ]
};

/// Lists the folders to look for a program in: those of `search_path`, the
/// value of `PATH`, and then the usual folders of the system.
fn program_folders(search_path: Option<&OsStr>) -> Vec<PathBuf> {
    search_path
        .into_iter()
        .flat_map(env::split_paths)
        // A relative entry such as `.` would name a file of the repository
        // that katai runs in.
        .filter(|p| p.is_absolute())
        .chain(USUAL_FOLDERS.iter().map(PathBuf::from))
        .collect()
}

/// Says whether the permissions of a file let someone execute it.
#[cfg(unix)]
fn is_executable(m: &Metadata) -> bool {
    // The executable bits of the owner, the group and everyone else.
    m.permissions().mode() & 0o111 != 0
}

/// Says that a file can be executed. Windows has no permission bit for it
/// and goes by the ending of the file's name.
#[cfg(not(unix))]
fn is_executable(_: &Metadata) -> bool {
    true
}

/// Says whether `p` is a file that the system can start.
fn is_program(p: &Path) -> bool {
    // A file that katai cannot examine is one that it cannot start, so an
    // error here only sends the search on to the next folder.
    p.metadata().is_ok_and(|m| m.is_file() && is_executable(&m))
}

/// Finds the program `name` in the first of `folders` that holds it as a
/// file that can be started. Fails with `NotFound`, which lists `folders`.
fn find_program(name: &'static str, folders: &[PathBuf]) -> Result<PathBuf, ProgramError> {
    // A program's file ends with `.exe` on Windows and has no ending
    // elsewhere.
    let file_name = format!("{name}{EXE_SUFFIX}");
    folders
        .iter()
        .map(|p| p.join(&file_name))
        .find(|p| is_program(p))
        .ok_or_else(|| ProgramError::NotFound {
            name,
            folders: folders.to_vec(),
        })
}

/// The `git` program of this machine.
#[derive(Debug)]
pub struct Git {
    program: PathBuf,
}

impl Git {
    /// Finds `git` on the search path or in the usual folders of the system.
    pub fn find() -> Result<Git, ProgramError> {
        let folders = program_folders(env::var_os("PATH").as_deref());
        find_program("git", &folders).map(|program| Git { program })
    }
}
