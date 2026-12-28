//! Finds out about the pull requests of a unit for one call, from a read of
//! katai or from the session, the coding agent that runs katai. Where katai
//! cannot read one, the session makes the same call again with the answer
//! (ADR-31).

use std::collections::BTreeMap;

use askama::Template;

use crate::code_host::{ChecksState, PullRequest, PullRequestState};
use crate::slug::Slug;
use crate::stage_settings::BranchName;
use crate::steps::format::{
    format_call_command, format_command_section, format_placeholder, join_parts,
};
use crate::steps::{parse_work_item_pair, render_text};
use crate::typed_key::TextSerializable;
use crate::word_enum::WordEnum as _;

#[cfg(test)]
mod tests;

/// The option by which a session hands in the state of a pull request, once per
/// work item. It belongs to the command and to no step, so no stage may declare
/// an option of this name.
const PULL_REQUEST_OPTION: &str = "pull-request";

/// The answer for a branch without a pull request.
const NO_PULL_REQUEST: &str = "none";

/// A pull request or none, as a session writes it:
/// `<state>,<checks>,<base-branch>`, as `open,passed,main`, or `none`.
impl TextSerializable for Option<PullRequest> {
    /// Parses `text`, or returns `None` where it has another form. The word
    /// `none` gives `Some(None)`.
    fn parse(text: &str) -> Option<Self> {
        if text == NO_PULL_REQUEST {
            return Some(None);
        }
        // The base branch stands last, because its name can hold a comma.
        let mut parts = text.splitn(3, ',');
        Some(Some(PullRequest {
            state: PullRequestState::from_word(parts.next()?)?,
            checks: ChecksState::from_word(parts.next()?)?,
            base_branch: BranchName::parse(parts.next()?)?,
        }))
    }

    fn to_text(&self) -> String {
        self.as_ref().map_or_else(
            || NO_PULL_REQUEST.to_owned(),
            |p| {
                let (state, checks) = (p.state.word(), p.checks.word());
                format!("{state},{checks},{}", p.base_branch.to_text())
            },
        )
    }
}

/// Returns the form of an answer for `work_item`, a slug or the placeholder of
/// one, with a place for each of its three values. A session reads it in a
/// command and in the text of an error, and `parse` above reads what the
/// session writes.
fn format_answer_placeholder(work_item: &str) -> String {
    format!(
        "{work_item}={},{},{}",
        format_placeholder("state", &PullRequestState::words()),
        format_placeholder("checks", &ChecksState::words()),
        format_placeholder("base-branch", &[]),
    )
}

/// What is wrong with an option `--pull-request`. The call changed nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum PullRequestOptionError {
    /// `value` has another form than
    /// `<work-item>=<state>,<checks>,<base-branch>` or `<work-item>=none`.
    InvalidValue { value: String },
    /// `value` is the second one for `work_item`.
    DuplicateWorkItem { work_item: Slug, value: String },
}

/// A call of `katai step` as the session made it, before the command takes the
/// answers out of its options and sends it to the server.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    pub stage: &'a str,
    pub target: &'a str,
    pub work_unit_number: Option<u32>,
    /// The options of the call as the session gave them, also those with an
    /// answer.
    pub options: &'a [(String, String)],
}

/// Returns the command that makes the call `c` again, without the values of
/// `--pull-request` that `is_replaced` picks, and with a place for an answer for
/// each of `work_items`, which are slugs or the placeholder of one.
fn format_answer_command(
    c: &Call<'_>,
    is_replaced: impl Fn(&str) -> bool,
    work_items: impl Iterator<Item = String>,
) -> String {
    // The other answers stay, because the next call starts from nothing.
    let kept = c
        .options
        .iter()
        .filter(|(name, value)| name != PULL_REQUEST_OPTION || !is_replaced(value))
        .map(|(name, value)| (name.as_str(), value.as_str()));
    // The places are not quoted, because the introduction to a run says that a
    // session changes nothing inside quotes.
    let open = work_items.map(|i| {
        let answer = format_answer_placeholder(&i);
        format!("--{PULL_REQUEST_OPTION} {answer}")
    });
    format_call_command(c.stage, c.target, c.work_unit_number, kept, open)
}

/// `form` is the form of an answer with its places.
#[derive(Template)]
#[template(path = "shared/errors/invalid-pull-request-value.md")]
struct InvalidPullRequestValueTemplate<'a> {
    value: &'a str,
    form: &'a str,
}

#[derive(Template)]
#[template(path = "shared/errors/duplicate-pull-request-answer.md")]
struct DuplicatePullRequestAnswerTemplate<'a> {
    work_item: &'a str,
    value: &'a str,
}

/// Returns the text of `e` for the session, with the call `c` again below it
/// and the refused answer open.
pub fn format_pull_request_option_error(c: &Call<'_>, e: &PullRequestOptionError) -> String {
    let (text, label, command) = match e {
        PullRequestOptionError::InvalidValue { value } => {
            // The work item is a place too, because its name can be what does
            // not parse.
            let work_item = format_placeholder("work-item", &[]);
            let text = render_text(&InvalidPullRequestValueTemplate {
                value,
                form: &format_answer_placeholder(&work_item),
            });
            let command = format_answer_command(c, |v| v == value, std::iter::once(work_item));
            (text, "you have the value in this form", command)
        }
        PullRequestOptionError::DuplicateWorkItem { work_item, value } => {
            let text = render_text(&DuplicatePullRequestAnswerTemplate {
                work_item: work_item.as_str(),
                value,
            });
            // Both values go, because katai cannot tell which one is right.
            let is_of_work_item = |v: &str| {
                v.split_once('=')
                    .is_some_and(|(i, _)| i == work_item.as_str())
            };
            let open = std::iter::once(work_item.as_str().to_owned());
            let command = format_answer_command(c, is_of_work_item, open);
            (text, "you know which value is right", command)
        }
    };
    let next = format_command_section(std::iter::once((label.to_owned(), command)));
    join_parts(std::iter::once(text).chain(next))
}

/// The pull request that the session handed in for each work item that it
/// answered. The inner value is `None` where the branch has no pull request.
type PullRequestAnswers = BTreeMap<Slug, Option<PullRequest>>;

/// Takes the pull requests that the session handed in out of the options of a
/// call. Returns them by their work item, and the other options in their order,
/// which are those of the step.
pub fn extract_pull_request_answers(
    options: Vec<(String, String)>,
) -> Result<(PullRequestAnswers, Vec<(String, String)>), PullRequestOptionError> {
    let (given, of_the_step): (Vec<_>, Vec<_>) = options
        .into_iter()
        .partition(|(name, _)| name == PULL_REQUEST_OPTION);
    let mut answers = BTreeMap::new();
    for (_, value) in given {
        let Some((work_item, answer)) = parse_work_item_pair(&value) else {
            return Err(PullRequestOptionError::InvalidValue { value });
        };
        // A second value would replace the first without a word.
        if answers.contains_key(&work_item) {
            return Err(PullRequestOptionError::DuplicateWorkItem { work_item, value });
        }
        answers.insert(work_item, answer);
    }
    Ok((answers, of_the_step))
}
