//! What `katai step` does between the command line and its output. It parses the
//! options of the step and reads the settings. It also reads the repository and
//! the pull requests, because the server runs neither `git` nor `gh` (ADR-4).
//! Then it sends the call to the server. `main.rs` prints the answer.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use jiff::Timestamp;

use crate::branch_points::read_plan_headers;
use crate::client::{ClientError, request_step, request_work_item_list};
use crate::command_context::{CommandContext, CommandInput, load_command_context};
use crate::programs::{Gh, escape_control_characters};
use crate::pull_request_lookup::{
    Call, CiSettings, PullRequestLookupInput, extract_pull_request_answers,
    format_missing_pull_request_state, format_pull_request_option_error, read_repository_state,
};
use crate::repository_state::RepositoryProperty;
use crate::server::{StepRequest, WorkUnitRequestQuery};
use crate::stage_calls::StepResponse;
use crate::stage_registry::find_stage;
use crate::stage_settings::{CI_PROVIDER, CI_SKILL};
use crate::steps::format::WORK_UNIT_OPTION;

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

/// Runs the call `c` of a step for the session and in the folder of `i`, and
/// returns what standard output has to say: the text of the step, and what the call
/// changed about each unit. A `start` can change two units, because the session lets
/// go of the one that it held. `read_at` is the time that the call gives for its
/// read of the repository. Where a pull request cannot be read, the text asks the
/// session for it. Such a call is not sent to the server, so it changes no unit
/// (ADR-31).
/// Fails with `BeforeCall` where katai has no such stage, as `load_command_context`
/// does, where the server cannot give the work items of the unit, and where the plan
/// of one cannot be read. Fails with `InvalidPullRequestOption` for a wrong answer on
/// a pull request, and with `Call` where the server refuses the call or the request
/// fails.
pub fn run_step_command(
    i: &CommandInput,
    c: Call,
    read_at: Timestamp,
) -> Result<StepResponse, StepCommandError> {
    // We collect everything that the server needs for the call and cannot read
    // itself, and then send the call.
    //
    // 1. We check what the call itself says: the stage and the answers on pull
    //    requests. A mistake there needs no server.
    // 2. We load the context of the command. Its settings say who checks a pull
    //    request, which the read of one needs to know.
    // 3. We read the properties of the repository that the stage names for this
    //    call. For pull requests we first ask the server for the work items and the
    //    start of the unit, and read the branches from the plans. A call without a
    //    unit has no pull request. Where katai cannot read one, and the call has no
    //    answer that settles it, we return the request to the session here.
    // 4. We send the call without the answers on pull requests. The server prints
    //    a step again where a call repeats the last one, and a call that differs
    //    only in such an answer has to count as a repeat too (ADR-31).

    // 1. check the call
    let stage = find_stage(&c.stage).map_err(wrap_error_before_call)?;
    let (answers, options) = extract_pull_request_answers(c.options.clone()).map_err(|e| {
        StepCommandError::InvalidPullRequestOption {
            text: format_pull_request_option_error(&c, &e),
        }
    })?;

    // 2. load the context of the command
    let CommandContext {
        caller,
        repository: location,
        server,
        settings,
        git,
    } = load_command_context(i).map_err(wrap_error_before_call)?;

    // 3. read the properties of the repository
    let properties = stage.required_repository_properties(&c.target);
    let work_unit = c
        .work_unit_number
        .filter(|_| properties.contains(&RepositoryProperty::PullRequests))
        .map(|work_unit_number| {
            let q = WorkUnitRequestQuery {
                main_worktree: location.main_worktree.clone(),
                work_unit_number,
            };
            request_work_item_list(&server, &q)
        })
        .transpose()
        .map_err(wrap_error_before_call)?;
    let branches = work_unit
        .as_ref()
        .map(|u| read_plan_headers(&u.work_unit_folder, u.work_items.iter().map(|w| &w.slug)))
        .transpose()
        .map_err(wrap_error_before_call)?
        .unwrap_or_default()
        .into_iter()
        .map(|(work_item, header)| (work_item, header.branch))
        .collect();
    let ci = CiSettings {
        provider: settings.resolve(&CI_PROVIDER).copied(),
        // There is no skill where the setting is missing, and none where the owner set it
        // to `none`.
        skill: settings.resolve(&CI_SKILL).cloned().flatten(),
    };
    let lookup = work_unit.as_ref().map(|u| PullRequestLookupInput {
        ci: &ci,
        // An older pull request from a branch of the same name does not belong to
        // the unit.
        opened_since: u.work_unit_started_at,
        branches: &branches,
        answers,
    });
    // `gh` is looked for only where a pull request is read. Where it is missing,
    // the session is asked for the pull request, and the call does not fail.
    let repo_state =
        match read_repository_state(&git, Gh::find, &location, &properties, lookup, read_at) {
            Ok(repo_state) => repo_state,
            Err(unreadable) => {
                let u = work_unit.expect("only the pull requests of a unit are looked up");
                let text = format_missing_pull_request_state(
                    &c,
                    &location,
                    u.work_unit_started_at,
                    &unreadable,
                );
                return Ok(StepResponse {
                    text,
                    work_unit_changes: Vec::new(),
                });
            }
        };

    // 4. send the call
    let request = StepRequest {
        stage: c.stage,
        target: c.target,
        work_unit_number: c.work_unit_number,
        options,
        repo_state,
        settings: settings.to_assignments(),
        capabilities: caller.agent.capabilities(),
        subagent_wait_method: caller.agent.subagent_wait_method(),
        main_worktree: location.main_worktree.as_path().to_path_buf(),
        working_folder: i.folder.to_path_buf(),
        worktree: PathBuf::from(location.worktree.as_str()),
        repository_display_name: location.repository_display_name().to_owned(),
    };
    request_step(&server, &request, &caller).map_err(StepCommandError::Call)
}
