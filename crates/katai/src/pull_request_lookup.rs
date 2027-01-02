//! Finds out about the pull requests of a unit for one call, from a read of
//! katai or from the session, the coding agent that runs katai. Where katai
//! cannot read one, the call prints a request in place of its step, and the
//! session makes the same call again with the answer (ADR-31). The module also
//! reads the default branch, and puts both into the `RepositoryState` of the
//! call.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use askama::Template;
use jiff::Timestamp;

use crate::code_host::{PullRequestReadError, read_pull_request};
use crate::programs::{Gh, Git, ProgramExecutionError};
use crate::repository_location::{RemoteRepository, RepositoryLocation, read_default_branch};
use crate::repository_state::{
    BranchName, ChecksState, LookupSource, PullRequest, PullRequestLookupResult, PullRequestState,
    RepositoryProperty, RepositoryState,
};
use crate::settings::format_name_list;
use crate::slug::Slug;
use crate::stage_settings::{CI_PROVIDER, CI_SKILL, CiProvider, LayeredSettings, SkillName};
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
            // No step decides anything on the merge itself, so the session is not asked
            // for it.
            merged_at: None,
            merge_commit: None,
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
#[derive(Clone, Debug)]
pub struct Call {
    pub stage: String,
    /// `start`, or the name of a step. The stage may have no such step.
    pub target: String,
    pub work_unit_number: Option<u32>,
    /// The options of the call as the session gave them, also those with an
    /// answer.
    pub options: Vec<(String, String)>,
}

/// Returns the command that makes the call `c` again, without the values of
/// `--pull-request` that `is_replaced` picks, and with a place for an answer for
/// each of `work_items`, which are slugs or the placeholder of one.
fn format_answer_command(
    c: &Call,
    is_replaced: impl Fn(&str) -> bool,
    work_items: impl Iterator<Item = String>,
) -> String {
    // The other answers stay, because the next call starts from nothing.
    let kept = c
        .options
        .iter()
        .filter(|(name, value)| name != PULL_REQUEST_OPTION || !is_replaced(value))
        .map(|(name, value)| (name.as_str(), value.as_str()));
    // The places are not quoted, because `stages/shared/frame.md`, which a
    // session reads at the start of a run, says to change nothing inside quotes.
    let unfilled = work_items.map(|i| {
        let answer = format_answer_placeholder(&i);
        format!("--{PULL_REQUEST_OPTION} {answer}")
    });
    format_call_command(&c.stage, &c.target, c.work_unit_number, kept, unfilled)
}

/// Says whether `value`, the text of an option `--pull-request`, is for
/// `work_item`.
fn is_answer_for(value: &str, work_item: &Slug) -> bool {
    // The answer is read as plain text, because a malformed one also belongs to
    // the work item before its `=`.
    parse_work_item_pair::<String>(value).is_some_and(|(i, _)| i == *work_item)
}

/// `form` is the form of an answer with its places, and `no_pull_request` the
/// answer for a branch without a pull request.
#[derive(Template)]
#[template(path = "shared/errors/invalid-pull-request-value.md")]
struct InvalidPullRequestValueTemplate<'a> {
    value: &'a str,
    form: &'a str,
    no_pull_request: &'a str,
}

#[derive(Template)]
#[template(path = "shared/errors/duplicate-pull-request-answer.md")]
struct DuplicatePullRequestAnswerTemplate<'a> {
    work_item: &'a str,
    value: &'a str,
}

