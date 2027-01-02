// Temporary: some modules below have items that no command uses yet, such as
// the functions that change the settings of the server. Each such module carries a
// pair of attributes that allows its dead code, and the reason in the pair says
// what the module waits for. A module with only one or two such items, such as
// `event`, has the attribute at each of them and no pair here. Remove the
// attributes of a module once its last waiting item is used. The checks of CI
// do not report such a leftover. This command lists it, and every item that
// still waits:
// `cargo rustc -p katai --bin katai -- --force-warn dead_code --force-warn unfulfilled_lint_expectations`.
mod adapter;
mod agent_files;
mod agent_settings;
mod artifacts;
mod branch_points;
mod check_answers;
mod check_command;
mod checks;
mod checks_report;
mod client;
mod code_host;
mod command_context;
mod commit_id;
mod event;
mod event_store;
mod files;
mod follow_up_input;
mod git_queries;
mod install;
mod lint;
mod log;
mod merge_order;
mod plan_header;
mod programs;
mod pull_request_lookup;
mod read_model;
mod reader_worktrees;
mod repository_location;
mod repository_state;
mod seed;
mod server;
mod session;
mod setting_sources;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the settings page of a later milestone changes the settings of the server"
    )
)]
// The tests may call every item of a module or only some of them, so the test
// build allows dead code and does not expect any.
#[cfg_attr(test, allow(dead_code))]
mod settings;
mod setup;
mod slug;
mod stage_calls;
mod stage_registry;
mod stage_settings;
mod status_correction;
mod step_command;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the stages that katai has use only a part of the step engine yet"
    )
)]
#[cfg_attr(test, allow(dead_code))]
mod steps;
mod subagents;
mod typed_key;
mod url_host;
mod word_enum;
mod work_item_activity;
mod work_item_command;
mod work_item_report;
mod work_unit_change;
mod workflow;

