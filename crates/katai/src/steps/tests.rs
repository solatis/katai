//! The tests of the table of steps, on the table of test steps. No caller
//! of the table exists yet, and the table is the logic of a state machine,
//! so the tests are unit tests of its functions.

use proptest::prelude::*;

use super::test_stage::{
    APPROVED, CHOICE, CHOICES, Choice, ISSUE, LAST_SHOWN, PerIssue, RepoState, SELECTION, Slug,
    TestStage, TestStep, UNIT,
};
use super::{
    CallError, Choices, CommandOption, Context, Destination, Need, NextCommand, NextOption,
    OptionValue, Parameter, RunState, Source, Stage, StateKey, StateValue, StepContent,
    StepDefinition, StepTransition, TableError, Target, Visibility, call_state, content,
    first_step, parse_call, parse_target, step_named,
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
        selection in ".*",
        choice in choice(),
        issue in slug(),
        junk in "[^0-9]{1,8}",
    ) {
        let open = parse_call::<TestStage>(
            Target::Open,
            &call(&[("unit", &unit.to_text()), ("selection", &selection)]),
        )
        .unwrap();
        prop_assert_eq!(open.get(&UNIT), Some(&unit));
        prop_assert_eq!(open.get(&SELECTION), Some(&selection));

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
            CallError::InvalidValue { option: "unit", value: junk.clone(), choices: Vec::new() }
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
            .fold(PerIssue::default(), |m, (i, v)| m.with(i, v));
        prop_assert_eq!(PerIssue::parse(&choices.to_text()), Some(choices));
        // The value of a step shown last is the name of a step, which has
        // the form of a slug.
        let shown = shown
            .into_iter()
            .fold(PerIssue::default(), |m, (i, v)| m.with(i, v));
        prop_assert_eq!(PerIssue::parse(&shown.to_text()), Some(shown));

        // One issue given twice is refused, as an option given twice is.
        let twice = format!(
            "{0}={1},{0}={2}",
            issue.as_str(),
            first.to_text(),
            second.to_text()
        );
        prop_assert_eq!(PerIssue::<Choice>::parse(&twice), None);
    }

    #[test]
    fn unknown_names_are_refused(
        name in "[a-z-]{1,20}",
        option in "[a-z-]{1,20}",
        value in ".*",
    ) {
        // `parse_target` takes `open` as the start of a run.
        prop_assume!(step_named::<TestStage>(&name).is_none() && name != "open");
        prop_assume!(!TestStage::definition(TestStep::Work).params.iter().any(|p| p.key.name == option));
        prop_assert_eq!(
            parse_target::<TestStage>(&name).unwrap_err(),
            CallError::UnknownStep { stage: "test", name: name.clone() }
        );
        prop_assert_eq!(
            parse_call(WORK, &call(&[(&option, &value)])).unwrap_err(),
            CallError::UnknownOption { step: "work", option: option.clone(), value: value.clone() }
        );
    }

    #[test]
    fn duplicate_options_and_unknown_words_are_refused(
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
            CallError::DuplicateOption { option: option.to_owned(), value: second.clone() }
        );

        prop_assume!(Choice::parse(&word).is_none());
        prop_assert_eq!(
            parse_call(WORK, &call(&[("issue", "a"), ("choice", &word)])).unwrap_err(),
            CallError::InvalidValue {
                option: "choice",
                value: word.clone(),
                choices: vec!["first", "second", "third"],
            }
        );
    }
}

#[test]
fn wrong_calls_are_refused() {
    let cases: [(&str, Result<(), CallError>, CallError); 2] = [
        (
            "an internal step by name",
            parse_target::<TestStage>("list").map(|_| ()),
            CallError::UnknownStep {
                stage: "test",
                name: "list".to_owned(),
            },
        ),
        (
            "a required option left out",
            parse_call(WORK, &call(&[("choice", "first")])).map(|_| ()),
            CallError::MissingOption { option: "issue" },
        ),
    ];
    for (name, actual, expected) in cases {
        assert_eq!(actual, Err(expected), "{name}");
    }
}

