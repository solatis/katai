// Temporary: some modules below have items that no command uses yet, such as
// the function that looks a setting up. Each such module carries a pair of
// attributes that allows its dead code, and the reason in the pair says what
// the module waits for. A module with only one or two such items, such as
// `programs`, has the attribute at each of them and no pair here.
// `stage_calls`, which no command uses yet, has no pair here either. In
// `src/stage_calls.rs` the attribute that expects dead code outside the tests
// stands at the function that calls a stage and at the error of a call, so that
// the compiler still reports any other item there that nothing uses. When a command uses the last waiting item under an `expect`, the
// compiler warns that the `expect` finds no dead code. Clippy's `-D warnings`
// then fails the build until the attributes are removed.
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
    expect(dead_code, reason = "no command reads a pull request yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod code_host;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command appends an event yet, so no event is written as a line"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod event;
mod event_store;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command names a repository's folder or lists the artifacts of a unit yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod files;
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
#[cfg_attr(not(test), expect(dead_code, reason = "no command calls a stage yet"))]
#[cfg_attr(test, allow(dead_code))]
mod pull_request_lookup;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no command claims a unit or appends an event to a log yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod read_model;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command reads the state of a repository yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod repository_state;
#[cfg_attr(not(test), expect(dead_code, reason = "no command starts a stage yet"))]
#[cfg_attr(test, allow(dead_code))]
mod seed;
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
        reason = "no command changes the owner's settings or reads a plan's header yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod settings;
#[cfg_attr(not(test), expect(dead_code, reason = "no command starts a stage yet"))]
#[cfg_attr(test, allow(dead_code))]
mod setup;
mod slug;
mod stage_calls;
#[cfg_attr(not(test), expect(dead_code, reason = "no command calls a stage yet"))]
#[cfg_attr(test, allow(dead_code))]
mod stage_registry;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command looks a setting up yet")
)]
#[cfg_attr(test, allow(dead_code))]
mod stage_settings;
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
mod url_host;
mod word_enum;
#[cfg_attr(not(test), expect(dead_code, reason = "no command starts a stage yet"))]
#[cfg_attr(test, allow(dead_code))]
mod workflow;

use std::env;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tokio::runtime::Runtime;

use crate::checkout::read_checkout;
use crate::client::{
    API_PREFIX, DiscoveredServer, REQUEST_TIMEOUT, discover_server,
    request_repository_settings_change, request_status,
};
use crate::event::AgentSession;
use crate::files::{
    FileError, KataiPaths, MainCheckoutPath, RawPathOverrides, find_user_base_folders, katai_paths,
    path_overrides_from_options_and_variables,
};
use crate::programs::{Git, escape_control_characters};
use crate::read_model::{UnfinishedRun, WorkUnitSummary};
use crate::server::{
    ServeError, SetRepositorySettingsRequest, SetRepositorySettingsResponse, StatusResponse, start,
};
use crate::session::read_calling_session;
use crate::word_enum::WordEnum;

