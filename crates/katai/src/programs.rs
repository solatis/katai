//! Finds the programs of the user's machine that katai runs, and runs them
//! with a time limit and a typed reason for a failure. `Git` is the one
//! program so far.

use std::env::{self, consts::EXE_SUFFIX};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::Metadata;
use std::io::{self, Read};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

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
    /// The system did not start the program. On Linux and macOS it gives the
    /// same error for a missing program and a missing folder, so the case
    /// names both.
    NotStarted {
        program: PathBuf,
        folder: PathBuf,
        source: io::Error,
    },
    /// At the limit the program still ran, or a process that it started
    /// still held its output open.
    TimedOut {
        program: PathBuf,
        arguments: Vec<OsString>,
        folder: PathBuf,
        timeout: Duration,
    },
    /// The program ended with a status other than success.
    UnsuccessfulExit {
        program: PathBuf,
        arguments: Vec<OsString>,
        folder: PathBuf,
        status: ExitStatus,
        stderr: String,
    },
    /// The program ran, and its output or its exit status could not be read.
    OutputUnreadable {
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
fn describe_call(program: &Path, arguments: &[OsString], folder: &Path) -> String {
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

impl fmt::Display for ProgramError {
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
            Self::TimedOut {
                program,
                arguments,
                folder,
                timeout,
            } => write!(
                f,
                "{} did not end and close its output within {timeout:?}",
                describe_call(program, arguments, folder)
            ),
            Self::UnsuccessfulExit {
                program,
                arguments,
                folder,
                status,
                stderr,
            } => {
                let call = describe_call(program, arguments, folder);
                // A failing command prints one line, so the message holds
                // one line of the error text, or the exit status where the
                // program printed none.
                match find_reason(stderr) {
                    Some(reason) => write!(f, "{call} failed: {reason}"),
                    None => write!(f, "{call} failed: {status}"),
                }
            }
            Self::OutputUnreadable {
                program,
                arguments,
                folder,
                source,
            } => write!(
                f,
                "cannot read the output or the exit status of {}: {source}",
                describe_call(program, arguments, folder)
            ),
        }
    }
}

impl Error for ProgramError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotStarted { source, .. } | Self::OutputUnreadable { source, .. } => Some(source),
            Self::NotFound { .. } | Self::TimedOut { .. } | Self::UnsuccessfulExit { .. } => None,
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
/// whether the user who runs katai may execute it.
fn is_program(p: &Path) -> bool {
    // A file that katai cannot examine is one that it cannot start, so an
    // error here only sends the search on to the next folder.
    p.metadata().is_ok_and(|m| m.is_file() && is_executable(&m))
}

/// Finds the program `name` in the first of `folders` that holds it as an
/// executable file. Fails with `NotFound`, which lists `folders`.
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

/// One call of a program, with everything that the call depends on.
pub struct Invocation<'a> {
    pub program: &'a Path,
    pub arguments: &'a [&'a str],
    /// The folder that the program runs in.
    pub folder: &'a Path,
    /// What differs from katai's own environment. A name with a value is
    /// set, and a name without one is removed.
    pub variables: &'a [(&'a str, Option<&'a str>)],
    /// How long the run may take. `run_program` panics where the system's
    /// clock cannot hold the end of it, as with `Duration::MAX`.
    pub timeout: Duration,
}

/// Reads `pipe` to its end on a thread of its own, and sends what it read.
/// Fails where the system starts no thread.
fn read_in_background(
    mut pipe: impl Read + Send + 'static,
) -> io::Result<Receiver<io::Result<Vec<u8>>>> {
    let (sender, receiver) = mpsc::channel();
    // `thread::spawn` would panic where the system starts no thread, and the
    // program that already runs would then go on without its limit.
    thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        let read = pipe.read_to_end(&mut bytes).map(|_| bytes);
        // The send fails where nobody waits for the output any more, as
        // after a time-out, and the output is then of no use.
        let _ = sender.send(read);
    })?;
    Ok(receiver)
}

/// Waits for what `read_in_background` sends, at most until `deadline`.
/// Returns none where the deadline came first.
fn receive_output(
    r: &Receiver<io::Result<Vec<u8>>>,
    deadline: Instant,
) -> io::Result<Option<Vec<u8>>> {
    match r.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(read) => read.map(Some),
        Err(RecvTimeoutError::Timeout) => Ok(None),
        Err(RecvTimeoutError::Disconnected) => {
            unreachable!("the thread that reads a pipe sends before it ends")
        }
    }
}

