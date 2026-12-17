//! The tests of the table of steps, on the table of test steps. No caller
//! of the table exists yet, and the table is the logic of a state machine,
//! so the tests are unit tests of its functions.

use proptest::prelude::*;

use super::test_stage::{
    ByIssue, ISSUE, ISSUES, LAST_REVIEW, MERGE_STYLE, MergeStyle, REVIEWED, STYLES, Situation,
    Slug, TestStage, TestStep, UNIT,
};
use super::{
    CallError, Choices, CommandOption, Destination, FactValue, Facts, Key, Need, NextCommand,
    NextOption, OptionValue, Outcome, Parameter, Run, Source, Stage, StepContent, StepRow,
    TableError, Target, Visibility, call_facts, content, first_step, parse_call, parse_target,
    step_named,
};
use crate::adapter::{Capabilities, Capability};

/// Draws the slug of an issue.
fn slug() -> impl Strategy<Value = Slug> {
    "[a-z0-9-]{1,16}".prop_map(|t| Slug::parse(&t).expect("the pattern draws a slug"))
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
    fn values_per_issue_round_trip(
        styles in proptest::collection::vec((slug(), merge_style()), 0..5),
        reviews in proptest::collection::vec((slug(), slug()), 0..5),
        issue in slug(),
        first in merge_style(),
        second in merge_style(),
    ) {
        let styles = styles
            .into_iter()
            .fold(ByIssue::default(), |m, (i, v)| m.with(i, v));
        prop_assert_eq!(ByIssue::parse(&styles.to_text()), Some(styles));
        // A review's value is the name of a review step, which has the form
        // of a slug.
        let reviews = reviews
            .into_iter()
            .fold(ByIssue::default(), |m, (i, v)| m.with(i, v));
        prop_assert_eq!(ByIssue::parse(&reviews.to_text()), Some(reviews));

        // One issue given twice is refused, as an option given twice is.
        let twice = format!(
            "{0}={1},{0}={2}",
            issue.as_str(),
            first.to_text(),
            second.to_text()
        );
        prop_assert_eq!(ByIssue::<MergeStyle>::parse(&twice), None);
    }

    #[test]
    fn unknown_names_are_refused(
        name in "[a-z-]{1,20}",
        option in "[a-z-]{1,20}",
        value in ".*",
    ) {
        // `parse_target` takes `open` as the entry of a run.
        prop_assume!(step_named::<TestStage>(&name).is_none() && name != "open");
        prop_assume!(!TestStage::row(TestStep::Build).params.iter().any(|p| p.key.name == option));
        prop_assert_eq!(
            parse_target::<TestStage>(&name).unwrap_err(),
            CallError::NoStep { stage: "test", name: name.clone() }
        );
        prop_assert_eq!(
            parse_call(BUILD, &call(&[(&option, &value)])).unwrap_err(),
            CallError::NotTaken { step: "build", option: option.clone(), value: value.clone() }
        );
    }

    #[test]
    fn repeated_options_and_unknown_words_are_refused(
        (option, first, second) in prop_oneof![
            (slug(), slug()).prop_map(|(a, b)| ("issue", a.to_text(), b.to_text())),
            (slug(), slug()).prop_map(|(a, b)| ("reviewed", a.to_text(), b.to_text())),
            (merge_style(), merge_style())
                .prop_map(|(a, b)| ("merge-style", a.to_text(), b.to_text())),
        ],
        word in "[a-z-]{0,12}",
    ) {
        prop_assert_eq!(
            parse_call(BUILD, &call(&[(option, &first), (option, &second)])).unwrap_err(),
            CallError::Repeated { option: option.to_owned(), value: second.clone() }
        );

        prop_assume!(MergeStyle::parse(&word).is_none());
        prop_assert_eq!(
            parse_call(BUILD, &call(&[("issue", "a"), ("merge-style", &word)])).unwrap_err(),
            CallError::BadValue {
                option: "merge-style",
                value: word.clone(),
                choices: vec!["fast-forward", "squash", "merge-commit"],
            }
        );
    }
}

