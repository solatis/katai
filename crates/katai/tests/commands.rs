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

/// Returns the command that runs the built `katai` with `--home home` and
/// `args`.
fn katai_command(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_katai"));
    c.arg("--home").arg(home).args(args);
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
    // One home sees a status with no server, a server, a second server and
    // a status that reaches the first.
    //
    // 1. We run `katai status` before any server ran, and it exits 2 with
    //    one `katai: ` line on stderr and nothing on stdout (ADR-7).
    // 2. We start `katai serve` and read the address that it prints.
    // 3. We start a second `katai serve` on the same home, and it exits 2
    //    with one `katai: ` line.
    // 4. We run `katai status` with `HTTP_PROXY` and `http_proxy` naming an
    //    address where nothing listens, and it reaches the first server at
    //    the record's address, because the settings name port 0 and the
    //    command uses no proxy. It exits 0 with four lines: the address
    //    that `katai serve` printed without its scheme, the katai version,
    //    the API prefix and the home's data folder.
    // 5. We run `katai status` with standard output on a closed pipe, and
    //    it exits 2 with one `katai: ` line and no panic.
    // 6. We run `katai stauts`, a command that does not exist, and it exits
    //    2 with the parser's own lines, which hold its usage text and no
    //    `katai: ` line.

    // 1. status before a server
    let home = a_home();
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
    let nothing_listens = "http://127.0.0.1:9";
    let reached = katai(
        home.path(),
        &[
            ("HTTP_PROXY", nothing_listens),
            ("http_proxy", nothing_listens),
        ],
        &["status"],
    );
    assert_eq!(reached.status.code(), Some(0), "{reached:?}");
    let expected = format!(
        "address: {}\nversion: {}\napi: /api/v1\ndata folder: {}\n",
        printed.trim_start_matches("http://"),
        env!("CARGO_PKG_VERSION"),
        home.path().join("data").display()
    );
    assert_eq!(String::from_utf8_lossy(&reached.stdout), expected);

    // 5. status to a closed pipe
    let unwritten = katai_to_closed_pipe(home.path(), &["status"]);
    assert!(failed_with_one_line(&unwritten), "{unwritten:?}");

    // 6. a mistyped command
    let mistyped = katai(home.path(), &[], &["stauts"]);
    let stderr = String::from_utf8_lossy(&mistyped.stderr);
    assert_eq!(mistyped.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("Usage:"), "{stderr}");
    assert!(
        !stderr.lines().any(|l| l.starts_with("katai: ")),
        "{stderr}"
    );
}
