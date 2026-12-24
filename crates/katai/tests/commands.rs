//! The end-to-end tests of katai: each runs the built binary on a temporary
//! home, as a user does.

use std::fs;
use std::io::{self, BufRead as _, BufReader};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use tempfile::TempDir;

/// The settings of a test's home: the loopback address with port 0, so
/// that the system picks a free port.
const BIND_ANY_PORT: &str = "server:\n  bind: 127.0.0.1:0\n";

/// Makes a home in a temporary folder whose settings bind
/// `BIND_ANY_PORT`, and returns the folder.
fn a_home() -> TempDir {
    let home = TempDir::new().unwrap();
    fs::write(home.path().join("config.yaml"), BIND_ANY_PORT).unwrap();
    home
}

/// The variables in which each agent gives a command its session's id.
const CLAUDE_CODE_SESSION: &str = "CLAUDE_CODE_SESSION_ID";
const CODEX_SESSION: &str = "CODEX_SESSION_ID";

/// Returns the command that runs the built `katai` with `--home home` and
/// `args`, outside any session of an agent.
fn katai_command(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_katai"));
    c.arg("--home").arg(home).args(args);
    // The tests may themselves run in a session of an agent, whose variable
    // the command would inherit.
    c.env_remove(CLAUDE_CODE_SESSION).env_remove(CODEX_SESSION);
    c
}

/// Runs the built `katai` with `--home home`, the variables `vars` and
/// `args` until it exits, and returns its exit status and output.
fn katai(home: &Path, vars: &[(&str, &str)], args: &[&str]) -> Output {
    katai_command(home, args)
        .envs(vars.iter().copied())
        .output()
        .unwrap()
}

/// Returns whether the command that gave `o` exited 2 with one line
/// `katai: <reason>` on stderr.
fn failed_with_one_line(o: &Output) -> bool {
    let stderr = String::from_utf8_lossy(&o.stderr);
    o.status.code() == Some(2) && stderr.lines().count() == 1 && stderr.starts_with("katai: ")
}

/// Runs the built `katai` with `--home home` and `args` until it exits,
/// with standard output on a pipe whose reader is closed before the start,
/// and returns its exit status and standard error.
fn katai_to_closed_pipe(home: &Path, args: &[&str]) -> Output {
    let (reader, writer) = io::pipe().unwrap();
    // The reader is dropped before the child starts, so every write of the
    // child fails, whatever the timing of the child.
    drop(reader);
    katai_command(home, args).stdout(writer).output().unwrap()
}

/// A `katai serve` that the test started, which is killed when the value
/// drops, also when the test panics.
struct RunningServer {
    child: Child,
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        // A child that already exited cannot be killed, and nothing is left
        // to do then.
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// Starts the built `katai serve` with `--home home` as a child, reads the
/// address that it prints on its first line of stdout, and returns the
/// running server and that address.
fn start_server(home: &Path) -> (RunningServer, String) {
    let child = katai_command(home, &["serve"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut server = RunningServer { child };
    let stdout = server.child.stdout.take().unwrap();
    let mut printed = String::new();
    BufReader::new(stdout).read_line(&mut printed).unwrap();
    assert!(!printed.is_empty(), "katai serve printed no address");
    (server, printed.trim_end().to_owned())
}

#[test]
fn a_failing_command_prints_one_katai_line_and_status_reaches_the_server() {
    // One home sees a status before any server, a server, a second server that
    // is refused, statuses with and without a session, and a mistyped command.
    //
    // 1. We run `katai status` before any server ran, and it fails with its
    //    one line (ADR-7).
    // 2. We start `katai serve` and read the address that it prints.
    // 3. A second `katai serve` on the same home fails with its one line.
    // 4. `katai status` reaches the first server at the record's address,
    //    because the settings name port 0. The environment names a proxy,
    //    which the command does not use, and no session.
    // 5. In a session, `katai status` prints that session as the server
    //    received it. The id holds a tab, which a header carries and the
    //    line shows escaped.
    // 6. A session id with a line feed fits in no header, so the command
    //    fails with its one line and prints no status without the session.
    // 7. With the session variables of two agents the command cannot tell
    //    which one calls, and fails with its one line (ADR-6).
    // 8. `katai status` with standard output on a closed pipe fails with
    //    its one line and does not panic.
    // 9. A command that does not exist gets the parser's own lines.

    // 1. status before a server
    let home = a_home();
    // Nothing answers at port 0, which the settings name. The command asks
    // the address of a server's record only where a lock file is there and
    // held, and no server has made one yet. So it finds no server.
    let refused = katai(home.path(), &[], &["status"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    assert!(refused.stdout.is_empty(), "{refused:?}");

    // 2. start the server
    let (_server, printed) = start_server(home.path());
    assert!(printed.starts_with("http://127.0.0.1:"), "{printed}");

    // 3. refuse a second server
    let second = katai(home.path(), &[], &["serve"]);
    assert!(failed_with_one_line(&second), "{second:?}");

    // 4. status reaches the server
    // Port 9 belongs to the discard service, which a test machine does not
    // run. Whether or not something listens there, a request sent through
    // this proxy does not reach katai.
    let unused_proxy = "http://127.0.0.1:9";
    let reached = katai(
        home.path(),
        &[("HTTP_PROXY", unused_proxy), ("http_proxy", unused_proxy)],
        &["status"],
    );
    assert_eq!(reached.status.code(), Some(0), "{reached:?}");
    let expected = |session: &str| {
        format!(
            "address: {}\nversion: {}\napi: /api/v1\ndata folder: {}\nsession: {session}\n",
            printed.trim_start_matches("http://"),
            env!("CARGO_PKG_VERSION"),
            home.path().join("data").display()
        )
    };
    assert_eq!(String::from_utf8_lossy(&reached.stdout), expected("none"));

    // 5. status in a session
    let in_session = katai(
        home.path(),
        &[(CLAUDE_CODE_SESSION, "32a2\t0500")],
        &["status"],
    );
    assert_eq!(in_session.status.code(), Some(0), "{in_session:?}");
    assert_eq!(
        String::from_utf8_lossy(&in_session.stdout),
        expected(r"claude-code 32a2\t0500")
    );

    // 6. a session id that no header takes
    let unsendable = katai(
        home.path(),
        &[(CLAUDE_CODE_SESSION, "32a2\n0500")],
        &["status"],
    );
    assert!(failed_with_one_line(&unsendable), "{unsendable:?}");
    assert!(unsendable.stdout.is_empty(), "{unsendable:?}");

    // 7. the sessions of two agents
    let ambiguous = katai(
        home.path(),
        &[(CLAUDE_CODE_SESSION, "1"), (CODEX_SESSION, "2")],
        &["status"],
    );
    assert!(failed_with_one_line(&ambiguous), "{ambiguous:?}");
    assert!(ambiguous.stdout.is_empty(), "{ambiguous:?}");

    // 8. status to a closed pipe
    let unwritten = katai_to_closed_pipe(home.path(), &["status"]);
    assert!(failed_with_one_line(&unwritten), "{unwritten:?}");

    // 9. a mistyped command
    let mistyped = katai(home.path(), &[], &["stauts"]);
    let stderr = String::from_utf8_lossy(&mistyped.stderr);
    assert_eq!(mistyped.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("Usage:"), "{stderr}");
    assert!(
        !stderr.lines().any(|l| l.starts_with("katai: ")),
        "{stderr}"
    );
}