#[test]
fn wrong_calls_are_refused() {
    let rows: [(&str, Result<(), CallError>, CallError); 2] = [
        (
            "an entry-only step by name",
            parse_target::<TestStage>("issues").map(|_| ()),
            CallError::NoStep {
                stage: "test",
                name: "issues".to_owned(),
            },
        ),
        (
            "a required option left out",
            parse_call(BUILD, &call(&[("merge-style", "squash")])).map(|_| ()),
            CallError::Missing { option: "issue" },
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

// The answers of the test table

/// Returns the slug `t`.
fn slug_of(t: &str) -> Slug {
    Slug::parse(t).expect("a test names a valid slug")
}

/// Returns a situation with `issues` in landing order, the waiting `units`,
/// and the owner's words `named` for the issues.
fn situation(issues: &[&str], units: &[u32], named: Option<&str>) -> Situation {
    Situation {
        issues: issues.iter().map(|i| slug_of(i)).collect(),
        units: units.to_vec(),
        named_issues: named.map(str::to_owned),
    }
}

/// Returns the facts of a run at `issue`, with the merge styles `styles` and
/// the reviews shown last `last_review`, each as the text of a value per
/// issue.
fn facts_at(issue: &str, styles: &str, last_review: &str) -> Facts {
    let mut f = Facts::default();
    f.insert(&ISSUE, slug_of(issue));
    f.insert(
        &STYLES,
        ByIssue::parse(styles).expect("a test names valid styles"),
    );
    f.insert(
        &LAST_REVIEW,
        ByIssue::parse(last_review).expect("a test names valid reviews"),
    );
    f
}

/// Returns an option that the run filled with `text`.
fn filled(name: &'static str, text: &str) -> NextOption {
    NextOption {
        name,
        value: OptionValue::Filled(text.to_owned()),
        choices: Vec::new(),
    }
}

/// Returns the command `label` to `target` with `options`.
fn command(
    label: &'static str,
    target: Target<TestStage>,
    options: Vec<NextOption>,
) -> NextCommand<TestStage> {
    NextCommand {
        label,
        target,
        options,
    }
}

const FIRST_ISSUE: &str = "build the first issue";
const NAMED_UNIT: &str = "the owner named the unit";
const NEXT_ISSUE: &str = "the owner approved, and an issue follows";
const CHANGES: &str = "the owner asked for changes";
const LAST_ISSUE: &str = "the owner approved the last issue";

/// What a row of `the_table_answers_each_shape` asks the table.
enum Ask {
    Entry,
    Content(TestStep),
}

/// What the table answers a row.
#[derive(Debug, PartialEq)]
enum Answer {
    Entry(TestStep),
    Content(StepContent<TestStage>),
}

/// Returns the content of `Issues` with `next`.
fn issues_content(next: Vec<NextCommand<TestStage>>) -> Answer {
    Answer::Content(StepContent {
        title: "The issues of this run",
        parts: vec!["issues"],
        next,
    })
}

/// Returns the content of `Answer` with `next`.
fn answer_content(next: Vec<NextCommand<TestStage>>) -> Answer {
    Answer::Content(StepContent {
        title: "Act on the owner's answer",
        parts: vec!["answer"],
        next,
    })
}

/// Returns the content of `Review` with `parts`, for issue `a`.
fn review_content(parts: Vec<&'static str>) -> Answer {
    Answer::Content(StepContent {
        title: "Show the review",
        parts,
        next: vec![command(
            "the owner answered",
            Target::Step(TestStep::Answer),
            vec![filled("issue", "a")],
        )],
    })
}

/// Checks one row per shape of the test table. A shape is one kind of
/// behavior that a stage's step has, such as a skipped step, an outcome
/// that a pick leaves out or a part that a capability adds. A pick is the
/// function of an outcome that returns the facts its command carries.
/// `facts_at` gives the merge styles and the reviews shown last as
/// `<issue>=<value>`, where a review's value is the name of its step.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a row per shape of the test table"
)]
fn the_table_answers_each_shape() {
    let words = vec!["fast-forward", "squash", "merge-commit"];
    let to_first = || {
        command(
            FIRST_ISSUE,
            Target::Step(TestStep::AskStyle),
            vec![filled("issue", "a")],
        )
    };
    // The outcome to `open` needs the unit that the owner named, although
    // `open` also takes a call without one.
    let unit_option = || NextOption {
        name: "unit",
        value: OptionValue::Unfilled(Need::Required),
        choices: Vec::new(),
    };
    let mut earlier_words = Facts::default();
    earlier_words.insert(&ISSUES, "earlier words".to_owned());
    let handover: Capabilities = [Capability::Handover].into_iter().collect();
    let none = Capabilities::default();

    let rows: Vec<(&str, Situation, Facts, &Capabilities, Ask, Answer)> = vec![
        (
            "the entry is Stop without issues",
            situation(&[], &[1, 2], None),
            Facts::default(),
            &none,
            Ask::Entry,
            Answer::Entry(TestStep::Stop),
        ),
        (
            "the entry is Issues with issues",
            situation(&["a", "b"], &[1, 2], None),
            Facts::default(),
            &none,
            Ask::Entry,
            Answer::Entry(TestStep::Issues),
        ),
        (
            "the outcome to open leaves out the owner's words where the pick carries none, although the run holds earlier words",
            situation(&["a", "b"], &[1, 2], None),
            earlier_words,
            &none,
            Ask::Content(TestStep::Issues),
            issues_content(vec![
                to_first(),
                command(NAMED_UNIT, Target::Open, vec![unit_option()]),
            ]),
        ),
        (
            "the outcome to open shows the owner's words where the pick carries them",
            situation(&["a", "b"], &[1, 2], Some("a and b")),
            Facts::default(),
            &none,
            Ask::Content(TestStep::Issues),
            issues_content(vec![
                to_first(),
                command(
                    NAMED_UNIT,
                    Target::Open,
                    vec![unit_option(), filled("issues", "a and b")],
                ),
            ]),
        ),
        (
            "the outcome to open is left out with one unit",
            situation(&["a", "b"], &[1], Some("a and b")),
            Facts::default(),
            &none,
            Ask::Content(TestStep::Issues),
            issues_content(vec![to_first()]),
        ),
        (
            "the next issue without a style leads to AskStyle, although the current issue has one",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "a=squash", "a=review"),
            &none,
            Ask::Content(TestStep::Answer),
            answer_content(vec![
                command(
                    NEXT_ISSUE,
                    Target::Step(TestStep::AskStyle),
                    vec![filled("issue", "b"), filled("reviewed", "a")],
                ),
                command(
                    CHANGES,
                    Target::Step(TestStep::Review),
                    vec![filled("issue", "a")],
                ),
            ]),
        ),
        (
            "the next issue with a style skips AskStyle, and the changes lead to the review shown last",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "a=squash,b=fast-forward", "a=how-it-works"),
            &none,
            Ask::Content(TestStep::Answer),
            answer_content(vec![
                command(
                    NEXT_ISSUE,
                    Target::Step(TestStep::Build),
                    vec![filled("issue", "b"), filled("reviewed", "a")],
                ),
                command(
                    CHANGES,
                    Target::Step(TestStep::HowItWorks),
                    vec![filled("issue", "a")],
                ),
            ]),
        ),
        (
            "the last issue leaves out the outcome to the next issue",
            situation(&["a", "b"], &[1], None),
            facts_at("b", "", ""),
            &none,
            Ask::Content(TestStep::Answer),
            answer_content(vec![
                command(
                    CHANGES,
                    Target::Step(TestStep::Review),
                    vec![filled("issue", "b")],
                ),
                command(
                    LAST_ISSUE,
                    Target::Step(TestStep::Message),
                    vec![filled("issue", "b"), filled("reviewed", "b")],
                ),
            ]),
        ),
        (
            "AskStyle requires the merge style and lists the words of MergeStyle, although Build takes it as optional",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "", ""),
            &none,
            Ask::Content(TestStep::AskStyle),
            Answer::Content(StepContent {
                title: "Ask for the merge style",
                parts: vec!["ask-style"],
                next: vec![command(
                    "the owner answered",
                    Target::Step(TestStep::Build),
                    vec![
                        filled("issue", "a"),
                        NextOption {
                            name: "merge-style",
                            value: OptionValue::Unfilled(Need::Required),
                            choices: words,
                        },
                    ],
                )],
            }),
        ),
        (
            "a session with the handover gets the part on the handover",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "", ""),
            &handover,
            Ask::Content(TestStep::Review),
            review_content(vec!["review", "handover"]),
        ),
        (
            "a session without the handover gets no part on the handover",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "", ""),
            &none,
            Ask::Content(TestStep::Review),
            review_content(vec!["review"]),
        ),
    ];

    for (name, situation, facts, capabilities, ask, expected) in rows {
        let r = Run {
            situation: &situation,
            facts: &facts,
            capabilities,
        };
        let actual = match ask {
            Ask::Entry => first_step(&r).map(Answer::Entry),
            Ask::Content(s) => content(s, &r).map(Answer::Content),
        };
        assert_eq!(actual, Ok(expected), "{name}");
    }
}

