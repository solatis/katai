//! What `katai step` does between the command line and its output. It parses the
//! options of the step and reads the settings. It also reads the repository and
//! the pull requests, because the server runs neither `git` nor `gh` (ADR-4).
//! Then it sends the call to the server. `main.rs` prints the answer.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::adapter::CodingAgent;
use crate::checkout::find_checkout_around;
use crate::client::{
    ClientError, REQUEST_TIMEOUT, discover_server, request_step, request_work_unit_branches,
};
use crate::event::AgentSession;
use crate::files::KataiPaths;
use crate::programs::{Gh, Git, escape_control_characters};
use crate::pull_request_lookup::{
    Call, CiSettings, PullRequestLookupInput, extract_pull_request_answers,
    format_missing_pull_request_state, format_pull_request_option_error, read_repository_state,
};
use crate::repository_state::RepositoryProperty;
use crate::server::{StepRequest, WorkUnitRequestQuery};
use crate::setting_sources::{SettingSources, load_layered_settings};
use crate::stage_calls::StepResponse;
use crate::stage_registry::find_stage;
use crate::stage_settings::{CI_PROVIDER, CI_SKILL, LayeredSettings};
use crate::steps::format::WORK_UNIT_OPTION;
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// The names of the options that every command takes and that give the folders
/// of katai.
pub const HOME_OPTION: &str = "home";
pub const CONFIG_OPTION: &str = "config";

/// Why the words after the step are no options. The text is one line.
#[derive(Debug, PartialEq, Eq)]
pub enum StepArgumentError {
    /// `word` stands where an option should, and does not start with `--` and a
    /// name.
    NotAnOption {
        word: String,
    },
    MissingValue {
        option: String,
    },
    /// `--work-unit` has a value that is no number of a unit.
    InvalidWorkUnit {
        value: String,
    },
    /// `--work-unit` is given twice.
    DuplicateWorkUnit {
        value: String,
    },
    /// `--home` or `--config` stands after the first option of the step, where
    /// clap does not read it.
    MisplacedPathOption {
        option: String,
    },
}

impl fmt::Display for StepArgumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Each text was typed, so it may hold any character, and the message has
        // to stay on one line.
        let show = |text: &str| escape_control_characters(text);
        match self {
            Self::NotAnOption { word } => write!(
                f,
                "`{}` is no option of a step, which has the form `--<name>`",
                show(word)
            ),
            Self::MissingValue { option } => {
                write!(f, "the option `--{}` has no value", show(option))
            }
            Self::InvalidWorkUnit { value } => write!(
                f,
                "`--work-unit` is `{}`, and it takes the number of a unit",
                show(value)
            ),
            Self::DuplicateWorkUnit { value } => write!(
                f,
                "`--work-unit` is given twice, the second time as `{}`",
                show(value)
            ),
            Self::MisplacedPathOption { option } => write!(
                f,
                "`--{}` stands after an option of the step, and it has to stand before the first one",
                show(option)
            ),
        }
    }
}

impl Error for StepArgumentError {}

/// Parses `words`, what stands after the step on the command line, as
/// `--<name> <value>` or `--<name>=<value>`. Returns the number of the unit and
/// the other options.
#[expect(
    clippy::type_complexity,
    reason = "a name for the pair would hide that these are the unit and the options"
)]
pub fn parse_step_options(
    words: &[String],
) -> Result<(Option<u32>, Vec<(String, String)>), StepArgumentError> {
    let mut work_unit_number = None;
    let mut options = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        // `--` alone and `--=1` give no name, so neither is an option.
        let Some(text) = word
            .strip_prefix("--")
            .filter(|t| !t.is_empty() && !t.starts_with('='))
        else {
            return Err(StepArgumentError::NotAnOption { word: word.clone() });
        };
        let (name, value_in_word) = match text.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (text.to_owned(), None),
        };
        // The call would otherwise go to the server of the default folders, and
        // the stage would get an option that it does not know.
        if [HOME_OPTION, CONFIG_OPTION].contains(&name.as_str()) {
            return Err(StepArgumentError::MisplacedPathOption { option: name });
        }
        // A value may itself start with `--`. A command that katai printed only
        // quotes such a value, and the shell takes the quotes off, so we take
        // whatever word comes next as the value.
        let Some(value) = value_in_word.or_else(|| words.next().cloned()) else {
            return Err(StepArgumentError::MissingValue { option: name });
        };
        if name != WORK_UNIT_OPTION {
            options.push((name, value));
        } else if work_unit_number.is_some() {
            return Err(StepArgumentError::DuplicateWorkUnit { value });
        } else {
            let number = value
                .parse()
                .map_err(|_| StepArgumentError::InvalidWorkUnit { value })?;
            work_unit_number = Some(number);
        }
    }
    Ok((work_unit_number, options))
}

/// The command was typed outside a session of a coding agent.
#[derive(Debug)]
pub struct NoCallingSession;

impl fmt::Display for NoCallingSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a step runs only in a session of a coding agent, because a run belongs to one"
        )
    }
}

impl Error for NoCallingSession {}

/// Why a call of `katai step` gave the session nothing to go on with.
#[derive(Debug)]
pub enum StepCommandError {
    /// An option `--pull-request` is malformed, or is the second one for its
    /// work item. `text` is the finished text of
    /// `format_pull_request_option_error`, and the server never saw the call.
    InvalidPullRequestOption { text: String },
    /// The request of the call failed. Where the server answered,
    /// `ClientError::error_response` gives its refusal, the sentence of a defect
    /// or its reason.
    Call(ClientError),
    /// Something before the call failed, such as the search for the server. Its
    /// text is one line.
    BeforeCall(Box<dyn Error>),
}

