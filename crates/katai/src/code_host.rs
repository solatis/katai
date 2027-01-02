//! Reads the state of a pull request from the code host of a repository, which
//! is a service such as GitHub, and opens and changes a pull request there.
//! GitHub is the one host that katai can use, through `gh`. For every other host
//! the read fails with a reason. A caller can then ask the session, which is the
//! coding agent that runs katai (ADR-31).

use std::error::Error;
use std::fmt;
use std::path::Path;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, de};

use crate::commit_id::CommitId;
use crate::programs::{Gh, ProgramExecutionError, escape_control_characters};
use crate::repository_location::RemoteRepository;
use crate::repository_state::{BranchName, ChecksState, PullRequest, PullRequestState};
use crate::typed_key::TextSerializable as _;
use crate::url_host::UrlHost;

#[cfg(test)]
mod tests;

/// Why katai could not read a pull request, or, for `ChecksNotOnHost`, its
/// checks alone. The text of each case is one line for a person.
#[derive(Debug)]
pub enum PullRequestReadError {
    /// The worktree has no remote `origin`, or its URL leads to no code host or
    /// is one that katai cannot read.
    NoRemoteRepository,
    /// The settings of `gh` hold no login for the host, as for a host that is
    /// not GitHub. A login that is only in the variable `GH_ENTERPRISE_TOKEN`
    /// does not count. The text ends with the reason in `source`, because a
    /// damaged settings file of `gh` ends the same way.
    NoLogin {
        host: String,
        source: Box<ProgramExecutionError>,
    },
    /// The repository is a fork, so the pull request is usually on the
    /// repository that this one was forked from.
    OriginIsFork { full_name: String },
    /// The branch has pull requests that were opened at `opened_since` or later,
    /// and each of them is from a fork, the owner's own or a stranger's. This is
    /// also the error where the repository has one of its own that stands behind
    /// 100 newer ones from forks, because the read gets only 100.
    OnlyForkPullRequests {
        full_name: String,
        branch: BranchName,
    },
    /// The run of `gh` failed, or the caller of `read_pull_request` did not
    /// find `gh`.
    Gh(ProgramExecutionError),
    /// `gh` succeeded and printed something that katai cannot read. `source`
    /// says where in `output`. The text of the error leaves `output` out,
    /// because an answer of GitHub is too long for one line.
    UnexpectedOutput {
        #[expect(dead_code, reason = "only the debug form of the error shows it")]
        output: String,
        source: serde_json::Error,
    },
    /// The host shows no check of the open pull request, although the settings
    /// `ci_provider` and `ci_skill` name a service or a skill that checks it.
    /// The check may not have started yet, it may run where the host does not
    /// show it, or none may come for this pull request. katai cannot tell these
    /// apart, so the session has to look. `resolve_pull_request` in
    /// `pull_request_lookup.rs` gives this error, and no read here does.
    ChecksNotOnHost,
}

impl fmt::Display for PullRequestReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The text of an error of `gh` holds the whole query, and its `reason`
        // leaves it out.
        let text = match self {
            Self::NoRemoteRepository => {
                "the remote `origin` names no repository on a code host".to_owned()
            }
            Self::NoLogin { host, source } => {
                format!("gh gave no login for {host}: {}", source.reason())
            }
            Self::OriginIsFork { full_name } => format!(
                "{full_name} is a fork, and its pull requests are usually on the repository that it was forked from"
            ),
            Self::OnlyForkPullRequests { full_name, branch } => format!(
                "each recent pull request of a branch {} on {full_name} is from a fork",
                branch.to_text()
            ),
            Self::Gh(e) => format!("gh gave no answer: {}", e.reason()),
            Self::UnexpectedOutput { source, .. } => {
                format!("cannot read the answer of gh: {source}")
            }
            Self::ChecksNotOnHost => {
                "the pull request is open, and its host shows no check of it".to_owned()
            }
        };
        f.write_str(&escape_control_characters(&text))
    }
}

impl Error for PullRequestReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NoLogin { source, .. } => Some(source.as_ref()),
            Self::Gh(source) => Some(source),
            Self::UnexpectedOutput { source, .. } => Some(source),
            Self::NoRemoteRepository
            | Self::OriginIsFork { .. }
            | Self::OnlyForkPullRequests { .. }
            | Self::ChecksNotOnHost => None,
        }
    }
}

/// Reads GitHub's word for the state of a pull request, which is katai's own word
/// in capitals.
fn deserialize_pull_request_state<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<PullRequestState, D::Error> {
    let text = String::deserialize(d)?;
    PullRequestState::try_from(text.to_ascii_lowercase()).map_err(de::Error::custom)
}

