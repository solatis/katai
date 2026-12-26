// Temporary: some modules below have items that no command uses yet, such as
// the function that looks a setting up. Each such module carries a pair of
// attributes that allows its dead code, and the reason in the pair says what
// the module waits for. The module `running`, which holds the event logs of a
// running server, is in use, and only some of its items wait: the functions
// that start a stage or list the units, and the error of a start. Each of them
// carries an attribute of its own that expects dead code outside the tests, in
// `src/running.rs` and `src/running/stage_calls.rs`. When a command uses the
// last waiting item under an `expect`, the compiler warns that the `expect`
// finds no dead code. Clippy's `-D warnings` then fails the build until the
// attributes are removed.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command passes the capabilities of a session to the step engine yet"
    )
)]
// In the test build the tests may call every item of a module, so an
// `expect` there could find no dead code and fail. The test build allows
// dead code instead.
#[cfg_attr(test, allow(dead_code))]
mod adapter;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the call of a step collects the versions of the artifacts, and no command invokes a step yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod artifacts;
mod checkout;
mod client;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command appends an event yet, so no event is written as a line"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod event;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command names a repository's folder or lists the artifacts of a unit yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod folders;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command appends an event yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod log;
#[cfg_attr(not(test), expect(dead_code, reason = "no stage reads a plan yet"))]
#[cfg_attr(test, allow(dead_code))]
mod plan_header;
mod programs;
mod running;
mod server;
mod session;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command looks a setting up yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod setting_sources;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command changes the user's settings or reads a plan's header yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod settings;
mod slug;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command looks a setting up yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod stage_settings;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command claims a unit or appends an event to a log yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod state;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command asks the step engine yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod steps;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the run state and the lookup of a setting give a value its type back, and no command uses either yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod typed_key;
mod word_enum;
#[cfg_attr(not(test), expect(dead_code, reason = "no command starts a stage yet"))]
#[cfg_attr(test, allow(dead_code))]
mod workflow;

use std::env;
use std::error::Error;
use std::fmt;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tokio::runtime::Runtime;

use crate::checkout::read_checkout;
use crate::client::{
    API_PREFIX, DiscoveredServer, REQUEST_TIMEOUT, discover_server,
    request_repository_settings_change, request_status,
};
use crate::event::AgentSession;
use crate::folders::{
    FoldersError, KataiPaths, RawPathOverrides, find_system_folders, katai_paths, read_overrides,
};
use crate::programs::{Git, escape_control_characters};
use crate::server::{
    RunError, SetRepositorySettingsRequest, SetRepositorySettingsResponse, StatusResponse, run,
    start,
};
use crate::session::read_calling_session;

/// The command line of katai.
#[derive(Parser)]
struct Cli {
    /// The folder that katai keeps its data and its settings file below,
    /// in place of the folders of the system.
    // Every command takes `--home` and `--config` the same way, and passes
    // them to `read_overrides` (ADR-7).
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// The settings file, in place of the one below the home or the
    /// system's.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

/// The commands of katai.
#[derive(Subcommand)]
enum Command {
    /// Runs the server in the foreground, until the user stops it, or until
    /// a task of the running logs panics.
    Serve,
    /// Prints the server that this katai reaches: the address where it
    /// reached it, its katai version, the API prefix that the command spoke
    /// and its data folder. One more line names the coding agent's session
    /// that ran the command, as the server received it, or `none`.
    Status,
    /// Changes settings.
    #[command(subcommand)]
    Settings(SettingsCommand),
}

/// The commands on settings.
#[derive(Subcommand)]
enum SettingsCommand {
    /// Sets settings of the repository around the current folder, in
    /// `.katai/config.yaml` of its main checkout. Checks every value first,
    /// and where one is wrong it writes none. Prints each value with the one
    /// that it replaced.
    Set {
        /// A setting and its value, as `merge_style=squash`.
        #[arg(required = true, value_name = "KEY=VALUE", value_parser = parse_assignment)]
        assignments: Vec<(String, String)>,
    },
}

/// Splits `text` at its first `=` into a setting's name and its value. A value
/// may hold more of them. Fails where there is none, and clap then prints its
/// own lines.
fn parse_assignment(text: &str) -> Result<(String, String), String> {
    text.split_once('=')
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| "it has no `=` between the setting and its value".to_owned())
}