// A table with a defect in each step that leads somewhere

/// The steps of `BrokenStage`. Each step whose name starts with `To` holds
/// one defect, and the others are the steps it leads to. The list of steps
/// lacks `Unlisted`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrokenStep {
    ToGated,
    ToUnlisted,
    ToMismatch,
    ToComputed,
    Accepting,
    Gated,
    Unlisted,
}

/// A stage whose table holds a defect in each step that leads somewhere,
/// and whose situation is the step that a run enters.
struct BrokenStage;

const WORD: Key<String> = Key::for_run("word");

const SHOWS_WORD: &[CommandOption] = &[CommandOption {
    key: WORD.spec(),
    source: Source::Run,
}];

/// Returns the row named `name` with one outcome to `to` that shows
/// `shows`, or with none where `to` is `None`. `applies` is the row's test
/// of whether the step applies.
fn broken_row(
    name: &'static str,
    to: Option<BrokenStep>,
    shows: &'static [CommandOption],
    applies: Option<fn(&Run<BrokenStage>) -> bool>,
) -> StepRow<BrokenStage> {
    StepRow {
        name,
        title: name,
        visibility: Visibility::Public,
        params: &[],
        parts: |_| Vec::new(),
        outcomes: to
            .map(|s| Outcome {
                label: "go",
                to: Destination::Fixed(s),
                shows,
                pick: |_| Some(Facts::default()),
            })
            .into_iter()
            .collect(),
        applies,
    }
}

