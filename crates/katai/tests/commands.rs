//! The end-to-end tests of katai: each runs the built binary as a user does,
//! on a temporary home or, without one, in the folders of the system below a
//! temporary home folder of the user.

use std::fs;
use std::io::{self, BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use tempfile::TempDir;

/// The settings of a test's home: the loopback address with port 0, so
/// that the system picks a free port.
const BIND_ANY_PORT: &str = "server:\n  bind: 127.0.0.1:0\n";

/// Returns settings that bind as `BIND_ANY_PORT` does and name `public_url`.
/// A server prints its public URL in place of the address that it bound, so
/// the line that it prints tells a test which settings file it read.
fn settings_with_public_url(public_url: &str) -> String {
    format!("server:\n  bind: 127.0.0.1:0\n  public_url: {public_url}\n")
}

/// A home that `a_home` made. Its temporary folder is removed when the value
/// drops.
struct Home {
    path: PathBuf,
    /// Kept only for its drop, which removes the folder.
    _temporary_folder: TempDir,
}

impl Home {
    /// Returns the folder that `--home` names.
    fn path(&self) -> &Path {
        &self.path
    }
}

/// Returns the home folder of the user as whom a command with `--home home`
/// runs: the folder `user` that `a_home` made beside `home`. It lies outside
/// `home`, so a list of the files of `home` does not show it.
fn user_home_beside(home: &Path) -> PathBuf {
    home.with_file_name("user")
}

/// Makes a temporary folder with a home whose settings bind `BIND_ANY_PORT`
/// and, beside it, the empty home folder of a user. Returns the home.
fn a_home() -> Home {
    let temporary_folder = TempDir::new().unwrap();
    let path = temporary_folder.path().join("home");
    fs::create_dir(&path).unwrap();
    fs::create_dir(user_home_beside(&path)).unwrap();
    fs::write(path.join("config.yaml"), BIND_ANY_PORT).unwrap();
    Home {
        path,
        _temporary_folder: temporary_folder,
    }
}

/// The variables in which each agent gives a command its session's id.
const CLAUDE_CODE_SESSION: &str = "CLAUDE_CODE_SESSION_ID";
const CODEX_SESSION: &str = "CODEX_SESSION_ID";

/// The variables by which Linux names a folder of the system. The crate
/// `directories`, which katai asks for these folders, takes each one that is
/// set in place of a folder below `HOME`. The list holds all that the crate
/// reads, whichever of the folders katai uses.
const XDG_FOLDER_VARIABLES: [&str; 6] = [
    "XDG_BIN_HOME",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
    "XDG_STATE_HOME",
];

/// Returns the command that runs the built `katai` as a user whose home
/// folder is `user_home`, outside any session of an agent, and with no home
/// and no settings file that a variable names. On Windows the user stays the
/// one who runs the tests.
fn katai_of_user(user_home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_katai"));
    // The tests may themselves run in a session of an agent, whose variable
    // the command would inherit.
    c.env_remove(CLAUDE_CODE_SESSION).env_remove(CODEX_SESSION);
    // The shell of the user who runs the tests can export a home of katai or
    // a settings file.
    c.env_remove("KATAI_HOME").env_remove("KATAI_CONFIG");
    // katai asks the crate `directories` for the folders of the system. On
    // every system but Windows the crate takes them from these variables. On
    // Windows it asks the system, and no variable moves the folders.
    if cfg!(not(windows)) {
        c.env("HOME", user_home);
        for variable in XDG_FOLDER_VARIABLES {
            c.env_remove(variable);
        }
    }
    c
}

/// Returns the command that runs the built `katai` with `--home home` and
/// `args`, as `katai_of_user` does, for the user whose home folder `a_home`
/// made beside `home`. A command that passes over `--home` by a mistake in
/// katai then writes into the folders of the system below that home folder,
/// and not into those of the user who runs the tests. On Windows only
/// `--home` keeps a command out of them.
fn katai_command(home: &Path, args: &[&str]) -> Command {
    let mut c = katai_of_user(&user_home_beside(home));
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

/// Returns whether `o` is the output of a command line that clap refused: exit
/// code 2, clap's hint at `--help`, and no line `katai: <reason>`.
fn failed_in_the_parser(o: &Output) -> bool {
    let stderr = String::from_utf8_lossy(&o.stderr);
    o.status.code() == Some(2)
        && stderr.contains("try '--help'")
        && !stderr.lines().any(|l| l.starts_with("katai: "))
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

/// Starts `serve`, a command that runs `katai serve`, as a child, reads the
/// address that it prints on its first line of stdout, and returns the
/// running server and that address.
fn start(mut serve: Command) -> (RunningServer, String) {
    let child = serve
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

/// Starts the built `katai serve` with `--home home`, as `start` does.
fn start_server(home: &Path) -> (RunningServer, String) {
    start(katai_command(home, &["serve"]))
}

#[test]
fn a_failing_command_prints_one_katai_line_the_home_option_wins_and_status_reaches_the_server() {
    // One home sees a status before any server, a server that starts in it
    // although the variables name another home, a second server that is
    // refused, statuses with and without a session, and a mistyped command.
    //
    // 1. We run `katai status` before any server ran, and it fails with its
    //    one line (ADR-7).
    // 2. We start `katai serve` and read the address that it prints. The
    //    variables `KATAI_HOME` and `KATAI_CONFIG` name another home, and
    //    `--home` wins over both.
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
    // The variables name another home and its settings file, as the shell of
    // a user can export them. A server that read that file would print its
    // public URL, so the bound address shows that `--home` wins over both
    // variables.
    let other_home = user_home_beside(home.path()).join("other");
    let other_settings = other_home.join("config.yaml");
    fs::create_dir(&other_home).unwrap();
    fs::write(
        &other_settings,
        settings_with_public_url("https://other.example"),
    )
    .unwrap();
    let mut serve = katai_command(home.path(), &["serve"]);
    serve
        .env("KATAI_HOME", &other_home)
        .env("KATAI_CONFIG", &other_settings);
    let (_server, printed) = start(serve);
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
    assert!(failed_in_the_parser(&mistyped), "{mistyped:?}");
}

// The test knows the folders of Linux and macOS only. On Windows no variable
// moves the folders, so the server of this test would write into those of the
// user who runs it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn serve_without_a_home_reads_its_settings_and_writes_its_record_in_the_folders_of_the_system() {
    // The folders of the system that katai keeps its data and its settings
    // file in, below the home folder of the user.
    let (data, settings) = if cfg!(target_os = "macos") {
        ("Library/Application Support", "Library/Preferences")
    } else {
        (".local/share", ".config")
    };
    let user_home = TempDir::new().unwrap();
    let data_folder = user_home.path().join(data).join("katai");
    let settings_folder = user_home.path().join(settings).join("katai");

    // The user's settings file names a public URL beside port 0.
    fs::create_dir_all(&settings_folder).unwrap();
    fs::write(
        settings_folder.join("config.yaml"),
        settings_with_public_url("https://katai.example"),
    )
    .unwrap();

    // No option and no variable names a home, so the server asks the system
    // for its folders. It prints the public URL in place of the address that
    // it bound, so it read the settings file there.
    let mut serve = katai_of_user(user_home.path());
    serve.arg("serve");
    let (server, printed) = start(serve);
    assert_eq!(printed, "https://katai.example/");

    // The record in the data folder of the system is the one that this
    // server wrote.
    let record = fs::read(data_folder.join("server.json")).unwrap();
    let record: serde_json::Value = serde_json::from_slice(&record).unwrap();
    assert_eq!(record["process_id"], server.child.id());
}

/// Runs git with `args` in `folder`. A repository that the environment of the
/// test names is not used, and a commit needs no identity and no key of the
/// machine.
fn git(folder: &Path, args: &[&str]) {
    let mut c = Command::new("git");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        c.env_remove(variable);
    }
    let o = c
        .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
}

/// Runs `katai settings set` with `assignments` in `folder` until it exits,
/// and returns its exit status and output.
fn set_settings(home: &Path, folder: &Path, assignments: &[&str]) -> Output {
    let args = [&["settings", "set"], assignments].concat();
    katai_command(home, &args)
        .current_dir(folder)
        .output()
        .unwrap()
}

/// Returns the lines that a successful command printed.
fn printed_lines(o: &Output) -> Vec<String> {
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let stdout = String::from_utf8_lossy(&o.stdout);
    stdout.lines().map(str::to_owned).collect()
}

#[test]
fn settings_set_command_writes_all_values_or_none() {
    // One repository with a linked worktree goes through several calls, and
    // each call starts from the file that the last one left.
    //
    // 1. We make the repository and its settings file, and set a value before
    //    any server runs. The command fails with its one line.
    // 2. We start a server and set two values. The file keeps its comments,
    //    and the command prints each value with the one that it replaced.
    // 3. The same call again leaves the bytes of the file.
    // 4. A right value beside a wrong one leaves the bytes too, and the one
    //    line names the setting and each word that it takes.
    // 5. A text of two paragraphs shows on one line.
    // 6. A call from a subfolder of the linked worktree changes the file of
    //    the main checkout.
    // 7. A folder of no repository and a session id that no header takes fail
    //    with one line, and an argument without `=` gets the parser's own
    //    lines.

    // 1. set a value without a server
    let home = a_home();
    let tmp = TempDir::new().unwrap();
    // The command prints the resolved path, which differs from that of the
    // temporary folder where a link leads to it, as on macOS.
    let folder = dunce::canonicalize(tmp.path()).unwrap();
    let main = folder.join("main");
    let settings_file = main.join(".katai").join("config.yaml");
    fs::create_dir_all(settings_file.parent().unwrap()).unwrap();
    git(&main, &["init", "--quiet"]);
    git(&main, &["commit", "--quiet", "--allow-empty", "-m", "a"]);
    git(&main, &["worktree", "add", "--quiet", "../linked"]);
    let text = |merge_style: &str, rest: &str| {
        format!("# ours\nmerge_style: {merge_style} # for each pull request\n{rest}")
    };
    fs::write(&settings_file, text("merge-commit", "")).unwrap();
    let file_text = || fs::read_to_string(&settings_file).unwrap();
    let refused = set_settings(home.path(), &main, &["merge_style=squash"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    assert_eq!(file_text(), text("merge-commit", ""));

    // 2. set two values
    let (_server, _) = start_server(home.path());
    // Only the first `=` splits an argument, so a command line with a `=` is a
    // value like any other.
    let two = [
        "ci_trigger_instructions=gh workflow run ci.yml -f suite=full",
        "merge_style=squash",
    ];
    let lines = printed_lines(&set_settings(home.path(), &main, &two));
    // On Windows, the printed path has forward slashes up to the checkout. A
    // comparison of paths takes both slashes as one.
    assert_eq!(Path::new(&lines[0]), settings_file);
    // The lines are in katai's order of the settings, not in that of the call.
    assert_eq!(
        lines[1..],
        [
            r#"merge_style: "squash" (was "merge-commit")"#,
            r#"ci_trigger_instructions: "gh workflow run ci.yml -f suite=full" (was not set)"#,
        ]
    );
    let after_two = text(
        "squash",
        "ci_trigger_instructions: gh workflow run ci.yml -f suite=full\n",
    );
    assert_eq!(file_text(), after_two);

    // 3. set them again
    let lines = printed_lines(&set_settings(home.path(), &main, &two));
    assert_eq!(
        lines[1..],
        [
            r#"merge_style: "squash" (unchanged)"#,
            r#"ci_trigger_instructions: "gh workflow run ci.yml -f suite=full" (unchanged)"#,
        ]
    );
    assert_eq!(file_text(), after_two);

    // 4. set a wrong value beside a right one
    let one_wrong = ["merge_style=skill", "ci_provider=jenkins"];
    let refused = set_settings(home.path(), &main, &one_wrong);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    let reason = String::from_utf8_lossy(&refused.stderr);
    for word in ["ci_provider", "github", "local", "skill", "none"] {
        assert!(reason.contains(word), "`{word}` in {reason}");
    }
    assert_eq!(file_text(), after_two);

    // 5. set two paragraphs
    let paragraphs = ["milestone_order=the first\n\nthe second"];
    let lines = printed_lines(&set_settings(home.path(), &main, &paragraphs));
    assert_eq!(
        lines[1..],
        [r#"milestone_order: "the first\n\nthe second" (was not set)"#]
    );

    // 6. set a value from a linked worktree
    let below_linked = folder.join("linked").join("src");
    fs::create_dir(&below_linked).unwrap();
    let from_linked = set_settings(home.path(), &below_linked, &["merge_style=skill"]);
    let lines = printed_lines(&from_linked);
    assert_eq!(Path::new(&lines[0]), settings_file);
    assert!(
        file_text().starts_with(&text("skill", "")),
        "{}",
        file_text()
    );
    assert!(!folder.join("linked").join(".katai").exists());

    // 7. fail with one line, or with the parser's lines
    // The error names the folder and has to stay one line, also where the name
    // holds a line feed. Windows allows no such name.
    let outside = folder.join(if cfg!(windows) { "out" } else { "out\nside" });
    fs::create_dir(&outside).unwrap();
    let refused = set_settings(home.path(), &outside, &["merge_style=squash"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    // The request names the calling session, and this id fits in no header.
    let unsendable = katai_command(home.path(), &["settings", "set", "merge_style=squash"])
        .env(CLAUDE_CODE_SESSION, "32a2\n0500")
        .current_dir(&main)
        .output()
        .unwrap();
    assert!(failed_with_one_line(&unsendable), "{unsendable:?}");
    let no_value = set_settings(home.path(), &main, &["merge_style"]);
    assert!(failed_in_the_parser(&no_value), "{no_value:?}");
}