#[test]
fn names_round_trip() {
    for s in TestStage::STEPS {
        let definition = TestStage::definition(*s);
        assert_eq!(
            step_named::<TestStage>(definition.name),
            Some(*s),
            "{}",
            definition.name
        );
        if definition.visibility == Visibility::Public {
            assert_eq!(
                parse_target::<TestStage>(definition.name),
                Ok(Target::Step(*s)),
                "{}",
                definition.name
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

/// Returns a repository state with `issues` in landing order, the waiting
/// `units`, and the owner's `selection` of issues.
fn repo_state(issues: &[&str], units: &[u32], selection: Option<&str>) -> RepoState {
    RepoState {
        issues: issues.iter().map(|i| slug_of(i)).collect(),
        units: units.to_vec(),
        selection: selection.map(str::to_owned),
    }
}

/// Returns the run state of a run at `issue`, with the choices `choices` and
/// the steps shown last `last_shown`, each as the text of a value per issue.
fn state_at(issue: &str, choices: &str, last_shown: &str) -> RunState {
    let mut state = RunState::default();
    state.insert(&ISSUE, slug_of(issue));
    state.insert(
        &CHOICES,
        PerIssue::parse(choices).expect("a test names valid choices"),
    );
    state.insert(
        &LAST_SHOWN,
        PerIssue::parse(last_shown).expect("a test names valid steps"),
    );
    state
}

/// Returns an option that the transition filled with `text`.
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

/// What a case of `the_table_answers_each_shape` asks the table.
enum Ask {
    Initial,
    Content(TestStep),
}

/// What the table answers a case.
#[derive(Debug, PartialEq)]
enum Answer {
    Initial(TestStep),
    Content(StepContent<TestStage>),
}

/// Returns the content of `List` with `next`.
fn list_content(next: Vec<NextCommand<TestStage>>) -> Answer {
    Answer::Content(StepContent {
        title: "The issues of this run",
        templates: vec!["list"],
        next,
    })
}

/// Returns the content of `Reply` with `next`.
fn reply_content(next: Vec<NextCommand<TestStage>>) -> Answer {
    Answer::Content(StepContent {
        title: "Act on the owner's reply",
        templates: vec!["reply"],
        next,
    })
}

/// Returns the content of `Show` with `templates`, for issue `a`.
fn show_content(templates: Vec<&'static str>) -> Answer {
    Answer::Content(StepContent {
        title: "Show the work",
        templates,
        next: vec![command(
            "the owner answered",
            Target::Step(TestStep::Reply),
            vec![filled("issue", "a")],
        )],
    })
}

/// Checks one case per shape of the test table. A shape is one kind of
/// behavior that a stage's step has, such as a skipped step, a transition
/// that its values leave out or a template that a capability adds. The
/// values of a transition are the run state that its command carries.
/// `state_at` gives the choices and the steps shown last as
/// `<issue>=<value>`, where the value of a step shown last is its name.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per shape of the test table"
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
    // The transition to `open` needs the unit that the owner named, although
    // `open` also takes a call without one.
    let unit_option = || NextOption {
        name: "unit",
        value: OptionValue::Unfilled(Need::Required),
        choices: Vec::new(),
    };
    let mut earlier_selection = RunState::default();
    earlier_selection.insert(&SELECTION, "earlier words".to_owned());
    let handover: Capabilities = [Capability::Handover].into_iter().collect();
    let none = Capabilities::default();

    let cases: Vec<(&str, RepoState, RunState, &Capabilities, Ask, Answer)> = vec![
        (
            "the initial step is Stop without issues",
            repo_state(&[], &[1, 2], None),
            RunState::default(),
            &none,
            Ask::Initial,
            Answer::Initial(TestStep::Stop),
        ),
        (
            "the initial step is List with issues",
            repo_state(&["a", "b"], &[1, 2], None),
            RunState::default(),
            &none,
            Ask::Initial,
            Answer::Initial(TestStep::List),
        ),
        (
            "the transition to open leaves out the owner's selection where its values carry none, although the run holds an earlier one",
            repo_state(&["a", "b"], &[1, 2], None),
            earlier_selection,
            &none,
            Ask::Content(TestStep::List),
            list_content(vec![
                to_first(),
                command(NAMED_UNIT, Target::Open, vec![unit_option()]),
            ]),
        ),
        (
            "the transition to open shows the owner's selection where its values carry it",
            repo_state(&["a", "b"], &[1, 2], Some("a and b")),
            RunState::default(),
            &none,
            Ask::Content(TestStep::List),
            list_content(vec![
                to_first(),
                command(
                    NAMED_UNIT,
                    Target::Open,
                    vec![unit_option(), filled("selection", "a and b")],
                ),
            ]),
        ),
        (
            "the transition to open is left out with one unit",
            repo_state(&["a", "b"], &[1], Some("a and b")),
            RunState::default(),
            &none,
            Ask::Content(TestStep::List),
            list_content(vec![to_first()]),
        ),
        (
            "the next issue without a choice leads to Ask, although the current issue has one",
            repo_state(&["a", "b"], &[1], None),
            state_at("a", "a=first", "a=show"),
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
            repo_state(&["a", "b"], &[1], None),
            state_at("a", "a=first,b=second", "a=preview"),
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
            "the last issue leaves out the transition to the next issue",
            repo_state(&["a", "b"], &[1], None),
            state_at("b", "", ""),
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
            repo_state(&["a", "b"], &[1], None),
            state_at("a", "", ""),
            &none,
            Ask::Content(TestStep::Ask),
            Answer::Content(StepContent {
                title: "Ask for a choice",
                templates: vec!["ask"],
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
            "a session with the handover gets the handover template",
            repo_state(&["a", "b"], &[1], None),
            state_at("a", "", ""),
            &handover,
            Ask::Content(TestStep::Show),
            show_content(vec!["show", "handover"]),
        ),
        (
            "a session without the handover gets no handover template",
            repo_state(&["a", "b"], &[1], None),
            state_at("a", "", ""),
            &none,
            Ask::Content(TestStep::Show),
            show_content(vec!["show"]),
        ),
    ];

    for (name, repo, state, capabilities, ask, expected) in cases {
        let cx = Context {
            repo: &repo,
            state: &state,
            capabilities,
        };
        let actual = match ask {
            Ask::Initial => first_step(&cx).map(Answer::Initial),
            Ask::Content(s) => content(s, &cx).map(Answer::Content),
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
/// and whose repository state is the initial step of a run.
struct BrokenStage;

const WORD: StateKey<String> = StateKey::for_run("word");

const WORD_OPTIONS: &[CommandOption] = &[CommandOption {
    key: WORD.spec(),
    source: Source::Transition,
}];

/// Returns the definition named `name` with one transition to `to` that
/// shows `options`, or with none where `to` is `None`. `guard` is the
/// definition's test of whether the step is enabled.
fn broken_definition(
    name: &'static str,
    to: Option<BrokenStep>,
    options: &'static [CommandOption],
    guard: Option<fn(&Context<BrokenStage>) -> bool>,
) -> StepDefinition<BrokenStage> {
    StepDefinition {
        name,
        title: name,
        visibility: Visibility::Public,
        params: &[],
        templates: |_| Vec::new(),
        transitions: to
            .map(|s| StepTransition {
                label: "go",
                to: Destination::Fixed(s),
                options,
                values: |_| Some(RunState::default()),
            })
            .into_iter()
            .collect(),
        guard,
    }
}

/// Returns `Gated` where the run's `word` is `gated`, and else `Accepting`.
fn gated_by_word(cx: &Context<BrokenStage>) -> BrokenStep {
    if cx.state.get(&WORD).is_some_and(|w| w == "gated") {
        BrokenStep::Gated
    } else {
        BrokenStep::Accepting
    }
}

/// Returns the definition of `ToComputed`, whose transition carries the word
/// `gated` to a destination computed from it. The run holds no word, so only
/// a destination computed from the carried values leads to `Gated`, whose
/// guard fails. One computed from the run's own state would lead to
/// `Accepting`, whose guard passes.
fn to_computed_definition() -> StepDefinition<BrokenStage> {
    let mut definition = broken_definition("to-computed", None, &[], None);
    definition.transitions.push(StepTransition {
        label: "go",
        to: Destination::Computed(gated_by_word),
        options: &[],
        values: |_| {
            let mut state = RunState::default();
            state.insert(&WORD, "gated".to_owned());
            Some(state)
        },
    });
    definition
}

impl Stage for BrokenStage {
    type Step = BrokenStep;
    type RepoState = BrokenStep;

    const NAME: &'static str = "broken";

    // `Gated` comes last, so no step from it on has a guard that passes.
    const STEPS: &'static [BrokenStep] = &[
        BrokenStep::ToGated,
        BrokenStep::ToUnlisted,
        BrokenStep::ToMismatch,
        BrokenStep::ToComputed,
        BrokenStep::Accepting,
        BrokenStep::Gated,
    ];

    const OPEN_PARAMS: &'static [Parameter] = &[];

    fn definition(s: BrokenStep) -> StepDefinition<Self> {
        match s {
            BrokenStep::ToGated => {
                broken_definition("to-gated", Some(BrokenStep::Gated), &[], None)
            }
            BrokenStep::ToUnlisted => {
                broken_definition("to-unlisted", Some(BrokenStep::Unlisted), &[], None)
            }
            // `Accepting` takes no option, and the transition shows `word`.
            BrokenStep::ToMismatch => broken_definition(
                "to-mismatch",
                Some(BrokenStep::Accepting),
                WORD_OPTIONS,
                None,
            ),
            BrokenStep::ToComputed => to_computed_definition(),
            BrokenStep::Accepting => broken_definition("accepting", None, &[], None),
            BrokenStep::Gated => broken_definition("gated", None, &[], Some(|_| false)),
            BrokenStep::Unlisted => broken_definition("unlisted", None, &[], None),
        }
    }

    fn initial(cx: &Context<Self>) -> BrokenStep {
        *cx.repo
    }

    fn derive_state(_: Target<Self>, _: &BrokenStep, state: RunState) -> RunState {
        state
    }
}

#[test]
fn table_defects_are_reported() {
    let no_enabled_step = TableError::NoEnabledStep {
        stage: "broken",
        from: "gated",
    };
    let not_listed = TableError::NotListed {
        stage: "broken",
        step: "unlisted",
    };
    // Each case is a name, the initial step, the step whose content it asks
    // for or `None` for the initial step, and the defect. `content` reads no
    // initial step, so those cases give `ToGated` as any initial step.
    let cases = [
        (
            "an initial step from which no step has a passing guard",
            BrokenStep::Gated,
            None,
            &no_enabled_step,
        ),
        (
            "an initial step that the list of steps lacks",
            BrokenStep::Unlisted,
            None,
            &not_listed,
        ),
        (
            "a destination from which no step has a passing guard",
            BrokenStep::ToGated,
            Some(BrokenStep::ToGated),
            &no_enabled_step,
        ),
        // This case fails where the destination is computed from the run's
        // state in place of the carried values, or where its skip is left
        // out.
        (
            "a computed destination from which no step has a passing guard",
            BrokenStep::ToGated,
            Some(BrokenStep::ToComputed),
            &no_enabled_step,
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
            &TableError::OptionNotAccepted {
                stage: "broken",
                transition: "go",
                option: "word",
            },
        ),
    ];
    let none = Capabilities::default();
    let state = RunState::default();
    for (name, initial, step, expected) in cases {
        let cx = Context::<BrokenStage> {
            repo: &initial,
            state: &state,
            capabilities: &none,
        };
        let actual = match step {
            None => first_step(&cx).err(),
            Some(s) => content(s, &cx).err(),
        };
        assert_eq!(actual.as_ref(), Some(expected), "{name}");
    }
}

// The run state from one step to the next

/// Parses a call of `step` with `options`, and returns the run state that
/// the call sees in a run whose recorded state is `recorded`.
fn state_of_call(
    step: TestStep,
    repo: &RepoState,
    recorded: RunState,
    options: &[(&str, &str)],
) -> RunState {
    let t = Target::<TestStage>::Step(step);
    let call = parse_call(t, &call(options)).expect("a test sends a valid call");
    call_state(t, repo, recorded, call)
}

proptest! {
    #[test]
    fn a_run_keeps_run_scoped_state_and_drops_step_scoped_state(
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
        // 4. `open` keeps none of the run's state, and with one waiting unit
        //    it derives the unit that the call does not name.

        // A later issue equal to the first could not show that the call
        // replaces the run's issue.
        prop_assume!(first != later);
        let repo = repo_state(&[], &[unit], None);
        let mut recorded = RunState::default();
        recorded.insert(&ISSUE, first);

        // 1. work
        let worked = state_of_call(
            TestStep::Work,
            &repo,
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
        let kept = state_of_call(TestStep::Preview, &repo, kept, &[("issue", later.as_str())])
            .after_step();
        // The stage records the step shown last by its name.
        let preview = Slug::parse("preview").expect("`preview` is a slug");
        prop_assert_eq!(
            kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)),
            Some(&preview)
        );
        let kept = state_of_call(TestStep::Show, &repo, kept, &[("issue", later.as_str())])
            .after_step();
        let show = Slug::parse("show").expect("`show` is a slug");
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

        // 3. report
        let reported = state_of_call(
            TestStep::Report,
            &repo,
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
        let opened = call_state::<TestStage>(Target::Open, &repo, kept.clone(), named);
        prop_assert_eq!(opened.get(&ISSUE), None);
        prop_assert_eq!(opened.get(&CHOICES), None);
        prop_assert_eq!(opened.get(&LAST_SHOWN), None);
        prop_assert_eq!(opened.get(&UNIT), Some(&other));
        let derived = call_state::<TestStage>(Target::Open, &repo, kept, RunState::default());
        prop_assert_eq!(derived.get(&UNIT), Some(&unit));
    }
}
