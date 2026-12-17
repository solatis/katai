//! The tests of the table of steps, on the table of test steps. No caller
//! of the table exists yet, and the table is the logic of a state machine,
//! so the tests are unit tests of its functions.

use proptest::prelude::*;

use super::test_stage::{
    APPROVED, ByIssue, CHOICE, CHOICES, Choice, ISSUE, ISSUES, LAST_SHOWN, Situation, Slug,
    TestStage, TestStep, UNIT,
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

/// Draws a choice.
fn choice() -> impl Strategy<Value = Choice> {
    proptest::sample::select(Choice::ALL)
}

/// Returns the options of a call, each a name and the text of its value.
fn call(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

const WORK: Target<TestStage> = Target::Step(TestStep::Work);

proptest! {
    #[test]
    fn option_values_round_trip(
        unit: u32,
        issues in ".*",
        choice in choice(),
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

        let work = parse_call(
            WORK,
            &call(&[("issue", &issue.to_text()), ("choice", &choice.to_text())]),
        )
        .unwrap();
        prop_assert_eq!(work.get(&ISSUE), Some(&issue));
        prop_assert_eq!(work.get(&CHOICE), Some(&choice));

        // A text without a digit is no number.
        prop_assert_eq!(
            parse_call::<TestStage>(Target::Open, &call(&[("unit", &junk)])).unwrap_err(),
            CallError::BadValue { option: "unit", value: junk.clone(), choices: Vec::new() }
        );
    }

    #[test]
    fn values_per_issue_round_trip(
        choices in proptest::collection::vec((slug(), choice()), 0..5),
        shown in proptest::collection::vec((slug(), slug()), 0..5),
        issue in slug(),
        first in choice(),
        second in choice(),
    ) {
        let choices = choices
            .into_iter()
            .fold(ByIssue::default(), |m, (i, v)| m.with(i, v));
        prop_assert_eq!(ByIssue::parse(&choices.to_text()), Some(choices));
        // The value of a step shown last is the name of a step, which has
        // the form of a slug.
        let shown = shown
            .into_iter()
            .fold(ByIssue::default(), |m, (i, v)| m.with(i, v));
        prop_assert_eq!(ByIssue::parse(&shown.to_text()), Some(shown));

        // One issue given twice is refused, as an option given twice is.
        let twice = format!(
            "{0}={1},{0}={2}",
            issue.as_str(),
            first.to_text(),
            second.to_text()
        );
        prop_assert_eq!(ByIssue::<Choice>::parse(&twice), None);
    }

    #[test]
    fn unknown_names_are_refused(
        name in "[a-z-]{1,20}",
        option in "[a-z-]{1,20}",
        value in ".*",
    ) {
        // `parse_target` takes `open` as the entry of a run.
        prop_assume!(step_named::<TestStage>(&name).is_none() && name != "open");
        prop_assume!(!TestStage::row(TestStep::Work).params.iter().any(|p| p.key.name == option));
        prop_assert_eq!(
            parse_target::<TestStage>(&name).unwrap_err(),
            CallError::NoStep { stage: "test", name: name.clone() }
        );
        prop_assert_eq!(
            parse_call(WORK, &call(&[(&option, &value)])).unwrap_err(),
            CallError::NotTaken { step: "work", option: option.clone(), value: value.clone() }
        );
    }

    #[test]
    fn repeated_options_and_unknown_words_are_refused(
        (option, first, second) in prop_oneof![
            (slug(), slug()).prop_map(|(a, b)| ("issue", a.to_text(), b.to_text())),
            (slug(), slug()).prop_map(|(a, b)| ("approved", a.to_text(), b.to_text())),
            (choice(), choice())
                .prop_map(|(a, b)| ("choice", a.to_text(), b.to_text())),
        ],
        word in "[a-z-]{0,12}",
    ) {
        prop_assert_eq!(
            parse_call(WORK, &call(&[(option, &first), (option, &second)])).unwrap_err(),
            CallError::Repeated { option: option.to_owned(), value: second.clone() }
        );

        prop_assume!(Choice::parse(&word).is_none());
        prop_assert_eq!(
            parse_call(WORK, &call(&[("issue", "a"), ("choice", &word)])).unwrap_err(),
            CallError::BadValue {
                option: "choice",
                value: word.clone(),
                choices: vec!["first", "second", "third"],
            }
        );
    }
}

#[test]
fn wrong_calls_are_refused() {
    let rows: [(&str, Result<(), CallError>, CallError); 2] = [
        (
            "an entry-only step by name",
            parse_target::<TestStage>("list").map(|_| ()),
            CallError::NoStep {
                stage: "test",
                name: "list".to_owned(),
            },
        ),
        (
            "a required option left out",
            parse_call(WORK, &call(&[("choice", "first")])).map(|_| ()),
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

/// Returns the facts of a run at `issue`, with the choices `choices` and the
/// steps shown last `last_shown`, each as the text of a value per issue.
fn facts_at(issue: &str, choices: &str, last_shown: &str) -> Facts {
    let mut f = Facts::default();
    f.insert(&ISSUE, slug_of(issue));
    f.insert(
        &CHOICES,
        ByIssue::parse(choices).expect("a test names valid choices"),
    );
    f.insert(
        &LAST_SHOWN,
        ByIssue::parse(last_shown).expect("a test names valid steps"),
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

const FIRST_ISSUE: &str = "work on the first issue";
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

/// Returns the content of `List` with `next`.
fn list_content(next: Vec<NextCommand<TestStage>>) -> Answer {
    Answer::Content(StepContent {
        title: "The issues of this run",
        parts: vec!["list"],
        next,
    })
}

/// Returns the content of `Reply` with `next`.
fn reply_content(next: Vec<NextCommand<TestStage>>) -> Answer {
    Answer::Content(StepContent {
        title: "Act on the owner's reply",
        parts: vec!["reply"],
        next,
    })
}

/// Returns the content of `Show` with `parts`, for issue `a`.
fn show_content(parts: Vec<&'static str>) -> Answer {
    Answer::Content(StepContent {
        title: "Show the work",
        parts,
        next: vec![command(
            "the owner answered",
            Target::Step(TestStep::Reply),
            vec![filled("issue", "a")],
        )],
    })
}

/// Checks one row per shape of the test table. A shape is one kind of
/// behavior that a stage's step has, such as a skipped step, an outcome
/// that a pick leaves out or a part that a capability adds. A pick is the
/// function of an outcome that returns the facts its command carries.
/// `facts_at` gives the choices and the steps shown last as
/// `<issue>=<value>`, where the value of a step shown last is its name.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a row per shape of the test table"
)]
fn the_table_answers_each_shape() {
    let words = vec!["first", "second", "third"];
    let to_first = || {
        command(
            FIRST_ISSUE,
            Target::Step(TestStep::Ask),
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
            "the entry is List with issues",
            situation(&["a", "b"], &[1, 2], None),
            Facts::default(),
            &none,
            Ask::Entry,
            Answer::Entry(TestStep::List),
        ),
        (
            "the outcome to open leaves out the owner's words where the pick carries none, although the run holds earlier words",
            situation(&["a", "b"], &[1, 2], None),
            earlier_words,
            &none,
            Ask::Content(TestStep::List),
            list_content(vec![
                to_first(),
                command(NAMED_UNIT, Target::Open, vec![unit_option()]),
            ]),
        ),
        (
            "the outcome to open shows the owner's words where the pick carries them",
            situation(&["a", "b"], &[1, 2], Some("a and b")),
            Facts::default(),
            &none,
            Ask::Content(TestStep::List),
            list_content(vec![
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
            Ask::Content(TestStep::List),
            list_content(vec![to_first()]),
        ),
        (
            "the next issue without a choice leads to Ask, although the current issue has one",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "a=first", "a=show"),
            &none,
            Ask::Content(TestStep::Reply),
            reply_content(vec![
                command(
                    NEXT_ISSUE,
                    Target::Step(TestStep::Ask),
                    vec![filled("issue", "b"), filled("approved", "a")],
                ),
                command(
                    CHANGES,
                    Target::Step(TestStep::Show),
                    vec![filled("issue", "a")],
                ),
            ]),
        ),
        (
            "the next issue with a choice skips Ask, and the changes lead to the step shown last",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "a=first,b=second", "a=preview"),
            &none,
            Ask::Content(TestStep::Reply),
            reply_content(vec![
                command(
                    NEXT_ISSUE,
                    Target::Step(TestStep::Work),
                    vec![filled("issue", "b"), filled("approved", "a")],
                ),
                command(
                    CHANGES,
                    Target::Step(TestStep::Preview),
                    vec![filled("issue", "a")],
                ),
            ]),
        ),
        (
            "the last issue leaves out the outcome to the next issue",
            situation(&["a", "b"], &[1], None),
            facts_at("b", "", ""),
            &none,
            Ask::Content(TestStep::Reply),
            reply_content(vec![
                command(
                    CHANGES,
                    Target::Step(TestStep::Show),
                    vec![filled("issue", "b")],
                ),
                command(
                    LAST_ISSUE,
                    Target::Step(TestStep::Report),
                    vec![filled("issue", "b"), filled("approved", "b")],
                ),
            ]),
        ),
        (
            "Ask requires the choice and lists the words of Choice, although Work takes it as optional",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "", ""),
            &none,
            Ask::Content(TestStep::Ask),
            Answer::Content(StepContent {
                title: "Ask for a choice",
                parts: vec!["ask"],
                next: vec![command(
                    "the owner answered",
                    Target::Step(TestStep::Work),
                    vec![
                        filled("issue", "a"),
                        NextOption {
                            name: "choice",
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
            Ask::Content(TestStep::Show),
            show_content(vec!["show", "handover"]),
        ),
        (
            "a session without the handover gets no part on the handover",
            situation(&["a", "b"], &[1], None),
            facts_at("a", "", ""),
            &none,
            Ask::Content(TestStep::Show),
            show_content(vec!["show"]),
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
    // Each row is a name, the entry, the step whose content it asks for or
    // `None` for the entry, and the defect. `content` reads no entry, so
    // those rows give `ToGated` as any entry.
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
        choice in choice(),
        approved in slug(),
        unit: u32,
    ) {
        // A run passes Work, Preview, Show and Report, and then a call of
        // `open` starts a new run.
        //
        // 1. Work reports a later issue and its choice. The run keeps the
        //    choice under that issue and drops the choice of the call.
        // 2. Preview and then Show each record themselves as the step shown
        //    last for the issue.
        // 3. Report reports an issue as approved, which holds for that step
        //    only.
        // 4. `open` keeps none of the run's facts, and with one waiting unit
        //    it derives the unit that the call does not name.

        // A later issue equal to the first could not show that the call
        // replaces the run's issue.
        prop_assume!(first != later);
        let s = situation(&[], &[unit], None);
        let mut recorded = Facts::default();
        recorded.insert(&ISSUE, first);

        // 1. work
        let worked = facts_of_call(
            TestStep::Work,
            &s,
            recorded,
            &[("issue", later.as_str()), ("choice", &choice.to_text())],
        );
        prop_assert_eq!(worked.get(&ISSUE), Some(&later));
        prop_assert_eq!(worked.get(&CHOICE), Some(&choice));
        prop_assert_eq!(worked.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));
        let kept = worked.after_step();
        prop_assert_eq!(kept.get(&CHOICE), None);
        prop_assert_eq!(kept.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));

        // 2. preview, then show
        let kept = facts_of_call(TestStep::Preview, &s, kept, &[("issue", later.as_str())])
            .after_step();
        // The stage records the step shown last by its name.
        let preview = Slug::parse("preview").expect("`preview` is a slug");
        prop_assert_eq!(
            kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)),
            Some(&preview)
        );
        let kept = facts_of_call(TestStep::Show, &s, kept, &[("issue", later.as_str())])
            .after_step();
        let show = Slug::parse("show").expect("`show` is a slug");
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

        // 3. report
        let reported = facts_of_call(
            TestStep::Report,
            &s,
            kept,
            &[("issue", later.as_str()), ("approved", approved.as_str())],
        );
        prop_assert_eq!(reported.get(&APPROVED), Some(&approved));
        let kept = reported.after_step();
        prop_assert_eq!(kept.get(&APPROVED), None);
        prop_assert_eq!(kept.get(&ISSUE), Some(&later));
        prop_assert_eq!(kept.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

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
        prop_assert_eq!(opened.get(&CHOICES), None);
        prop_assert_eq!(opened.get(&LAST_SHOWN), None);
        prop_assert_eq!(opened.get(&UNIT), Some(&other));
        let derived = call_facts::<TestStage>(Target::Open, &s, kept, Facts::default());
        prop_assert_eq!(derived.get(&UNIT), Some(&unit));
    }
}
