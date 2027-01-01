//! The tests of the reader of pull requests. One asks the real GitHub through
//! the real `gh`. The drawn ones read made answers, because GitHub gives a
//! failed or a running check, or a pull request from a fork with the name of a
//! branch, only where somebody makes one.

use super::*;
use crate::commit_id::drawn_commit_id;
use crate::programs::Git;
use crate::repository_location::read_repository_location;
use crate::repository_location::tests::{make_repository, run_git};
use proptest::prelude::*;
use proptest::sample::Index;
use serde_json::{Value, json};

fn branch_name(text: &str) -> BranchName {
    BranchName::parse(text).unwrap()
}

/// What a row of the table of reads expects. For a pull request these are its state, its base,
/// and the time and the commit of its merge. For a failure it is a function that says whether
/// the error is the right case.
type ExpectedRead = Result<
    Option<(
        PullRequestState,
        &'static str,
        Option<(&'static str, &'static str)>,
    )>,
    fn(&PullRequestReadError) -> bool,
>;

/// Checks that the text of `e`, the error of the row `name`, is one line. Where `gh` ran, the
/// text has to end with its reason and leave the query out.
fn check_reason(name: &str, e: &PullRequestReadError) {
    let text = e.to_string();
    assert_eq!(text.lines().count(), 1, "{name}: got {text}");
    if let PullRequestReadError::NoLogin { source, .. } = e {
        assert!(text.ends_with(&source.reason()), "{name}: got {text}");
    }
    if let PullRequestReadError::Gh(source) = e {
        assert!(text.ends_with(&source.reason()), "{name}: got {text}");
        assert!(!text.contains("graphql"), "{name}: got {text}");
    }
}