/// Returns the text that tells the session about `e`. Below it stands the
/// command that makes the call `c` again, with a place for the refused answer.
pub fn format_pull_request_option_error(c: &Call, e: &PullRequestOptionError) -> String {
    let (text, label, command) = match e {
        PullRequestOptionError::InvalidValue { value } => {
            // The work item is a place too, because its name can be what does
            // not parse.
            let work_item = format_placeholder("work-item", &[]);
            let text = render_text(&InvalidPullRequestValueTemplate {
                value,
                form: &format_answer_placeholder(&work_item),
                no_pull_request: NO_PULL_REQUEST,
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
            let asked = std::iter::once(work_item.as_str().to_owned());
            let command = format_answer_command(c, |v| is_answer_for(v, work_item), asked);
            (text, "you know which value is right", command)
        }
    };
    let next = format_command_section(std::iter::once((label.to_owned(), command)));
    join_parts(std::iter::once(text).chain(next))
}

/// Takes the pull requests that the session handed in out of the options of a
/// call. Returns them by their work item, with `None` for a branch that has no
/// pull request, and the other options in their order, which are those of the
/// step.
#[expect(
    clippy::type_complexity,
    reason = "a name for the pair would hide that these are the answers and the options"
)]
pub fn extract_pull_request_answers(
    options: Vec<(String, String)>,
) -> Result<(BTreeMap<Slug, Option<PullRequest>>, Vec<(String, String)>), PullRequestOptionError> {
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

/// The settings that say who checks the pull requests of a unit.
#[derive(Clone, Debug)]
pub struct CiSettings {
    /// The value of `ci_provider`. It is `None` where the setting is not
    /// recorded yet, as in the first call of a stage, `start`, before the stage
    /// `setup` has settled the settings.
    pub provider: Option<CiProvider>,
    /// The value of `ci_skill`, which is `None` where no skill is named.
    pub skill: Option<SkillName>,
}

impl CiSettings {
    /// Takes the two settings out of `s`.
    pub fn from_settings(s: &LayeredSettings) -> Self {
        Self {
            provider: s.resolve(&CI_PROVIDER).copied(),
            // There is no skill where the setting is missing, and none where the owner set
            // it to `none`.
            skill: s.resolve(&CI_SKILL).cloned().flatten(),
        }
    }

    /// Says whether a service or a skill checks the pull requests, so that the
    /// session has a place to look for a check that the host does not show.
    pub fn has_check_service(&self) -> bool {
        // A named skill takes the step whatever `ci_provider` says, as
        // `step_skill_key` in `stage_settings.rs` has it.
        self.skill.is_some()
            || match self.provider {
                Some(CiProvider::GitHub | CiProvider::Skill) => true,
                Some(CiProvider::LocalCommands | CiProvider::None) | None => false,
            }
    }
}

/// Decides between katai's own read of a pull request and the session's answer,
/// if there is one. Fails with the error of the read where there is neither,
/// and with `ChecksNotOnHost` where only the checks are missing.
#[expect(
    clippy::option_option,
    reason = "the outer one is a missing answer, and the inner one the answer that there is no pull request"
)]
fn resolve_pull_request(
    read: Result<Option<PullRequest>, PullRequestReadError>,
    answer: Option<Option<PullRequest>>,
    ci: &CiSettings,
) -> Result<PullRequestLookupResult, PullRequestReadError> {
    match read {
        // GitHub shows no check in the moment after a push, and the checks of a
        // skill can run where the host does not show them. The answer gives the
        // checks alone, and the state and the base stay those of the read.
        Ok(Some(p))
            if ci.has_check_service()
                && p.state == PullRequestState::Open
                && p.checks == ChecksState::None =>
        {
            let read_error = PullRequestReadError::ChecksNotOnHost;
            match answer {
                Some(Some(a)) => Ok(PullRequestLookupResult {
                    pull_request: Some(PullRequest {
                        checks: a.checks,
                        ..p
                    }),
                    source: LookupSource::Session {
                        read_error: read_error.to_string(),
                    },
                }),
                // The answer that there is no pull request is wrong, because
                // katai found one, and it says nothing of the checks.
                Some(None) | None => Err(read_error),
            }
        }
        // A read that worked wins over an answer of the session, because the
        // session can be wrong. This holds also for a read that found no pull
        // request.
        Ok(pull_request) => Ok(PullRequestLookupResult {
            pull_request,
            source: LookupSource::Katai,
        }),
        Err(read_error) => match answer {
            Some(pull_request) => Ok(PullRequestLookupResult {
                pull_request,
                source: LookupSource::Session {
                    read_error: read_error.to_string(),
                },
            }),
            None => Err(read_error),
        },
    }
}