/// The command line of katai.
#[derive(Parser)]
struct Cli {
    /// The folder that katai keeps its data and its settings file below,
    /// in place of the folders of the system.
    // Every command takes `--home` and `--config` the same way, and passes
    // them to `path_overrides_from_options_and_variables` (ADR-7).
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
    /// Runs the server in the foreground, until the owner stops it, or until
    /// one of its background tasks panics.
    Serve,
    /// Prints the server that this katai reaches: the address where it
    /// reached it, its katai version, the API prefix that the command spoke
    /// and its data folder. One more line names the coding agent's session
    /// that ran the command, as the server received it, or `none`. Inside a
    /// repository it also prints each unit in flight of that repository, with
    /// the stage and the step of its run and its work items, and then how many
    /// of the repository's units are archived and how many are finished. Units
    /// whose log the server could not read, or not open for writes, are counted
    /// as damaged. A unit has `no run` where no stage has started in it or
    /// every run ended.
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
/// `KATAI_HOME` and `KATAI_CONFIG` and the system. Fails as
/// `path_overrides_from_options_and_variables` and `katai_paths` do.
fn find_katai_paths(o: RawPathOverrides) -> Result<KataiPaths, FileError> {
    katai_paths(
        &path_overrides_from_options_and_variables(o)?,
        find_user_base_folders().as_ref(),
    )
}

/// Prints each of `warnings` as one line `warning: <text>` on stderr.
fn print_warnings(warnings: &[String]) {
    for w in warnings {
        eprintln!("warning: {w}");
    }
}

/// Returns the lines of the unit `number` whose summary is `u`: one line with
/// the stage and the step of its run, and then one indented line per work item,
/// in landing order.
fn work_unit_lines(number: u32, u: &WorkUnitSummary) -> String {
    // A unit without an unfinished run, and a run before its first step, each
    // say so. An empty place would look like a line that was cut off.
    let run = match &u.latest_unfinished_run {
        None => "no run".to_owned(),
        Some(UnfinishedRun {
            stage,
            current_step: None,
        }) => format!("{stage}, before its first step"),
        Some(UnfinishedRun {
            stage,
            current_step: Some(step),
        }) => format!("{stage} at {step}"),
    };
    let work_items = u.work_items.iter().map(|w| {
        let ticket = w
            .ticket
            .as_ref()
            .map_or_else(String::new, |t| format!(" {t}"));
        let status = w.status.map_or("no status", WordEnum::word);
        format!("  {}{ticket}: {status}", w.slug)
    });
    std::iter::once(format!("unit {number}: {run}"))
        .chain(work_items)
        // A ticket is the text of a tracker and can hold a line feed.
        .map(|line| escape_control_characters(&line) + "\n")
        .collect()
}

/// Returns the lines that `katai status` prints. The first four describe the
/// server `r`: its address, its katai version, `API_PREFIX` and its data
/// folder. The fifth is the calling session in the server's answer `s`. Where
/// `s` holds a repository, the lines of each of its units in flight follow, and
/// then one line that counts its other units.
fn status_lines(r: &DiscoveredServer, s: &StatusResponse) -> String {
    // A session's id can hold a control character that a header carries, such
    // as a tab.
    let session = s.agent.as_ref().map_or_else(
        || "none".to_owned(),
        |a| escape_control_characters(&format!("{} {}", a.name, a.session)),
    );
    let server_and_session = format!(
        "address: {}\nversion: {}\napi: {API_PREFIX}\ndata folder: {}\nsession: {session}\n",
        r.address, r.response.version, r.response.data_folder
    );
    let Some(repository) = &s.repository else {
        return server_and_session;
    };
    let in_flight: String = repository
        .in_flight_work_units
        .iter()
        .map(|(number, u)| work_unit_lines(*number, u))
        .collect();
    // A repository rarely has a damaged unit, so the line counts these units
    // only where there is one.
    let damaged = match repository.damaged_count {
        0 => String::new(),
        n => format!(", {n} damaged"),
    };
    format!(
        "{server_and_session}{in_flight}other units: {} archived, {} finished{damaged}\n",
        repository.archived_count, repository.finished_count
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

/// Reads the main checkout of the repository around `folder`, or returns `None`
/// where git finds no repository around it, as also for a repository whose
/// `HEAD` is damaged. Fails where git is not found, and as `read_checkout`
/// does.
fn read_main_checkout_around(folder: &Path) -> Result<Option<MainCheckoutPath>, Box<dyn Error>> {
    // A linked worktree has the units and the settings of its main checkout
    // (ADR-19, ADR-23).
    Ok(read_checkout(&Git::find()?, folder)?.map(|c| c.main_checkout))
}

/// Runs `katai status` with the folders that `o` names. Fails as
/// `discover_session_and_server` does, and where the request fails. Where the
/// main checkout around the current folder cannot be found, it prints the lines
/// of the server and the session, and then fails with that error.
fn status(o: RawPathOverrides) -> Result<(), Box<dyn Error>> {
    // We print the server's answer even where the main checkout cannot be
    // found, and only then fail with that error.
    //
    // 1. We find the session and the server. A command that finds no server
    //    fails here, before it runs git.
    // 2. We look for the main checkout around the current folder, and keep an
    //    error for step 4.
    // 3. We ask the server and print its answer. After an error of step 2 the
    //    request names no main checkout, so only the lines of the server and
    //    the session are printed. They are true all the same, and they tell the
    //    owner that the server runs. Where the request fails too, the command
    //    ends there with the error of the request. A command prints one
    //    reason, and the owner first needs a server that answers.
    // 4. We fail with the error of step 2. Without it, the printed lines would
    //    say that the folder lies in no repository.

    // 1. find the session and the server
    let (caller, server) = discover_session_and_server(o)?;

    // 2. look for the main checkout
    let main_checkout = env::current_dir()
        .map_err(Into::into)
        .and_then(|f| read_main_checkout_around(&f));

    // 3. ask the server and print
    let known = main_checkout.as_ref().ok().and_then(Option::as_ref);
    let s = request_status(&server, known, caller.as_ref(), REQUEST_TIMEOUT)?;
    print!("{}", status_lines(&server, &s));

    // 4. fail where the main checkout was not found
    main_checkout.map(|_| ())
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
    let main_checkout = read_main_checkout_around(&folder)?.ok_or(NotARepository { folder })?;
    let request = SetRepositorySettingsRequest {
        main_checkout: main_checkout.as_path().to_path_buf(),
        assignments,
    };
    let r =
        request_repository_settings_change(&server, &request, caller.as_ref(), REQUEST_TIMEOUT)?;
    print!("{}", format_setting_changes(&r));
    Ok(())
}

/// Runs `katai serve` with the folders that `o` names: starts the server,
/// prints the warnings of the start and the address, serves until Ctrl-C or
/// until a task of the event store panics, and prints the warnings of the
/// serving. Fails with the error of the first step that fails.
fn serve(o: RawPathOverrides) -> Result<(), Box<dyn Error>> {
    // We start the server, tell the owner where it is, and then serve until
    // something ends it.
    //
    // 1. We find katai's paths.
    // 2. We start the server, and print a line for each warning of the
    //    start on stderr and its address on stdout. The address comes
    //    after `start` wrote `server.json`, so the record already exists
    //    when the owner sees the line.
    // 3. We serve on a runtime of tokio until Ctrl-C or a panic of a task
    //    of the event store, and print a line for each warning of the
    //    serving on stderr before its outcome. Only this step builds the
    //    runtime, so that the start does its file work without one. A `kill`
    //    or a closed console ends the process without this stop. The system
    //    then gives the lock back all the same.

    // 1. find katai's paths
    let f = find_katai_paths(o)?;

    // 2. start and print
    let s = start(&f)?;
    print_warnings(&s.warnings);
    println!("{}", s.advertised_url);

    // 3. serve until Ctrl-C or a panic
    let ended = Runtime::new()
        .map_err(ServeError::Runtime)?
        .block_on(server::serve(s, tokio::signal::ctrl_c()));
    print_warnings(&ended.warnings);
    ended.result?;
    Ok(())
}

/// The exit code of a command that returns an error. clap exits with the
/// same code on a mistake of the command line.
const FAILED: u8 = 2;

fn main() -> ExitCode {
    // A mistake on the command line never gets past the parse, because
    // clap prints its own lines with the usage text and exits 2 by itself.
    let cli = Cli::parse();
    let o = RawPathOverrides {
        home: cli.home,
        owner_settings_file: cli.config,
    };
    let done = match cli.command {
        Command::Serve => serve(o),
        Command::Status => status(o),
        Command::Settings(SettingsCommand::Set { assignments }) => set_settings(o, assignments),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        // A command that returns an error prints its reason as
        // `katai: <reason>` on stderr and exits 2 (ADR-4). The reason is one
        // line, except where tasks of the event store panicked, and then each
        // panic has a line.
        // A command whose write to stdout fails, as on a closed pipe,
        // returns no error. It prints with `print!` or `println!`, which
        // panics there, and the record says that this panic ends the
        // command.
        Err(e) => {
            eprintln!("katai: {e}");
            ExitCode::from(FAILED)
        }
    }
}
