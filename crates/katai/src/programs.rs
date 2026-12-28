//! Finds the programs of the owner's machine that katai runs, and runs them
//! with a typed reason for a failure. `Git` is the one program so far.

use std::env::{self, consts::EXE_SUFFIX};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::Metadata;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

#[cfg(test)]
mod tests;

/// Why the execution of a program gave no result.
#[derive(Debug)]
pub enum ProgramExecutionError {
    /// None of `folders` holds the program.
    NotFound {
        name: &'static str,
        folders: Vec<PathBuf>,
    },
    /// The system did not start the program. On Linux and macOS it gives the
    /// same error for a missing program and a missing folder, so the case
    /// names both.
    NotStarted {
        program: PathBuf,
        folder: PathBuf,
        source: io::Error,
    },
    /// The program ended with a status other than success.
    UnsuccessfulExit {
        program: PathBuf,
        arguments: Vec<OsString>,
        folder: PathBuf,
        status: ExitStatus,
        stderr: String,
    },
    /// The program ran, and its exit status could not be read.
    ExitStatusUnreadable {
        program: PathBuf,
        arguments: Vec<OsString>,
        folder: PathBuf,
        source: io::Error,
    },
}

/// Escapes every control character of `s`, such as a line feed as `\n` and
/// the start of a terminal's colour code as `\u{1b}`, so that a message that
/// shows `s` stays on one line and changes nothing in the terminal.
pub fn escape_control_characters(s: &str) -> String {
    s.chars().fold(String::new(), |mut line, c| {
        if c.is_control() {
            line.extend(c.escape_default());
        } else {
            line.push(c);
        }
        line
    })
}

/// Writes a call of a program for a message, on one line, as
/// `/usr/bin/git status in /repo`.
fn describe_invocation(program: &Path, arguments: &[OsString], folder: &Path) -> String {
    let mut words = vec![program.display().to_string()];
    words.extend(arguments.iter().map(|a| a.display().to_string()));
    // An argument can hold a line feed, as `--format=%H\n%s` of `git log`.
    escape_control_characters(&format!("{} in {}", words.join(" "), folder.display()))
}

/// Finds the line of the error text `stderr` that says why a program
/// failed. Returns none where the text has only empty lines.
fn find_reason(stderr: &str) -> Option<&str> {
    // git can print other lines before the reason, such as a warning. Where
    // several lines start with `fatal:` or `error:`, we take the first.
    stderr
        .lines()
        .find(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .or_else(|| stderr.lines().find(|l| !l.trim().is_empty()))
}

impl fmt::Display for ProgramExecutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { name, folders } => {
                let folders: Vec<String> =
                    folders.iter().map(|p| p.display().to_string()).collect();
                write!(f, "cannot find {name} in any of {}", folders.join(", "))
            }
            Self::NotStarted {
                program,
                folder,
                source,
            } => write!(
                f,
                "cannot start {} in {}: {source}",
                program.display(),
                folder.display()
            ),
            Self::UnsuccessfulExit {
                program,
                arguments,
                folder,
                status,
                stderr,
            } => {
                let invocation = describe_invocation(program, arguments, folder);
                // A failing command prints one line, so the message holds
                // one line of the error text, or the exit status where the
                // program printed none.
                match find_reason(stderr) {
                    Some(reason) => write!(f, "{invocation} failed: {reason}"),
                    None => write!(f, "{invocation} failed: {status}"),
                }
            }
            Self::ExitStatusUnreadable {
                program,
                arguments,
                folder,
                source,
            } => write!(
                f,
                "cannot read the exit status of {}: {source}",
                describe_invocation(program, arguments, folder)
            ),
        }
    }
}

impl Error for ProgramExecutionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotStarted { source, .. } | Self::ExitStatusUnreadable { source, .. } => {
                Some(source)
            }
            Self::NotFound { .. } | Self::UnsuccessfulExit { .. } => None,
        }
    }
}

/// The folders that package managers and installers of this system put
/// programs in, in the order in which katai looks.
const USUAL_FOLDERS: &[&str] = if cfg!(target_os = "macos") {
    // These are the folders of Homebrew, MacPorts, a local install and the
    // system.
    &[
        "/opt/homebrew/bin",
        "/opt/local/bin",
        "/usr/local/bin",
        "/usr/bin",
    ]
} else if cfg!(windows) {
    // The installer of Git for Windows uses the first folder in its 64-bit
    // form and the second in its 32-bit form.
    &[
        r"C:\Program Files\Git\cmd",
        r"C:\Program Files (x86)\Git\cmd",
    ]
} else {
    // These are the folders of a local install, the system, Homebrew on
    // Linux and NixOS.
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
        // With a relative entry such as `.`, katai could run a program that
        // the repository holds.
        .filter(|p| p.is_absolute())
        // A coding agent can start its shell with a short search path, which
        // lacks a folder such as Homebrew's.
        .chain(USUAL_FOLDERS.iter().map(PathBuf::from))
        .collect()
}

/// Says whether the permissions of a file let someone execute it.
#[cfg(unix)]
fn is_executable(m: &Metadata) -> bool {
    // The mask holds the executable bits of the owner, the group and
    // everyone else.
    m.permissions().mode() & 0o111 != 0
}

/// Says that a file can be executed. Windows has no permission bit for it
/// and goes by the ending of the file's name.
#[cfg(not(unix))]
fn is_executable(_: &Metadata) -> bool {
    true
}

