//! The end-to-end tests of katai: each runs the built binary as an owner does,
//! on a temporary home or, without one, in the account's base folders below a
//! temporary home folder of that account.

use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use sha2::{Digest as _, Sha256};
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

/// Returns the home folder of the account as which a command with `--home home`
/// runs: the folder `user` that `a_home` made beside `home`. It lies outside
/// `home`, so a list of the files of `home` does not show it.
fn user_home_beside(home: &Path) -> PathBuf {
    home.with_file_name("user")
}

/// Makes a temporary folder with a home whose settings bind `BIND_ANY_PORT`
/// and, beside it, the empty home folder of an account. Returns the home.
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

/// The variables by which Linux names a base folder of the account. The crate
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

/// The variables by which an owner moves the own folder of each agent.
const CLAUDE_CODE_FOLDER: &str = "CLAUDE_CONFIG_DIR";
const CODEX_FOLDER: &str = "CODEX_HOME";

/// Returns a command that runs the built `katai` for an account with the home
/// folder `user_home`. It runs outside any session of an agent, and no variable
/// names a home of katai, a settings file or the folder of an agent. On Windows the
/// account stays the one that runs the tests.
fn katai_of_user(user_home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_katai"));
    // The tests may themselves run in a session of an agent, whose variable
    // the command would inherit.
    c.env_remove(CLAUDE_CODE_SESSION).env_remove(CODEX_SESSION);
    // An install would write into the folder that the account's shell names.
    c.env_remove(CLAUDE_CODE_FOLDER).env_remove(CODEX_FOLDER);
    // The shell of the account that runs the tests can export a home of katai
    // or a settings file.
    c.env_remove("KATAI_HOME").env_remove("KATAI_CONFIG");
    // katai asks the crate `directories` for the account's base folders. On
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
/// `args`, as `katai_of_user` does, for the account whose home folder `a_home`
/// made beside `home`. A command that passes over `--home` by a mistake in
/// katai then writes into the base folders below that home folder,
/// and not into those of the account that runs the tests. On Windows only
/// `--home` keeps a command out of them. The command runs in `home`, which lies
/// in no repository. In the folder of the crate, what `katai status` prints
/// would depend on whether katai's source is in a repository.
fn katai_command(home: &Path, args: &[&str]) -> Command {
    let mut c = katai_of_user(&user_home_beside(home));
    c.arg("--home").arg(home).args(args).current_dir(home);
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
    // refused, a status that finds the home by the variables, statuses with
    // and without a session, and a mistyped command.

    let home = a_home();
    // Before any server ran, `katai status` fails with its one line
    // (ADR-7). Nothing answers at port 0, which the settings name. The
    // command asks the address of a server's record only where a lock file
    // is there and held, and no server has made one yet. So it finds no
    // server.
    let refused = katai(home.path(), &[], &["status"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    assert!(refused.stdout.is_empty(), "{refused:?}");

    // The variables name another home and its settings file, as the shell of
    // an owner can export them. A server that read that file would print its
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

    // A second `katai serve` on the same home fails with its one line.
    let second = katai(home.path(), &[], &["serve"]);
    assert!(failed_with_one_line(&second), "{second:?}");

    // The environment names a proxy, which the command does not use. Port 9
    // belongs to the discard service, which a test machine does not run.
    // Whether or not something listens there, a request sent through this
    // proxy does not reach katai.
    let unused_proxy = "http://127.0.0.1:9";
    // `katai status` reaches the first server at the record's address,
    // because the settings name port 0. The environment names no session.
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

    // Without `--home`, `KATAI_HOME` names the home, so the command reaches
    // the same server. A command that took `KATAI_CONFIG` for it, and the
    // other way round, would read the home, a folder, as its settings file and
    // fail. One that passed over `KATAI_HOME` would look for a server in the
    // data folder of the account, on Windows that of the account that runs the
    // tests, where `katai status` writes nothing. The command runs in the home,
    // as every status of this test does, so it prints no units.
    let by_variables = katai_of_user(&user_home_beside(home.path()))
        .env("KATAI_HOME", home.path())
        .env("KATAI_CONFIG", &other_settings)
        .current_dir(home.path())
        .arg("status")
        .output()
        .unwrap();
    assert_eq!(by_variables.status.code(), Some(0), "{by_variables:?}");
    assert_eq!(
        String::from_utf8_lossy(&by_variables.stdout),
        expected("none")
    );

    // In a session, `katai status` prints that session as the server
    // received it. The id holds a tab, which a header carries and the line
    // shows escaped.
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

    // A session id with a line feed fits in no header, so the command fails
    // with its one line and prints no status without the session.
    let unsendable = katai(
        home.path(),
        &[(CLAUDE_CODE_SESSION, "32a2\n0500")],
        &["status"],
    );
    assert!(failed_with_one_line(&unsendable), "{unsendable:?}");
    assert!(unsendable.stdout.is_empty(), "{unsendable:?}");

    // With the session variables of two agents the command cannot tell
    // which one calls, and fails with its one line (ADR-6).
    let ambiguous = katai(
        home.path(),
        &[(CLAUDE_CODE_SESSION, "1"), (CODEX_SESSION, "2")],
        &["status"],
    );
    assert!(failed_with_one_line(&ambiguous), "{ambiguous:?}");
    assert!(ambiguous.stdout.is_empty(), "{ambiguous:?}");

    // A command that does not exist gets the parser's own lines.
    let mistyped = katai(home.path(), &[], &["stauts"]);
    assert!(failed_in_the_parser(&mistyped), "{mistyped:?}");
}

// The test knows the folders of Linux and macOS only. On Windows no variable
// moves the folders, so the server of this test would write into those of the
// account that runs it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn serve_without_a_home_reads_its_settings_and_writes_its_record_in_the_folders_of_the_system() {
    // The base folders that katai keeps its data and its settings
    // file in, below the home folder of the account.
    let (data, settings) = if cfg!(target_os = "macos") {
        ("Library/Application Support", "Library/Preferences")
    } else {
        (".local/share", ".config")
    };
    let user_home = TempDir::new().unwrap();
    let data_folder = user_home.path().join(data).join("katai");
    let settings_folder = user_home.path().join(settings).join("katai");

    // The owner's settings file names a public URL beside port 0.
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

    // The record below the account's base folder for data is the one that this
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
#[expect(
    clippy::too_many_lines,
    reason = "each call starts from the files that the last one left"
)]
fn settings_set_writes_all_values_or_none_and_sets_models_without_a_repository_and_status_counts_the_units_of_a_repository_and_fails_in_a_bare_clone()
 {
    // One repository with a linked worktree goes through several calls of
    // `katai settings set`, and each call starts from the files that the last one
    // left. `katai status` then runs in the linked worktree and in a bare clone
    // of the repository. Calls for a model alone run in the bare clone and in a
    // folder outside a repository.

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
    // Before any server runs, the command fails with its one line.
    let refused = set_settings(home.path(), &main, &["merge_style=squash"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    assert_eq!(file_text(), text("merge-commit", ""));

    let (_server, _) = start_server(home.path());
    // Only the first `=` splits an argument, so a command line with a `=` is a
    // value like any other.
    let two = [
        "ci_trigger_instructions=gh workflow run ci.yml -f suite=full",
        "merge_style=squash",
    ];
    let lines = printed_lines(&set_settings(home.path(), &main, &two));
    // On Windows, the printed path has forward slashes up to the worktree. A
    // comparison of paths takes both slashes as one.
    assert_eq!(Path::new(&lines[0]), settings_file);
    // The command prints each value with the one that it replaced. The lines
    // are in katai's order of the settings, not in that of the call.
    assert_eq!(
        lines[1..],
        [
            r#"merge_style: "squash" (was "merge-commit")"#,
            r#"ci_trigger_instructions: "gh workflow run ci.yml -f suite=full" (was not set)"#,
        ]
    );
    // The file keeps its comments.
    let after_two = text(
        "squash",
        "ci_trigger_instructions: gh workflow run ci.yml -f suite=full\n",
    );
    assert_eq!(file_text(), after_two);

    // The same call again leaves the bytes of the file.
    let lines = printed_lines(&set_settings(home.path(), &main, &two));
    assert_eq!(
        lines[1..],
        [
            r#"merge_style: "squash" (unchanged)"#,
            r#"ci_trigger_instructions: "gh workflow run ci.yml -f suite=full" (unchanged)"#,
        ]
    );
    assert_eq!(file_text(), after_two);

    // A right value beside a wrong one leaves the bytes too, and the one line
    // names the setting and each word that it takes.
    let one_wrong = ["merge_style=skill", "ci_provider=jenkins"];
    let refused = set_settings(home.path(), &main, &one_wrong);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    let reason = String::from_utf8_lossy(&refused.stderr);
    for word in ["ci_provider", "github", "local", "skill", "none"] {
        assert!(reason.contains(word), "`{word}` in {reason}");
    }
    assert_eq!(file_text(), after_two);

    // A text of two paragraphs shows on one line.
    let paragraphs = ["milestone_order=the first\n\nthe second"];
    let lines = printed_lines(&set_settings(home.path(), &main, &paragraphs));
    assert_eq!(
        lines[1..],
        [r#"milestone_order: "the first\n\nthe second" (was not set)"#]
    );

    // A call from a subfolder of the linked worktree changes the file of the
    // main worktree.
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

    // One call sets two models of one agent and a setting of the repository. The
    // pairs are mixed, because their order in the call does not matter. In the
    // output, the owner's file comes first.
    let owner_file = home.path().join("config.yaml");
    let owner_text = || fs::read_to_string(&owner_file).unwrap();
    let for_both_files = [
        "models.claude-code.judge.effort=max",
        "merge_style=squash",
        "models.claude-code.judge.model=opus",
        "models.claude-code.explore.model=haiku",
    ];
    let lines = printed_lines(&set_settings(home.path(), &main, &for_both_files));
    assert_eq!(Path::new(&lines[0]), owner_file);
    assert_eq!(
        lines[1..4],
        [
            r#"models.claude-code.explore.model: "haiku" (was not set)"#,
            r#"models.claude-code.judge.model: "opus" (was not set)"#,
            r#"models.claude-code.judge.effort: "max" (was not set)"#,
        ]
    );
    assert_eq!(Path::new(&lines[4]), settings_file);
    assert_eq!(lines[5..], [r#"merge_style: "squash" (was "skill")"#]);
    let explore = "models:\n  claude-code:\n    explore:\n      model: haiku\n";
    assert_eq!(
        owner_text(),
        format!("{BIND_ANY_PORT}{explore}    judge:\n      model: opus\n      effort: max\n")
    );
    // Below its start, the file still has the values of the earlier calls.
    assert!(
        file_text().starts_with(&text("squash", "")),
        "{}",
        file_text()
    );

    let status_in = |folder: &Path| {
        katai_command(home.path(), &["status"])
            .current_dir(folder)
            .output()
            .unwrap()
    };
    // The first five lines are on the server and the session, and the sixth
    // counts the units. No command has started a unit here, so it counts none.
    // The line would be the same if the command sent the path of the linked
    // worktree, so this step does not show that it sends the main worktree. The
    // call of `katai settings set` above shows that the function which both
    // commands use finds the main worktree.
    let lines = printed_lines(&status_in(&below_linked));
    assert_eq!(lines[5..], ["other units: 0 archived, 0 finished"]);
    // katai finds no main worktree in a bare clone. The status prints its five
    // lines on the server and the session, and then fails with one line.
    git(&folder, &["clone", "--quiet", "--bare", "main", "bare"]);
    let in_bare_clone = status_in(&folder.join("bare"));
    assert!(failed_with_one_line(&in_bare_clone), "{in_bare_clone:?}");
    let stdout = String::from_utf8_lossy(&in_bare_clone.stdout);
    assert_eq!(stdout.lines().count(), 5, "{stdout}");
    assert!(stdout.ends_with("session: none\n"), "{stdout}");
    // A call for a model alone needs no main worktree. It names no effort, so the
    // old one goes.
    let sonnet = ["models.claude-code.judge.model=sonnet"];
    let lines = printed_lines(&set_settings(home.path(), &folder.join("bare"), &sonnet));
    assert_eq!(Path::new(&lines[0]), owner_file);
    assert_eq!(
        lines[1..],
        [
            r#"models.claude-code.judge.model: "sonnet" (was "opus")"#,
            r#"models.claude-code.judge.effort: removed (was "max")"#,
        ]
    );
    let with_sonnet = format!("{BIND_ANY_PORT}{explore}    judge:\n      model: sonnet\n");
    assert_eq!(owner_text(), with_sonnet);

    // A call from a folder of no repository fails with one line. The error
    // names the folder and has to stay one line, also where the name holds a
    // line feed. Windows allows no such name.
    let outside = folder.join(if cfg!(windows) { "out" } else { "out\nside" });
    fs::create_dir(&outside).unwrap();
    let refused = set_settings(home.path(), &outside, &["merge_style=squash"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    // A call for a model alone runs there. It writes the file that `--config`
    // names, which is not the file of the server.
    let other_file = folder.join("other.yaml");
    let with_config = katai_command(home.path(), &["--config"])
        .arg(&other_file)
        .args(["settings", "set", "models.codex.judge.model=gpt-5"])
        .current_dir(&outside)
        .output()
        .unwrap();
    let lines = printed_lines(&with_config);
    assert_eq!(Path::new(&lines[0]), other_file);
    assert_eq!(
        lines[1..],
        [r#"models.codex.judge.model: "gpt-5" (was not set)"#]
    );
    assert_eq!(
        fs::read_to_string(&other_file).unwrap(),
        "models:\n  codex:\n    judge:\n      model: gpt-5\n"
    );
    assert_eq!(owner_text(), with_sonnet);
    // The request names the calling session, and this id fits in no header,
    // so the command fails with one line.
    let unsendable = katai_command(home.path(), &["settings", "set", "merge_style=squash"])
        .env(CLAUDE_CODE_SESSION, "32a2\n0500")
        .current_dir(&main)
        .output()
        .unwrap();
    assert!(failed_with_one_line(&unsendable), "{unsendable:?}");
    // An argument without `=` gets the parser's own lines.
    let no_value = set_settings(home.path(), &main, &["merge_style"]);
    assert!(failed_in_the_parser(&no_value), "{no_value:?}");
}

/// Writes the logs of a data folder below `home` in which the repository at
/// `main` has unit 1, with a run of the seed at `breakdown` that the session `s1`
/// of Claude Code holds. The object `step_fields` holds further fields of the event
/// of that step, such as the work items and the statuses that the step gives. No
/// command brings a run of the seed there yet. Returns the path of the unit's log and
/// the name of the repository's folder in the data folder.
fn write_seed_run_at_breakdown(
    home: &Path,
    main: &Path,
    step_fields: &serde_json::Value,
) -> (PathBuf, String) {
    // katai stores a path with forward slashes, on Windows too.
    let main = main.to_str().unwrap().replace('\\', "/");
    // The server takes the name that the log gives, but a command that writes into the
    // unit's folder works the name out from the path, so the name has to be the real
    // one. It is the name of the worktree's folder and the first six hex digits of a
    // hash of its path, as `repository_folder_name` in `src/files.rs` makes it.
    let hash = Sha256::digest(main.as_bytes());
    let repository_folder_name = format!("main-{:02x}{:02x}{:02x}", hash[0], hash[1], hash[2]);
    let id = |n: u32| format!("0193a1e0-7b1c-7000-8000-{n:012}");
    let agent = serde_json::json!({"name": "claude-code", "session": "s1"});
    let root_meta = serde_json::json!({"agent": agent, "katai_version": "0.0.0"});
    let unit_meta = serde_json::json!({
        "work_unit": {"repository_folder_name": repository_folder_name, "number": 1},
        "agent": agent,
        "katai_version": "0.0.0",
    });
    let line = |n: u32, kind: &str, meta: &serde_json::Value, data: serde_json::Value| {
        let event = serde_json::json!({
            "id": id(n),
            "at": "2026-12-08T10:41:07Z",
            "kind": kind,
            "v": 1,
            "meta": meta,
            "data": data,
        });
        format!("{event}\n")
    };
    let seen = serde_json::json!({
        "folder_name": repository_folder_name,
        "main_worktree": main,
    });
    let holder = serde_json::json!({"holder": agent});
    let run = serde_json::json!({"stage": "seed", "worktree": main});
    let mut step = serde_json::json!({
        // The id of a run is the id of its event `run_started`, which is number 4 below.
        "run": id(4),
        "stage": "seed",
        "step": "breakdown",
        "call": {"target": "breakdown", "options": {}},
        "run_values": {},
        "step_values": {},
        "with_frame": false,
    });
    let fields = step.as_object_mut().unwrap();
    fields.extend(step_fields.as_object().unwrap().clone());
    let unit_log = [
        line(2, "work_unit_started", &unit_meta, serde_json::json!({})),
        line(3, "work_unit_acquired", &unit_meta, holder),
        line(4, "run_started", &unit_meta, run),
        line(5, "step_invoked", &unit_meta, step),
    ];

    let data = home.join("data");
    let unit = data
        .join("repos")
        .join(&repository_folder_name)
        .join("work_units")
        .join("0001");
    fs::create_dir_all(&unit).unwrap();
    let root_line = line(1, "repository_seen", &root_meta, seen);
    fs::write(data.join("events.jsonl"), root_line).unwrap();
    let unit_log_path = unit.join("events.jsonl");
    fs::write(&unit_log_path, unit_log.concat()).unwrap();
    (unit_log_path, repository_folder_name)
}

#[test]
fn katai_step_prints_a_step_a_refusal_or_one_line_and_exits_with_the_code_of_each() {
    let home = a_home();
    let tmp = TempDir::new().unwrap();
    let main = dunce::canonicalize(tmp.path()).unwrap().join("main");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "--quiet"]);
    write_seed_run_at_breakdown(home.path(), &main, &serde_json::json!({}));
    let (_server, _) = start_server(home.path());
    let step = |args: &[&str]| {
        katai_command(home.path(), &[&["step"], args].concat())
            .env(CLAUDE_CODE_SESSION, "s1")
            .current_dir(&main)
            .output()
            .unwrap()
    };
    // The step `breakdown`, at which the run is, offers a call of `clarify`.
    let clarify = ["seed", "clarify", "--work-unit", "1"];

    // The text of a step is on standard output alone.
    let printed = step(&clarify);
    assert_eq!(printed.status.code(), Some(0), "{printed:?}");
    assert!(printed.stderr.is_empty(), "{printed:?}");
    let text = String::from_utf8_lossy(&printed.stdout);
    assert!(text.starts_with("# seed: "), "{text}");
    assert!(
        text.ends_with("`katai step seed brief --work-unit 1`\n"),
        "{text}"
    );

    // Between the step and its first option, `--home` names katai's folder. No
    // `--home` stands before the command here, and the call repeated prints the
    // same text.
    let home_after_step = katai_of_user(&user_home_beside(home.path()))
        .args(["step", "seed", "clarify", "--home"])
        .arg(home.path())
        .args(["--work-unit", "1"])
        .env(CLAUDE_CODE_SESSION, "s1")
        .current_dir(&main)
        .output()
        .unwrap();
    assert_eq!(
        home_after_step.status.code(),
        Some(0),
        "{home_after_step:?}"
    );
    assert_eq!(home_after_step.stdout, printed.stdout);

    // A refusal and an error of the call are finished texts for the session. They
    // stand on standard error without `katai: `. Below an error of the call stand
    // the commands of the run. Below a malformed answer stands the call itself, to
    // make again. A start of the seed leads to its first step, `intake`.
    let unknown_option = [&clarify[..], &["--nothing", "x"]].concat();
    let malformed_answer = [&clarify[..], &["--pull-request", "a=MERGED"]].concat();
    for (name, args, named) in [
        (
            "a step that is not built",
            &["seed", "start"][..],
            ["`intake`", "`seed`"],
        ),
        (
            "an unknown option",
            &unknown_option,
            ["nothing", "\n## Next\n"],
        ),
        (
            "a malformed answer on a pull request",
            &malformed_answer,
            ["`a=MERGED`", "\n## Next\n"],
        ),
    ] {
        let refused = step(args);
        assert_eq!(refused.status.code(), Some(2), "{name}: {refused:?}");
        assert!(refused.stdout.is_empty(), "{name}: {refused:?}");
        let text = String::from_utf8_lossy(&refused.stderr);
        assert!(!text.contains("katai: "), "{name}: {text}");
        for n in named {
            assert!(text.contains(n), "{name}: `{n}` in {text}");
        }
    }

    // Every other error has its one line, such as that of a stage that katai does
    // not have. The stage `test` is only in the build of the unit tests.
    let no_stage = step(&["test", "start"]);
    assert!(failed_with_one_line(&no_stage), "{no_stage:?}");
    assert!(no_stage.stdout.is_empty(), "{no_stage:?}");
}

/// Returns the folder and the session of each correction in the log of a unit at
/// `log`, in their order.
fn read_correction_origins(log: &Path) -> Vec<(PathBuf, Option<String>)> {
    fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .filter(|e| e["kind"] == "status_corrected")
        .map(|e| {
            let folder = e["meta"]["working_folder"].as_str().unwrap();
            let session = e["meta"]["agent"]["session"].as_str().map(str::to_owned);
            (PathBuf::from(folder), session)
        })
        .collect()
}

/// Hands in an answer with one finding for `work_item` of unit 1, whose log is `log`, as
/// a reader of the session `s1` does in the repository `main`, and checks that it is
/// saved as it was written. The finding holds the signs that a shell would read. The
/// task belongs to the check `code-audit` and is written here. Returns what the command
/// printed on stderr.
fn hand_in_answer(home: &Path, main: &Path, log: &Path, work_item: &str) -> String {
    // A line that starts with a number, a period and a space is a finding. The place and
    // the text after it are free.
    let finding = "1. a.rs:3 | `$HOME` is \"quoted\" and isn't read";
    let checks = log.with_file_name("artifacts").join("checks");
    fs::create_dir_all(&checks).unwrap();
    let task = checks.join(format!("{work_item}-code-audit-task.md"));
    let commit = "9e01d4a7".repeat(5);
    let header = format!(
        "Unit: 1\nWork item: {work_item}\nCheck: code-audit\nCommit: {commit}\n\
         Prepared at: 2026-12-08T10:41:07Z\n"
    );
    fs::write(&task, header).unwrap();

    let mut child = katai_command(home, &["check", "submit-answer", "--work-unit", "1"])
        .arg(&task)
        .env(CLAUDE_CODE_SESSION, "s1")
        .current_dir(main)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The handle is dropped at the end of the statement, which ends the answer.
    child
        .stdin
        .take()
        .unwrap()
        .write_all(finding.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let answer_file = checks.join(format!("{work_item}-code-audit.md"));
    let lines = printed_lines(&output);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].ends_with(&answer_file.display().to_string()),
        "{lines:?}"
    );
    assert!(fs::read_to_string(&answer_file).unwrap().contains(finding));
    String::from_utf8(output.stderr).unwrap()
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one server and one unit serve every part, and each part goes on from the one before"
)]
fn the_units_are_listed_a_reader_hands_in_an_answer_and_a_status_is_corrected_from_a_terminal_and_in_a_session()
 {
    // The work of a unit is done once its brief is planned, its work items are merged
    // and its lessons are recorded. The one unit here lacks the last two.

    let home = a_home();
    let tmp = TempDir::new().unwrap();
    let main = dunce::canonicalize(tmp.path()).unwrap().join("main");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "--quiet"]);
    let step_fields = serde_json::json!({
        "work_items": [{"slug": "upload-retries", "ticket": "#391", "status": "reviewed"}],
        "brief_status": "planned",
    });
    let (log, repository) = write_seed_run_at_breakdown(home.path(), &main, &step_fields);
    let of_unit = |lines: &[&str]| -> Vec<String> {
        lines
            .iter()
            .map(|l| format!("unit 1 of {repository}: {l}"))
            .collect()
    };
    let (_server, _) = start_server(home.path());
    let run = |folder: &Path, vars: &[(&str, &str)], args: &[&str]| {
        katai_command(home.path(), args)
            .envs(vars.iter().copied())
            .current_dir(folder)
            .output()
            .unwrap()
    };
    let in_terminal = |args: &[&str]| run(&main, &[], args);

    let list = ["work-unit", "list"];
    let unit = [
        "unit 1: seed at breakdown",
        "  upload-retries #391: reviewed",
    ];
    assert_eq!(printed_lines(&in_terminal(&list)), unit);
    // The home lies in no repository, so the list needs `--all` there, and then
    // names the repository.
    let refused = run(home.path(), &[], &list);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    let of_all = printed_lines(&run(home.path(), &[], &["work-unit", "list", "--all"]));
    assert_eq!(Path::new(&of_all[0]), main);
    assert_eq!(of_all[1..], unit);

    // The owner corrects a status in a terminal. The same command again changes
    // nothing and says so.
    let set_work_item = |rest: &[&str]| {
        let args = ["work-item", "set-status", "--work-unit", "1"];
        in_terminal(&[&args, rest].concat())
    };
    let merged = ["upload-retries", "merged"];
    assert_eq!(
        printed_lines(&set_work_item(&merged)),
        of_unit(&["work item upload-retries is merged (was reviewed)"])
    );
    assert_eq!(
        printed_lines(&set_work_item(&merged)),
        of_unit(&["nothing changed"])
    );

    // A reader of the session that holds the unit hands in an answer, and the status
    // counts its finding.
    let hand_in = |work_item: &str| hand_in_answer(home.path(), &main, &log, work_item);
    assert_eq!(hand_in("upload-retries"), "");
    let activity = "    answer to code-audit submitted at 9e01d4a, 1 of 1 findings open";
    assert!(printed_lines(&in_terminal(&["status"])).contains(&activity.to_owned()));
    // The unit lacks the work item of this task, so the server refuses the event. The
    // answer is saved all the same, with a warning.
    let warning = hand_in("page-cursor");
    assert_eq!(warning.lines().count(), 1, "{warning}");
    assert!(warning.starts_with("warning: "), "{warning}");

    // A session that does not hold the unit corrects the last status that the work
    // lacks, from a folder inside the worktree. So the unit is finished and its run
    // ends.
    let set_work_unit = ["work-unit", "set-status", "--work-unit", "1"];
    let recorded = [&set_work_unit[..], &["--lessons", "recorded"]].concat();
    let inside = main.join("inside");
    fs::create_dir(&inside).unwrap();
    assert_eq!(
        printed_lines(&run(&inside, &[(CLAUDE_CODE_SESSION, "s2")], &recorded)),
        of_unit(&[
            "lessons are recorded (had no status)",
            "the run of seed ended",
            "finished (was in flight)",
        ])
    );
    assert_eq!(printed_lines(&in_terminal(&list)), ["no unit in flight"]);
    assert_eq!(
        printed_lines(&in_terminal(&["work-unit", "list", "--ended"])),
        [
            "unit 1 (finished): no run",
            "  upload-retries #391: merged",
            activity,
        ]
    );

    // The finished unit refuses a correction, and the line names the option with
    // which the same command reopens the unit. Both commands have
    // the option.
    let refused = set_work_item(&["upload-retries", "approved"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    let reason = String::from_utf8_lossy(&refused.stderr);
    assert!(reason.contains("--reopen"), "{reason}");
    let set_brief = |rest: &[&str]| in_terminal(&[&set_work_unit, &["--brief"][..], rest].concat());
    assert_eq!(
        printed_lines(&set_brief(&["seeded", "--reopen"])),
        of_unit(&["brief is seeded (was planned)", "in flight (was finished)"])
    );
    assert_eq!(
        printed_lines(&set_brief(&["planned"])),
        of_unit(&["brief is planned (was seeded)", "finished (was in flight)"])
    );
    assert_eq!(
        printed_lines(&set_work_item(&["upload-retries", "approved", "--reopen"])),
        of_unit(&[
            "work item upload-retries is approved (was merged)",
            "in flight (was finished)",
        ])
    );

    // The event of each correction names the folder that the command ran in and the
    // session that ran it, which is none for a command in a terminal. Of the five,
    // only the second, that of the lessons, ran in a session.
    let mut expected = vec![(main.clone(), None); 5];
    expected[1] = (inside, Some("s2".to_owned()));
    assert_eq!(read_correction_origins(&log), expected);

    // The parser refuses a command that names no status, two of them or an unknown
    // one. For an unknown one it lists the words.
    let unknown = set_work_item(&["upload-retries", "done"]);
    let reason = String::from_utf8_lossy(&unknown.stderr).into_owned();
    assert!(reason.contains("approved, reviewed, merged"), "{reason}");
    let none = in_terminal(&set_work_unit);
    let both = set_brief(&["planned", "--lessons", "recorded"]);
    for refused in [unknown, none, both, set_brief(&["done"])] {
        assert!(failed_in_the_parser(&refused), "{refused:?}");
    }
}

#[test]
fn a_session_lists_starts_and_pushes_a_work_item() {
    // We make a repository with an `origin` and a unit with one approved work item. Then the
    // session lists the work item, starts it, commits in the worktree that the start made, and
    // pushes the branch. After the start and after the push comes a call that is refused.
    let home = a_home();
    let tmp = TempDir::new().unwrap();
    let main = dunce::canonicalize(tmp.path()).unwrap().join("main");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "--quiet", "--initial-branch", "trunk"]);
    git(
        &main,
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
    );
    git(&main, &["init", "--quiet", "--bare", "../origin.git"]);
    git(&main, &["remote", "add", "origin", "../origin.git"]);
    git(&main, &["push", "--quiet", "origin", "trunk"]);
    fs::create_dir(main.join(".katai")).unwrap();
    fs::write(main.join(".katai/config.yaml"), "base_branch: trunk\n").unwrap();
    let step_fields = serde_json::json!({
        "work_items": [{"slug": "upload-retries", "ticket": null, "status": "approved"}],
    });
    let (log, _) = write_seed_run_at_breakdown(home.path(), &main, &step_fields);
    let artifacts = log.with_file_name("artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let plan = "Branch: upload-retries\nBase: trunk\nNeeds: none\nPR title: a title\n";
    fs::write(artifacts.join("upload-retries-plan.md"), plan).unwrap();
    let (_server, _) = start_server(home.path());
    let run = |rest: &[&str]| {
        katai_command(home.path(), &[&["work-item"], rest].concat())
            .env(CLAUDE_CODE_SESSION, "s1")
            .current_dir(&main)
            .output()
            .unwrap()
    };

    let listed = printed_lines(&run(&["list", "--work-unit", "1"]));
    let entry = "upload-retries: needs nothing, merges into trunk".to_owned();
    assert!(listed.contains(&entry), "{listed:?}");

    // Standard output has the task alone, because the session hands it on as it is.
    let start = ["start", "--work-unit", "1", "upload-retries"];
    let started = run(&start);
    let task = printed_lines(&started);
    assert_eq!(task[0], "# Build the work item `upload-retries`");
    assert!(started.stdout.ends_with(b"\n"), "{started:?}");
    let stderr = String::from_utf8_lossy(&started.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("the owner's key"), "{stderr}");

    // The unit has no such work item.
    let refused = run(&["start", "--work-unit", "1", "page-cursor"]);
    assert!(failed_with_one_line(&refused), "{refused:?}");

    // `origin` is a folder and no code host, so the output asks the session for the pull
    // request. The path of the text starts at the folder of the call.
    let worktree = task
        .iter()
        .find_map(|l| l.strip_prefix("- Worktree: `")?.split('`').next())
        .unwrap();
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "retry"];
    git(Path::new(worktree), &commit);
    fs::write(main.join("body.md"), "the text\n").unwrap();
    let push = ["push", "--work-unit", "1", "upload-retries"];
    let pushed = run(&[&push[..], &["--body-file", "body.md"]].concat());
    let lines = printed_lines(&pushed);
    assert!(lines[0].starts_with("Pushed `upload-retries` at "));
    let body_file = main.join("body.md").display().to_string();
    assert!(lines[1].contains(&body_file), "{lines:?}");
    let stderr = String::from_utf8_lossy(&pushed.stderr);
    assert!(stderr.contains("git pushes `upload-retries`"), "{stderr}");

    let refused = run(&[&push[..], &["--body-file", "missing.md"]].concat());
    assert!(failed_with_one_line(&refused), "{refused:?}");
}

/// Returns the arguments of the one command that the skill at `skill_file` tells
/// a session to run. The command stands alone on a line, in backticks.
fn read_skill_command(skill_file: &Path) -> Vec<String> {
    let text = fs::read_to_string(skill_file).unwrap();
    let command = text
        .lines()
        .find_map(|l| l.strip_prefix("`katai ")?.strip_suffix('`'))
        .unwrap();
    command.split(' ').map(str::to_owned).collect()
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one install serves every part, and each part needs its files"
)]
fn katai_install_writes_below_its_home_and_without_a_terminal_only_the_approval_rule_and_a_command_in_a_session_names_old_files_and_a_read_only_git_folder()
 {
    // One install into both agents, run in the repository `main`, comes first, and
    // each later part works on what it wrote or in that repository. A part that
    // changes the manifest puts it back, because the last part needs it.
    let home = a_home();
    let claude_skills = home.path().join(".claude").join("skills");
    let codex_skills = home.path().join(".agents").join("skills");

    // The shell of the owner names the real folder of an agent. An install with
    // `--home` leaves it alone.
    let real_folder = user_home_beside(home.path()).join("claude");
    fs::create_dir(&real_folder).unwrap();
    let main = home.path().join("main");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "--quiet"]);
    let both = ["install", "claude-code", "codex"];
    let installed = katai_command(home.path(), &both)
        .env(CLAUDE_CODE_FOLDER, &real_folder)
        .current_dir(&main)
        .output()
        .unwrap();
    let lines = printed_lines(&installed);
    // No server runs yet, so the last line names the command that starts one.
    assert!(lines.last().unwrap().contains("`katai serve`"), "{lines:?}");
    assert_eq!(fs::read_dir(&real_folder).unwrap().count(), 0);
    for skills in [&claude_skills, &codex_skills] {
        assert!(skills.join("katai-standards").join("SKILL.md").is_file());
    }
    // The test gives the command no terminal, so it lists the settings that need a
    // yes and writes only the approval of katai's commands.
    let claude_settings = home.path().join(".claude").join("settings.json");
    let codex_settings = home.path().join(".codex").join("config.toml");
    for settings_file in ["home/.claude/settings.json", "home/.codex/config.toml"] {
        assert!(lines.iter().any(|l| l.contains(settings_file)), "{lines:?}");
    }
    // The install ran in a repository, whose git folder Codex keeps read-only.
    let git_folder = "home/main/.git";
    assert!(lines.iter().any(|l| l.contains(git_folder)), "{lines:?}");
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&claude_settings).unwrap()).unwrap();
    let approval = serde_json::json!({ "permissions": { "allow": ["Bash(katai:*)"] } });
    assert_eq!(written, approval);
    // The line of a written file names its path, and that of the approval has none.
    let names_the_approval = |l: &&String| l.starts_with("claude-code: ") && !l.contains('/');
    assert_eq!(
        lines.iter().filter(names_the_approval).count(),
        1,
        "{lines:?}"
    );
    // The run wrote no setting for Codex, so it left no lock file there either.
    assert!(!codex_settings.exists());
    assert!(!codex_settings.with_file_name("config.toml.lock").exists());

    // git names no worktree for a bare repository. An install there warns and still
    // writes what does not depend on it.
    git(home.path(), &["init", "--quiet", "--bare", "bare"]);
    let codex_standards = codex_skills.join("katai-standards").join("SKILL.md");
    fs::remove_file(&codex_standards).unwrap();
    let in_bare = katai_command(home.path(), &["install", "codex"])
        .current_dir(home.path().join("bare"))
        .output()
        .unwrap();
    printed_lines(&in_bare);
    let warning = String::from_utf8_lossy(&in_bare.stderr);
    assert_eq!(warning.lines().count(), 1, "{warning}");
    assert!(warning.starts_with("warning: "), "{warning}");
    assert!(codex_standards.is_file());

    // Each skill that the owner types holds a command that katai has. The stages of
    // the two have no step yet, so the command names the first one as missing.
    let (_server, _) = start_server(home.path());
    // The server has the version of the install, so the owner has nothing to start.
    let again = katai(home.path(), &[], &both);
    let lines = printed_lines(&again);
    assert!(
        !lines.iter().any(|l| l.contains("katai serve")),
        "{lines:?}"
    );
    for (skill, first_step) in [("katai-start", "`intake`"), ("katai-setup", "`detect`")] {
        let args = read_skill_command(&claude_skills.join(skill).join("SKILL.md"));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let refused = katai_command(home.path(), &args)
            .env(CLAUDE_CODE_SESSION, "s1")
            .current_dir(&main)
            .output()
            .unwrap();
        assert_eq!(refused.status.code(), Some(2), "{skill}: {refused:?}");
        let text = String::from_utf8_lossy(&refused.stderr);
        assert!(text.contains(first_step), "{skill}: {text}");
    }

    // After an update of the binary, the manifest has the hashes of the old files. A
    // command in a session then warns where a file of the session's agent is an old
    // one. The test changes a hash in the manifest for this.
    let warnings_of = |vars: &[(&str, &str)]| {
        let set = katai_command(home.path(), &["settings", "set", "merge_style=squash"])
            .envs(vars.iter().copied())
            .current_dir(&main)
            .output()
            .unwrap();
        // A warning does not stop the command, and this call asserts its success.
        printed_lines(&set);
        String::from_utf8(set.stderr).unwrap()
    };
    let in_claude_code = [(CLAUDE_CODE_SESSION, "s1")];
    let in_codex = [(CODEX_SESSION, "s1")];
    assert_eq!(warnings_of(&in_claude_code), "");
    assert_eq!(warnings_of(&in_codex), "");
    let manifest_path = home.path().join("data").join("install.json");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    let mut updated: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    let file_of_claude_code = updated["files"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .find(|f| f["agents"] == serde_json::json!(["claude-code"]))
        .unwrap();
    file_of_claude_code["sha256"] = "0".repeat(64).into();
    fs::write(&manifest_path, updated.to_string()).unwrap();
    let warning = warnings_of(&in_claude_code);
    assert_eq!(warning.lines().count(), 1, "{warning}");
    assert!(warning.starts_with("warning: "), "{warning}");
    assert!(warning.contains("`katai install claude-code`"), "{warning}");
    assert_eq!(warnings_of(&in_codex), "");
    assert_eq!(warnings_of(&[]), "");
    // A manifest that does not read is a warning and does not stop the command.
    fs::write(&manifest_path, "{").unwrap();
    let warning = warnings_of(&in_codex);
    assert!(warning.contains("install.json"), "{warning}");
    fs::write(&manifest_path, manifest).unwrap();
    // A `HEAD` without write permission stands for the sandbox of Codex, which keeps
    // the git folder read-only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let head = main.join(".git").join("HEAD");
        fs::set_permissions(&head, fs::Permissions::from_mode(0o444)).unwrap();
        let warning = warnings_of(&in_codex);
        assert_eq!(warning.lines().count(), 1, "{warning}");
        assert!(warning.contains(git_folder), "{warning}");
        assert_eq!(warnings_of(&in_claude_code), "");
    }

    // An edited file fails the install with its one line, and the change of the
    // other agent is on standard output.
    let edited = claude_skills.join("katai-start").join("SKILL.md");
    fs::write(&edited, "edited").unwrap();
    fs::remove_file(codex_skills.join("katai-start").join("SKILL.md")).unwrap();
    let refused = katai(home.path(), &[], &both);
    assert!(failed_with_one_line(&refused), "{refused:?}");
    let reason = String::from_utf8_lossy(&refused.stderr);
    assert!(reason.contains("claude-code: "), "{reason}");
    let stdout = String::from_utf8_lossy(&refused.stdout);
    let count_changes = |start: &str| stdout.lines().filter(|l| l.starts_with(start)).count();
    assert_eq!(count_changes("codex: "), 1, "{stdout}");
    assert_eq!(count_changes("claude-code: "), 0, "{stdout}");
    // With force an uninstall removes the edited file too. The folder of Claude Code
    // held only what katai wrote, so its skills folder and its settings file go.
    let forced = katai(home.path(), &[], &["uninstall", "claude-code", "--force"]);
    printed_lines(&forced);
    assert!(!claude_skills.exists());
    assert!(!claude_settings.exists());
}