/// Returns `Gated` where the run's `word` is `gated`, and else `Accepting`.
fn gated_by_word(r: &Run<BrokenStage>) -> BrokenStep {
    if r.facts.get(&WORD).is_some_and(|w| w == "gated") {
        BrokenStep::Gated
    } else {
        BrokenStep::Accepting
    }
}

/// Returns the row of `ToComputed`, whose outcome carries the word `gated`
/// to a destination computed from it. The run holds no word, so only a
/// destination computed from the carried facts leads to `Gated`, from
/// which no step applies. One computed from the run's own facts would lead
/// to `Accepting`, which applies.
fn to_computed_row() -> StepRow<BrokenStage> {
    let mut row = broken_row("to-computed", None, &[], None);
    row.outcomes.push(Outcome {
        label: "go",
        to: Destination::Computed(gated_by_word),
        shows: &[],
        pick: |_| {
            let mut f = Facts::default();
            f.insert(&WORD, "gated".to_owned());
            Some(f)
        },
    });
    row
}

impl Stage for BrokenStage {
    type Step = BrokenStep;
    type Situation = BrokenStep;

    const NAME: &'static str = "broken";

    // `Gated` comes last, so no step from it on applies.
    const STEPS: &'static [BrokenStep] = &[
        BrokenStep::ToGated,
        BrokenStep::ToUnlisted,
        BrokenStep::ToMismatch,
        BrokenStep::ToComputed,
        BrokenStep::Accepting,
        BrokenStep::Gated,
    ];

    const OPEN_PARAMS: &'static [Parameter] = &[];

    fn row(s: BrokenStep) -> StepRow<Self> {
        match s {
            BrokenStep::ToGated => broken_row("to-gated", Some(BrokenStep::Gated), &[], None),
            BrokenStep::ToUnlisted => {
                broken_row("to-unlisted", Some(BrokenStep::Unlisted), &[], None)
            }
            // `Accepting` takes no option, and the outcome shows `word`.
            BrokenStep::ToMismatch => {
                broken_row("to-mismatch", Some(BrokenStep::Accepting), SHOWS_WORD, None)
            }
            BrokenStep::ToComputed => to_computed_row(),
            BrokenStep::Accepting => broken_row("accepting", None, &[], None),
            BrokenStep::Gated => broken_row("gated", None, &[], Some(|_| false)),
            BrokenStep::Unlisted => broken_row("unlisted", None, &[], None),
        }
    }

    fn entry(r: &Run<Self>) -> BrokenStep {
        *r.situation
    }

    fn derive_facts(_: Target<Self>, _: &BrokenStep, f: Facts) -> Facts {
        f
    }
}