/// Says whether `p` is a file that is executable for someone. It does not say
/// whether the account that runs katai may execute it.
fn is_executable_file(p: &Path) -> bool {
    // A file that katai cannot examine is one that it cannot start, so an
    // error here only sends the search on to the next folder.
    p.metadata().is_ok_and(|m| m.is_file() && is_executable(&m))
}

/// Finds the program `name` in the first of `folders` that holds it as an
/// executable file. Fails with `NotFound`, which lists `folders`.
fn find_program(name: &'static str, folders: &[PathBuf]) -> Result<PathBuf, ProgramExecutionError> {
    // A program's file ends with `.exe` on Windows and has no ending
    // elsewhere.
    let file_name = format!("{name}{EXE_SUFFIX}");
    folders
        .iter()
        .map(|p| p.join(&file_name))
        .find(|p| is_executable_file(p))
        .ok_or_else(|| ProgramExecutionError::NotFound {
            name,
            folders: folders.to_vec(),
        })
}

/// Finds the program `name` on the search path or in the usual folders of the
/// system, and returns its path. Fails with `NotFound`, which lists the folders
/// searched.
fn find_installed_program(name: &'static str) -> Result<PathBuf, ProgramExecutionError> {
    find_program(name, &program_folders(env::var_os("PATH").as_deref()))
}

/// One call of a program, with everything that the call depends on.
pub struct Invocation<'a> {
    pub program: &'a Path,
    pub arguments: &'a [&'a str],
    /// The folder that the program runs in.
    pub folder: &'a Path,
    /// What differs from katai's own environment. A name with a value is
    /// set, and a name without one is removed.
    pub variables: &'a [(&'a str, Option<&'a str>)],
}

/// Runs a program and returns the bytes that it printed. The program reads
/// an empty input. A run lasts until the program ended and each process
/// that it started has closed its output, however long that takes. Fails
/// where the program cannot be started or ends with a status other than
/// success, and where its exit status cannot be read.
///
/// # Panics
///
/// Panics where the system returns an error for a read of the output,
/// because `wait_with_output` of the standard library does (ADR-2).
pub fn run_program(i: &Invocation<'_>) -> Result<Vec<u8>, ProgramExecutionError> {
    let program = i.program.to_path_buf();
    let folder = i.folder.to_path_buf();
    let arguments: Vec<OsString> = i.arguments.iter().map(OsString::from).collect();

    let mut command = Command::new(&program);
    command
        .args(&arguments)
        .current_dir(&folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in i.variables {
        match value {
            Some(v) => command.env(name, v),
            None => command.env_remove(name),
        };
    }

    let child = match command.spawn() {
        Ok(child) => child,
        Err(source) => {
            return Err(ProgramExecutionError::NotStarted {
                program,
                folder,
                source,
            });
        }
    };
    // This wait reads both pipes at once. A program that fills one pipe while
    // katai reads only the other would wait forever.
    match child.wait_with_output() {
        Ok(output) if output.status.success() => Ok(output.stdout),
        Ok(output) => Err(ProgramExecutionError::UnsuccessfulExit {
            program,
            arguments,
            folder,
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }),
        Err(source) => Err(ProgramExecutionError::ExitStatusUnreadable {
            program,
            arguments,
            folder,
            source,
        }),
    }
}

/// How the environment of git differs from katai's own. The variables that
/// pass settings, such as `GIT_CONFIG_COUNT`, stay, because an owner can set
/// them on purpose.
const GIT_VARIABLES: &[(&str, Option<&str>)] = &[
    // git fails where it would ask for a password on the terminal, because
    // the coding agent that runs katai could not answer. A question that ssh
    // or an askpass program asks is not covered.
    ("GIT_TERMINAL_PROMPT", Some("0")),
    // Without it, a read such as `git status` may write the index.
    ("GIT_OPTIONAL_LOCKS", Some("0")),
    // git translates its messages, and a caller can tell some failures, such
    // as a folder of no repository, only by the message.
    ("LC_ALL", Some("C")),
    // Each of these makes git use files of another repository than the
    // folder's. katai can inherit them from git, which sets `GIT_DIR` for
    // `git rebase --exec` and `GIT_INDEX_FILE` for a hook of a commit.
    ("GIT_DIR", None),
    ("GIT_WORK_TREE", None),
    ("GIT_COMMON_DIR", None),
    ("GIT_INDEX_FILE", None),
    ("GIT_OBJECT_DIRECTORY", None),
    ("GIT_ALTERNATE_OBJECT_DIRECTORIES", None),
];

/// The `git` program of this machine.
#[derive(Debug)]
pub struct Git {
    program: PathBuf,
}

impl Git {
    /// Finds `git` on the search path or in the usual folders of the system.
    /// Fails with `NotFound`, which lists the folders searched.
    pub fn find() -> Result<Git, ProgramExecutionError> {
        find_installed_program("git").map(|program| Git { program })
    }

    /// Runs git in `folder` and returns the bytes that it printed, as
    /// `run_program` does. git's messages are in English, and git answers
    /// for `folder` also where the environment names another repository.
    pub fn run(&self, folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, ProgramExecutionError> {
        run_program(&Invocation {
            program: &self.program,
            arguments,
            folder,
            variables: GIT_VARIABLES,
        })
    }
}
