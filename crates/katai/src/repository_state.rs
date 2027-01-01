//! What katai read from git and the code host for a call of `katai step`, in the
//! one form that every stage shares and that the event of a step keeps (ADR-24).
//! A stage names the properties that it needs. The events, the settings and the
//! code that reads git and the code host all use these types, so the types have
//! a module of their own, which reads nothing itself.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use jiff::Timestamp;
#[cfg(test)]
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use crate::commit_id::CommitId;
#[cfg(test)]
use crate::commit_id::drawn_commit_id;
use crate::slug::Slug;
#[cfg(test)]
use crate::slug::drawn_slug;
use crate::typed_key::{TextSerializable, is_single_word};
use crate::word_enum::{UnknownWordError, WordEnum, parse_word};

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

impl Error for NotABranchName {}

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
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "state of a pull request")
    }
}

impl From<PullRequestState> for String {
    fn from(s: PullRequestState) -> Self {
        s.word().to_owned()
    }
}

/// How the checks of the last commit of a pull request stand together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum ChecksState {
    /// The host shows no check of the commit. GitHub says so also in the moment
    /// after a push, before a check has registered, and where the checks run on
    /// a service that does not report to it. `CiSettings::has_check_service` says
    /// when the session is asked for the checks instead (ADR-31).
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
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "state of the checks of a pull request")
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
    /// When the pull request was merged. It is `None` for one that was not, and where a
    /// session handed the state in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<Timestamp>,
    /// The commit that the merge left at the head of the base branch. It is `None` where
    /// `merged_at` is, and where the host does not name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<CommitId>,
}

/// Who said how a pull request stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum LookupSource {
    /// katai read it from the code host.
    Katai,
    /// The session handed it in, because katai's own read was not enough.
    /// `read_error` is the one line of the `PullRequestReadError` that says why.
    /// It is a text, because that error can hold the error of a program, which
    /// cannot be written into an event. For `ChecksNotOnHost` only the checks are the session's.
    Session { read_error: String },
}

/// What is known of the pull request of a work item, and who said so.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullRequestLookupResult {
    /// It is `None` where the branch has no pull request, and a line then holds
    /// `null`. The attribute makes an absent key an error, which serde would
    /// otherwise read as `null`, so a damaged line does not read as a branch
    /// without a pull request.
    #[serde(deserialize_with = "Option::deserialize")]
    pub pull_request: Option<PullRequest>,
    pub source: LookupSource,
}

/// A property of the repository that a stage can ask for. `RepositoryState` has
/// a field for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RepositoryProperty {
    /// The pull request of each work item, which is a piece of the unit's work
    /// that can merge on its own.
    PullRequests,
    /// The default branch of the remote `origin`, as the clone recorded it.
    DefaultBranch,
}

/// What katai read from git and the code host for one call, and what the session
/// handed in about its pull requests. A property is `None` where nobody asked
/// for it. A property whose read failed says so and is never empty instead
/// (ADR-24).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryState {
    /// When the command began to read.
    pub read_at: Timestamp,
    /// A work item whose plan does not name its branch yet is left out. A pull
    /// request that nobody could read is never here, because the command then
    /// asks the session and sends no call (ADR-31).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_requests: Option<BTreeMap<Slug, PullRequestLookupResult>>,
    /// `Ok` holds the branch, or `None` where the clone recorded none. Where the
    /// read failed, `Err` holds the reason as one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<Result<Option<BranchName>, String>>,
}

impl RepositoryState {
    /// Returns the state with only the properties in `properties`. Returns `None`
    /// where `properties` is empty, because a stage that names no property has
    /// no state, as where a call read nothing.
    pub fn restrict_to(&self, properties: &[RepositoryProperty]) -> Option<Self> {
        let has = |p| properties.contains(&p);
        (!properties.is_empty()).then(|| Self {
            read_at: self.read_at,
            pull_requests: self
                .pull_requests
                .clone()
                .filter(|_| has(RepositoryProperty::PullRequests)),
            default_branch: self
                .default_branch
                .clone()
                .filter(|_| has(RepositoryProperty::DefaultBranch)),
        })
    }
}

/// Returns a repository state that has only the default branch `name`. A test
/// picks the first step of the stages `PlainStage` and `BrokenStage` with it,
/// because they start at the step of that name. Where `PlainStage` has no step of
/// that name, it starts at `Only`.
#[cfg(test)]
pub fn build_repository_state(name: &str) -> RepositoryState {
    RepositoryState {
        read_at: Timestamp::UNIX_EPOCH,
        pull_requests: None,
        default_branch: Some(Ok(Some(
            BranchName::parse(name).expect("a test names a branch"),
        ))),
    }
}

/// Draws a pull request with any state and any checks, as a session can hand it in.
#[cfg(test)]
pub fn drawn_pull_request() -> impl Strategy<Value = PullRequest> {
    (
        prop::sample::select(PullRequestState::ALL),
        prop::sample::select(ChecksState::ALL),
        // The name of a branch can hold a comma and an equals sign, which also
        // part an answer of the session, as in `parser=open,passed,main`.
        "[a-z][a-z,=/]{0,8}",
    )
        .prop_map(|(state, checks, base)| PullRequest {
            state,
            checks,
            base_branch: BranchName::parse(&base).expect("the pattern draws a branch"),
            merged_at: None,
            merge_commit: None,
        })
}

/// Draws a repository state. Each property can be missing, and the default
/// branch can be a failed read.
#[cfg(test)]
pub fn drawn_repository_state() -> impl Strategy<Value = RepositoryState> {
    let source = prop_oneof![
        Just(LookupSource::Katai),
        ".{0,8}".prop_map(|read_error| LookupSource::Session { read_error }),
    ];
    // The fields of the merge are drawn for a pull request of any state, because an event
    // keeps them in the same way for each.
    let merge = (
        prop::option::of(crate::event::tests::a_time()),
        prop::option::of(drawn_commit_id()),
    );
    let pull_request =
        (drawn_pull_request(), merge).prop_map(|(p, (merged_at, merge_commit))| PullRequest {
            merged_at,
            merge_commit,
            ..p
        });
    let lookup = (prop::option::of(pull_request), source).prop_map(|(pull_request, source)| {
        PullRequestLookupResult {
            pull_request,
            source,
        }
    });
    // No answer of the session holds the default branch, so its name needs no
    // comma and no equals sign.
    let branch =
        "[a-z][a-z/]{0,8}".prop_map(|b| BranchName::parse(&b).expect("the pattern draws a branch"));
    let default_branch = prop_oneof![
        prop::option::of(branch).prop_map(Ok),
        ".{0,8}".prop_map(Err),
    ];
    (
        crate::event::tests::a_time(),
        prop::option::of(prop::collection::btree_map(drawn_slug(), lookup, 0..=3)),
        prop::option::of(default_branch),
    )
        .prop_map(|(read_at, pull_requests, default_branch)| RepositoryState {
            read_at,
            pull_requests,
            default_branch,
        })
        // The strategies of the events hold this one by value, and without the
        // box a test that draws any event overflows its stack.
        .boxed()
}