/// How long katai waits before it asks again whether a program ended. The
/// standard library has no wait with a limit, and a program normally ends
/// within a few milliseconds after it closed its pipes.
const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Waits for the output and the end of a started program, at most until
/// `deadline`. Returns none where the deadline came first. The program can
/// still run after that and after an error, and the caller ends it.
fn wait_for_output(child: &mut Child, deadline: Instant) -> io::Result<Option<Output>> {
    // We read both pipes and then ask for the exit status, all within one
    // deadline.
    //
    // 1. We start to read both pipes at once. A program that fills one pipe
    //    while katai reads only the other would wait forever.
    // 2. We wait for the end of both pipes, which comes once the program and
    //    each process that it started have closed them.
    // 3. We ask for the exit status until it is there, because a program can
    //    close its pipes before it ends.

    // 1. start to read both pipes
    // `run_program` starts every program with both pipes, and only this
    // function takes them.
    let stdout = read_in_background(child.stdout.take().expect("stdout is a pipe"))?;
    let stderr = read_in_background(child.stderr.take().expect("stderr is a pipe"))?;

    // 2. wait for the end of both
    let Some(stdout) = receive_output(&stdout, deadline)? else {
        return Ok(None);
    };
    let Some(stderr) = receive_output(&stderr, deadline)? else {
        return Ok(None);
    };

    // 3. ask for the exit status
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(Output {
                status,
                stdout,
                stderr,
            }));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(EXIT_POLL_INTERVAL);
    }
}

/// Ends a program that katai no longer waits for.
fn end_program(child: &mut Child) {
    // Only the program itself is ended. A process that it started can hold a
    // pipe open, so the threads that read the pipes are left alone. After a
    // failed kill, a wait could last forever.
    if child.kill().is_ok() {
        // This wait has no limit, so a program that hangs on a drive can hold
        // katai here. Its error is dropped, as that of the kill is, because
        // the caller returns the error that made it end the program.
        let _ = child.wait();
    }
}

/// Runs a program and returns the bytes that it printed. The program reads
/// an empty input. A run lasts until the program ended and each process
/// that it started has closed its output, or until the time limit, where
/// katai ends the program. The start of the program and the wait for its end
/// after the limit have no limit of their own. Fails where the program cannot be started, runs
/// out of time, or ends with a status other than success, and where its
/// output cannot be read.
pub fn run_program(i: &Invocation<'_>) -> Result<Vec<u8>, ProgramError> {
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

    let deadline = Instant::now() + i.timeout;
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(source) => {
            return Err(ProgramError::NotStarted {
                program,
                folder,
                source,
            });
        }
    };
    match wait_for_output(&mut child, deadline) {
        Ok(Some(output)) if output.status.success() => Ok(output.stdout),
        Ok(Some(output)) => Err(ProgramError::UnsuccessfulExit {
            program,
            arguments,
            folder,
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }),
        Ok(None) => {
            end_program(&mut child);
            Err(ProgramError::TimedOut {
                program,
                arguments,
                folder,
                timeout: i.timeout,
            })
        }
        Err(source) => {
            end_program(&mut child);
            Err(ProgramError::OutputUnreadable {
                program,
                arguments,
                folder,
                source,
            })
        }
    }
}

/// How the environment of git differs from katai's own. The variables that
/// pass settings, such as `GIT_CONFIG_COUNT`, stay, because a user can set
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
    pub fn find() -> Result<Git, ProgramError> {
        let folders = program_folders(env::var_os("PATH").as_deref());
        find_program("git", &folders).map(|program| Git { program })
    }

    /// Runs git in `folder` and returns the bytes that it printed, as
    /// `run_program` does. git's messages are in English, and git answers
    /// for `folder` also where the environment names another repository.
    pub fn run(
        &self,
        folder: &Path,
        arguments: &[&str],
        timeout: Duration,
    ) -> Result<Vec<u8>, ProgramError> {
        run_program(&Invocation {
            program: &self.program,
            arguments,
            folder,
            variables: GIT_VARIABLES,
            timeout,
        })
    }
}
