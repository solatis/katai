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

/// Draws an outcome and an input that leads to it. The outcome says whether
/// katai asks the session for the checks. The input is what a read of katai
/// found, and the setting `ci_provider`.
fn drawn_read() -> impl Strategy<Value = (bool, Option<PullRequest>, Option<CiProvider>)> {
    let with = |states: Vec<PullRequestState>, checks: Vec<ChecksState>| {
        let words = (prop::sample::select(states), prop::sample::select(checks));
        (drawn_pull_request(), words)
            .prop_map(|(p, (state, checks))| Some(PullRequest { state, checks, ..p }))
    };
    let open_without_check = || with(vec![PullRequestState::Open], vec![ChecksState::None]);
    let services = vec![Some(CiProvider::GitHub), Some(CiProvider::Skill)];
    let others = vec![
        None,
        Some(CiProvider::LocalCommands),
        Some(CiProvider::None),
    ];
    let any_provider = || prop::option::of(prop::sample::select(CiProvider::ALL));
    prop_oneof![
        // The weight 3 is there because this outcome has one case, and it also
        // needs each of the three kinds of answer.
        3 => (Just(true), open_without_check(), prop::sample::select(services)),
        // Each case below rules out one thing that the first one needs: the
        // service, the open state, the missing check or the pull request.
        1 => (Just(false), open_without_check(), prop::sample::select(others)),
        1 => (
            Just(false),
            with(
                vec![PullRequestState::Closed, PullRequestState::Merged],
                ChecksState::ALL.to_vec(),
            ),
            any_provider(),
        ),
        1 => (
            Just(false),
            with(
                PullRequestState::ALL.to_vec(),
                vec![ChecksState::Pending, ChecksState::Passed, ChecksState::Failed],
            ),
            any_provider(),
        ),
        1 => (Just(false), Just(None), any_provider()),
    ]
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

/// Writes the answer `p` for `work_item` with the fault `f`. The two wrong words
/// are GitHub's own, which a session could copy from there.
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
        // Without a `p`, no name is `pull-request`.
        others in prop::collection::vec(("[a-o]{1,8}", "[a-z=, ]{0,8}"), 0..=4),
        // One for each answer, of which there are at most four.
        places in prop::collection::vec(any::<Index>(), 4),
        // A base branch that starts with a word of the checks would make a value
        // without its checks valid.
        invalid in drawn_pull_request().prop_filter("it starts with a word of the checks", |p| {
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

    // This test makes up what katai read. The real GitHub has no open pull
    // request without a check that a test could rely on.
    #[test]
    fn checks_that_the_host_does_not_show_come_from_the_session_and_nothing_else_does(
        (is_asked_for, read, ci_provider) in drawn_read(),
        // No answer, the answer that there is no pull request, or one with it.
        answer in prop::option::of(prop::option::of(drawn_pull_request())),
    ) {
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

/// Makes a scratch repository in the new folder `folder` whose `origin` has the
/// URL `url`, and reads its checkout.
fn make_checkout(git: &Git, folder: &Path, url: &str) -> Checkout {
    make_repository(git, folder);
    run_git(git, folder, &["remote", "add", "origin", url]);
    read_checkout(git, folder).unwrap().unwrap()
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
    // 1. No pull request can be read at a host for which `gh` has no login, and
    //    none on a machine without `gh`. Each work item keeps its own error.
    // 2. An answer of the session counts there, with the error of the read.
    // 3. At GitHub, a read of katai beats a wrong answer, also where it finds
    //    no pull request from the time of the unit.
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    let repository =
        make_checkout(&git, &elsewhere, "https://host.invalid/group/feed").remote_repository;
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
    let repository =
        make_checkout(&git, &at_github, "https://github.com/solatis/katai").remote_repository;
    let closed = PullRequest {
        state: PullRequestState::Closed,
        ..answer
    };
    // This branch has a closed and a newer merged pull request, both opened on
    // 2026-12-26.
    let after = "2026-12-27T00:00:00Z".parse().unwrap();
    for (since, expected) in [(since, Some(PullRequestState::Merged)), (after, None)] {
        let known = resolve_pull_requests(
            Gh::find,
            &at_github,
            repository.as_ref(),
            None,
            since,
            &BTreeMap::from([(slug("checks"), branch("released-checks"))]),
            BTreeMap::from([(slug("checks"), Some(closed.clone()))]),
        )
        .unwrap();
        let result = &known[&slug("checks")];
        let state = result.pull_request.as_ref().map(|p| p.state);
        assert_eq!(state, expected, "since {since}");
        assert!(matches!(result.source, LookupSource::Katai), "{result:?}");
    }
}

/// Returns the command that `text` ends with, which stands between backticks in
/// the last line.
fn last_command(text: &str) -> &str {
    let line = text.lines().last().unwrap();
    let (_, command) = line.split_once('`').unwrap();
    command.strip_suffix('`').unwrap()
}

/// Reads the options of `command` as a shell and the command line do.
fn read_options(command: &str) -> Vec<(String, String)> {
    let words = shlex::split(command).unwrap();
    // The first six words are `katai step build queue --work-unit 41`.
    let (start, options) = words.split_at(6);
    assert_eq!(start.join(" "), "katai step build queue --work-unit 41");
    options
        .chunks(2)
        .map(|o| (o[0].strip_prefix("--").unwrap().to_owned(), o[1].clone()))
        .collect()
}

fn options_of(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// The call of the two tests below, with `options`.
fn call_with(options: &[(String, String)]) -> Call<'_> {
    Call {
        stage: "build",
        target: "queue",
        work_unit_number: Some(41),
        options,
    }
}

#[test]
fn a_printed_command_holds_what_the_call_gave_and_a_place_for_each_open_answer() {
    // 1. No pull request can be read at this host, so the request asks for both,
    //    and its command leads to the answers once its places are filled in.
    // 2. With one answer given, the request asks for the other alone.
    // 3. The command below an error of the option holds the right answers.
    // 4. An answer that did not settle a pull request is asked for again. The
    //    real GitHub has no open pull request without a check that a test could
    //    rely on, so the test makes this one itself.
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("elsewhere");
    let checkout = make_checkout(&git, &folder, "https://host.invalid/group/feed");
    let branches = BTreeMap::from(
        ["parser", "writer"].map(|i| (slug(i), BranchName::parse(&format!("feed-{i}")).unwrap())),
    );
    // Any time will do. The request has to show it.
    let since = Timestamp::from_second(1_798_000_000).unwrap();
    // Makes a call as the command does, and returns the options of the step or
    // the request that the session reads.
    let make_call = |options: &[(String, String)]| {
        let (answers, of_the_step) = extract_pull_request_answers(options.to_vec()).unwrap();
        let repository = checkout.remote_repository.as_ref();
        resolve_pull_requests(
            Gh::find,
            &folder,
            repository,
            None,
            since,
            &branches,
            answers,
        )
        .map(|_| of_the_step)
        .map_err(|unreadable| {
            format_missing_pull_request_state(&call_with(options), &checkout, since, &unreadable)
        })
    };
    // An option of the step, with a value that the printed command has to quote.
    let own = ("selection", "a 'b' c");
    let parser_answer = ("pull-request", "parser=open,passed,main");
    // The test writes the form out and does not call `format_answer_placeholder`,
    // so it fails where the order of the values differs from that of `parse`.
    let place_of = |work_item: &str| {
        format!("{work_item}=<open|closed|merged>,<none|pending|passed|failed>,<base-branch>")
    };

    // 1. The request asks for both.
    let request = make_call(&options_of(&[own])).unwrap_err();
    for part in [
        "`group/feed`",
        "`host.invalid`",
        "`parser`",
        "`feed-parser`",
        "`writer`",
        "`feed-writer`",
        &since.to_string(),
    ] {
        assert!(request.contains(part), "{part} is not in {request}");
    }
    // The text explains the state first, so its words have to come first.
    let place_in_request = |words: &str| request.find(words).expect("the words are listed");
    assert!(
        place_in_request("`open`, `closed`, `merged`")
            < place_in_request("`none`, `pending`, `passed`, `failed`"),
        "{request}"
    );
    let filled = last_command(&request)
        .replace(&place_of("parser"), parser_answer.1)
        .replace(&place_of("writer"), "writer=none");
    let options = read_options(&filled);
    assert_eq!(
        options,
        options_of(&[own, parser_answer, ("pull-request", "writer=none")])
    );
    assert_eq!(make_call(&options), Ok(options_of(&[own])));

    // 2. The request asks for the other alone.
    let request = make_call(&options_of(&[own, parser_answer])).unwrap_err();
    assert!(!request.contains("`parser`"), "{request}");
    let for_writer = last_command(&request);
    let options = read_options(&for_writer.replace(&place_of("writer"), "writer=none"));
    assert_eq!(make_call(&options), Ok(options_of(&[own])));

    // 3. The command below an error holds the right answers.
    let error_of = |options: &[(String, String)]| {
        let e = extract_pull_request_answers(options.to_vec()).unwrap_err();
        format_pull_request_option_error(&call_with(options), &e)
    };
    let first = ("pull-request", "writer=none");
    let second = ("pull-request", "writer=closed,none,main");
    let error = error_of(&options_of(&[own, first, parser_answer, second]));
    assert_eq!(last_command(&error), for_writer);
    assert!(error.contains("`writer`"), "{error}");
    assert!(error.contains("`writer=closed,none,main`"), "{error}");
    let malformed = ("pull-request", "writer=MERGED");
    let error = error_of(&options_of(&[own, malformed, parser_answer]));
    assert!(error.contains("`writer=MERGED`"), "{error}");
    let form = format!("`{}`", place_of("<work-item>"));
    assert!(error.contains(&form), "{error}");
    let filled = last_command(&error).replace(&place_of("<work-item>"), "writer=none");
    assert_eq!(
        read_options(&filled),
        options_of(&[own, parser_answer, ("pull-request", "writer=none")])
    );

    // 4. The answer that did not settle it is asked for again.
    let options = options_of(&[("pull-request", "parser=none"), own]);
    let unreadable = [UnreadablePullRequest {
        work_item: slug("parser"),
        branch: branches[&slug("parser")].clone(),
        read_error: PullRequestReadError::ChecksNotOnHost,
    }];
    let request =
        format_missing_pull_request_state(&call_with(&options), &checkout, since, &unreadable);
    let reason = unreadable[0].read_error.to_string();
    assert!(request.contains(&reason), "{reason} is not in {request}");
    let filled = last_command(&request).replace(&place_of("parser"), parser_answer.1);
    assert_eq!(read_options(&filled), options_of(&[own, parser_answer]));
}

#[test]
fn a_request_names_a_repository_without_a_remote_by_its_folder() {
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let since = Timestamp::UNIX_EPOCH;
    let branches = BTreeMap::from([(slug("parser"), BranchName::parse("feed-parser").unwrap())]);
    let local = tmp.path().join("local-feed");
    make_repository(&git, &local);
    let checkout = read_checkout(&git, &local).unwrap().unwrap();
    let unreadable = resolve_pull_requests(
        Gh::find,
        &local,
        None,
        None,
        since,
        &branches,
        BTreeMap::new(),
    )
    .unwrap_err();
    let request = format_missing_pull_request_state(&call_with(&[]), &checkout, since, &unreadable);
    assert!(request.contains("`local-feed`"), "{request}");
}