#[test]
fn a_pull_request_on_github_is_read_and_each_failure_keeps_its_reason() {
    let katai = Some("https://github.com/solatis/katai.git");
    // Each row has the URL of the remote `origin`, the branch, the time since
    // which a pull request counts, and what the read gives. No row compares the
    // checks, because GitHub removes their data in time.
    let rows: [(&str, Option<&str>, &str, &str, ExpectedRead); 7] = [
        (
            // The branch has an older pull request that is closed, so a query in
            // the wrong order fails here.
            "a merged one after a closed one",
            katai,
            "released-checks",
            "2026-12-26T00:00:00Z",
            Ok(Some((
                PullRequestState::Merged,
                "master",
                Some((
                    "2026-12-26T04:41:32Z",
                    "fe858e0ea3573042240b85cdc13e0d218fa475ef",
                )),
            ))),
        ),
        (
            "both opened before the time",
            katai,
            "released-checks",
            "2026-12-27T00:00:00Z",
            Ok(None),
        ),
        (
            "a closed one",
            katai,
            "record-leftovers",
            "1970-01-01T00:00:00Z",
            Ok(Some((PullRequestState::Closed, "master", None))),
        ),
        (
            // The option `-F` of `gh` would take this name for that of a file
            // and read it. The read uses `-f`, which does not.
            "a branch that nobody made",
            katai,
            "@a-branch-that-nobody-made",
            "1970-01-01T00:00:00Z",
            Ok(None),
        ),
        (
            "a repository that is not there",
            Some("https://github.com/solatis/a-repository-that-nobody-made"),
            "released-checks",
            "1970-01-01T00:00:00Z",
            Err(|e| matches!(e, PullRequestReadError::Gh(_))),
        ),
        (
            "a host without a login",
            Some("https://host.invalid/solatis/katai"),
            "released-checks",
            "1970-01-01T00:00:00Z",
            Err(
                |e| matches!(e, PullRequestReadError::NoLogin { host, .. } if host == "host.invalid"),
            ),
        ),
        (
            "no remote",
            None,
            "released-checks",
            "1970-01-01T00:00:00Z",
            Err(|e| matches!(e, PullRequestReadError::NoRemoteRepository)),
        ),
    ];

    let git = Git::find().unwrap();
    let gh = Gh::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for (i, (name, url, branch, since, expected)) in rows.into_iter().enumerate() {
        let folder = tmp.path().join(i.to_string());
        make_repository(&git, &folder);
        if let Some(url) = url {
            run_git(&git, &folder, &["remote", "add", "origin", url]);
        }
        let location = read_repository_location(&git, &folder).unwrap().unwrap();
        let read = read_pull_request(
            &gh,
            &folder,
            location.remote_repository.as_ref(),
            &branch_name(branch),
            since.parse().unwrap(),
        );
        match (read, expected) {
            (Ok(got), Ok(expected)) => assert_eq!(
                got.map(|p| (p.state, p.base_branch, p.merged_at.zip(p.merge_commit))),
                expected.map(|(state, base, merge)| {
                    let merge = merge.map(|(at, commit)| {
                        let commit = CommitId::try_from(commit.to_owned()).unwrap();
                        (at.parse().unwrap(), commit)
                    });
                    (state, branch_name(base), merge)
                }),
                "{name}"
            ),
            (Err(e), Err(is_expected)) => {
                assert!(is_expected(&e), "{name}: got {e:?}");
                check_reason(name, &e);
            }
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }
}

/// The words of GitHub for the checks of a commit, each with its state.
const CHECKS: &[(Option<&str>, ChecksState)] = &[
    (None, ChecksState::None),
    (Some("EXPECTED"), ChecksState::Pending),
    (Some("PENDING"), ChecksState::Pending),
    (Some("SUCCESS"), ChecksState::Passed),
    (Some("ERROR"), ChecksState::Failed),
    (Some("FAILURE"), ChecksState::Failed),
];

/// A pull request of a made answer.
#[derive(Clone, Debug)]
struct DrawnPullRequest {
    state: PullRequestState,
    checks: (Option<&'static str>, ChecksState),
    base: String,
    is_from_fork: bool,
    /// The time and the commit of the merge, for one that is merged.
    merge: Option<(Timestamp, CommitId)>,
}

/// Draws a pull request with one of `states`, from a fork or not as
/// `is_from_fork` draws.
fn drawn_pull_request(
    states: &'static [PullRequestState],
    is_from_fork: impl Strategy<Value = bool>,
) -> impl Strategy<Value = DrawnPullRequest> {
    (
        prop::sample::select(states),
        prop::sample::select(CHECKS),
        "[a-z]{1,8}",
        is_from_fork,
        (crate::event::tests::a_time(), drawn_commit_id()),
    )
        .prop_map(
            |(state, checks, base, is_from_fork, merge)| DrawnPullRequest {
                state,
                checks,
                base,
                is_from_fork,
                merge: (state == PullRequestState::Merged).then_some(merge),
            },
        )
}

const ANY_STATE: &[PullRequestState] = &[
    PullRequestState::Open,
    PullRequestState::Closed,
    PullRequestState::Merged,
];
const NOT_OPEN: &[PullRequestState] = &[PullRequestState::Closed, PullRequestState::Merged];

/// Draws up to three pull requests of any kind.
fn drawn_any() -> impl Strategy<Value = Vec<DrawnPullRequest>> {
    prop::collection::vec(drawn_pull_request(ANY_STATE, any::<bool>()), 0..=3)
}

/// Draws up to three pull requests, of which none is an open one of the
/// repository's own branch.
fn drawn_without_own_open() -> impl Strategy<Value = Vec<DrawnPullRequest>> {
    let one = prop_oneof![
        drawn_pull_request(ANY_STATE, Just(true)),
        drawn_pull_request(NOT_OPEN, Just(false)),
    ];
    prop::collection::vec(one, 0..=3)
}

#[derive(Clone, Debug)]
enum ExpectedAnswer {
    OriginIsFork,
    OnlyForkPullRequests,
    NoPullRequest,
    Counts(DrawnPullRequest),
}

/// Draws the expected result first, and then the pull requests of an answer that
/// gives it, the newest first. The test opens each of them at `SINCE` or later.
fn drawn_answer() -> impl Strategy<Value = (ExpectedAnswer, Vec<DrawnPullRequest>)> {
    let join = |(before, counted, after): (Vec<_>, DrawnPullRequest, Vec<_>)| {
        let all = [before, vec![counted.clone()], after].concat();
        (ExpectedAnswer::Counts(counted), all)
    };
    // The last two cases are drawn more often, because only in them the order of
    // the list decides.
    prop_oneof![
        1 => drawn_any().prop_map(|all| (ExpectedAnswer::OriginIsFork, all)),
        1 => prop::collection::vec(drawn_pull_request(ANY_STATE, Just(true)), 1..=3)
            .prop_map(|all| (ExpectedAnswer::OnlyForkPullRequests, all)),
        1 => Just((ExpectedAnswer::NoPullRequest, Vec::new())),
        // An open one of the own branch counts wherever it stands, unless
        // another open one of the own branch is newer.
        3 => (
            drawn_without_own_open(),
            drawn_pull_request(&[PullRequestState::Open], Just(false)),
            drawn_any(),
        )
            .prop_map(join),
        // One of the own branch that is not open counts where only those from
        // forks are newer and no open one of the own branch is older.
        3 => (
            prop::collection::vec(drawn_pull_request(ANY_STATE, Just(true)), 0..=3),
            drawn_pull_request(NOT_OPEN, Just(false)),
            drawn_without_own_open(),
        )
            .prop_map(join),
    ]
}

/// Writes the answer of GitHub that lists `pull_requests` in their order. Each
/// is one second older than the one before it, and the first was opened at
/// `newest`, in seconds since 1970.
fn write_answer(is_fork: bool, newest: i64, pull_requests: &[DrawnPullRequest]) -> Value {
    let nodes: Vec<Value> = pull_requests
        .iter()
        .zip(0..)
        .map(|(p, age)| {
            json!({
                "state": match p.state {
                    PullRequestState::Open => "OPEN",
                    PullRequestState::Closed => "CLOSED",
                    PullRequestState::Merged => "MERGED",
                },
                "createdAt": Timestamp::from_second(newest - age).unwrap().to_string(),
                "isCrossRepository": p.is_from_fork,
                "baseRefName": p.base,
                "statusCheckRollup": p.checks.0.map(|word| json!({ "state": word })),
                "mergedAt": p.merge.as_ref().map(|(at, _)| at.to_string()),
                "mergeCommit": p.merge.as_ref().map(|(_, c)| json!({ "oid": c.as_str() })),
            })
        })
        .collect();
    json!({ "data": { "repository": { "isFork": is_fork, "pullRequests": { "nodes": nodes } } } })
}

/// The time since which a pull request counts in the drawn tests, in seconds
/// since 1970. Any other time would do as well.
const SINCE: i64 = 1_798_000_000;

/// Parses an answer for the branch `feed` of `octocat/hello-world`, with
/// `SINCE` as the time since which a pull request counts.
fn parse_answer(answer: &Value) -> Result<Option<PullRequest>, PullRequestReadError> {
    parse_pull_request_of_branch(
        "octocat/hello-world",
        &branch_name("feed"),
        Timestamp::from_second(SINCE).unwrap(),
        answer.to_string().as_bytes(),
    )
}

/// Lists the JSON pointer of each key of each object in `value`, which stands
/// at the pointer `at`.
fn list_keys(value: &Value, at: &str) -> Vec<String> {
    let below = |name: &str, v: &Value| list_keys(v, &format!("{at}/{name}"));
    match value {
        Value::Object(fields) => fields
            .iter()
            .flat_map(|(name, v)| [vec![format!("{at}/{name}")], below(name, v)].concat())
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .flat_map(|(i, v)| below(&i.to_string(), v))
            .collect(),
        _ => Vec::new(),
    }
}

proptest! {
    #[test]
    fn the_open_or_else_the_newest_pull_request_of_the_own_branch_counts(
        (expected, recent) in drawn_answer(),
        older in drawn_any(),
    ) {
        // The last of `recent` was opened at `SINCE` itself, and the first of
        // `older` a second before, so none of `older` changes the result.
        let newest = SINCE + i64::try_from(recent.len()).unwrap() - 1;
        let is_fork = matches!(expected, ExpectedAnswer::OriginIsFork);
        let answer = write_answer(is_fork, newest, &[recent, older].concat());

        match (parse_answer(&answer), expected) {
            (Err(PullRequestReadError::OriginIsFork { full_name }), ExpectedAnswer::OriginIsFork) => {
                prop_assert_eq!(full_name, "octocat/hello-world");
            }
            (
                Err(PullRequestReadError::OnlyForkPullRequests { full_name, branch }),
                ExpectedAnswer::OnlyForkPullRequests,
            ) => {
                prop_assert_eq!(full_name, "octocat/hello-world");
                prop_assert_eq!(branch, branch_name("feed"));
            }
            (Ok(None), ExpectedAnswer::NoPullRequest) => {}
            (Ok(Some(got)), ExpectedAnswer::Counts(p)) => {
                let (merged_at, merge_commit) = p.merge.unzip();
                let expected = PullRequest {
                    state: p.state,
                    checks: p.checks.1,
                    base_branch: branch_name(&p.base),
                    merged_at,
                    merge_commit,
                };
                prop_assert_eq!(got, expected);
            }
            (got, expected) => prop_assert!(false, "got {got:?}, expected {expected:?}"),
        }
    }

    #[test]
    fn an_answer_that_lacks_a_part_is_an_error(
        pull_requests in prop::collection::vec(drawn_pull_request(ANY_STATE, any::<bool>()), 1..=3),
        key in any::<Index>(),
        // The key is left out, or its value becomes one of these two. No part of
        // an answer is a number.
        other_value in prop::sample::select(vec![None, Some(json!(7)), Some(Value::Null)]),
    ) {
        let mut answer = write_answer(false, SINCE, &pull_requests);
        // Before the answer loses a part it gives a pull request, or
        // `OnlyForkPullRequests` where each drawn one is from a fork. So the
        // error below comes from the lost part.
        let whole = parse_answer(&answer);
        prop_assert!(
            !matches!(whole, Err(PullRequestReadError::UnexpectedOutput { .. })),
            "got {whole:?}"
        );

        let keys = list_keys(&answer, "");
        let pointer = key.get(&keys);
        // `null` is a value of these keys: the commit has no check, or there was no merge.
        let takes_null = ["/statusCheckRollup", "/mergedAt", "/mergeCommit"]
            .iter()
            .any(|key| pointer.ends_with(key));
        prop_assume!(!(takes_null && other_value == Some(Value::Null)));
        let (parent, name) = pointer.rsplit_once('/').unwrap();
        let fields = answer.pointer_mut(parent).unwrap().as_object_mut().unwrap();
        match other_value {
            None => fields.remove(name),
            Some(v) => fields.insert(name.to_owned(), v),
        };

        let got = parse_answer(&answer);
        prop_assert!(
            matches!(got, Err(PullRequestReadError::UnexpectedOutput { .. })),
            "{pointer}: got {got:?}"
        );
    }
}