/// Finds katai's paths from the folders that `o` names, the variables
/// `KATAI_HOME` and `KATAI_CONFIG` and the system. Fails as `read_overrides`
/// and `katai_paths` do.
fn find_katai_paths(o: RawPathOverrides) -> Result<KataiPaths, FoldersError> {
    katai_paths(&read_overrides(o)?, find_system_folders().as_ref())
}

/// Writes `text` to standard output. Fails where the write fails, as where
/// the reader closed the pipe.
fn write_out(text: &str) -> io::Result<()> {
    // `println!` panics where the write fails, and a failure here goes to
    // the one line of `main` instead.
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Prints each of `warnings` as one line `warning: <text>` on stderr.
fn print_warnings(warnings: &[String]) {
    for w in warnings {
        eprintln!("warning: {w}");
    }
}

/// Returns the five lines that `katai status` prints. The first four describe
/// the server `r`: its address, its katai version, `API_PREFIX` and its data
/// folder. The fifth is the calling session in the server's answer `s`.
fn status_lines(r: &DiscoveredServer, s: &StatusResponse) -> String {
    // A session's id can hold a control character that a header carries, such
    // as a tab.
    let session = s.agent.as_ref().map_or_else(
        || "none".to_owned(),
        |a| escape_control_characters(&format!("{} {}", a.name, a.session)),
    );
    format!(
        "address: {}\nversion: {}\napi: {API_PREFIX}\ndata folder: {}\nsession: {session}\n",
        r.address, r.response.version, r.response.data_folder
    )
}

/// Returns the calling session, and the server that the folders of `o` lead
/// to. Fails with the error of the first step that fails: the read of the
/// session, the search for the folders, or that for the server.
fn discover_session_and_server(
    o: RawPathOverrides,
) -> Result<(Option<AgentSession>, DiscoveredServer), Box<dyn Error>> {
    // The environment can name the sessions of two coding agents. Nothing then
    // tells which one calls, so the command fails before it asks a server.
    let caller = read_calling_session()?;
    let f = find_katai_paths(o)?;
    Ok((caller, discover_server(&f, REQUEST_TIMEOUT)?))
}

/// Runs `katai status` with the folders that `o` names. Fails as
/// `discover_session_and_server` does, and where the request or the write of
/// the lines fails.
fn status(o: RawPathOverrides) -> Result<(), Box<dyn Error>> {
    let (caller, server) = discover_session_and_server(o)?;
    let s = request_status(&server, caller.as_ref(), REQUEST_TIMEOUT)?;
    write_out(&status_lines(&server, &s))?;
    Ok(())
}

/// No repository is around `folder`, so no settings file is there to change.
#[derive(Debug)]
struct NotARepository {
    folder: PathBuf,
}

impl fmt::Display for NotARepository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} lies in no git repository, and the settings are those of a repository",
            // A folder's name can hold a line feed, and the message has to
            // stay on one line.
            escape_control_characters(&self.folder.to_string_lossy())
        )
    }
}

impl Error for NotARepository {}