use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::io::{self, IsTerminal as _, Read as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::{Args, Parser, Subcommand};
use jiff::Timestamp;
use tokio::runtime::Runtime;

use crate::adapter::CodingAgent;
use crate::agent_files::{find_standards_folder, read_agent_folders};
use crate::check_command::{CheckSelection, PrepareChecksCall, prepare_checks, submit_answer};
use crate::checks::{CHECKS, CheckTarget};
use crate::client::{
    API_PREFIX, DiscoveredServer, REQUEST_TIMEOUT, discover_server, request_settings_change,
    request_status, request_status_correction, request_work_unit_list,
};
use crate::command_context::{CommandInput, NoCallingSession};
use crate::event::{
    BriefStatus, CheckFindingCounts, LessonsStatus, StatusCorrection, WorkItemActivity,
    WorkItemStatus,
};
use crate::files::{
    FileError, KataiPaths, MainWorktreePath, RawPathOverrides, ResolvedPath,
    find_user_base_folders, katai_paths, path_overrides_from_options_and_variables, resolve_folder,
};
use crate::install::{
    AgentSettingOutcome, AppliedAgentSettingChange, AppliedFileChange, Consent, FileOutcome,
    InstallError, InstallOperation, find_git_folder_warning, find_outdated_files_warning,
    find_serve_hint, prepare_install,
};
use crate::lint::{LintDiagnostic, LintInput, lint};
use crate::programs::{Git, escape_control_characters};
use crate::pull_request_lookup::Call;
use crate::read_model::{UnfinishedRun, WorkUnitLifecycleState, WorkUnitSummary};
use crate::repository_location::{
    RepositoryLocation, find_repository_around, read_repository_around,
};
use crate::repository_state::BranchName;
use crate::server::{
    ErrorResponse, ServeError, SetSettingsRequest, SetSettingsResponse, StatusCorrectionRequest,
    StatusResponse, WorkUnitListQuery, WorkUnitListResponse, start,
};
use crate::session::{CallingSession, read_calling_session};
use crate::setting_sources::AppliedSettingChange;
use crate::slug::Slug;
use crate::stage_calls::StepResponse;
use crate::stage_settings::parse_setting_assignments;
use crate::step_command::{
    CONFIG_OPTION, HOME_OPTION, StepCommandError, parse_step_options, run_step_command,
};
use crate::word_enum::WordEnum;
use crate::work_item_command::push::{PushWorkItemCall, push_work_item};
use crate::work_item_command::{StartWorkItemCall, list_work_items, start_work_item};
use crate::work_unit_change::format_work_unit_changes;

/// The command line of katai.
#[derive(Parser)]
struct Cli {
    /// The folder that katai keeps its data and its settings file below,
    /// in place of the folders of the system. An install puts the folders of the
    /// agents below it too.
    // Every command takes `--home` and `--config` the same way, and passes
    // them to `path_overrides_from_options_and_variables` (ADR-7).
    #[arg(long = HOME_OPTION, global = true)]
    home: Option<PathBuf>,
    /// The settings file, in place of the one below the home or the
    /// system's.
    #[arg(long = CONFIG_OPTION, global = true)]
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
    /// of the repository's units are archived and how many are finished. Below a
    /// work item stands the last thing that a session reported on it between two
    /// steps, such as a push. Units whose log the server could not read, or not
    /// open for writes, are counted as damaged. A unit has `no run` where no
    /// stage has started in it or every run ended.
    Status,
    /// Changes settings.
    #[command(subcommand)]
    Settings(SettingsCommand),
    /// Reads units and corrects their statuses.
    #[command(subcommand)]
    WorkUnit(WorkUnitCommand),
    /// Lists the work items of a unit, starts one, pushes one, and corrects their statuses.
    #[command(subcommand)]
    WorkItem(WorkItemCommand),
    /// Prepares the checks of a plan or of a change for the subagents that make them,
    /// which are called readers, and takes the answers of the readers.
    #[command(subcommand)]
    Check(CheckCommand),
    /// Reports each place in the named files, or in the changed ones, that breaks a rule
    /// which a program can check, as one line `file:line: what is wrong`. It sees the kind
    /// of each file by itself. It exits 0 where it found nothing, 1 where it found
    /// something and 2 where it could not do its work. It needs no unit and no server.
    Lint {
        /// The files and folders to check. A folder stands for the files below it that
        /// git tracks or would add, so it has to lie in a repository.
        #[arg(required_unless_present = "diff", conflicts_with = "diff")]
        paths: Vec<PathBuf>,
        /// Checks what changed on this branch since it left `<base>`, also what is not
        /// committed yet. In source code that was there before, a numbered comment counts only
        /// if the change touched it, or added or took out a number that belongs with it.
        #[arg(long, value_name = "base")]
        diff: Option<String>,
    },
    /// Calls a step of a stage and prints its text. Above the text it lists each
    /// state of a unit that the call changed, such as a run that ended. A coding
    /// agent runs this command when a skill, or the text of the step before,
    /// tells it to.
    /// `--home` and `--config` stand before the options of the step.
    Step {
        /// The stage, such as `seed`.
        stage: String,
        /// `start`, or the name of a step.
        target: String,
        /// `--work-unit <number>` and the options of the step.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        options: Vec<String>,
    },
    /// Installs katai into coding agents: the skills that you type, the
    /// standards and the subagents. It writes what is missing or out of date and
    /// removes what this katai no longer has. If an agent lacks settings that katai
    /// needs, it lists them and asks once whether to write them all. If standard
    /// input is no terminal, it lists them and writes none of them. It writes one
    /// setting without the question: the approval of katai's own commands in an
    /// agent that would otherwise ask before each of them. The sandbox of an agent can
    /// keep the git folder of a repository read-only, as that of Codex does. Run the
    /// install in each repository in which such an agent has to commit. The files of
    /// an agent are in one folder at a time. If the agent's variable, such as
    /// `CLAUDE_CONFIG_DIR`, names another folder than at the last install, the files
    /// move there. Where a file was changed or is not katai's, it leaves that agent
    /// as it is, names the file and exits 2. If `katai serve` has to be started, it
    /// says so at the end.
    Install {
        /// The coding agents.
        #[arg(required = true, value_parser = build_word_parser::<CodingAgent>())]
        agents: Vec<CodingAgent>,
        /// Also writes over a file that was changed or is not katai's.
        #[arg(long)]
        force: bool,
    },
    /// Removes from coding agents what `katai install` wrote. It lists the settings
    /// that katai wrote and asks once whether to take them all back. A setting that
    /// was changed since stays. If standard input is no terminal, it lists them and
    /// takes none of them back. The approval of katai's own commands goes without
    /// the question. Where a file was changed, it leaves that agent as it is, names
    /// the file and exits 2.
    Uninstall {
        /// The coding agents.
        #[arg(required = true, value_parser = build_word_parser::<CodingAgent>())]
        agents: Vec<CodingAgent>,
        /// Also removes a file that was changed.
        #[arg(long)]
        force: bool,
    },
}

/// The commands on settings.
#[derive(Subcommand)]
enum SettingsCommand {
    /// Sets settings of the owner and of the repository around the current
    /// folder, each in its settings file: the models of the subagents in the
    /// owner's, and every other setting in `.katai/config.yaml` of the main
    /// worktree. A call that sets only models runs in any folder. A model that
    /// is set without an effort removes the old effort. The command checks the
    /// call and the files first, and writes nothing where one of them has a
    /// mistake. It prints each value with the one that it replaced.
    Set {
        /// A setting and its value, as `merge_style=squash` or
        /// `models.claude-code.judge.model=opus`.
        #[arg(required = true, value_name = "KEY=VALUE", value_parser = parse_assignment)]
        assignments: Vec<(String, String)>,
    },
}

/// The commands on units.
#[derive(Subcommand)]
enum WorkUnitCommand {
    /// Prints the units in flight of the repository around the current folder,
    /// each with the stage and the step of its run and its work items, as
    /// `katai status` prints them. A unit whose log the server could not read, or
    /// not open for writes, is always in the list, with the error. The command
    /// picks no unit. The caller chooses the one to go on with.
    List {
        /// Also prints the finished and the archived units.
        #[arg(long)]
        ended: bool,
        /// Prints the units of every repository that katai knows, below the path
        /// of each. The command then runs in any folder.
        #[arg(long)]
        all: bool,
    },
    /// Corrects a wrong status of the brief or of the lessons, and prints each
    /// state that it changed. A session runs it only where the owner said so in
    /// words, and never by its own judgement. Where the change leaves a unit in
    /// flight with its brief planned, its lessons recorded and every work item
    /// merged, the unit is finished and its runs end.
    SetStatus {
        /// The number of the unit.
        #[arg(long)]
        work_unit: u32,
        #[command(flatten)]
        status: WorkUnitStatusOptions,
        /// Reopens the unit where it is finished and the status changes. Without
        /// this option the command refuses to change a status of a finished unit.
        #[arg(long)]
        reopen: bool,
    },
}

/// Which status of a unit a correction sets. The command takes exactly one.
#[derive(Args)]
#[group(required = true, multiple = false)]
struct WorkUnitStatusOptions {
    /// The right status of the brief.
    #[arg(long, value_name = "STATUS", value_parser = build_word_parser::<BriefStatus>())]
    brief: Option<BriefStatus>,
    /// The right status of the lessons.
    #[arg(long, value_name = "STATUS", value_parser = build_word_parser::<LessonsStatus>())]
    lessons: Option<LessonsStatus>,
}

/// The commands on work items.
#[derive(Subcommand)]
enum WorkItemCommand {
    /// Prints where each work item of a unit stands, in the order in which they are
    /// merged: what it needs, its branch with its commits, what is not committed, its
    /// checks and its pull request. Where a branch has to move, it prints the rebase
    /// that moves it, or what to look at first where it is not sure which rebase is
    /// right. It also says which lines `Base:` and `Needs:` of the plans do not fit
    /// together. The command reads the plans, git and the code host at each call, and
    /// prints the rest where the host gives no answer. It changes nothing, and each
    /// session of a coding agent can run it.
    List {
        /// The number of the unit.
        #[arg(long)]
        work_unit: u32,
    },
    /// Makes the worktree and the branch of a work item where they are missing, and prints
    /// the task of building it. A second call makes nothing, and its task says what is
    /// committed, what is not, and what has to run. Where the line `Base:` of the plan
    /// names the base branch of the unit, or the new branch starts there, the command
    /// first fetches that one, and says so on standard error, because git may wait for
    /// the owner's key. It makes nothing where the plan is not approved, and where the
    /// branch is checked out outside the worktrees of the unit. It runs for the session
    /// that holds the unit, and for the subagents of that session.
    Start {
        /// The number of the unit that the work item is in.
        #[arg(long)]
        work_unit: u32,
        /// The slug of the work item, as `katai work-unit list` prints it.
        #[arg(value_parser = parse_slug)]
        work_item: Slug,
        /// Starts a new branch from this one, which is the base branch of the unit or the
        /// branch of another of its work items. Without this option the branch starts from
        /// the last work item in merge order that the line `Needs:` of the plan names and
        /// that is not merged, or else from the base branch of the unit. The option
        /// changes nothing where the branch of the work item exists.
        #[arg(long, value_name = "BRANCH", value_parser = parse_branch_name)]
        from_branch: Option<BranchName>,
    },
    /// Pushes the branch of a work item to `origin`, also where the branch was rewritten, and
    /// opens a draft pull request. That one goes into the branch of the work item that the line
    /// `Base:` of the plan names, or into the unit's base. A later call pushes what is new and
    /// gives the pull request its new base where the merge order changed, and a call that
    /// finds nothing to do changes nothing. It prints the commit that is on `origin` and the
    /// URL of the pull request, and it asks no reviewer. Where katai cannot reach the pull
    /// request, the output says what to open or to change. Where the setting
    /// `pull_request_skill` names a skill, it pushes nothing and prints what that skill needs.
    ///
    /// Before git starts, a line on standard error says so, because git may wait for the
    /// owner's key. There the command also names each commit that the last push had and the
    /// branch no longer has, and pushes all the same. It leaves out edited commits, merges,
    /// commits that change nothing, and commits that another work item has, other than one
    /// above.
    ///
    /// It pushes nothing where the plan is not approved, where its line `Base:` names neither
    /// the unit's base nor the branch of a work item, where the work item is merged or its
    /// pull request closed, where a rebase or another operation of git is not finished in its
    /// worktree, and where somebody else pushed a commit that the branch never had. It also
    /// pushes nothing where the work item below has to be pushed first, and where the pull
    /// request would show commits of another work item or none at all. Where it is not sure
    /// whose a commit is, it names the commit and pushes only with `--confirm`. It runs for
    /// the session that holds the unit, and for the subagents of that session.
    Push {
        /// The number of the unit that the work item is in.
        #[arg(long)]
        work_unit: u32,
        /// The slug of the work item, as `katai work-unit list` prints it.
        #[arg(value_parser = parse_slug)]
        work_item: Slug,
        /// Gives the pull request the text in this file, also where it is open already.
        /// Without this option a new pull request has no text, and an open one keeps its
        /// own.
        #[arg(long, value_name = "PATH")]
        body_file: Option<PathBuf>,
        /// Says that you looked at each commit that a refused call named as maybe of another
        /// work item, and that all of them are of this one. Every other refusal stays, and
        /// where no such commit is there the option changes nothing.
        #[arg(long)]
        confirm: bool,
    },
    /// Corrects a wrong status of a work item, and prints each state that it
    /// changed. A session runs it only where the owner said so in words, and never
    /// by its own judgement. Where the change leaves a unit in flight with its brief
    /// planned, its lessons recorded and every work item merged, the unit is
    /// finished and its runs end.
    SetStatus {
        /// The number of the unit that the work item is in.
        #[arg(long)]
        work_unit: u32,
        /// The slug of the work item, as `katai work-unit list` prints it.
        #[arg(value_parser = parse_slug)]
        work_item: Slug,
        /// The right status of the work item.
        #[arg(value_parser = build_word_parser::<WorkItemStatus>())]
        status: WorkItemStatus,
        /// Reopens the unit where it is finished and the status changes. Without
        /// this option the command refuses to change a status of a finished unit.
        #[arg(long)]
        reopen: bool,
    },
}

/// The commands on the checks of a work item.
#[derive(Subcommand)]
enum CheckCommand {
    /// Writes the task of each check that has to run, or of each one that `--check`
    /// names, and a copy of what its reader reads. It prints why a check has to run, how
    /// to start the readers and how to wait for them. Where no check has to run, it says
    /// so. Below that it lists the open findings of the work item. A line below an answer
    /// closes a finding. The command also lists each such line that closes nothing,
    /// because katai does not know its form or the number of its finding. It names each
    /// check whose reader has not answered, with the age of its task, and prepares such a
    /// check again only where `--check` names it. For a change it counts the changed lines
    /// that are newer than what the first readers read. A reader is a subagent that
    /// changes no file of the repository.
    /// The readers of a change get a worktree of their own at the head of its branch.
    /// Where a check of the change is to be prepared, and the worktree of the work item
    /// has uncommitted changes, or a rebase, a merge, a cherry-pick or a revert in
    /// progress, the command says so and prepares nothing. It runs for the session that
    /// holds the unit, which is the one that works on it now, and for the subagents of
    /// that session.
    Prepare {
        /// The number of the unit that the work item is in.
        #[arg(long)]
        work_unit: u32,
        /// The slug of the work item, as `katai work-unit list` prints it.
        #[arg(value_parser = parse_slug)]
        work_item: Slug,
        /// Takes the checks of the plan. Without this option the command takes those of
        /// the code. With `--check` it is not needed, and a named check that does not
        /// read the plan is then refused.
        #[arg(long)]
        plan: bool,
        /// The name of a check to prepare, also where it does not have to run. Give it
        /// once for each check. Without it the command finds the checks that have to run.
        #[arg(long = "check", value_name = "CHECK")]
        checks: Vec<String>,
    },
    /// Saves the answer of a reader, which it reads from standard input, beside the
    /// task of that reader. The task gives the full command and the form of an answer.
    /// An answer of another form is refused, and the command then prints the form. It
    /// runs for the session that holds the unit, and for the subagents of that
    /// session.
    SubmitAnswer {
        /// The number of the unit that the task belongs to.
        #[arg(long)]
        work_unit: u32,
        /// The full path of the task file.
        task: PathBuf,
    },
}

/// Returns a parser that accepts the words of the enum `W` and no other text. The
/// help and the error of a wrong word list these words.
fn build_word_parser<W: WordEnum>() -> impl TypedValueParser<Value = W> {
    // clap maps only a text that is one of the words, and refuses every other one
    // before.
    PossibleValuesParser::new(W::words())
        .map(|text| W::from_word(&text).expect("clap takes only the words of the enum"))
}

/// Parses `text` as the slug of a work item. Fails where it is none, and clap then
/// prints its own lines.
fn parse_slug(text: &str) -> Result<Slug, String> {
    Slug::try_from(text.to_owned()).map_err(|e| e.to_string())
}

/// Parses `text` as the name of a branch. Fails where it is none, and clap then prints its
/// own lines.
fn parse_branch_name(text: &str) -> Result<BranchName, String> {
    BranchName::try_from(text.to_owned()).map_err(|e| e.to_string())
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

/// Returns what `katai status` prints of the activity `a` of a work item, as
/// `checks prepared at 9e01d4a, 5 of 21 findings open`. `CheckFindingCounts` says what a
/// finding is.
fn format_activity(a: &WorkItemActivity) -> String {
    let format_findings =
        |f: &CheckFindingCounts| format!(", {} of {} findings open", f.open(), f.total());
    match a {
        WorkItemActivity::Started { commit } => format!("started at {}", commit.abbreviated()),
        WorkItemActivity::ChecksPrepared { commit, findings } => format!(
            "checks prepared at {}{}",
            commit.abbreviated(),
            format_findings(findings)
        ),
        WorkItemActivity::CheckAnswerSubmitted {
            commit,
            check,
            findings,
        } => format!(
            "answer to {check} submitted at {}{}",
            commit.abbreviated(),
            format_findings(findings)
        ),
        WorkItemActivity::Pushed { commit, findings } => format!(
            "pushed at {}{}",
            commit.abbreviated(),
            findings.as_ref().map_or_else(String::new, format_findings)
        ),
    }
}

/// Returns the lines of the unit `number` whose summary is `u`: one line with
/// the stage and the step of its run, and then one indented line per work item, in the
/// order in which the latest step listed them. The first line says so where the unit is
/// archived or finished, as `unit 40 (finished): no run`. Where something happened to a
/// work item outside a step, a line on the latest such thing stands below it, indented
/// further.
fn work_unit_lines(number: u32, u: &WorkUnitSummary) -> String {
    let state = match u.lifecycle_state {
        WorkUnitLifecycleState::InFlight => String::new(),
        s @ (WorkUnitLifecycleState::Archived | WorkUnitLifecycleState::Finished) => {
            format!(" ({})", s.word())
        }
    };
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
    let work_items = u.work_items.iter().flat_map(|w| {
        let ticket = w
            .ticket
            .as_ref()
            .map_or_else(String::new, |t| format!(" {t}"));
        let status = w.status.map_or("no status", WordEnum::word);
        let activity = u.latest_activity.get(&w.slug);
        std::iter::once(format!("  {}{ticket}: {status}", w.slug))
            .chain(activity.map(|a| format!("    {}", format_activity(a))))
    });
    std::iter::once(format!("unit {number}{state}: {run}"))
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

/// Reads the calling session and finds the folders of katai that `o` names.
/// Fails with the error of the first of the two that fails.
fn read_session_and_paths(
    o: RawPathOverrides,
) -> Result<(Option<CallingSession>, KataiPaths), Box<dyn Error>> {
    // The environment can name the sessions of two coding agents. Nothing then
    // tells which one calls, so the command fails before it asks a server.
    let caller = read_calling_session()?;
    Ok((caller, find_katai_paths(o)?))
}

/// Returns the calling session, the server that the folders of `o` lead to, and
/// those folders. Fails as `read_session_and_paths` and `discover_server` do.
fn discover_session_and_server(
    o: RawPathOverrides,
) -> Result<(Option<CallingSession>, DiscoveredServer, KataiPaths), Box<dyn Error>> {
    let (caller, f) = read_session_and_paths(o)?;
    let server = discover_server(&f, REQUEST_TIMEOUT)?;
    Ok((caller, server, f))
}

/// Reads the worktree around the current folder, or none where it lies in no
/// repository. Fails where the current folder is gone, and as
/// `read_repository_around` does.
fn read_current_repository() -> Result<Option<RepositoryLocation>, Box<dyn Error>> {
    read_repository_around(&env::current_dir()?)
}

/// Runs `katai status` with the folders that `o` names. Fails as
/// `discover_session_and_server` does, and where the request fails. Where the
/// main worktree around the current folder cannot be found, it prints the lines
/// of the server and the session, and then fails with that error.
fn status(o: RawPathOverrides) -> Result<(), Box<dyn Error>> {
    // We print the server's answer even where the main worktree cannot be
    // found, and only then fail with that error.
    //
    // 1. We find the session and the server. A command that finds no server
    //    fails here, before it runs git.
    // 2. We look for the main worktree around the current folder, and keep an
    //    error for step 4.
    // 3. We ask the server and print its answer. After an error of step 2 the
    //    request names no main worktree, so only the lines of the server and
    //    the session are printed. They are true all the same, and they tell the
    //    owner that the server runs. Where the request fails too, the command
    //    ends there with the error of the request. A command prints one
    //    reason, and the owner first needs a server that answers.
    // 4. We fail with the error of step 2. Without it, the printed lines would
    //    say that the folder lies in no repository.

    // 1. find the session and the server
    let (caller, server, _) = discover_session_and_server(o)?;

    // 2. look for the main worktree
    // A linked worktree has the units of its main worktree (ADR-23).
    let main_worktree = read_current_repository().map(|c| c.map(|c| c.main_worktree));

    // 3. ask the server and print
    let known = main_worktree.as_ref().ok().and_then(Option::as_ref);
    let s = request_status(&server, known, caller.as_ref())?;
    print!("{}", status_lines(&server, &s));

    // 4. fail where the main worktree was not found
    main_worktree.map(|_| ())
}

/// Returns the main worktree of the repository around the current folder. Fails
/// with `NotARepository` outside a repository, and where git fails.
fn find_current_main_worktree() -> Result<MainWorktreePath, Box<dyn Error>> {
    // A linked worktree has the settings (ADR-19) and the units (ADR-23) of its
    // main worktree.
    Ok(find_repository_around(&env::current_dir()?)?.main_worktree)
}

/// Returns the calling session where there is one, the server that the folders of
/// `o` lead to, and the main worktree of the repository around the current
/// folder. Fails as `discover_session_and_server` and
/// `find_current_main_worktree` do.
fn discover_session_server_and_main_worktree(
    o: RawPathOverrides,
) -> Result<(Option<CallingSession>, DiscoveredServer, MainWorktreePath), Box<dyn Error>> {
    let (caller, server, _) = discover_session_and_server(o)?;
    Ok((caller, server, find_current_main_worktree()?))
}

/// Returns what `katai work-unit list` prints of the answer `r`: the lines of
/// each unit, and for a damaged unit one line with its error. With
/// `names_repositories` the path of each repository stands above its units.
/// `includes_ended` says whether `r` was asked for the ended units too.
fn format_work_unit_list(
    r: &WorkUnitListResponse,
    includes_ended: bool,
    names_repositories: bool,
) -> String {
    let format_units = |units: &BTreeMap<u32, Result<WorkUnitSummary, String>>| -> String {
        units
            .iter()
            .map(|(number, unit)| match unit {
                Ok(u) => work_unit_lines(*number, u),
                Err(e) => escape_control_characters(&format!("unit {number}: damaged, {e}")) + "\n",
            })
            .collect()
    };
    // A repository without a unit gets this line, and so does a list without a
    // repository, because an empty output looks like a failed command.
    let no_unit = if includes_ended {
        "no unit\n"
    } else {
        "no unit in flight\n"
    };
    if r.repositories.is_empty() {
        return no_unit.to_owned();
    }
    r.repositories
        .iter()
        .map(|repository| {
            let path = if names_repositories {
                let path = repository.main_worktree.as_path().display().to_string();
                escape_control_characters(&path) + "\n"
            } else {
                String::new()
            };
            let units = if repository.work_units.is_empty() {
                no_unit.to_owned()
            } else {
                format_units(&repository.work_units)
            };
            path + &units
        })
        .collect()
}

/// Runs `katai work-unit list` with the folders that `o` names. Fails where the
/// request fails, and as `discover_session_server_and_main_worktree` does. With
/// `all` it needs no repository around the current folder.
fn list_work_units(o: RawPathOverrides, ended: bool, all: bool) -> Result<(), Box<dyn Error>> {
    // Both calls find the calling session together with the server. The list is the
    // same for every session, so the request does not name it.
    let (server, main_worktree) = if all {
        (discover_session_and_server(o)?.1, None)
    } else {
        let (_, server, main_worktree) = discover_session_server_and_main_worktree(o)?;
        (server, Some(main_worktree))
    };
    let q = WorkUnitListQuery {
        main_worktree,
        includes_ended: ended,
    };
    let r = request_work_unit_list(&server, &q)?;
    print!("{}", format_work_unit_list(&r, ended, all));
    Ok(())
}

/// Returns the correction that `o` asks for.
fn build_status_correction(o: &WorkUnitStatusOptions) -> StatusCorrection {
    match (o.brief, o.lessons) {
        (Some(s), None) => StatusCorrection::Brief(s),
        (None, Some(s)) => StatusCorrection::Lessons(s),
        // The group of the two options takes exactly one, so clap refuses both and
        // neither.
        (Some(_), Some(_)) | (None, None) => {
            unreachable!("clap takes exactly one of the options")
        }
    }
}

/// Runs `katai work-unit set-status` and `katai work-item set-status` with the
/// folders that `o` names: makes the correction `s` in the unit `number` of the
/// repository around the current folder, and prints what changed. Fails where the
/// request fails, and as `discover_session_server_and_main_worktree` does.
fn set_status(
    o: RawPathOverrides,
    number: u32,
    s: StatusCorrection,
    reopens: bool,
) -> Result<(), Box<dyn Error>> {
    let (caller, server, main_worktree) = discover_session_server_and_main_worktree(o)?;
    let request = StatusCorrectionRequest {
        main_worktree,
        work_unit_number: number,
        // Only the event of the correction holds this folder. The unit is found by
        // the main worktree.
        working_folder: env::current_dir()?,
        correction: s,
        reopens,
    };
    let changes = request_status_correction(&server, &request, caller.as_ref())?;
    for line in format_work_unit_changes(&changes) {
        println!("{line}");
    }
    Ok(())
}

/// Returns which checks the options of `katai check prepare` choose: `plan` says whether
/// `--plan` was given, and `checks` are the names after `--check`.
fn select_checks(plan: bool, checks: Vec<String>) -> CheckSelection {
    if !checks.is_empty() {
        return CheckSelection::Named {
            checks,
            // A named check says itself what it reads. Only `--plan` asks for one of the two,
            // and a check of a change is then refused.
            target: plan.then_some(CheckTarget::Plan),
        };
    }
    CheckSelection::ByTrigger(if plan {
        CheckTarget::Plan
    } else {
        CheckTarget::Change
    })
}

/// Returns the calling session, the folders of katai that `o` names, and the folder of the
/// standards in the coding agent of the session. Fails as `read_session_and_paths`,
/// `read_agent_folders` and `find_standards_folder` do, and with `NoCallingSession` where no
/// session calls.
fn read_session_with_standards(
    o: RawPathOverrides,
) -> Result<(CallingSession, KataiPaths, String), Box<dyn Error>> {
    let (caller, f) = read_session_and_paths(o.clone())?;
    let caller = caller.ok_or(NoCallingSession)?;
    // `f` has only the folders of katai. Those of the coding agents need the overrides again.
    let o = path_overrides_from_options_and_variables(o)?;
    let agent_folders = read_agent_folders(caller.agent, &o, find_user_base_folders().as_ref())?;
    let standards_folder = find_standards_folder(caller.agent, &agent_folders)?;
    Ok((caller, f, standards_folder))
}

/// Runs `katai check prepare` with the folders that `o` names and prints which checks
/// have to run and how to start their readers. Fails as `read_session_with_standards` and
/// `prepare_checks` do.
fn prepare_and_print_checks(
    o: RawPathOverrides,
    c: &PrepareChecksCall,
) -> Result<(), Box<dyn Error>> {
    let (caller, f, standards_folder) = read_session_with_standards(o)?;
    let input = CommandInput {
        paths: &f,
        folder: &env::current_dir()?,
        caller: Some(caller),
    };
    let output = prepare_checks(&input, CHECKS, &standards_folder, c, Timestamp::now())?;
    print!("{}", output.text);
    print_warnings(&output.warnings);
    Ok(())
}

/// Runs `katai check submit-answer` with the folders that `o` names and the answer on
/// standard input, and prints where the answer lies. Fails as `read_session_and_paths`
/// and `submit_answer` do.
fn submit_answer_from_stdin(
    o: RawPathOverrides,
    work_unit_number: u32,
    task: &Path,
) -> Result<(), Box<dyn Error>> {
    let (caller, f) = read_session_and_paths(o)?;
    let input = CommandInput {
        paths: &f,
        folder: &env::current_dir()?,
        caller,
    };
    let mut answer = Vec::new();
    io::stdin().read_to_end(&mut answer)?;
    let output = submit_answer(&input, work_unit_number, task, &answer)?;
    println!("The answer is saved in {}", output.answer_file.display());
    print_warnings(output.warning.as_slice());
    Ok(())
}

/// Runs `katai work-item list` with the folders that `o` names, and prints the list. Fails as
/// `read_session_and_paths` and `list_work_items` do.
fn print_work_item_list(o: RawPathOverrides, work_unit_number: u32) -> Result<(), Box<dyn Error>> {
    let (caller, f) = read_session_and_paths(o)?;
    let input = CommandInput {
        paths: &f,
        folder: &env::current_dir()?,
        caller,
    };
    print!(
        "{}",
        list_work_items(&input, CHECKS, work_unit_number, Timestamp::now())?
    );
    Ok(())
}

/// Runs `katai work-item start` with the folders that `o` names, and prints the task. The line
/// on the wait for a fetch and the warnings go to standard error, because the caller hands on
/// standard output as it is. Fails as `read_session_with_standards` and `start_work_item` do.
fn start_work_item_and_print_task(
    o: RawPathOverrides,
    c: &StartWorkItemCall,
) -> Result<(), Box<dyn Error>> {
    let (caller, f, standards_folder) = read_session_with_standards(o)?;
    let input = CommandInput {
        paths: &f,
        folder: &env::current_dir()?,
        caller: Some(caller),
    };
    let output = start_work_item(
        &input,
        CHECKS,
        &standards_folder,
        c,
        Timestamp::now(),
        |line| eprintln!("{line}"),
    )?;
    println!("{}", output.task);
    print_warnings(&output.warnings);
    Ok(())
}

/// Runs `katai work-item push` with the folders that `o` names, and prints what it did. The
/// lines on the waits for git and the warnings go to standard error. A relative path of
/// `c.body_file` starts at the folder that the command was typed in. Fails as
/// `read_session_and_paths` and `push_work_item` do, and also where the branch was pushed and
/// the pull request was neither opened nor changed.
fn push_and_print_work_item(
    o: RawPathOverrides,
    c: PushWorkItemCall,
) -> Result<(), Box<dyn Error>> {
    let (caller, f) = read_session_and_paths(o)?;
    let folder = env::current_dir()?;
    let call = PushWorkItemCall {
        body_file: c.body_file.map(|file| folder.join(file)),
        ..c
    };
    let input = CommandInput {
        paths: &f,
        folder: &folder,
        caller,
    };
    let output = push_work_item(&input, CHECKS, &call, |line| eprintln!("{line}"))?;
    println!("{}", output.text);
    print_warnings(&output.warnings);
    output.pull_request_error.map_or(Ok(()), |e| Err(e.into()))
}

/// Returns the line that `katai settings set` prints for the change `c`: the
/// setting with its new value and what it was before, as
/// `merge_style: "squash" (was "merge-commit")`, `(was not set)`,
/// `(unchanged)` or `models.claude-code.judge.effort: removed (was "max")`.
fn format_setting_change(c: &AppliedSettingChange) -> String {
    // A text can have several lines, and each setting has one line here. The
    // quotes and the escapes show a line feed apart from a typed backslash.
    match c {
        AppliedSettingChange::Set {
            key,
            old_value,
            new_value,
        } => {
            let before = match old_value {
                None => "was not set".to_owned(),
                Some(old_value) if old_value == new_value => "unchanged".to_owned(),
                Some(old_value) => format!("was {old_value:?}"),
            };
            format!("{key}: {new_value:?} ({before})\n")
        }
        AppliedSettingChange::Removed { key, old_value } => {
            format!("{key}: removed (was {old_value:?})\n")
        }
    }
}

/// Returns what `katai settings set` prints: the path of each settings file,
/// and below it a line per setting.
fn format_setting_changes(r: &SetSettingsResponse) -> String {
    r.settings_file_changes
        .iter()
        .flat_map(|f| {
            // The path stands without escapes, so that it opens the file as
            // printed.
            std::iter::once(format!("{}\n", f.settings_file))
                .chain(f.changes.iter().map(format_setting_change))
        })
        .collect()
}

/// Runs `katai settings set` with the folders that `o` names. Fails with the
/// error of the first step that fails, and with `NotARepository` where the call
/// names a setting of a repository and none is around the current folder.
fn set_settings(
    o: RawPathOverrides,
    assignments: Vec<(String, String)>,
) -> Result<(), Box<dyn Error>> {
    // The server parses the call again. The parse here reports a mistake in the
    // call before the command looks for a server. It also says whether the call
    // needs a repository, so that a call for models runs also where git fails.
    let update = parse_setting_assignments(&assignments)?;
    let (caller, server, paths) = discover_session_and_server(o)?;
    let main_worktree = if update.repository_settings.is_empty() {
        None
    } else {
        Some(find_current_main_worktree()?.as_path().to_path_buf())
    };
    let request = SetSettingsRequest {
        // A later `katai step` reads the models from the file that its options
        // `--home` and `--config` name. So the models go into the file that the
        // same options name here, which may be another one than that of the server.
        owner_settings_file: paths.owner_settings_file().clone(),
        main_worktree,
        assignments,
    };
    let r = request_settings_change(&server, &request, caller.as_ref())?;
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

/// The exit code of `katai lint` where it found something. No other command has it. It
/// differs from `FAILED`, so that a script can tell a diagnostic from a failure.
const DIAGNOSTICS_FOUND: u8 = 1;

/// The exit code of a command that returns an error, and of a call of a step
/// that katai refuses. clap exits with the same code on a mistake of the
/// command line.
const FAILED: u8 = 2;

/// The exit code of a call that met a defect of katai. Rust ends a program that
/// panicked with the same code.
const DEFECT: u8 = 101;

/// Returns `path` relative to `folder` where it lies below it, and as it is elsewhere.
fn shorten_path<'a>(folder: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(folder).unwrap_or(path)
}

/// Returns the line that `katai lint` prints for the diagnostic `d`, as
/// `doc/a.md:12: what is wrong (knowledge.md, "the title of the rule")`. The path is relative
/// to `folder` where the file lies below it.
fn format_diagnostic(folder: &Path, d: &LintDiagnostic) -> String {
    let file = shorten_path(folder, &d.file).display();
    let citation = d
        .rule
        .citation()
        .map_or_else(String::new, |(file, title)| format!(" ({file}, {title:?})"));
    // The name of a file can hold a line feed, and a diagnostic is one line.
    escape_control_characters(&format!("{file}:{}: {}{citation}", d.line, d.message))
}

/// Runs `katai lint` on `input`. Prints each diagnostic on standard output, and each file
/// that was not checked as a warning on standard error, so that a program can read the
/// diagnostics. Such a file does not change the exit code. Returns 0 where there is no
/// diagnostic, and `DIAGNOSTICS_FOUND` otherwise. Fails where the current folder is gone, where
/// git is not found, and as `lint` does.
fn run_lint(input: &LintInput) -> Result<ExitCode, Box<dyn Error>> {
    let folder = resolve_folder(&env::current_dir()?)?;
    let folder = Path::new(folder.as_str());
    let report = lint(&Git::find()?, folder, input)?;
    for d in &report.diagnostics {
        println!("{}", format_diagnostic(folder, d));
    }
    let unchecked: Vec<String> = report
        .unchecked_files
        .iter()
        .map(|file| {
            let file = shorten_path(folder, file).display();
            let text = format!(
                "{file} was not checked, because katai does not know its language or it is no UTF-8"
            );
            escape_control_characters(&text)
        })
        .collect();
    print_warnings(&unchecked);
    Ok(if report.diagnostics.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(DIAGNOSTICS_FOUND)
    })
}

/// Returns what `katai step` prints for the answer `r`: a list of the states that
/// the call changed, where it changed one, and below it the text of the step.
fn format_step_response(r: &StepResponse) -> String {
    let lines: Vec<_> = r
        .work_unit_changes
        .iter()
        .flat_map(format_work_unit_changes)
        .collect();
    if lines.is_empty() {
        return r.text.clone();
    }
    // The list stands above the step, because a session takes its next command from
    // the end of the text. It is Markdown, as the step is.
    format!(
        "This call changed:\n\n- {}\n\n{}",
        lines.join("\n- "),
        r.text
    )
}

/// Runs `katai step` with the folders that `o` names and prints what it gives.
/// Returns 0 for a text on standard output, `FAILED` for a refusal and `DEFECT`
/// for a defect. Fails with every other error, which `main` prints as one line.
fn step(
    o: RawPathOverrides,
    stage: String,
    target: String,
    options: &[String],
) -> Result<ExitCode, Box<dyn Error>> {
    let (work_unit_number, options) = parse_step_options(options)?;
    let (caller, f) = read_session_and_paths(o)?;
    let c = Call {
        stage,
        target,
        work_unit_number,
        options,
    };
    let input = CommandInput {
        paths: &f,
        folder: &env::current_dir()?,
        caller,
    };
    // A refusal and a defect go to standard error without `katai: `, because each
    // is a finished text for the session (ADR-4).
    match run_step_command(&input, c, Timestamp::now()) {
        Ok(response) => {
            print!("{}", format_step_response(&response));
            Ok(ExitCode::SUCCESS)
        }
        Err(StepCommandError::InvalidPullRequestOption { text }) => {
            eprint!("{text}");
            Ok(ExitCode::from(FAILED))
        }
        Err(StepCommandError::Call(e)) => match e.error_response() {
            Some(ErrorResponse::Refusal(text)) => {
                eprint!("{text}");
                Ok(ExitCode::from(FAILED))
            }
            // The sentence is the message of a panic, which has no line feed at
            // its end. The other texts end with one.
            Some(ErrorResponse::Defect(sentence)) => {
                eprintln!("{sentence}");
                Ok(ExitCode::from(DEFECT))
            }
            Some(ErrorResponse::Reason(_)) | None => Err(e.into()),
        },
        Err(StepCommandError::BeforeCall(e)) => Err(e),
    }
}

/// Returns the line that an install or an uninstall prints for the change `c`, as
/// `claude-code: wrote /a/b`.
fn format_file_change(c: &AppliedFileChange) -> String {
    let done = match c.outcome {
        FileOutcome::Written => "wrote",
        FileOutcome::Removed => "removed",
    };
    // The name of a folder can hold a line feed, and a change is one line.
    format!(
        "{}: {done} {}",
        c.agent.word(),
        escape_control_characters(&c.path)
    )
}

/// Returns the line that an install or an uninstall prints for the change `c`, as
/// `codex: wrote a setting: Lets katai choose the model of each subagent that Codex starts.`.
fn format_agent_setting_change(c: &AppliedAgentSettingChange) -> String {
    let done = match c.outcome {
        AgentSettingOutcome::Written => "wrote",
        AgentSettingOutcome::TakenBack => "took back",
    };
    // The reason can name a folder, whose name can hold a line feed.
    format!(
        "{}: {done} a setting: {}",
        c.agent.word(),
        escape_control_characters(&c.reason)
    )
}

/// Asks the owner on the terminal whether an install writes, or an uninstall takes
/// back, the settings that `lines` name. Returns `Given` without a question where
/// `lines` is empty. Where standard input is no terminal, prints the lines and how
/// to decide on them, and returns `NotAsked`. Returns `Refused` for every answer but
/// `y` and `yes`. Fails where the answer cannot be read.
fn ask_for_consent(operation: InstallOperation, lines: &[String]) -> io::Result<Consent> {
    if lines.is_empty() {
        return Ok(Consent::Given);
    }
    let list = lines.join("\n  ");
    let (state, question) = match operation {
        InstallOperation::Install => ("katai needs these settings", "Write all of them?"),
        InstallOperation::Uninstall => ("katai wrote these settings", "Take all of them back?"),
    };
    if !io::stdin().is_terminal() {
        println!(
            "{state}, and leaves them as they are, because standard input is no terminal. Run the same command in a terminal to decide on them:\n  {list}"
        );
        return Ok(Consent::NotAsked);
    }
    // The question goes to standard error, so the owner sees it also where standard
    // output goes into a file.
    eprint!("{state}:\n  {list}\n{question} [y/N] ");
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(match answer.trim().to_lowercase().as_str() {
        "y" | "yes" => Consent::Given,
        _ => Consent::Refused,
    })
}

/// Returns the git folder of the repository around the current folder, or `None`
/// where there is none. Where the read of the repository fails, it prints a warning
/// with the error and returns `None`, and the install goes on: of all the settings that
/// it writes, only the one that gives an agent access to the git folder needs the path.
/// The read fails in a worktree of a bare clone, for example, because git names no
/// main worktree there.
fn find_git_folder_for_install() -> Option<ResolvedPath> {
    match read_current_repository() {
        Ok(c) => c.map(|c| c.common_git_folder),
        Err(e) => {
            print_warnings(&[format!(
                "the install gives no access to the git folder of a repository: {e}"
            )]);
            None
        }
    }
}

/// Runs `katai install` or `katai uninstall` for `agents` with the folders that
/// `o` names, asks the owner about the settings and prints each change. At its end
/// an install says when the server has to be started. Fails where the options, the
/// variables and the account do not give the folders of katai or of an agent, as
/// `prepare_install` does, and where the owner's answer cannot be read. After it
/// printed the changes, it fails with the error of the change that failed or of
/// the write of the manifest, and with `InstallError::Conflicts` where an agent
/// has a conflict.
fn run_install(
    o: RawPathOverrides,
    agents: &[CodingAgent],
    operation: InstallOperation,
    force: bool,
) -> Result<(), Box<dyn Error>> {
    let o = path_overrides_from_options_and_variables(o)?;
    let base_folders = find_user_base_folders();
    let f = katai_paths(&o, base_folders.as_ref())?;
    let agent_folders = agents
        .iter()
        .map(|&a| Ok((a, read_agent_folders(a, &o, base_folders.as_ref())?)))
        .collect::<Result<_, FileError>>()?;
    // An install only into agents that do not keep git folders read-only runs no git,
    // so it meets none of git's errors.
    let needs_git_folder = operation == InstallOperation::Install
        && agents.iter().any(|a| a.keeps_git_folder_read_only());
    let common_git_folder = needs_git_folder.then(find_git_folder_for_install).flatten();
    let prepared = prepare_install(
        &f,
        &agent_folders,
        common_git_folder.as_ref(),
        operation,
        force,
    )?;
    let consent = ask_for_consent(operation, &prepared.consent_lines())
        .map_err(InstallError::UnreadableAnswer)?;
    let report = prepared.apply(consent);
    for c in &report.file_changes {
        println!("{}", format_file_change(c));
    }
    for c in &report.setting_changes {
        println!("{}", format_agent_setting_change(c));
    }
    if let Err(e) = report.result {
        // The command ends with the failure as its one error, so the agents in
        // conflict are named in a warning.
        if !report.conflicts.is_empty() {
            print_warnings(&[InstallError::Conflicts(report.conflicts).to_string()]);
        }
        return Err(e.into());
    }
    // A run that changed nothing says so, because an empty output looks like a
    // failed command.
    if report.file_changes.is_empty()
        && report.setting_changes.is_empty()
        && report.conflicts.is_empty()
    {
        println!("nothing changed");
    }
    // The agents without a conflict are installed, so the server is named also
    // where another agent has one.
    if operation == InstallOperation::Install
        && let Some(hint) = find_serve_hint(&f)
    {
        println!("{hint}");
    }
    if !report.conflicts.is_empty() {
        return Err(InstallError::Conflicts(report.conflicts).into());
    }
    Ok(())
}

/// Prints a warning where the agent whose session runs this command holds files
/// of another katai, or where `install.json` does not read, and one where the
/// session cannot commit in the repository around the current folder. Prints
/// nothing outside a session.
fn print_session_warnings(o: RawPathOverrides) {
    // An error is dropped here. The command reads the session and the folders
    // itself and fails with the same error, if it does not fail before that.
    if let Ok((Some(caller), f)) = read_session_and_paths(o) {
        print_warnings(find_outdated_files_warning(&f, caller.agent).as_slice());
        // Without a current folder there is no repository that the warning could name.
        if let Ok(folder) = env::current_dir() {
            print_warnings(find_git_folder_warning(caller.agent, &folder).as_slice());
        }
    }
}

/// Runs the command `c` on a work item with the folders that `o` names. Fails as the function of
/// that command does.
fn run_work_item_command(o: RawPathOverrides, c: WorkItemCommand) -> Result<(), Box<dyn Error>> {
    match c {
        WorkItemCommand::List { work_unit } => print_work_item_list(o, work_unit),
        WorkItemCommand::Start {
            work_unit,
            work_item,
            from_branch,
        } => {
            let call = StartWorkItemCall {
                work_unit_number: work_unit,
                work_item,
                from_branch,
            };
            start_work_item_and_print_task(o, &call)
        }
        WorkItemCommand::Push {
            work_unit,
            work_item,
            body_file,
            confirm,
        } => {
            let call = PushWorkItemCall {
                work_unit_number: work_unit,
                work_item,
                body_file,
                are_commits_confirmed: confirm,
            };
            push_and_print_work_item(o, call)
        }
        WorkItemCommand::SetStatus {
            work_unit,
            work_item,
            status,
            reopen,
        } => {
            let correction = StatusCorrection::WorkItem { work_item, status };
            set_status(o, work_unit, correction, reopen)
        }
    }
}

fn main() -> ExitCode {
    // For a mistake that clap finds, it prints its own lines with the usage text
    // and exits 2 by itself. It does not check the options of a step.
    // `parse_step_options` does, and a mistake there ends in one line
    // `katai: <reason>`.
    let cli = Cli::parse();
    let o = RawPathOverrides {
        home: cli.home,
        owner_settings_file: cli.config,
    };
    // An install and an uninstall change the files and the settings that the two
    // warnings are about, and the owner runs the server for every agent.
    if !matches!(
        cli.command,
        Command::Install { .. } | Command::Uninstall { .. } | Command::Serve
    ) {
        print_session_warnings(o.clone());
    }
    let succeeded = |()| ExitCode::SUCCESS;
    let done = match cli.command {
        Command::Serve => serve(o).map(succeeded),
        Command::Status => status(o).map(succeeded),
        Command::Settings(SettingsCommand::Set { assignments }) => {
            set_settings(o, assignments).map(succeeded)
        }
        Command::WorkUnit(WorkUnitCommand::List { ended, all }) => {
            list_work_units(o, ended, all).map(succeeded)
        }
        Command::WorkUnit(WorkUnitCommand::SetStatus {
            work_unit,
            status,
            reopen,
        }) => set_status(o, work_unit, build_status_correction(&status), reopen).map(succeeded),
        Command::WorkItem(c) => run_work_item_command(o, c).map(succeeded),
        Command::Check(CheckCommand::Prepare {
            work_unit,
            work_item,
            plan,
            checks,
        }) => {
            let call = PrepareChecksCall {
                work_unit_number: work_unit,
                work_item,
                selection: select_checks(plan, checks),
            };
            prepare_and_print_checks(o, &call).map(succeeded)
        }
        Command::Check(CheckCommand::SubmitAnswer { work_unit, task }) => {
            submit_answer_from_stdin(o, work_unit, &task).map(succeeded)
        }
        Command::Lint { paths, diff } => {
            run_lint(&diff.map_or(LintInput::Paths(paths), LintInput::DiffBase))
        }
        Command::Step {
            stage,
            target,
            options,
        } => step(o, stage, target, &options),
        Command::Install { agents, force } => {
            run_install(o, &agents, InstallOperation::Install, force).map(succeeded)
        }
        Command::Uninstall { agents, force } => {
            run_install(o, &agents, InstallOperation::Uninstall, force).map(succeeded)
        }
    };
    match done {
        Ok(code) => code,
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