#[test]
fn table_defects_are_reported() {
    let no_step_applies = TableError::NoStepApplies {
        stage: "broken",
        from: "gated",
    };
    let not_listed = TableError::NotListed {
        stage: "broken",
        step: "unlisted",
    };
    // Each row is a name, the step that a run enters, the step whose content
    // the row asks for, or `None` to ask for the entry, and the defect.
    // `content` does not read the entry, so a row that asks for a step's
    // content gives `ToGated` as any entry.
    let rows = [
        (
            "an entry from which no step applies",
            BrokenStep::Gated,
            None,
            &no_step_applies,
        ),
        (
            "an entry that the list of steps lacks",
            BrokenStep::Unlisted,
            None,
            &not_listed,
        ),
        (
            "a destination from which no step applies",
            BrokenStep::ToGated,
            Some(BrokenStep::ToGated),
            &no_step_applies,
        ),
        // This row fails where the destination is computed from the run's
        // facts in place of the carried ones, or where its skip is left out.
        (
            "a computed destination from which no step applies",
            BrokenStep::ToGated,
            Some(BrokenStep::ToComputed),
            &no_step_applies,
        ),
        (
            "a destination that the list of steps lacks",
            BrokenStep::ToGated,
            Some(BrokenStep::ToUnlisted),
            &not_listed,
        ),
        (
            "an option that the target does not accept",
            BrokenStep::ToGated,
            Some(BrokenStep::ToMismatch),
            &TableError::NotAccepted {
                stage: "broken",
                outcome: "go",
                option: "word",
            },
        ),
    ];
    let none = Capabilities::default();
    let facts = Facts::default();
    for (name, entry, step, expected) in rows {
        let r = Run::<BrokenStage> {
            situation: &entry,
            facts: &facts,
            capabilities: &none,
        };
        // A row without a step asks for the entry, and a row with one asks
        // for the step's content.
        let actual = match step {
            None => first_step(&r).err(),
            Some(s) => content(s, &r).err(),
        };
        assert_eq!(actual.as_ref(), Some(expected), "{name}");
    }
}

// The facts of a run from one step to the next

/// Parses a call of `step` with `options`, and returns the facts that the
/// call sees in a run whose recorded facts are `recorded`.
fn facts_of_call(
    step: TestStep,
    s: &Situation,
    recorded: Facts,
    options: &[(&str, &str)],
) -> Facts {
    let t = Target::<TestStage>::Step(step);
    let call = parse_call(t, &call(options)).expect("a test sends a valid call");
    call_facts(t, s, recorded, call)
}