/// Wraps `e`, which ended the command before its call.
fn wrap_error_before_call(e: impl Into<Box<dyn Error>>) -> StepCommandError {
    StepCommandError::BeforeCall(e.into())
}

/// Runs the call `c` of a step for the session `caller` in `folder`, and returns
/// what standard output has to say: the text of the step, and what the call changed
/// about each unit. A `start` can change two units, because the session lets go of
/// the one that it held. `f` gives the server and the owner's settings file, and
/// `read_at` is the time that the call gives for its read of the repository.
/// Where a pull request cannot be read, the text asks the session for it. Such a
/// call is not sent to the server, so it changes no unit (ADR-31).
/// Fails with `BeforeCall` where the caller is no session, the stage, the
/// repository or git is not there, a settings file cannot be read, no server
/// answers, or the server cannot give the branches of the unit. Fails with
/// `InvalidPullRequestOption` for a wrong answer on a pull request, and with
/// `Call` where the server refuses the call or the request fails.
pub fn run_step_command(
    f: &KataiPaths,
    folder: &Path,
    caller: Option<AgentSession>,
    c: Call,
    read_at: Timestamp,
) -> Result<StepResponse, StepCommandError> {
    // We collect everything that the server needs for the call and cannot read
    // itself, and then send the call.
    //
    // 1. We check what the call itself says: the session, the stage and the
    //    answers on pull requests. A mistake there needs no server.
    // 2. We find the repository around the folder and then the server.
    // 3. We load the settings, because the read of a pull request needs to know
    //    who checks it. The settings of a unit and of a work item have no source
    //    yet, so only the owner and the repository give any.
    // 4. We read the properties of the repository that the stage names for this
    //    call. For pull requests we first ask the server for the branches and the
    //    start of the unit. A call without a unit has no pull request. Where
    //    katai cannot read one, and the call has no answer that settles it, we
    //    return the request to the session here.
    // 5. We send the call without the answers on pull requests. The server prints
    //    a step again where a call repeats the last one, and a call that differs
    //    only in such an answer has to count as a repeat too (ADR-31).

    // 1. check the call
    let caller = caller.ok_or_else(|| wrap_error_before_call(NoCallingSession))?;
    let coding_agent = CodingAgent::from_word(&caller.name)
        .expect("the name of a calling session is the name of a coding agent");
    let stage = find_stage(&c.stage).map_err(wrap_error_before_call)?;
    let (answers, options) = extract_pull_request_answers(c.options.clone()).map_err(|e| {
        StepCommandError::InvalidPullRequestOption {
            text: format_pull_request_option_error(&c, &e),
        }
    })?;

    // 2. find the repository and the server
    let checkout = find_checkout_around(folder).map_err(wrap_error_before_call)?;
    let server = discover_server(f, REQUEST_TIMEOUT).map_err(wrap_error_before_call)?;

    // 3. load the settings
    let settings = load_layered_settings(SettingSources {
        coding_agent,
        owner_settings_file: f.owner_settings_file(),
        main_checkout: &checkout.main_checkout,
        work_unit_settings: LayeredSettings::default(),
        plan_file: None,
    })
    .map_err(wrap_error_before_call)?;

    // 4. read the properties of the repository
    let properties = stage.required_repository_properties(&c.target);
    let work_unit = c
        .work_unit_number
        .filter(|_| properties.contains(&RepositoryProperty::PullRequests))
        .map(|work_unit_number| {
            let q = WorkUnitRequestQuery {
                main_checkout: checkout.main_checkout.clone(),
                work_unit_number,
            };
            request_work_unit_branches(&server, &q)
        })
        .transpose()
        .map_err(wrap_error_before_call)?;
    let ci = CiSettings {
        provider: settings.resolve(&CI_PROVIDER).copied(),
        skill: settings.resolve(&CI_SKILL).cloned().flatten(),
    };
    let lookup = work_unit.as_ref().map(|u| PullRequestLookupInput {
        ci: &ci,
        // An older pull request from a branch of the same name does not belong to
        // the unit.
        opened_since: u.started_at,
        branches: &u.branches,
        answers,
    });
    let git = Git::find().map_err(wrap_error_before_call)?;
    // `gh` is looked for only where a pull request is read. Where it is missing,
    // the session is asked for the pull request, and the call does not fail.
    let repo_state =
        match read_repository_state(&git, Gh::find, &checkout, &properties, lookup, read_at) {
            Ok(repo_state) => repo_state,
            Err(unreadable) => {
                let u = work_unit.expect("only the pull requests of a unit are looked up");
                let text =
                    format_missing_pull_request_state(&c, &checkout, u.started_at, &unreadable);
                return Ok(StepResponse {
                    text,
                    work_unit_changes: Vec::new(),
                });
            }
        };

    // 5. send the call
    let request = StepRequest {
        stage: c.stage,
        target: c.target,
        work_unit_number: c.work_unit_number,
        options,
        repo_state,
        settings: settings.to_assignments(),
        capabilities: coding_agent.capabilities(),
        subagent_wait_method: coding_agent.subagent_wait_method(),
        main_checkout: checkout.main_checkout.as_path().to_path_buf(),
        working_folder: folder.to_path_buf(),
        checkout: PathBuf::from(checkout.path.as_str()),
        repository_display_name: checkout.repository_display_name().to_owned(),
    };
    request_step(&server, &request, &caller).map_err(StepCommandError::Call)
}