/// A pull request of which katai could not read everything, and for which the
/// session gave no answer that settles it. With the error `ChecksNotOnHost`,
/// katai read an open pull request for which the host shows no check, so only
/// the checks are missing. The answer that there is no pull request does not
/// settle them.
#[derive(Debug)]
pub struct UnreadablePullRequest {
    pub work_item: Slug,
    pub branch: BranchName,
    pub read_error: PullRequestReadError,
}

/// What the lookup of a unit's pull requests rests on.
pub struct PullRequestLookupInput<'a> {
    /// Where it names a service or a skill that checks the pull requests, an
    /// open pull request without a check needs an answer of the session.
    /// Otherwise it is returned as it was read.
    pub ci: &'a CiSettings,
    /// The time at which the unit started.
    pub opened_since: Timestamp,
    /// The branch of each work item.
    pub branches: &'a BTreeMap<Slug, BranchName>,
    /// The answers that `extract_pull_request_answers` returns. One counts only
    /// where katai could not read the pull request or its checks.
    pub answers: BTreeMap<Slug, Option<PullRequest>>,
}

/// Finds `gh` by `find_gh` and reads the pull request of `branch`, with the other
/// parameters of `read_pull_request`. Fails as it does, and with `Gh` where there is no
/// `gh`.
pub fn find_gh_and_read_pull_request(
    find_gh: impl Fn() -> Result<Gh, ProgramExecutionError>,
    folder: &Path,
    repository: Option<&RemoteRepository>,
    branch: &BranchName,
    opened_since: Timestamp,
) -> Result<Option<PullRequest>, PullRequestReadError> {
    // A caller that needs the pull requests of several branches searches for `gh` once for
    // each. The error of the search cannot be copied, and each work item keeps one. The search
    // looks into a few folders and starts nothing.
    let gh = find_gh().map_err(PullRequestReadError::Gh)?;
    read_pull_request(&gh, folder, repository, branch, opened_since)
}

/// Returns what is known of the pull request of each work item in the branches
/// of `l`. Fails with each `UnreadablePullRequest` where there is at least one.
///
/// `find_gh` searches for `gh`, as `Gh::find` does. `folder` is the worktree,
/// and `repository` its remote repository, which is `None` where the origin
/// leads to no code host.
///
/// Asks the network at most once per work item.
pub fn resolve_pull_requests(
    find_gh: impl Fn() -> Result<Gh, ProgramExecutionError>,
    folder: &Path,
    repository: Option<&RemoteRepository>,
    l: PullRequestLookupInput<'_>,
) -> Result<BTreeMap<Slug, PullRequestLookupResult>, Vec<UnreadablePullRequest>> {
    let PullRequestLookupInput {
        ci,
        opened_since,
        branches,
        mut answers,
    } = l;
    let mut known = BTreeMap::new();
    let mut unreadable = Vec::new();
    for (work_item, branch) in branches {
        let read =
            find_gh_and_read_pull_request(&find_gh, folder, repository, branch, opened_since);
        // An answer for a work item that is not in `branches` is passed over.
        // Where its name was mistyped, the one that was meant has no answer and
        // ends up in `unreadable`.
        match resolve_pull_request(read, answers.remove(work_item), ci) {
            Ok(result) => {
                known.insert(work_item.clone(), result);
            }
            Err(read_error) => unreadable.push(UnreadablePullRequest {
                work_item: work_item.clone(),
                branch: branch.clone(),
                read_error,
            }),
        }
    }
    if unreadable.is_empty() {
        Ok(known)
    } else {
        Err(unreadable)
    }
}