proptest! {
    #[test]
    fn a_run_keeps_run_facts_and_drops_step_facts(
        first in slug(),
        later in slug(),
        style in merge_style(),
        reviewed in slug(),
        unit: u32,
    ) {
        // A run passes Build, HowItWorks, Review and Message, and then a
        // call of `open` starts a new run.
        //
        // 1. Build reports a later issue and its merge style. The run keeps
        //    the style under that issue and drops the style of the call.
        // 2. HowItWorks and then Review each record themselves as the review
        //    shown last for the issue.
        // 3. Message reports an issue as reviewed, which holds for that step
        //    only.
        // 4. `open` keeps none of the run's facts, and with one waiting unit
        //    it derives the unit that the call does not name.
        // A later issue equal to the first could not show that the call
        // replaces the run's issue.
        prop_assume!(first != later);
        let s = situation(&[], &[unit], None);
        let mut recorded = Facts::default();
        recorded.insert(&ISSUE, first);

        // 1. build
        let built = facts_of_call(
            TestStep::Build,
            &s,
            recorded,
            &[("issue", later.as_str()), ("merge-style", &style.to_text())],
        );
        prop_assert_eq!(built.get(&ISSUE), Some(&later));
        prop_assert_eq!(built.get(&MERGE_STYLE), Some(&style));
        prop_assert_eq!(built.get(&STYLES).and_then(|m| m.get(&later)), Some(&style));
        let kept = built.after_step();
        prop_assert_eq!(kept.get(&MERGE_STYLE), None);
        prop_assert_eq!(kept.get(&STYLES).and_then(|m| m.get(&later)), Some(&style));

        // 2. show both reviews
        let kept = facts_of_call(TestStep::HowItWorks, &s, kept, &[("issue", later.as_str())])
            .after_step();
        // The stage records a review step by its name.
        let how_it_works = Slug::parse("how-it-works").expect("`how-it-works` is a slug");
        prop_assert_eq!(
            kept.get(&LAST_REVIEW).and_then(|m| m.get(&later)),
            Some(&how_it_works)
        );
        let kept = facts_of_call(TestStep::Review, &s, kept, &[("issue", later.as_str())])
            .after_step();
        let review = Slug::parse("review").expect("`review` is a slug");
        prop_assert_eq!(kept.get(&LAST_REVIEW).and_then(|m| m.get(&later)), Some(&review));

        // 3. message
        let messaged = facts_of_call(
            TestStep::Message,
            &s,
            kept,
            &[("issue", later.as_str()), ("reviewed", reviewed.as_str())],
        );
        prop_assert_eq!(messaged.get(&REVIEWED), Some(&reviewed));
        let kept = messaged.after_step();
        prop_assert_eq!(kept.get(&REVIEWED), None);
        prop_assert_eq!(kept.get(&ISSUE), Some(&later));
        prop_assert_eq!(kept.get(&STYLES).and_then(|m| m.get(&later)), Some(&style));
        prop_assert_eq!(kept.get(&LAST_REVIEW).and_then(|m| m.get(&later)), Some(&review));

        // 4. open
        // A unit other than the waiting one shows that the unit the call
        // names wins over the one the stage would derive.
        let other = unit.wrapping_add(1);
        let named = parse_call::<TestStage>(
            Target::Open,
            &call(&[("unit", &other.to_text())]),
        )
        .expect("a test sends a valid call");
        let opened = call_facts::<TestStage>(Target::Open, &s, kept.clone(), named);
        prop_assert_eq!(opened.get(&ISSUE), None);
        prop_assert_eq!(opened.get(&STYLES), None);
        prop_assert_eq!(opened.get(&LAST_REVIEW), None);
        prop_assert_eq!(opened.get(&UNIT), Some(&other));
        let derived = call_facts::<TestStage>(Target::Open, &s, kept, Facts::default());
        prop_assert_eq!(derived.get(&UNIT), Some(&unit));
    }
}
