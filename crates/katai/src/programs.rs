//! Finds the programs of the owner's machine that katai runs, and runs them
//! with a typed reason for a failure. The programs are git, as `Git`, and the
//! command line tool of GitHub, as `Gh`.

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
// Every query of git returns it, and clippy refuses an error of 128 bytes or more. The boxed
// texts and lists are smaller than a `String` and a `Vec`.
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
        arguments: Box<[OsString]>,
        folder: PathBuf,
        status: ExitStatus,
        /// For some commands another status is an answer, such as that two files differ.
        stdout: Box<[u8]>,
        stderr: Box<str>,
    },
    /// The program ran, and its exit status could not be read.
    ExitStatusUnreadable {
        program: PathBuf,
        arguments: Box<[OsString]>,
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

impl ProgramExecutionError {
    /// Returns why the program gave no result, on one line and without its
    /// arguments, which can be long. For an exit it is the line of the error
    /// output that gives the reason, or the exit status where the program
    /// printed none.
    pub fn reason(&self) -> String {
        // The name of a folder can hold a line feed.
        escape_control_characters(&match self {
            Self::NotFound { name, folders } => {
                let folders: Vec<String> =
                    folders.iter().map(|p| p.display().to_string()).collect();
                format!("cannot find {name} in any of {}", folders.join(", "))
            }
            Self::NotStarted {
                program,
                folder,
                source,
            } => format!(
                "cannot start {} in {}: {source}",
                program.display(),
                folder.display()
            ),
            Self::UnsuccessfulExit { status, stderr, .. } => {
                find_reason(stderr).map_or_else(|| status.to_string(), str::to_owned)
            }
            Self::ExitStatusUnreadable { source, .. } => {
                format!("cannot read the exit status: {source}")
            }
        })
    }
}

impl fmt::Display for ProgramExecutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = self.reason();
        match self {
            // The reason names the program and its folder already.
            Self::NotFound { .. } | Self::NotStarted { .. } => f.write_str(&reason),
            Self::UnsuccessfulExit {
                program,
                arguments,
                folder,
                ..
            }
            | Self::ExitStatusUnreadable {
                program,
                arguments,
                folder,
                ..
            } => {
                let invocation = describe_invocation(program, arguments, folder);
                write!(f, "{invocation} failed: {reason}")
            }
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
    // form and the second in its 32-bit form. The installer of `gh` uses the
    // third.
    &[
        r"C:\Program Files\Git\cmd",
        r"C:\Program Files (x86)\Git\cmd",
        r"C:\Program Files\GitHub CLI",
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
    let arguments: Box<[OsString]> = i.arguments.iter().map(OsString::from).collect();

    let mut command = Command::new(&program);
    command
        .args(arguments.iter())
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
            stdout: output.stdout.into_boxed_slice(),
            stderr: String::from_utf8_lossy(&output.stderr).into(),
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

/// Why git gave no answer to a query, which is a read that changes nothing.
#[derive(Debug)]
pub enum GitQueryError {
    Git(ProgramExecutionError),
    /// git succeeded and printed something that katai cannot read.
    UnexpectedOutput {
        folder: PathBuf,
        arguments: String,
        output: String,
    },
    /// The file `path` is there and could not be read. It is one of the files in which
    /// git keeps what it needs to go on with a rebase, a cherry-pick or a revert that
    /// stopped, such as `rebase-merge/head-name`, which names the branch.
    UnreadableStateFile {
        path: PathBuf,
        source: io::Error,
    },
}

impl GitQueryError {
    /// Builds the error for the output `output` of git that katai cannot read.
    pub fn unexpected_output(folder: &Path, arguments: &[&str], output: &str) -> Self {
        Self::UnexpectedOutput {
            folder: folder.to_path_buf(),
            arguments: arguments.join(" "),
            output: output.to_owned(),
        }
    }
}

impl fmt::Display for GitQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(e) => e.fmt(f),
            Self::UnexpectedOutput {
                folder,
                arguments,
                output,
            } => write!(
                f,
                "cannot read what {}: {output:?}",
                escape_control_characters(&format!(
                    "`git {arguments}` printed in {}",
                    folder.display()
                ))
            ),
            Self::UnreadableStateFile { path, source } => write!(
                f,
                "cannot read git's file {}: {source}",
                escape_control_characters(&path.display().to_string())
            ),
        }
    }
}

impl Error for GitQueryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::UnexpectedOutput { .. } => None,
            Self::UnreadableStateFile { source, .. } => Some(source),
        }
    }
}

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

    /// Runs git in `folder` as `run` does, and returns what it printed as text,
    /// without the last line end.
    pub fn read_text(&self, folder: &Path, arguments: &[&str]) -> Result<String, GitQueryError> {
        let bytes = self.run(folder, arguments).map_err(GitQueryError::Git)?;
        // katai keeps what it reads here, such as a path or the name of a branch, as
        // UTF-8, so output that is not UTF-8 is an error.
        let text = String::from_utf8(bytes).map_err(|e| {
            let output = String::from_utf8_lossy(e.as_bytes());
            GitQueryError::unexpected_output(folder, arguments, &output)
        })?;
        Ok(text.strip_suffix('\n').unwrap_or(&text).to_owned())
    }
}

/// How the environment of `gh` differs from katai's own.
const GH_VARIABLES: &[(&str, Option<&str>)] = &[
    // `gh` fails where it would ask, because the coding agent that runs katai
    // could not answer.
    ("GH_PROMPT_DISABLED", Some("1")),
    // A notice on a new version of `gh` would stand before the reason of a
    // failure.
    ("GH_NO_UPDATE_NOTIFIER", Some("1")),
    // Each of these two puts colour codes into the JSON that katai reads.
    ("GH_FORCE_TTY", None),
    ("CLICOLOR_FORCE", None),
    // Each of these two prints log lines before the reason of a failure.
    ("GH_DEBUG", None),
    ("DEBUG", None),
];

/// The `gh` program of this machine, the command line tool of GitHub. katai
/// works without it (ADR-31). It is a type of its own beside `Git`, so that the
/// compiler finds one that is passed in the place of the other.
#[derive(Debug)]
pub struct Gh {
    program: PathBuf,
}

impl Gh {
    /// Finds `gh` on the search path or in the usual folders of the system.
    /// Fails with `NotFound`, which lists the folders searched.
    pub fn find() -> Result<Gh, ProgramExecutionError> {
        find_installed_program("gh").map(|program| Gh { program })
    }

    /// Runs `gh` in `folder` and returns the bytes that it printed, as
    /// `run_program` does. It asks nothing on the terminal.
    pub fn run(&self, folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, ProgramExecutionError> {
        run_program(&Invocation {
            program: &self.program,
            arguments,
            folder,
            variables: GH_VARIABLES,
        })
    }
}