// On Windows no variable moves the account's home folder, so the install would
// write into the account that runs the test.
#[cfg(not(windows))]
#[test]
fn an_install_without_a_home_follows_the_folders_that_the_agents_use() {
    let home = a_home();
    let user_home = user_home_beside(home.path());
    let codex_folder = user_home.join("moved-codex");
    let install_with_folder = |folder: &str| {
        katai_of_user(&user_home)
            .args(["install", "claude-code", "codex"])
            .env(CLAUDE_CODE_FOLDER, folder)
            .env(CODEX_FOLDER, &codex_folder)
            .output()
            .unwrap()
    };
    let start = Path::new("skills").join("katai-start").join("SKILL.md");

    // The variable of Claude Code moves its files. That of Codex moves its subagents
    // and its settings, and its skills stay below the account's home folder.
    let moved_folder = user_home.join("moved");
    let installed = install_with_folder(moved_folder.to_str().unwrap());
    let lines = printed_lines(&installed);
    assert!(moved_folder.join(&start).is_file());
    assert!(!user_home.join(".claude").exists());
    assert!(user_home.join(".agents").join(&start).is_file());
    assert!(codex_folder.join("agents/katai-attacker.toml").is_file());
    // Without a terminal the install writes no setting for Codex. It lists each one
    // that is missing, with the path of the settings file.
    let names_the_settings = |l: &String| l.contains("user/moved-codex/config.toml");
    assert!(lines.iter().any(names_the_settings), "{lines:?}");
    assert!(!user_home.join(".codex").exists());

    // An empty variable counts as unset, so the files move back. The settings file
    // stays in the folder that they leave until an uninstall (ADR-12).
    printed_lines(&install_with_folder(""));
    let start_at_home = user_home.join(".claude").join(&start);
    assert!(start_at_home.is_file());
    assert!(!moved_folder.join("skills").exists());
    assert!(moved_folder.join("settings.json").is_file());

    // No server runs. The install says so also where an agent has a conflict.
    fs::write(&start_at_home, "edited").unwrap();
    let refused = install_with_folder("");
    assert!(failed_with_one_line(&refused), "{refused:?}");
    let stdout = String::from_utf8_lossy(&refused.stdout);
    assert!(stdout.contains("`katai serve`"), "{stdout}");
}

