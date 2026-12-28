//! The state of a pull request, in the form in which an event keeps it and with
//! who gave it (ADR-24). The types here are used by the settings and the readers
//! too, so the module reads nothing itself.

use std::fmt;

#[cfg(test)]
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use crate::typed_key::{TextSerializable, is_single_word};
use crate::word_enum::WordEnum;

/// Why a text is no name of a branch.
#[derive(Debug)]
pub struct NotABranchName {
    pub text: String,
}

impl fmt::Display for NotABranchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is no name of a branch, which is one word that does not start with `-`",
            self.text
        )
    }
}

/// The name of a branch. git decides whether a repository can have it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BranchName(String);

impl TextSerializable for BranchName {
    /// Parses `text`, or returns `None` where it is no single word or starts
    /// with `-`.
    fn parse(text: &str) -> Option<Self> {
        // A command that a step prints would take a name that starts with `-`
        // for an option.
        (is_single_word(text) && !text.starts_with('-')).then(|| Self(text.to_owned()))
    }

    fn to_text(&self) -> String {
        self.0.clone()
    }
}

impl TryFrom<String> for BranchName {
    type Error = NotABranchName;

    /// Refuses what `parse` refuses.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s).ok_or(NotABranchName { text: s })
    }
}

impl From<BranchName> for String {
    fn from(b: BranchName) -> Self {
        b.0
    }
}

/// Prints the name as its text, so that a template can name the branch.
impl fmt::Display for BranchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Why a text is no state of a pull request.
#[derive(Debug)]
pub struct NotAPullRequestState {
    pub text: String,
}

impl fmt::Display for NotAPullRequestState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is no state of a pull request, which is one of {}",
            self.text,
            PullRequestState::words().join(", ")
        )
    }
}

/// Whether a pull request is open, closed without a merge, or merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum PullRequestState {
    Open,
    Closed,
    Merged,
}

/// The words in which an event keeps the state, and in which a session writes
/// it in its answer, as `pull_request_lookup.rs` reads it.
impl WordEnum for PullRequestState {
    const ALL: &'static [Self] = &[Self::Open, Self::Closed, Self::Merged];

    fn word(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Merged => "merged",
        }
    }
}

impl TryFrom<String> for PullRequestState {
    type Error = NotAPullRequestState;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::from_word(&s).ok_or(NotAPullRequestState { text: s })
    }
}

impl From<PullRequestState> for String {
    fn from(s: PullRequestState) -> Self {
        s.word().to_owned()
    }
}

/// Why a text is no state of the checks of a pull request.
#[derive(Debug)]
pub struct NotAChecksState {
    pub text: String,
}

impl fmt::Display for NotAChecksState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is no state of the checks of a pull request, which is one of {}",
            self.text,
            ChecksState::words().join(", ")
        )
    }
}

/// How the checks of the last commit of a pull request stand together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum ChecksState {
    /// The host shows no check of the commit. GitHub says so also in the moment
    /// after a push, before a check has registered, and where the checks run on
    /// a service that does not report to it. For an open pull request, a caller
    /// asks the session for the checks where the setting `ci_provider` is
    /// `github` or `skill`, or `ci_skill` names a skill (ADR-31).
    None,
    /// A check has not ended or has not begun.
    Pending,
    Passed,
    Failed,
}

/// The words in which an event keeps the checks, and in which a session writes
/// them in its answer. The word `none` stands there between the state and the
/// base branch, as `open,none,main`. As the whole answer, `none` says that the
/// branch has no pull request.
impl WordEnum for ChecksState {
    const ALL: &'static [Self] = &[Self::None, Self::Pending, Self::Passed, Self::Failed];

    fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }
}

impl TryFrom<String> for ChecksState {
    type Error = NotAChecksState;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::from_word(&s).ok_or(NotAChecksState { text: s })
    }
}

impl From<ChecksState> for String {
    fn from(s: ChecksState) -> Self {
        s.word().to_owned()
    }
}

/// What the program decides on of a pull request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullRequest {
    pub state: PullRequestState,
    pub checks: ChecksState,
    /// The branch that the pull request targets.
    pub base_branch: BranchName,
}

/// Who said how a pull request stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum LookupSource {
    /// katai read it from the code host.
    Katai,
    /// The session handed it in, because katai's own read was not enough.
    /// `read_error` is the one line of the `PullRequestReadError` that says why.
    /// For `ChecksNotOnHost` only the checks are the session's.
    Session { read_error: String },
}

/// What is known of the pull request of a work item, and who said so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullRequestLookupResult {
    /// It is `None` where the branch has no pull request.
    pub pull_request: Option<PullRequest>,
    pub source: LookupSource,
}

/// Draws a pull request with any state and any checks.
#[cfg(test)]
pub fn drawn_pull_request() -> impl Strategy<Value = PullRequest> {
    (
        prop::sample::select(PullRequestState::ALL),
        prop::sample::select(ChecksState::ALL),
        // The name of a branch can hold the two signs that part an answer of
        // the session.
        "[a-z][a-z,=/]{0,8}",
    )
        .prop_map(|(state, checks, base)| PullRequest {
            state,
            checks,
            base_branch: BranchName::parse(&base).expect("the pattern draws a branch"),
        })
}
