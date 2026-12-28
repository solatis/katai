//! The tests of the lookup of pull requests.

use super::*;
use crate::checkout::read_checkout;
use crate::checkout::tests::{make_repository, run_git};
use crate::programs::Git;
use crate::slug::drawn_slug;
use proptest::prelude::*;
use proptest::sample::Index;

fn drawn_pull_request() -> impl Strategy<Value = PullRequest> {
    (
        prop::sample::select(PullRequestState::ALL),
        prop::sample::select(ChecksState::ALL),
        // The name of a branch can hold the two signs that part an answer.
        "[a-z][a-z,=/]{0,8}",
    )
        .prop_map(|(state, checks, base)| PullRequest {
            state,
            checks,
            base_branch: BranchName::parse(&base).unwrap(),
        })
}

/// Writes the option that hands in the answer with the text `answer` for
/// `work_item`.
fn write_option(work_item: &Slug, answer: &str) -> (String, String) {
    let value = format!("{}={answer}", work_item.as_str());
    (PULL_REQUEST_OPTION.to_owned(), value)
}

/// How a test makes a valid value of the option invalid.
#[derive(Clone, Copy, Debug)]
enum Fault {
    NoWorkItem,
    NoState,
    NoChecks,
    NoBaseBranch,
    OtherState,
    OtherChecks,
}

/// Writes the answer `p` for `work_item` with the fault `f`.
fn write_invalid_value(work_item: &Slug, p: &PullRequest, f: Fault) -> String {
    let (work_item, state, checks) = (work_item.as_str(), p.state.word(), p.checks.word());
    let base = p.base_branch.to_text();
    match f {
        Fault::NoWorkItem => format!("={state},{checks},{base}"),
        Fault::NoState => format!("{work_item}={checks},{base}"),
        Fault::NoChecks => format!("{work_item}={state},{base}"),
        Fault::NoBaseBranch => format!("{work_item}={state},{checks}"),
        Fault::OtherState => format!("{work_item}=MERGED,{checks},{base}"),
        Fault::OtherChecks => format!("{work_item}={state},SUCCESS,{base}"),
    }
}

proptest! {
    #[test]
    fn the_answers_come_back_and_the_other_options_stay_and_a_malformed_or_second_answer_is_refused(
        answers in prop::collection::btree_map(
            drawn_slug(),
            prop::option::of(drawn_pull_request()),
            1..=4,
        ),
        others in prop::collection::vec(("[a-o]{1,8}", "[a-z=, ]{0,8}"), 0..=4),
        places in prop::collection::vec(any::<Index>(), 4),
        // A base branch that starts with a word of the checks would make a value
        // without its checks valid.
        invalid in drawn_pull_request().prop_filter("the rest is a valid answer", |p| {
            let base = p.base_branch.to_text();
            let first = base.split(',').next().unwrap();
            ChecksState::from_word(first).is_none()
        }),
        fault in prop::sample::select(vec![
            Fault::NoWorkItem,
            Fault::NoState,
            Fault::NoChecks,
            Fault::NoBaseBranch,
            Fault::OtherState,
            Fault::OtherChecks,
        ]),
        changed in any::<Index>(),
    ) {
        // The answers stand at drawn places between the other options.
        let mut options = others.clone();
        for ((work_item, answer), place) in answers.iter().zip(&places) {
            let at = place.index(options.len() + 1);
            options.insert(at, write_option(work_item, &answer.to_text()));
        }
        prop_assert_eq!(
            extract_pull_request_answers(options.clone()),
            Ok((answers.clone(), others))
        );

        // One of the answers becomes invalid.
        let at = changed.index(answers.len());
        let (work_item, answer) = answers.iter().nth(at).unwrap();
        let option = write_option(work_item, &answer.to_text());
        let value = write_invalid_value(work_item, &invalid, fault);
        let mut with_invalid = options.clone();
        let position = with_invalid.iter().position(|o| *o == option).unwrap();
        with_invalid[position].1.clone_from(&value);
        prop_assert_eq!(
            extract_pull_request_answers(with_invalid),
            Err(PullRequestOptionError::InvalidValue { value })
        );

        // One of the work items gets a second answer.
        let second = write_option(work_item, &Some(invalid).to_text());
        let expected = PullRequestOptionError::DuplicateWorkItem {
            work_item: work_item.clone(),
            value: second.1.clone(),
        };
        options.push(second);
        prop_assert_eq!(extract_pull_request_answers(options), Err(expected));
    }

    // An open pull request without a check stands on the real GitHub only while
    // somebody keeps one open, so this test makes the read itself.
    #[test]
    fn checks_that_the_host_does_not_show_come_from_the_session_and_nothing_else_does(
        // Half of the pull requests are open ones without a check.
        read in prop::option::of(prop_oneof![
            drawn_pull_request(),
            drawn_pull_request().prop_map(|p| PullRequest {
                state: PullRequestState::Open,
                checks: ChecksState::None,
                ..p
            }),
        ]),
        answer in prop::option::of(prop::option::of(drawn_pull_request())),
        ci_provider in prop::option::of(prop::sample::select(CiProvider::ALL)),
    ) {
        let lacks_checks = read
            .as_ref()
            .is_some_and(|p| p.state == PullRequestState::Open && p.checks == ChecksState::None);
        let is_asked_for = lacks_checks
            && [Some(CiProvider::GitHub), Some(CiProvider::Skill)].contains(&ci_provider);

        let result = resolve_pull_request(Ok(read.clone()), answer.clone(), ci_provider);
        match (is_asked_for, answer, result) {
            (true, Some(Some(a)), Ok(got)) => {
                let expected = read.map(|p| PullRequest { checks: a.checks, ..p });
                prop_assert_eq!(got.pull_request, expected);
                prop_assert!(matches!(
                    got.source,
                    LookupSource::Session { read_error: PullRequestReadError::ChecksNotOnHost }
                ), "got {:?}", got.source);
            }
            (true, None | Some(None), Err(PullRequestReadError::ChecksNotOnHost)) => {}
            (false, _, Ok(got)) => {
                prop_assert_eq!(got.pull_request, read);
                prop_assert!(matches!(got.source, LookupSource::Katai), "got {:?}", got.source);
            }
            (_, _, got) => prop_assert!(false, "got {got:?}"),
        }
    }
}