/// Reads `properties` of the repository that `location` describes. Returns `None` where
/// `properties` is empty.
/// `lookup` is `None` where the call names no unit, because there is no pull
/// request yet then. `find_gh` searches for `gh`, as `Gh::find` does. `read_at`
/// is the time that the state gives for the read.
/// Fails with each pull request that katai could not read in full and that no
/// answer in `lookup` settles, because the session has to be asked for those. A
/// default branch that cannot be read is no failure here, and the state says why
/// it could not.
pub fn read_repository_state(
    git: &Git,
    find_gh: impl Fn() -> Result<Gh, ProgramExecutionError>,
    location: &RepositoryLocation,
    properties: &BTreeSet<RepositoryProperty>,
    lookup: Option<PullRequestLookupInput<'_>>,
    read_at: Timestamp,
) -> Result<Option<RepositoryState>, Vec<UnreadablePullRequest>> {
    if properties.is_empty() {
        return Ok(None);
    }
    let folder = Path::new(location.worktree.as_str());
    // The pull requests come first, because their failure ends the call, and the
    // read of the branch would be for nothing.
    let pull_requests = properties
        .contains(&RepositoryProperty::PullRequests)
        .then(|| {
            lookup.map_or_else(
                || Ok(BTreeMap::new()),
                |l| resolve_pull_requests(find_gh, folder, location.remote_repository.as_ref(), l),
            )
        })
        .transpose()?;
    let default_branch = properties
        .contains(&RepositoryProperty::DefaultBranch)
        .then(|| match read_default_branch(git, folder) {
            // git allows names that `BranchName` refuses, so the refusal is kept
            // as a failed read.
            Ok(Some(text)) => BranchName::try_from(text)
                .map(Some)
                .map_err(|e| e.to_string()),
            Ok(None) => Ok(None),
            Err(e) => Err(e.to_string()),
        });
    Ok(Some(RepositoryState {
        read_at,
        pull_requests,
        default_branch,
    }))
}

/// `repository` names the repository as a sentence of the text shows it.
/// `states` and `checks` each list the words of an answer, joined by commas, and
/// `no_pull_request` is the answer for a branch without a pull request.
#[derive(Template)]
#[template(path = "shared/missing-pull-request-state.md")]
struct MissingPullRequestStateTemplate<'a> {
    repository: &'a str,
    opened_since: Timestamp,
    unreadable: &'a [UnreadablePullRequest],
    states: &'a str,
    checks: &'a str,
    no_pull_request: &'a str,
}

/// Returns the text that asks the session for the state of each pull request in
/// `unreadable`. It ends with the command that makes the call `c` again with a
/// place for each answer. `location` gives the name of the repository. A pull
/// request that was opened before `opened_since` does not count, and the text
/// says so.
pub fn format_missing_pull_request_state(
    c: &Call,
    location: &RepositoryLocation,
    opened_since: Timestamp,
    unreadable: &[UnreadablePullRequest],
) -> String {
    let name = location.repository_display_name();
    // The session has to look the pull requests up, so it gets the host too.
    let repository = location.remote_repository.as_ref().map_or_else(
        || format!("`{name}`"),
        |r| format!("`{name}` on `{}`", r.host().as_str()),
    );
    let text = render_text(&MissingPullRequestStateTemplate {
        repository: &repository,
        opened_since,
        unreadable,
        states: &format_name_list(&PullRequestState::words()),
        checks: &format_name_list(&ChecksState::words()),
        no_pull_request: NO_PULL_REQUEST,
    });
    // The call can already hold an answer for a work item in `unreadable`. The
    // session said that there is no pull request, and katai found an open one
    // and needs its checks. That answer goes, because the next call would
    // otherwise hold two for this work item.
    let is_replaced = |v: &str| unreadable.iter().any(|u| is_answer_for(v, &u.work_item));
    let asked = unreadable.iter().map(|u| u.work_item.as_str().to_owned());
    let command = format_answer_command(c, is_replaced, asked);
    let next = format_command_section(std::iter::once((
        "you found every value".to_owned(),
        command,
    )));
    join_parts(std::iter::once(text).chain(next))
}
