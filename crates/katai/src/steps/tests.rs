//! The tests of the table of steps, on the table of test steps. No caller
//! of the table exists yet, and the table is the logic of a state machine,
//! so the tests are unit tests of its functions.

use proptest::prelude::*;

use super::test_stage::{ISSUE, ISSUES, MERGE_STYLE, MergeStyle, Slug, TestStage, TestStep, UNIT};
use super::{
    CallError, Choices, FactValue, Stage, Target, Visibility, parse_call, parse_target, step_named,
};

/// Draws the slug of an issue.
fn slug() -> impl Strategy<Value = Slug> {
    "[a-z0-9][a-z0-9-]{0,15}".prop_map(|t| Slug::parse(&t).expect("the pattern draws a slug"))
}

/// Draws a merge style.
fn merge_style() -> impl Strategy<Value = MergeStyle> {
    proptest::sample::select(MergeStyle::ALL)
}

/// Returns the options of a call, each a name and the text of its value.
fn call(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

const BUILD: Target<TestStage> = Target::Step(TestStep::Build);

proptest! {
    #[test]
    fn option_values_round_trip(
        unit: u32,
        issues in ".*",
        style in merge_style(),
        issue in slug(),
        junk in "[^0-9]{1,8}",
    ) {
        let open = parse_call::<TestStage>(
            Target::Open,
            &call(&[("unit", &unit.to_text()), ("issues", &issues)]),
        )
        .unwrap();
        prop_assert_eq!(open.get(&UNIT), Some(&unit));
        prop_assert_eq!(open.get(&ISSUES), Some(&issues));

        let build = parse_call(
            BUILD,
            &call(&[("issue", &issue.to_text()), ("merge-style", &style.to_text())]),
        )
        .unwrap();
        prop_assert_eq!(build.get(&ISSUE), Some(&issue));
        prop_assert_eq!(build.get(&MERGE_STYLE), Some(&style));

        // A text without a digit is no number.
        prop_assert_eq!(
            parse_call::<TestStage>(Target::Open, &call(&[("unit", &junk)])).unwrap_err(),
            CallError::BadValue { option: "unit", value: junk.clone(), choices: Vec::new() }
        );
    }

    #[test]
    fn unknown_names_are_refused(
        name in "[a-z-]{1,20}",
        option in "[a-z-]{1,20}",
        value in ".*",
    ) {
        prop_assume!(step_named::<TestStage>(&name).is_none() && name != "open");
        prop_assume!(!["issue", "merge-style", "reviewed"].contains(&option.as_str()));
        prop_assert_eq!(
            parse_target::<TestStage>(&name).unwrap_err(),
            CallError::NoStep { stage: "test", name: name.clone() }
        );
        prop_assert_eq!(
            parse_call(BUILD, &call(&[(&option, &value)])).unwrap_err(),
            CallError::NotTaken { step: "build", option: option.clone(), value: value.clone() }
        );
    }
}

#[test]
fn wrong_calls_are_refused() {
    let rows: [(&str, Result<(), CallError>, CallError); 4] = [
        (
            "an entry-only step by name",
            parse_target::<TestStage>("issues").map(|_| ()),
            CallError::NoStep {
                stage: "test",
                name: "issues".to_owned(),
            },
        ),
        (
            "an option given twice",
            parse_call(BUILD, &call(&[("issue", "a"), ("issue", "b")])).map(|_| ()),
            CallError::Repeated {
                option: "issue".to_owned(),
                value: "b".to_owned(),
            },
        ),
        (
            "a required option left out",
            parse_call(BUILD, &call(&[("merge-style", "squash")])).map(|_| ()),
            CallError::Missing { option: "issue" },
        ),
        (
            "a word that is no merge style",
            parse_call(BUILD, &call(&[("issue", "a"), ("merge-style", "rebase")])).map(|_| ()),
            CallError::BadValue {
                option: "merge-style",
                value: "rebase".to_owned(),
                choices: vec!["fast-forward", "squash", "merge-commit"],
            },
        ),
    ];
    for (name, actual, expected) in rows {
        assert_eq!(actual, Err(expected), "{name}");
    }
}

#[test]
fn names_round_trip() {
    for s in TestStage::STEPS {
        let row = TestStage::row(*s);
        assert_eq!(step_named::<TestStage>(row.name), Some(*s), "{}", row.name);
        if row.visibility == Visibility::Public {
            assert_eq!(
                parse_target::<TestStage>(row.name),
                Ok(Target::Step(*s)),
                "{}",
                row.name
            );
        }
    }
    assert_eq!(parse_target::<TestStage>("open"), Ok(Target::Open));
}