fn slug(text: &str) -> Slug {
    Slug::parse(text).unwrap()
}

/// Reads the remote repository of a new scratch repository in `folder` whose
/// `origin` has the URL `url`.
fn remote_repository_of(git: &Git, folder: &Path, url: &str) -> Option<RemoteRepository> {
    make_repository(git, folder);
    run_git(git, folder, &["remote", "add", "origin", url]);
    let checkout = read_checkout(git, folder).unwrap().unwrap();
    checkout.remote_repository
}

/// Says that no `gh` is installed, as `Gh::find` does on such a machine.
fn find_no_gh() -> Result<Gh, ProgramExecutionError> {
    Err(ProgramExecutionError::NotFound {
        name: "gh",
        folders: Vec::new(),
    })
}

#[test]
fn a_pull_request_is_asked_for_until_the_session_hands_it_in_and_a_read_of_katai_beats_its_answer()
{
    // 1. At a host without a login, and without `gh`, no work item can be read,
    //    and each keeps its own error.
    // 2. An answer of the session counts there, with the error of the read.
    // 3. At GitHub, a read of katai beats a wrong answer.
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    let repository = remote_repository_of(&git, &elsewhere, "https://host.invalid/group/feed");
    let branch = |name: &str| BranchName::parse(name).unwrap();
    let branches = BTreeMap::from([
        (slug("parser"), branch("feed-parser")),
        (slug("writer"), branch("feed-writer")),
    ]);
    let since = Timestamp::UNIX_EPOCH;
    let resolve = |find_gh: fn() -> Result<Gh, ProgramExecutionError>, answers| {
        resolve_pull_requests(
            find_gh,
            &elsewhere,
            repository.as_ref(),
            None,
            since,
            &branches,
            answers,
        )
    };

    // 1. No work item can be read.
    let unreadable = resolve(Gh::find, BTreeMap::new()).unwrap_err();
    let asked: Vec<_> = unreadable
        .iter()
        .map(|u| (&u.work_item, &u.branch))
        .collect();
    assert_eq!(asked, branches.iter().collect::<Vec<_>>());
    for u in &unreadable {
        let e = &u.read_error;
        assert!(matches!(e, PullRequestReadError::NoLogin { .. }), "{e:?}");
    }
    let without_gh = resolve(find_no_gh, BTreeMap::new()).unwrap_err();
    assert_eq!(without_gh.len(), 2);
    for u in &without_gh {
        let e = &u.read_error;
        assert!(
            matches!(
                e,
                PullRequestReadError::Gh(ProgramExecutionError::NotFound { .. })
            ),
            "{e:?}"
        );
    }

    // 2. An answer of the session counts.
    let answer = PullRequest {
        state: PullRequestState::Open,
        checks: ChecksState::Passed,
        base_branch: branch("main"),
    };
    let answers = BTreeMap::from([
        (slug("parser"), Some(answer.clone())),
        (slug("writer"), None),
    ]);
    let known = resolve(Gh::find, answers).unwrap();
    assert_eq!(known[&slug("parser")].pull_request, Some(answer.clone()));
    assert_eq!(known[&slug("writer")].pull_request, None);
    for result in known.values() {
        assert!(
            matches!(
                result.source,
                LookupSource::Session {
                    read_error: PullRequestReadError::NoLogin { .. }
                }
            ),
            "{result:?}"
        );
    }

    // 3. A read of katai beats a wrong answer.
    let at_github = tmp.path().join("at-github");
    let repository = remote_repository_of(&git, &at_github, "https://github.com/solatis/katai");
    let closed = PullRequest {
        state: PullRequestState::Closed,
        ..answer
    };
    let known = resolve_pull_requests(
        Gh::find,
        &at_github,
        repository.as_ref(),
        None,
        since,
        &BTreeMap::from([(slug("checks"), branch("released-checks"))]),
        BTreeMap::from([(slug("checks"), Some(closed))]),
    )
    .unwrap();
    let result = &known[&slug("checks")];
    let state = result.pull_request.as_ref().map(|p| p.state);
    assert_eq!(state, Some(PullRequestState::Merged));
    assert!(matches!(result.source, LookupSource::Katai), "{result:?}");
}
