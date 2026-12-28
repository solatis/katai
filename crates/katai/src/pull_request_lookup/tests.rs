//! The tests of the lookup of pull requests.

use super::*;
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
}