// GitHub's answer to `PULL_REQUESTS_QUERY`. The fields have GitHub's names.

#[derive(Deserialize)]
struct Answer {
    data: AnswerData,
}

#[derive(Deserialize)]
struct AnswerData {
    repository: AnswerRepository,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerRepository {
    is_fork: bool,
    pull_requests: AnswerPullRequests,
}

#[derive(Deserialize)]
struct AnswerPullRequests {
    nodes: Vec<AnswerPullRequest>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerPullRequest {
    #[serde(deserialize_with = "deserialize_pull_request_state")]
    state: PullRequestState,
    created_at: Timestamp,
    /// Whether the pull request is from a fork.
    is_cross_repository: bool,
    base_ref_name: BranchName,
    /// GitHub gives `null` where the commit has no check. The attribute makes an
    /// absent key an error, which serde would otherwise read as `null`. A query
    /// that no longer asks for the checks would then read as "no check".
    #[serde(deserialize_with = "Option::deserialize")]
    status_check_rollup: Option<StatusCheckRollup>,
    /// GitHub gives `null` here and in the next field where the pull request was not
    /// merged. The attribute is there for the same reason.
    #[serde(deserialize_with = "Option::deserialize")]
    merged_at: Option<Timestamp>,
    #[serde(deserialize_with = "Option::deserialize")]
    merge_commit: Option<MergeCommit>,
}

#[derive(Deserialize)]
struct MergeCommit {
    oid: CommitId,
}

/// GitHub's one state for all checks of a commit.
#[derive(Deserialize)]
struct StatusCheckRollup {
    state: StatusState,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum StatusState {
    Error,
    Expected,
    Failure,
    Pending,
    Success,
}

/// Turns GitHub's word for the checks of a commit into its state.
fn convert_rollup_state(rollup: Option<StatusState>) -> ChecksState {
    match rollup {
        None => ChecksState::None,
        // `EXPECTED` says that GitHub waits for a required check that has not
        // begun.
        Some(StatusState::Expected | StatusState::Pending) => ChecksState::Pending,
        Some(StatusState::Success) => ChecksState::Passed,
        // A check that could not run has not passed.
        Some(StatusState::Error | StatusState::Failure) => ChecksState::Failed,
    }
}

/// Reads the answer to `PULL_REQUESTS_QUERY` for the branch `branch` of the
/// repository `full_name`. Of the pull requests of the repository's own branch
/// that were opened at `opened_since` or later, it returns the open one, or
/// else the newest, or none where there is none. Fails with `OriginIsFork`,
/// `OnlyForkPullRequests` and `UnexpectedOutput`.
fn parse_pull_request_of_branch(
    full_name: &str,
    branch: &BranchName,
    opened_since: Timestamp,
    output: &[u8],
) -> Result<Option<PullRequest>, PullRequestReadError> {
    // We take away what cannot be the pull request of the branch, and choose
    // from the rest.
    //
    // 1. We read the answer.
    // 2. We refuse a fork. Its pull requests are usually on its parent, so
    //    neither "none" nor an old one inside the fork is an answer.
    // 3. We drop the older pull requests. A branch name can have been used
    //    before, and the state of that earlier pull request would pass for that
    //    of the new work. This comes before step 4, so that an older one from a
    //    fork gives "none" and no error.
    // 4. We drop those from forks. Anyone can open one from a branch of this
    //    name, and its state would pass for that of the owner's work. The owner
    //    can also push to a fork of their own, so where only such ones are left,
    //    "none" would be wrong too.
    // 5. We choose the open one, because an older pull request can be opened
    //    again after a newer one was closed. Where none is open, we take the
    //    first, which is the newest, because `PULL_REQUESTS_QUERY` asks for that
    //    order.

    // 1. We read the answer.
    let answer: Answer = serde_json::from_slice(output).map_err(|source| {
        PullRequestReadError::UnexpectedOutput {
            output: String::from_utf8_lossy(output).into_owned(),
            source,
        }
    })?;
    let repository = answer.data.repository;

    // 2. We refuse a fork.
    if repository.is_fork {
        return Err(PullRequestReadError::OriginIsFork {
            full_name: full_name.to_owned(),
        });
    }

    // 3. We drop the older pull requests.
    let mut recent = repository.pull_requests.nodes;
    recent.retain(|p| p.created_at >= opened_since);
    if recent.is_empty() {
        return Ok(None);
    }

    // 4. We drop those from forks.
    let mut own = recent;
    own.retain(|p| !p.is_cross_repository);
    if own.is_empty() {
        return Err(PullRequestReadError::OnlyForkPullRequests {
            full_name: full_name.to_owned(),
            branch: branch.clone(),
        });
    }

    // 5. We choose the open one.
    let position = own
        .iter()
        .position(|p| p.state == PullRequestState::Open)
        .unwrap_or(0);
    let counted = own.swap_remove(position);
    Ok(Some(PullRequest {
        state: counted.state,
        checks: convert_rollup_state(counted.status_check_rollup.map(|r| r.state)),
        base_branch: counted.base_ref_name,
        merged_at: counted.merged_at,
        merge_commit: counted.merge_commit.map(|c| c.oid),
    }))
}

/// Checks that `gh` can be asked about `host`: it is github.com, or `gh` has a
/// login for it. Fails with `NoLogin`, and with `Gh` where the run did not come
/// to an answer.
fn check_login(gh: &Gh, folder: &Path, host: &UrlHost) -> Result<(), PullRequestReadError> {
    // The login for github.com can be in a variable such as `GH_TOKEN`, which
    // the settings of `gh` do not show, so we let the query itself find out.
    if host.as_str() == "github.com" {
        return Ok(());
    }
    // This reads the settings of `gh` without a network. Without this check,
    // `gh` would send the query, and the token of `GH_ENTERPRISE_TOKEN`, to any
    // host that an origin names.
    match gh.run(folder, &["config", "get", "-h", host.as_str(), "user"]) {
        Ok(_) => Ok(()),
        // Only in this case did `gh` run and give no login. It ends the same way
        // for a damaged settings file, so the error keeps the reason of `gh`.
        Err(source @ ProgramExecutionError::UnsuccessfulExit { .. }) => {
            Err(PullRequestReadError::NoLogin {
                host: host.as_str().to_owned(),
                source: Box::new(source),
            })
        }
        Err(e) => Err(PullRequestReadError::Gh(e)),
    }
}

/// The query for the pull requests of one branch, the newest first.
/// `statusCheckRollup` is one state for all checks of the last commit.
// 100 is the most that GitHub gives at once.
const PULL_REQUESTS_QUERY: &str = "query($owner:String!,$name:String!,$branch:String!){\
    repository(owner:$owner,name:$name){isFork \
    pullRequests(headRefName:$branch,first:100,orderBy:{field:CREATED_AT,direction:DESC}){\
    nodes{state createdAt isCrossRepository baseRefName statusCheckRollup{state} \
    mergedAt mergeCommit{oid}}}}}";

/// Reads the pull request of the branch `branch` of `repository`, or none where
/// the branch has none that was opened at `opened_since` or later. A caller
/// passes the time at which the unit, the piece of work that the branch belongs
/// to, started. An older pull request belongs to earlier work under the same
/// branch name. Where the branch has several, it returns the open one, or the
/// newest where none is open. The read gets only the 100 newest of a branch
/// name, those from forks among them, so it misses an open one behind these.
///
/// Fails where "none" could be wrong, as for a fork, and where katai cannot ask.
/// `repository` is `None` where the worktree has no remote repository. That is
/// an error too, so that a caller has one reason to show in each case.
///
/// `folder` is the folder that `gh` runs in, and it does not change the answer.
/// Asks the network and waits as long as `gh` does (ADR-2).
pub fn read_pull_request(
    gh: &Gh,
    folder: &Path,
    repository: Option<&RemoteRepository>,
    branch: &BranchName,
    opened_since: Timestamp,
) -> Result<Option<PullRequest>, PullRequestReadError> {
    let repository = repository.ok_or(PullRequestReadError::NoRemoteRepository)?;
    let host = repository.host();
    check_login(gh, folder, host)?;

    // GitHub's names have two parts. For a name of another form GitHub itself
    // answers that it has no such repository.
    let full_name = repository.full_name();
    let (owner, name) = full_name.split_once('/').unwrap_or((full_name, ""));
    let arguments = [
        "api",
        "graphql",
        // Without it `gh` asks the host that `GH_HOST` names.
        "--hostname",
        host.as_str(),
        // `-f` sends each value as text. `-F` would read a branch named `@notes`
        // as a file.
        "-f",
        &format!("query={PULL_REQUESTS_QUERY}"),
        "-f",
        &format!("owner={owner}"),
        "-f",
        &format!("name={name}"),
        "-f",
        &format!("branch={}", branch.to_text()),
    ];
    let output = gh
        .run(folder, &arguments)
        .map_err(PullRequestReadError::Gh)?;
    parse_pull_request_of_branch(full_name, branch, opened_since, &output)
}

/// Runs `gh pr` with `arguments` for `repository`, and returns what it printed on standard
/// output, without the line end. `folder` is the folder that `gh` runs in, and it does not
/// change what happens.
fn run_gh_pr(
    gh: &Gh,
    folder: &Path,
    repository: &RemoteRepository,
    arguments: &[&str],
) -> Result<String, ProgramExecutionError> {
    // Without the host `gh` asks the one that `GH_HOST` names.
    let full = format!("{}/{}", repository.host().as_str(), repository.full_name());
    let all = [&["pr"], arguments, &["-R", &full]].concat();
    let output = gh.run(folder, &all)?;
    Ok(String::from_utf8_lossy(&output).trim_end().to_owned())
}

/// What a new pull request gets.
pub struct NewPullRequest<'a> {
    pub branch: &'a BranchName,
    pub base: &'a BranchName,
    pub title: &'a str,
    /// The file with its text, by its full path. Without one the pull request has no text.
    pub body_file: Option<&'a Path>,
}

/// A pull request that was opened.
pub struct OpenedPullRequest {
    pub url: String,
    /// `false` where the host refused a draft with the words of `DRAFTS_NOT_SUPPORTED`.
    pub is_draft: bool,
}

/// The words in the answer to a draft by which katai knows a host without drafts, in lower case.
/// No such host was at hand, so no run has shown these words (ADR-42).
const DRAFTS_NOT_SUPPORTED: &str = "draft pull requests are not supported";

/// Opens a draft pull request. On a host without drafts it opens an ordinary one. It asks no
/// reviewer. It fails where the branch has an open pull request and where `gh` has no login for
/// the host. The caller rules out both, because it reads the pull request of the branch first.
pub fn open_pull_request(
    gh: &Gh,
    folder: &Path,
    repository: &RemoteRepository,
    p: &NewPullRequest,
) -> Result<OpenedPullRequest, ProgramExecutionError> {
    let (branch, base) = (p.branch.to_text(), p.base.to_text());
    let body_file = p.body_file.map(|f| f.to_string_lossy());
    // Without a text `gh` would ask for one, and it fails where it cannot ask.
    let body = body_file
        .as_ref()
        .map_or(["--body", ""], |f| ["--body-file", f]);
    let create = ["create", "--head", &branch, "--base", &base];
    let ordinary = [&create[..], &["--title", p.title], &body].concat();
    let draft = [&ordinary[..], &["--draft"]].concat();
    match run_gh_pr(gh, folder, repository, &draft) {
        Ok(url) => Ok(OpenedPullRequest {
            url,
            is_draft: true,
        }),
        // `gh` has one exit status for every failure, so only the words of the host tell this
        // one apart.
        Err(ProgramExecutionError::UnsuccessfulExit { stderr, .. })
            if stderr.to_lowercase().contains(DRAFTS_NOT_SUPPORTED) =>
        {
            let url = run_gh_pr(gh, folder, repository, &ordinary)?;
            Ok(OpenedPullRequest {
                url,
                is_draft: false,
            })
        }
        Err(e) => Err(e),
    }
}

/// Says whether `gh` takes the name of `branch` for the number of a pull request where it
/// looks for the pull request of a branch. It would then find the one of another branch.
pub fn is_pull_request_number(branch: &BranchName) -> bool {
    let name = branch.to_text();
    name.strip_prefix('#')
        .unwrap_or(&name)
        .parse::<u64>()
        .is_ok()
}

/// Gives the open pull request of `branch` the base `base` and the text in `body_file`, each
/// where it is given, and returns its URL. `is_pull_request_number` has to be false for `branch`.
pub fn update_pull_request(
    gh: &Gh,
    folder: &Path,
    repository: &RemoteRepository,
    branch: &BranchName,
    base: Option<&BranchName>,
    body_file: Option<&Path>,
) -> Result<String, ProgramExecutionError> {
    let (branch, base) = (branch.to_text(), base.map(BranchName::to_text));
    let body_file = body_file.map(|f| f.to_string_lossy());
    let mut arguments = vec!["edit", &branch];
    arguments.extend(base.iter().flat_map(|b| ["--base", b]));
    arguments.extend(body_file.iter().flat_map(|f| ["--body-file", f]));
    run_gh_pr(gh, folder, repository, &arguments)
}

/// Returns the URL of the open pull request of `branch`. The caller has read that there is one.
/// `is_pull_request_number` has to be false for `branch`.
pub fn read_pull_request_url(
    gh: &Gh,
    folder: &Path,
    repository: &RemoteRepository,
    branch: &BranchName,
) -> Result<String, ProgramExecutionError> {
    let arguments = ["view", &branch.to_text(), "--json", "url", "--jq", ".url"];
    run_gh_pr(gh, folder, repository, &arguments)
}