#[test]
fn the_linter_says_by_its_exit_code_what_it_found() {
    // No server runs, and the home lies in no repository. The linter knows a plan by its path.
    let home = a_home();
    // katai prints a path with forward slashes on Windows too.
    let plan = "artifacts/feed-plan.md";
    fs::create_dir(home.path().join("artifacts")).unwrap();
    let lint_plan = |text: &str| {
        fs::write(home.path().join(plan), text).unwrap();
        katai(home.path(), &[], &["lint", plan])
    };

    let good = "Branch: feed-lint
Base: master
Needs: none
PR title: feat(feed): check the feed
## New types, stored values and settings
None.
## Tests
None.
";
    let clean = lint_plan(good);
    assert!(printed_lines(&clean).is_empty(), "{clean:?}");

    let found = lint_plan(&good.replace("Base: ", "Basis: "));
    assert_eq!(found.status.code(), Some(1), "{found:?}");
    let stdout = String::from_utf8_lossy(&found.stdout);
    // The unknown key is on the second line, and the missing one belongs above the first
    // heading.
    let starts = [2, 5].map(|line| format!("{plan}:{line}: "));
    assert_eq!(stdout.lines().count(), starts.len(), "{stdout}");
    for (line, start) in stdout.lines().zip(&starts) {
        assert!(line.starts_with(start), "{stdout}");
    }

    // A file that was not checked is no diagnostic, and it is named.
    fs::write(home.path().join("feed.zig"), "const a = 1;\n").unwrap();
    let unchecked = katai(home.path(), &[], &["lint", "feed.zig"]);
    assert_eq!(unchecked.status.code(), Some(0), "{unchecked:?}");
    assert!(unchecked.stdout.is_empty(), "{unchecked:?}");
    let stderr = String::from_utf8_lossy(&unchecked.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.starts_with("warning: feed.zig "), "{stderr}");

    // The linter cannot do its work where nothing is at the path. Outside a repository nothing
    // says which files of a folder count, or what changed.
    for path in ["missing.md", "artifacts"] {
        let failed = katai(home.path(), &[], &["lint", path]);
        assert!(failed_with_one_line(&failed), "{failed:?}");
    }
    let failed = katai(home.path(), &[], &["lint", "--diff", "main"]);
    assert!(failed_with_one_line(&failed), "{failed:?}");
    for both_or_none in [&["lint"][..], &["lint", "artifacts", "--diff", "main"]] {
        assert!(failed_in_the_parser(&katai(home.path(), &[], both_or_none)));
    }
}