/// Returns what `katai settings set` prints: the settings file, and a line per
/// setting with its new value and what it was before, as
/// `merge_style: "squash" (was "merge-commit")`, `(was not set)` or
/// `(unchanged)`.
fn format_setting_changes(r: &SetRepositorySettingsResponse) -> String {
    let lines = r.changes.iter().map(|c| {
        // A text can have several lines, and each setting has one line here.
        // The quotes and the escapes show a line feed apart from a typed
        // backslash.
        let new_value = format!("{:?}", c.new_value);
        let before = match &c.old_value {
            None => "was not set".to_owned(),
            Some(old_value) if *old_value == c.new_value => "unchanged".to_owned(),
            Some(old_value) => format!("was {old_value:?}"),
        };
        format!("{}: {new_value} ({before})\n", c.key)
    });
    // The path stands without escapes, so that it opens the file as printed.
    std::iter::once(format!("{}\n", r.settings_file))
        .chain(lines)
        .collect()
}

/// Runs `katai settings set` with the folders that `o` names, for the
/// repository around the current folder. Fails with the error of the first
/// step that fails, and with `NotARepository` outside a repository.
fn set_settings(
    o: RawPathOverrides,
    assignments: Vec<(String, String)>,
) -> Result<(), Box<dyn Error>> {
    let (caller, server) = discover_session_and_server(o)?;
    let folder = env::current_dir()?;
    // A linked worktree has the settings of its main checkout (ADR-19).
    let main_checkout = read_checkout(&Git::find()?, &folder)?
        .ok_or(NotARepository { folder })?
        .main_checkout;
    let request = SetRepositorySettingsRequest {
        main_checkout: main_checkout.as_path().to_path_buf(),
        assignments,
    };
    let r =
        request_repository_settings_change(&server, &request, caller.as_ref(), REQUEST_TIMEOUT)?;
    write_out(&format_setting_changes(&r))?;
    Ok(())
}

/// Runs `katai serve` with the folders that `o` names: starts the server,
/// prints the warnings of the start and the address, serves until Ctrl-C or
/// until a task that writes katai's logs panics, and prints the warnings of
/// the run. Fails with the error of the first step that fails.
fn serve(o: RawPathOverrides) -> Result<(), Box<dyn Error>> {
    // We find katai's paths, start the server and then run it on a runtime
    // until Ctrl-C.
    //
    // 1. We find katai's paths.
    // 2. We start the server, and print a line for each warning of the
    //    start on stderr and its address on stdout. The address comes
    //    after `start` wrote `server.json`, so the record already exists
    //    when the user sees the line. A failed write of the address, as on
    //    a closed pipe, fails the command.
    // 3. We serve on a runtime of tokio until Ctrl-C or a panic of a task
    //    of the running logs, and print a line for each warning of the run on stderr
    //    before its outcome. Only this step builds the runtime, so that the
    //    start does its file work without one. A `kill` or a closed console
    //    ends the process without this stop. The system then gives the lock
    //    back all the same.

    // 1. find katai's paths
    let f = find_katai_paths(o)?;

    // 2. start and print
    let s = start(&f)?;
    print_warnings(&s.warnings);
    write_out(&format!("{}\n", s.advertised_url))?;

    // 3. run until Ctrl-C or a panic
    let ended = Runtime::new()
        .map_err(RunError::Runtime)?
        .block_on(run(s, tokio::signal::ctrl_c()));
    print_warnings(&ended.warnings);
    ended.result?;
    Ok(())
}

/// The exit code of a command that cannot do its work. clap exits with the
/// same code on a mistake of the command line.
const FAILED: u8 = 2;

fn main() -> ExitCode {
    // A mistake on the command line never gets past the parse, because
    // clap prints its own lines with the usage text and exits 2 by itself.
    let cli = Cli::parse();
    let o = RawPathOverrides {
        home: cli.home,
        user_settings_file: cli.config,
    };
    let done = match cli.command {
        Command::Serve => serve(o),
        Command::Status => status(o),
        Command::Settings(SettingsCommand::Set { assignments }) => set_settings(o, assignments),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        // Every command that cannot do its work prints one line
        // `katai: <reason>` on stderr and exits 2 (ADR-4).
        Err(e) => {
            eprintln!("katai: {e}");
            ExitCode::from(FAILED)
        }
    }
}
