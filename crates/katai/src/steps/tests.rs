//! The tests of the step engine. Most run on the test stage, and the tests of
//! a defective definition run on `BrokenStage`. No command reaches the step
//! engine yet, and its functions touch nothing outside the process, so the
//! tests are unit tests of these functions.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use clap::Parser as _;
use proptest::prelude::*;

use super::format::{FrameValues, Ownership, format_call_error, format_refusal, format_step};
use super::test_stage::{
    APPROVED, AskTemplate, CHOICE, CHOICES, Choice, HandoverTemplate, LAST_SHOWN, ListTemplate,
    NoWorkItemTemplate, PreviewTemplate, ReplyTemplate, RepoState, ReportTemplate, SELECTION,
    START_AT, ShowTemplate, TestStage, TestStep, WORK_ITEM, WorkTemplate,
};
use super::{
    Answer, Arrival, AskingRulesTemplate, CallError, CallNotOfferedTemplate, CommandOption,
    Context, CurrentStep, Destination, Need, NextCommand, NextOption, OptionValue,
    OwnerMessageRulesTemplate, Parameter, PerWorkItem, RecordedValueError, Refusal, RunState, Slug,
    Source, StageDefect, StageDefinition, StateKey, StateScope, StepContent, StepDefinition,
    StepNotBuiltTemplate, StepTexts, StepTransition, Target, Token, answer_call, call_state,
    commands_to_itself, content, format_missing_setting, parse_call, parse_run_state, parse_target,
    render_text,
};
use crate::adapter::{Capabilities, Capability};
use crate::event::StepCall;
use crate::event::tests::{checkout_path_of, drawn_value_text};
use crate::folders::repository_settings_path;
use crate::slug::drawn_slug;
use crate::stage_settings::{
    JUDGE_MODEL, LayeredSettings, MILESTONE_ORDER, SettingDefinition, describe_expected_value,
    parse_setting_assignments, repository_setting_keys,
};
use crate::typed_key::{TextSerializable, UntypedKey};
use crate::word_enum::WordEnum;
use crate::{Cli, Command, SettingsCommand};

mod stage_templates;

/// Draws a choice.
fn choice() -> impl Strategy<Value = Choice> {
    proptest::sample::select(Choice::ALL)
}

/// Draws the target of a call, `start` or a step of the test stage, with the
/// word that a call names it by.
fn target() -> impl Strategy<Value = (Target<TestStage>, &'static str)> {
    let steps = TestStage::STEPS
        .iter()
        .map(|s| (Target::Step(*s), TestStage::definition(*s).name));
    proptest::sample::select(
        std::iter::once((Target::Start, "start"))
            .chain(steps)
            .collect::<Vec<_>>(),
    )
}

/// Draws any step of the test stage.
fn step() -> impl Strategy<Value = TestStep> {
    proptest::sample::select(TestStage::STEPS)
}

/// Returns the steps of the test stage whose definition has texts, as
/// `StepTexts::Built`. A run can be at each of them and at no other step.
fn built_steps() -> Vec<TestStep> {
    TestStage::STEPS
        .iter()
        .copied()
        .filter(|s| !matches!(TestStage::definition(*s).texts, StepTexts::NotBuilt))
        .collect()
}

/// Draws a step of the test stage that is built.
fn built_step() -> impl Strategy<Value = TestStep> {
    proptest::sample::select(built_steps())
}

/// Draws the slug of a step that a run shows, `preview` or `show`.
fn shown_step() -> impl Strategy<Value = Slug> {
    proptest::sample::select(vec!["preview", "show"])
        .prop_map(|n| Slug::parse(n).expect("a step's name is a slug"))
}

/// Pairs each work item of `work_items` with the draw at its position. A work
/// item whose draw is `None` gets no pair, and a draw beyond the last work
/// item is dropped.
fn paired_draws<T: Clone>(
    work_items: &[Slug],
    draws: &[Option<T>],
) -> impl Iterator<Item = (Slug, T)> {
    work_items
        .iter()
        .zip(draws)
        .filter_map(|(i, d)| d.clone().map(|v| (i.clone(), v)))
}

/// Returns a value per work item that holds the pairs of `paired_draws`. Where
/// a slug comes twice in `work_items`, its later pair replaces the earlier
/// one, as it does in a map that collects the pairs.
fn per_work_item<T: Token>(work_items: &[Slug], draws: &[Option<T>]) -> PerWorkItem<T> {
    paired_draws(work_items, draws).fold(PerWorkItem::default(), |m, (i, v)| m.with(i, v))
}

/// A value whose text holds `=`, as `x=y`. No value of the test stage has
/// such a text, and a value per work item still has to read it back.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Assignment(String);

impl TextSerializable for Assignment {
    fn parse(text: &str) -> Option<Self> {
        (text.contains('=') && !text.contains(',')).then(|| Self(text.to_owned()))
    }

    fn to_text(&self) -> String {
        self.0.clone()
    }
}

impl Token for Assignment {}

/// Returns the options of a call, each a name and the text of its value.
fn call(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

/// Returns the call of `target` with `options`, as the event of a step keeps it.
fn step_call(target: &str, options: &[(&str, &str)]) -> StepCall {
    StepCall {
        target: target.to_owned(),
        options: call(options).into_iter().collect(),
    }
}

const WORK: Target<TestStage> = Target::Step(TestStep::Work);

/// Returns settings in which the repository gives the order of the milestones,
/// the one setting that a step of the test stage asks for.
pub(crate) fn milestone_order_given() -> LayeredSettings {
    let order = ("milestone_order".to_owned(), "by number".to_owned());
    parse_setting_assignments(&[order]).expect("the value is a text")
}

proptest! {
    #[test]
    fn a_value_per_work_item_that_holds_an_equals_sign_reads_back(
        assignments in proptest::collection::vec((drawn_slug(), "[a-z]{1,4}=[a-z]{1,4}"), 0..5),
    ) {
        // Each pair splits at its first `=`.
        let assignments = assignments
            .into_iter()
            .fold(PerWorkItem::default(), |m, (i, v)| m.with(i, Assignment(v)));
        prop_assert_eq!(PerWorkItem::parse(&assignments.to_text()), Some(assignments));
    }
}

// The answers of the step engine on the test stage

/// Returns the slug `t`.
fn slug_of(t: &str) -> Slug {
    Slug::parse(t).expect("a test names a valid slug")
}

/// Returns a repository state with `work_items` in landing order, the owner's
/// `selection` of work items, and the settings of `milestone_order_given`.
fn repo_state(work_items: &[&str], selection: Option<&str>) -> RepoState {
    RepoState {
        work_items: work_items.iter().map(|i| slug_of(i)).collect(),
        selection: selection.map(str::to_owned),
        settings: milestone_order_given(),
    }
}

/// Returns the run state of a run at `work_item`, with the choices `choices`
/// and the steps shown last `last_shown`, each as the text of a value per
/// work item.
fn state_at(work_item: &str, choices: &str, last_shown: &str) -> RunState {
    let mut state = RunState::default();
    state.insert(&WORK_ITEM, slug_of(work_item));
    state.insert(
        &CHOICES,
        PerWorkItem::parse(choices).expect("a test names valid choices"),
    );
    state.insert(
        &LAST_SHOWN,
        PerWorkItem::parse(last_shown).expect("a test names valid steps"),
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

/// Returns the text of the refusal of a call that leads to `step`, a step of
/// `stage` that is not built.
fn not_built_text(stage: &str, step: &str) -> String {
    render_text(&StepNotBuiltTemplate { stage, step })
}

const FIRST_WORK_ITEM: &str = "work on the first work item";
const START_AT_PICKED: &str = "the owner picked the work item to start at";
const NEXT_WORK_ITEM: &str = "the owner approved, and a work item follows";
const CHANGES: &str = "the owner asked for changes";
const REMARKS: &str = "the owner approved with remarks";
const LAST_WORK_ITEM: &str = "the owner approved the last work item";

/// What a case of `the_step_engine_answers_each_shape` asks the step engine.
enum Query {
    Call(Target<TestStage>),
    Content(TestStep),
}

/// What the step engine answers a case.
#[derive(Debug, PartialEq)]
enum Response {
    Call(Result<Answer<TestStage>, Refusal<TestStage>>),
    Content(StepContent<TestStage>),
}

/// Returns the content of `List` for the work items `work_items`, with
/// `next`.
fn list_content(work_items: &[&str], next: Vec<NextCommand<TestStage>>) -> Response {
    let work_items: Vec<Slug> = work_items.iter().map(|i| slug_of(i)).collect();
    Response::Content(StepContent {
        title: "The work items of this run",
        texts: vec![render_text(&ListTemplate {
            work_items: &work_items,
        })],
        next,
    })
}

/// Returns the content of `Reply` for `work_item`, with `next`.
fn reply_content(work_item: &str, next: Vec<NextCommand<TestStage>>) -> Response {
    Response::Content(StepContent {
        title: "Act on the owner's reply",
        texts: vec![render_text(&ReplyTemplate {
            work_item: &slug_of(work_item),
        })],
        next,
    })
}

/// Returns `own`, the texts of a step that asks the owner, with the rules for
/// asking and for writing to the owner below them.
fn with_asking_rules(mut own: Vec<String>) -> Vec<String> {
    own.push(render_text(&AskingRulesTemplate));
    own.push(render_text(&OwnerMessageRulesTemplate));
    own
}

/// Returns the content titled `title` with the step's own texts `own`, both
/// sets of shared rules and one command, which leads to `Reply` for work
/// item `a`, as `Preview` and `Show` have it.
fn shown_content(title: &'static str, own: Vec<String>) -> Response {
    Response::Content(StepContent {
        title,
        texts: with_asking_rules(own),
        next: vec![command(
            "the owner answered",
            Target::Step(TestStep::Reply),
            vec![filled("work-item", "a")],
        )],
    })
}

/// Checks one case per shape of the test stage. A shape is one kind of answer
/// that a stage's definition can lead to, and the name of each case says
/// which. Examples are a skipped step, a transition left out, a text with a
/// value of the run, a text added for a capability of the session, and the
/// refusal at `start`.
/// The expected texts come from the templates themselves, so a case checks
/// that the step uses its own template with the right values, and not how
/// the text is worded.
/// The values of a transition decide where its command leads and fill the
/// options that the command shows. `state_at` gives the choices and the
/// steps shown last as `<work item>=<value>`, where the value of a step shown
/// last is its name.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per shape of the test stage"
)]
fn the_step_engine_answers_each_shape() {
    let words = vec!["first", "second", "third"];
    let to_first = || {
        command(
            FIRST_WORK_ITEM,
            Target::Step(TestStep::Ask),
            vec![filled("work-item", "a")],
        )
    };
    // The transition to `start` needs the work item that the owner picked,
    // although `start` also takes a call without one.
    let start_at_option = || NextOption {
        name: "start-at",
        value: OptionValue::Unfilled(Need::Required),
        choices: Vec::new(),
    };
    let mut earlier_selection = RunState::default();
    earlier_selection.insert(&SELECTION, "earlier words".to_owned());
    let handover: Capabilities = [Capability::Handover].into_iter().collect();
    let none = Capabilities::default();
    let a = slug_of("a");
    let show_text = || render_text(&ShowTemplate { work_item: &a });

    let cases: Vec<(&str, RepoState, RunState, &Capabilities, Query, Response)> = vec![
        (
            "a run without work items is refused",
            repo_state(&[], None),
            RunState::default(),
            &none,
            Query::Call(Target::Start),
            Response::Call(Err(Refusal {
                text: render_text(&NoWorkItemTemplate),
                next: Vec::new(),
            })),
        ),
        (
            "start with work items answers List",
            repo_state(&["a", "b"], None),
            RunState::default(),
            &none,
            Query::Call(Target::Start),
            Response::Call(Ok(Answer {
                step: TestStep::List,
                arrival: Arrival::Start,
            })),
        ),
        (
            "the transition to start leaves out the owner's selection where its values hold none, although the run holds an earlier one",
            repo_state(&["a", "b"], None),
            earlier_selection,
            &none,
            Query::Content(TestStep::List),
            list_content(
                &["a", "b"],
                vec![
                    to_first(),
                    command(START_AT_PICKED, Target::Start, vec![start_at_option()]),
                ],
            ),
        ),
        (
            "the transition to start shows the owner's selection where its values hold it",
            repo_state(&["a", "b"], Some("a and b")),
            RunState::default(),
            &none,
            Query::Content(TestStep::List),
            list_content(
                &["a", "b"],
                vec![
                    to_first(),
                    command(
                        START_AT_PICKED,
                        Target::Start,
                        vec![start_at_option(), filled("selection", "a and b")],
                    ),
                ],
            ),
        ),
        // With one work item the run has no other work item to start at, so
        // `start_at_values` leaves the transition out.
        (
            "the transition to start is left out with one work item",
            repo_state(&["a"], Some("a")),
            RunState::default(),
            &none,
            Query::Content(TestStep::List),
            list_content(&["a"], vec![to_first()]),
        ),
        // The changes and the remarks lead to one step with one work item.
        // `content` panics where one call could match two commands, and it
        // does not here, because only one of the two shows `approved`.
        (
            "the next work item without a choice leads to Ask, although the current work item has one",
            repo_state(&["a", "b"], None),
            state_at("a", "a=first", "a=show"),
            &none,
            Query::Content(TestStep::Reply),
            reply_content(
                "a",
                vec![
                    command(
                        CHANGES,
                        Target::Step(TestStep::Show),
                        vec![filled("work-item", "a")],
                    ),
                    command(
                        REMARKS,
                        Target::Step(TestStep::Show),
                        vec![filled("work-item", "a"), filled("approved", "a")],
                    ),
                    command(
                        NEXT_WORK_ITEM,
                        Target::Step(TestStep::Ask),
                        vec![filled("work-item", "b"), filled("approved", "a")],
                    ),
                ],
            ),
        ),
        (
            "the next work item with a choice skips Ask, and the changes lead to the step shown last",
            repo_state(&["a", "b"], None),
            state_at("a", "a=first,b=second", "a=preview"),
            &none,
            Query::Content(TestStep::Reply),
            reply_content(
                "a",
                vec![
                    command(
                        CHANGES,
                        Target::Step(TestStep::Preview),
                        vec![filled("work-item", "a")],
                    ),
                    command(
                        REMARKS,
                        Target::Step(TestStep::Preview),
                        vec![filled("work-item", "a"), filled("approved", "a")],
                    ),
                    command(
                        NEXT_WORK_ITEM,
                        Target::Step(TestStep::Work),
                        vec![filled("work-item", "b"), filled("approved", "a")],
                    ),
                ],
            ),
        ),
        (
            "the last work item leaves out the transition to the next work item",
            repo_state(&["a", "b"], None),
            state_at("b", "", ""),
            &none,
            Query::Content(TestStep::Reply),
            reply_content(
                "b",
                vec![
                    // The run showed no step for `b` yet, so the changes lead to
                    // `Show`, as `last_shown` gives it then.
                    command(
                        CHANGES,
                        Target::Step(TestStep::Show),
                        vec![filled("work-item", "b")],
                    ),
                    command(
                        REMARKS,
                        Target::Step(TestStep::Show),
                        vec![filled("work-item", "b"), filled("approved", "b")],
                    ),
                    command(
                        LAST_WORK_ITEM,
                        Target::Step(TestStep::Report),
                        vec![filled("work-item", "b"), filled("approved", "b")],
                    ),
                ],
            ),
        ),
        (
            "Ask has the rules for asking, requires the choice and lists the words of Choice, although Work takes it as optional",
            repo_state(&["a", "b"], None),
            state_at("a", "", ""),
            &none,
            Query::Content(TestStep::Ask),
            Response::Content(StepContent {
                title: "Ask for a choice",
                texts: with_asking_rules(vec![render_text(&AskTemplate { work_item: &a })]),
                next: vec![command(
                    "the owner answered",
                    Target::Step(TestStep::Work),
                    vec![
                        filled("work-item", "a"),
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
            "Ask prints only the text on the missing setting, and leads only back to itself, where no scope gives the setting",
            RepoState {
                settings: LayeredSettings::default(),
                ..repo_state(&["a", "b"], None)
            },
            state_at("a", "", ""),
            &none,
            Query::Content(TestStep::Ask),
            Response::Content(StepContent {
                title: "Ask for a choice",
                texts: with_asking_rules(vec![format_missing_setting(
                    MILESTONE_ORDER.untyped_key(),
                )]),
                next: vec![command(
                    "the setting is recorded",
                    Target::Step(TestStep::Ask),
                    vec![filled("work-item", "a")],
                )],
            }),
        ),
        (
            "Work names its work item, and offers the step that is not built",
            repo_state(&["a", "b"], None),
            state_at("a", "", ""),
            &none,
            Query::Content(TestStep::Work),
            Response::Content(StepContent {
                title: "Work on the work item",
                texts: vec![render_text(&WorkTemplate { work_item: &a })],
                next: vec![
                    command(
                        "the work is done",
                        Target::Step(TestStep::Show),
                        vec![filled("work-item", "a")],
                    ),
                    command(
                        "the work needs an inspection",
                        Target::Step(TestStep::Inspect),
                        vec![filled("work-item", "a")],
                    ),
                ],
            }),
        ),
        (
            "Preview gets the handover text as Show does",
            repo_state(&["a", "b"], None),
            state_at("a", "", ""),
            &handover,
            Query::Content(TestStep::Preview),
            shown_content(
                "Show a preview",
                vec![
                    render_text(&PreviewTemplate { work_item: &a }),
                    render_text(&HandoverTemplate),
                ],
            ),
        ),
        (
            "a session with the handover gets the handover text",
            repo_state(&["a", "b"], None),
            state_at("a", "", ""),
            &handover,
            Query::Content(TestStep::Show),
            shown_content(
                "Show the work",
                vec![show_text(), render_text(&HandoverTemplate)],
            ),
        ),
        (
            "a session without the handover gets no handover text",
            repo_state(&["a", "b"], None),
            state_at("a", "", ""),
            &none,
            Query::Content(TestStep::Show),
            shown_content("Show the work", vec![show_text()]),
        ),
        (
            "Report has a text without values, the rules for writing and no command",
            repo_state(&["a", "b"], None),
            state_at("b", "", ""),
            &none,
            Query::Content(TestStep::Report),
            Response::Content(StepContent {
                title: "Post the report",
                texts: vec![
                    render_text(&ReportTemplate),
                    render_text(&OwnerMessageRulesTemplate),
                ],
                next: Vec::new(),
            }),
        ),
    ];

    for (name, repo, state, capabilities, query, expected) in cases {
        let cx = Context {
            repo: &repo,
            state: &state,
            capabilities,
            current_stage: None,
        };
        let actual = match query {
            Query::Call(t) => Response::Call(answer_call(None, t, &RunState::default(), &cx)),
            Query::Content(s) => Response::Content(content(s, &cx)),
        };
        assert_eq!(actual, expected, "{name}");
    }
}

/// What a test gave a run, as plain values that it keeps beside the run state:
/// the work item that the run is at, and the choice and the step shown last of
/// each work item that has one. A run as a `start` left it has none of them.
/// `expected_content` reads these values and not the run state, in which a
/// guard and a destination of the test stage look a value per work item up. A
/// lookup that answers with the value of another work item would give the
/// expected content the same wrong value.
#[derive(Default)]
struct GivenRun {
    work_item: Option<Slug>,
    choices: BTreeMap<Slug, Choice>,
    last_shown: BTreeMap<Slug, Slug>,
}

/// Returns the target of a command that leads to `Ask` for `work_item`: `Work`
/// where `run` has a choice for that work item, because a run skips `Ask`
/// then, and else `Ask`. The work item is the one that the command carries,
/// which can be another than the run's own.
fn ask_unless_chosen(run: &GivenRun, work_item: &Slug) -> Target<TestStage> {
    Target::Step(if run.choices.contains_key(work_item) {
        TestStep::Work
    } else {
        TestStep::Ask
    })
}

/// Returns the commands that `List` has to offer for the work items and the
/// selection of `repo`, in the run `run`. Panics where `repo` has no work
/// item.
fn expected_list_commands(repo: &RepoState, run: &GivenRun) -> Vec<NextCommand<TestStage>> {
    let first = repo
        .work_items
        .first()
        .expect("a run at `List` has a work item");
    let mut next = vec![command(
        "work on the first work item",
        ask_unless_chosen(run, first),
        vec![filled("work-item", first.as_str())],
    )];
    // With one work item the run has no other work item to start at, so the
    // command back to `start` is left out.
    if repo.work_items.len() > 1 {
        // The command requires the work item that the owner picked, although
        // `start` also takes a call without one.
        let mut options = vec![NextOption {
            name: "start-at",
            value: OptionValue::Unfilled(Need::Required),
            choices: Vec::new(),
        }];
        // The command shows the selection that the stage read for this call.
        // A selection that an earlier call left in the run is not shown.
        let selection = repo.selection.as_deref();
        options.extend(selection.map(|words| filled("selection", words)));
        next.push(command(
            "the owner picked the work item to start at",
            Target::Start,
            options,
        ));
    }
    next
}

/// Returns the step's own text of `Ask` and its commands, for the run `run` at
/// `work_item`.
fn expected_ask(
    run: &GivenRun,
    work_item: &Slug,
    has_milestone_order: bool,
) -> (String, Vec<NextCommand<TestStage>>) {
    let of_work_item = filled("work-item", work_item.as_str());
    if has_milestone_order {
        // The command requires the choice and lists the words of `Choice`,
        // although `Work` takes the choice as optional.
        let choice = NextOption {
            name: "choice",
            value: OptionValue::Unfilled(Need::Required),
            choices: vec!["first", "second", "third"],
        };
        let answered = command("the owner answered", WORK, vec![of_work_item, choice]);
        (render_text(&AskTemplate { work_item }), vec![answered])
    } else {
        // The text on the missing setting stands in place of the step's own,
        // and the only command leads back to `Ask`, or past it where the work
        // item has a choice.
        let recorded = command(
            "the setting is recorded",
            ask_unless_chosen(run, work_item),
            vec![of_work_item],
        );
        let text = format_missing_setting(MILESTONE_ORDER.untyped_key());
        (text, vec![recorded])
    }
}

/// Returns the commands that `Reply` has to offer in the run `run` at
/// `work_item`, for the work items of `repo`.
fn expected_reply_commands(
    repo: &RepoState,
    run: &GivenRun,
    work_item: &Slug,
) -> Vec<NextCommand<TestStage>> {
    // The changes lead back to the step that the run showed last for its
    // work item, and to `Show` where it showed none yet.
    let shown = run.last_shown.get(work_item);
    let back = Target::Step(if shown.is_some_and(|s| s.as_str() == "preview") {
        TestStep::Preview
    } else {
        TestStep::Show
    });
    let of_work_item = || filled("work-item", work_item.as_str());
    let approved = || filled("approved", work_item.as_str());
    let mut following = repo.work_items.iter().skip_while(|i| *i != work_item);
    let approval = match following.nth(1) {
        // The choice of the work item that follows decides whether the run
        // skips `Ask`, and the choice of the run's own work item does not.
        Some(next) => command(
            "the owner approved, and a work item follows",
            ask_unless_chosen(run, next),
            vec![filled("work-item", next.as_str()), approved()],
        ),
        None => command(
            "the owner approved the last work item",
            Target::Step(TestStep::Report),
            vec![of_work_item(), approved()],
        ),
    };
    vec![
        // The changes and the remarks lead to one step with one work item.
        // `content` panics where one call could match two commands, and it
        // does not here, because only one of the two shows `approved`.
        command("the owner asked for changes", back, vec![of_work_item()]),
        command(
            "the owner approved with remarks",
            back,
            vec![of_work_item(), approved()],
        ),
        approval,
    ]
}

/// Returns the content that the test stage has to answer for step `at`, in
/// each shape of the stage. A shape is one kind of answer that a stage's
/// definition can lead to, such as a skipped step, a transition left out, a
/// text with a value of the run, and a text added for a capability of the
/// session.
/// The function works the content out from what a test gave the run: the
/// work items and the selection of `repo`, the work item, the choices and the
/// steps shown last of `run`, whether the session can be handed over, and
/// whether a scope gives the order of the milestones. It reads no transition,
/// guard or destination of the stage's definition and no run state, so that a
/// mistake in one of them, or in a lookup of the run state, shows as a
/// difference to `content`.
/// The texts come from the templates themselves, so a comparison shows that a
/// step uses its own template with the right values, and not how the text is
/// worded.
/// Panics for `Inspect`, which is not built, and for another step than `List`
/// and `Report` where `run` has no work item.
fn expected_content(
    at: TestStep,
    repo: &RepoState,
    run: &GivenRun,
    has_handover: bool,
    has_milestone_order: bool,
) -> StepContent<TestStage> {
    let work_item = || {
        run.work_item
            .as_ref()
            .expect("a run at a step that names the work item holds it")
    };
    let to_reply = || {
        let of_work_item = filled("work-item", work_item().as_str());
        let reply = Target::Step(TestStep::Reply);
        vec![command("the owner answered", reply, vec![of_work_item])]
    };
    // A step that shows the owner the work has the text on the handover below
    // its own, where the session can be handed over to a fresh one.
    let shown_texts = |own: String| {
        let handover = has_handover.then(|| render_text(&HandoverTemplate));
        with_asking_rules(std::iter::once(own).chain(handover).collect())
    };
    let (title, texts, next) = match at {
        TestStep::List => {
            let work_items = &repo.work_items;
            let text = render_text(&ListTemplate { work_items });
            let next = expected_list_commands(repo, run);
            ("The work items of this run", vec![text], next)
        }
        TestStep::Ask => {
            let (own, next) = expected_ask(run, work_item(), has_milestone_order);
            ("Ask for a choice", with_asking_rules(vec![own]), next)
        }
        TestStep::Work => {
            let work_item = work_item();
            let text = render_text(&WorkTemplate { work_item });
            let of_work_item = || filled("work-item", work_item.as_str());
            let done = command(
                "the work is done",
                Target::Step(TestStep::Show),
                vec![of_work_item()],
            );
            // `Work` offers `Inspect` although the step is not built.
            let inspection = command(
                "the work needs an inspection",
                Target::Step(TestStep::Inspect),
                vec![of_work_item()],
            );
            ("Work on the work item", vec![text], vec![done, inspection])
        }
        TestStep::Inspect => panic!("no run is at a step that is not built"),
        TestStep::Preview => {
            let work_item = work_item();
            let text = render_text(&PreviewTemplate { work_item });
            ("Show a preview", shown_texts(text), to_reply())
        }
        TestStep::Show => {
            let work_item = work_item();
            let text = render_text(&ShowTemplate { work_item });
            ("Show the work", shown_texts(text), to_reply())
        }
        TestStep::Reply => {
            let work_item = work_item();
            let text = render_text(&ReplyTemplate { work_item });
            let next = expected_reply_commands(repo, run, work_item);
            ("Act on the owner's reply", vec![text], next)
        }
        // The text of `Report` names no value of the run, and only the rules
        // for writing to the owner follow it.
        TestStep::Report => {
            let texts = vec![
                render_text(&ReportTemplate),
                render_text(&OwnerMessageRulesTemplate),
            ];
            ("Post the report", texts, Vec::new())
        }
    };
    StepContent { title, texts, next }
}

/// Looks for each of `parts` in `text`, behind the place where it found the
/// part before. Returns the first part that is not there, or `None` where it
/// finds them all.
fn first_out_of_order<'a>(text: &str, parts: &'a [String]) -> Option<&'a str> {
    let mut rest = text;
    for part in parts {
        match rest.split_once(part.as_str()) {
            Some((_, behind)) => rest = behind,
            None => return Some(part),
        }
    }
    None
}

#[test]
fn missing_setting_text_says_what_the_setting_takes_and_holds_a_command_that_the_cli_parses() {
    // Any path serves as the checkout, because only the path below it counts.
    let checkout = checkout_path_of("/a/feed");
    let path = repository_settings_path(&checkout);
    // The text writes the path with `/` on every system.
    let file = path
        .strip_prefix(checkout.as_path())
        .expect("the settings file lies in the checkout")
        .to_string_lossy()
        .replace('\\', "/");
    for s in repository_setting_keys() {
        let text = format_missing_setting(s);
        assert!(text.contains(&describe_expected_value(s)), "{text}");
        assert!(text.contains(&format!("`{file}`")), "{file} in {text}");

        let (_, command) = text
            .split_once("`katai settings set ")
            .expect("the text holds the command");
        let (assignment, _) = command.split_once('`').expect("the command ends");
        // The value holds a `=` too, because an answer in prose may, and only
        // the first `=` ends the setting's name.
        let assignment = assignment.replace("<value>", "a=b");
        let cli = Cli::try_parse_from(["katai", "settings", "set", &assignment])
            .unwrap_or_else(|e| panic!("{assignment}: {e}"));
        let Command::Settings(SettingsCommand::Set { assignments }) = cli.command else {
            panic!("{assignment} is read as another command");
        };
        assert_eq!(assignments, [(s.name.to_owned(), "a=b".to_owned())]);
    }
}

// Calls held against the step that the run is at

/// Returns the section "Next" of the printed text `text`, from its heading to
/// the end, or `None` where the text has no such section.
pub(crate) fn next_section(text: &str) -> Option<&str> {
    text.find("\n## Next\n").map(|at| &text[at..])
}

/// Returns the commands that the printed text `text` shows under "Next", for
/// the labels `labels` in their order.
fn printed_commands(text: &str, labels: &[&str]) -> Vec<String> {
    let Some(section) = next_section(text) else {
        assert!(labels.is_empty(), "no section for {labels:?}: {text}");
        return Vec::new();
    };
    let mut rest = section
        .strip_prefix("\n## Next\n\n")
        .expect("an empty line follows the heading");
    // A value can hold a line feed, so the end of a line does not show where
    // an entry ends. Only the last entry has a known end, the end of the
    // text. So the loop starts with the last label, reads its entry and cuts
    // it off, which makes the entry before it the last one.
    let mut commands = Vec::new();
    for label in labels.iter().rev() {
        let (before, entry) = rest
            .rsplit_once(&format!("- {label}: `"))
            .unwrap_or_else(|| panic!("no entry `{label}`: {text}"));
        let command = entry
            .strip_suffix("`\n")
            .expect("a backtick and a line feed end an entry");
        commands.push(command.to_owned());
        rest = before;
    }
    assert_eq!(rest, "", "an entry without a label: {text}");
    commands.reverse();
    commands
}

/// Returns the call that a session sends for the printed command `command`,
/// as the word that names its target and its options. For the open options, the
/// session picks the choice `first` and starts at `start_at`.
/// Panics where the command does not name the test stage, where it lacks
/// `--work-unit` with the number that `work_unit_number` gives, and where an
/// open option shows another text than `<first|second|third>` or `<start-at>`,
/// or shows it in quotes.
pub(crate) fn read_command(
    command: &str,
    work_unit_number: Option<u32>,
    start_at: &Slug,
) -> (String, Vec<(String, String)>) {
    let words = shlex::split(command).expect("a shell splits the command");
    let after_stage = words
        .strip_prefix(["katai", "step", "test"].map(str::to_owned).as_slice())
        .unwrap_or_else(|| panic!("the command names another stage: {command}"));
    let (target, rest) = after_stage.split_first().expect("the command has a step");
    let unit: Vec<String> =
        work_unit_number.map_or_default(|n| vec!["--work-unit".to_owned(), n.to_string()]);
    let words = rest
        .strip_prefix(unit.as_slice())
        .unwrap_or_else(|| panic!("the command lacks its unit: {command}"));
    let options = words
        .chunks(2)
        .map(|pair| {
            let [name, value] = pair else {
                panic!("an option without a value: {command}")
            };
            let name = name.strip_prefix("--").expect("an option has two dashes");
            // The frame tells a session to fill a form only where it stands
            // outside quotes, so the command has to hold the form as it is,
            // before a shell splits it.
            let bare = command.contains(&format!(" --{name} {value}"));
            let value = match (name, value.as_str()) {
                ("choice", "<first|second|third>") if bare => "first".to_owned(),
                ("start-at", "<start-at>") if bare => start_at.to_text(),
                // No command of the test stage fills these two options, and
                // a session takes any other text, and a form in quotes, for
                // a value that is filled.
                ("choice" | "start-at", shown) => {
                    panic!("an option that the session fills shows {shown} or quotes it: {command}")
                }
                _ => value.clone(),
            };
            (name.to_owned(), value)
        })
        .collect();
    (target.clone(), options)
}

/// Returns the call that `read_command` reads from `command`, as its target and
/// its run state. Panics as `read_command` does, and where the command has
/// `--work-unit` although `work_unit_number` is `None`.
fn sent_call(
    command: &str,
    work_unit_number: Option<u32>,
    start_at: &Slug,
) -> (Target<TestStage>, RunState) {
    let (target, options) = read_command(command, work_unit_number, start_at);
    let target = parse_target(&target).expect("the command names a step");
    // `--work-unit` is no option of the stage, so this fails for a command
    // that carries one where the run has no unit.
    let call = parse_call(target, &options).expect("a command shows a valid call");
    (target, call)
}

/// Draws the owner's selection of work items: any text without a NUL byte,
/// which no command line can carry. The second pattern draws more of the
/// characters that a shell reads, and of the hyphens, the backticks and the
/// line feeds that set the entries under "Next" apart.
fn drawn_selection() -> impl Strategy<Value = String> {
    prop_oneof!["(?s)[^\0]{0,12}", "[a-z '\"`$<>|\\\\\n-]{0,12}"]
}

/// The number of cases of the test below, which has to reach every shape of
/// the test stage in each run. The rarest shapes take five draws at once,
/// such as a run at `List` as a `start` left it that holds an earlier
/// selection while the stage read none, and come in about one case of 100.
const CASES_FOR_EACH_SHAPE: u32 = 2048;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_FOR_EACH_SHAPE))]
    #[test]
    fn the_step_engine_answers_each_shape_and_each_printed_command_takes_its_transition_and_others_are_refused_and_a_step_without_a_command_ends_after_its_texts(
        at in built_step(),
        work_items in proptest::collection::vec(drawn_slug(), 1..4),
        current in any::<proptest::sample::Index>(),
        // Says whether a run at `List` holds only what a `start` leaves it.
        as_started in any::<bool>(),
        start_at in drawn_slug(),
        // Each draw list is longer than the longest list of work items, so
        // that every work item can get a draw, and `paired_draws` drops the
        // surplus.
        choices in proptest::collection::vec(proptest::option::of(choice()), 4),
        shown in proptest::collection::vec(proptest::option::of(shown_step()), 4),
        named in step(),
        selection in proptest::option::of(drawn_selection()),
        earlier_selection in proptest::option::of(drawn_selection()),
        work_unit_number in proptest::option::of(any::<u32>()),
        has_handover in any::<bool>(),
        has_milestone_order in any::<bool>(),
    ) {
        // The test asks for the content of a drawn step, prints it, sends
        // each printed command back as a call, and then calls `start` and a
        // drawn step, the step also where there is no run. The drawn values
        // vary the texts of the step and the commands that the run offers.
        //
        // 1. We compare the content with the one that `expected_content`
        //    works out from the drawn values: the title, each text, and each
        //    command with its label, its target and its options, in their
        //    order. `expected_content` takes the choice and the step shown
        //    last of a work item from the draws, so a run state that answers
        //    with the value of another work item shows here.
        // 2. We print the step and find one entry under "Next" for each
        //    label, in the order of its transitions, and nothing beside them.
        //    `Report` offers no command, and its text has no heading "Next":
        //    it ends after the last of its texts, and after its title where
        //    we print it without them.
        // 3. We split each command as a shell does, fill its open options and
        //    answer the call. Each takes the transition of its label, since
        //    no two commands to one step match one call. The call to
        //    `Inspect` is refused with one line and no command, because the
        //    step is not built.
        // 4. We call `start` with no option. No command of the test stage
        //    matches it, since "the owner picked the work item to start at"
        //    requires `start-at`, so the call is answered as one that no
        //    command led to, although a run exists. It answers `List`, the
        //    initial step for the drawn work items, which are never empty,
        //    and so does a `start` that no run holds. Where the stage read no
        //    work item, the `start` is refused with the stage's reason alone
        //    and no command.
        // 5. We call the drawn step with no option. Each command that leads
        //    to a step carries the work item, so the call matches none. `List`
        //    is answered again by way of `Repeat` where the run is at it,
        //    because the last call was then a `start` without options. Any
        //    other call is refused with the commands that the step itself
        //    prints, also one of the run's own step.
        // 6. We call the drawn step where no run holds the call. A call names
        //    the step by its name, also `List`, which no command leads to.
        //    The step is the answer, also where the run's work item has a
        //    choice and a run would skip `Ask`. The call of `Inspect` is
        //    refused, because the step is not built.
        let mut state = RunState::default();
        // The work item, the choices and the steps shown last of the run state
        // go into `given` as plain values too, which `expected_content` reads.
        let mut given = GivenRun::default();
        // A `start` leaves a run without a work item, a choice and a step shown
        // last. Each step but `List` requires the work item, so only a run at
        // `List` can be as the `start` left it.
        if at != TestStep::List || !as_started {
            let work_item = current.get(&work_items);
            state.insert(&WORK_ITEM, work_item.clone());
            given.work_item = Some(work_item.clone());
            // A next work item that has a choice skips `Ask`.
            state.insert(&CHOICES, per_work_item(&work_items, &choices));
            given.choices = paired_draws(&work_items, &choices).collect();
            // The step that the run showed last, `Preview` or `Show`, is the one
            // that the owner's changes lead back to.
            state.insert(&LAST_SHOWN, per_work_item(&work_items, &shown));
            given.last_shown = paired_draws(&work_items, &shown).collect();
        }
        // The run keeps the selection of the `start` that began it. The command
        // back to `start` shows only the selection that the stage read for this
        // call, so this one never shows.
        if let Some(words) = &earlier_selection {
            state.insert(&SELECTION, words.clone());
        }
        // Without the order of the milestones, `Ask` offers only "the setting is
        // recorded", which leads back to it, or to `Work` where the work item has
        // a choice.
        let settings = if has_milestone_order {
            milestone_order_given()
        } else {
            LayeredSettings::default()
        };
        let repo = RepoState { work_items, selection, settings };
        // A handover adds a text above the commands of `Preview` and `Show`.
        let capabilities: Capabilities =
            has_handover.then_some(Capability::Handover).into_iter().collect();
        let cx = Context::<TestStage> { repo: &repo, state: &state, capabilities: &capabilities, current_stage: None };
        let content = content(at, &cx);

        // 1. compare the content
        prop_assert_eq!(
            &content,
            &expected_content(at, &repo, &given, has_handover, has_milestone_order)
        );

        let next = &content.next;
        // No command to a step itself shows `approved`, so none of those that
        // the test sends is the last call. `Reply` does not accept `approved`. That
        // does no harm, because the program only compares the last call with others
        // and does not parse it.
        let work_item = current.get(&repo.work_items).as_str();
        let last_call = if at == TestStep::List {
            step_call("start", &[])
        } else {
            let name = TestStage::definition(at).name;
            step_call(name, &[("work-item", work_item), ("approved", work_item)])
        };
        let current_step = CurrentStep {
            step: at,
            next,
            last_call: &last_call,
            commands_to_itself: &commands_to_itself(at, next),
        };

        // 2. print and read back
        let printed = format_step(&content, work_unit_number, None);
        prop_assert_eq!(next_section(&printed).is_some(), !next.is_empty());
        if next.is_empty() {
            let title = format!("# test: {}\n", content.title);
            prop_assert_eq!(&printed, &format!("{title}\n{}\n", content.texts.join("\n\n")));
            let title_alone: StepContent<TestStage> =
                StepContent { title: content.title, texts: Vec::new(), next: Vec::new() };
            prop_assert_eq!(format_step(&title_alone, work_unit_number, None), title);
        }
        let labels: Vec<_> = next.iter().map(|c| c.label).collect();
        let commands = printed_commands(&printed, &labels);

        // 3. send each command back
        for (c, command) in next.iter().zip(&commands) {
            let (target, call) = sent_call(command, work_unit_number, &start_at);
            prop_assert_eq!(target, c.target);
            let answer = answer_call(Some(current_step), target, &call, &cx);
            let step = match target {
                Target::Step(s) => s,
                Target::Start => TestStep::List,
            };
            if step == TestStep::Inspect {
                let line = not_built_text("test", "inspect");
                prop_assert_eq!(line.lines().count(), 1);
                let refusal = Refusal { text: line.clone(), next: Vec::new() };
                prop_assert_eq!(format_refusal(&refusal, work_unit_number), format!("{line}\n"));
                prop_assert_eq!(answer, Err(refusal));
            } else {
                prop_assert_eq!(
                    answer,
                    Ok(Answer { step, arrival: Arrival::Transition { label: c.label } })
                );
            }
        }

        // 4. call start
        let call = RunState::default();
        let started = Ok(Answer { step: TestStep::List, arrival: Arrival::Start });
        prop_assert_eq!(&answer_call(Some(current_step), Target::Start, &call, &cx), &started);
        // A `start` that no run holds sees only the state of its own call.
        let fresh = Context::<TestStage> { state: &call, ..cx };
        prop_assert_eq!(&answer_call(None, Target::Start, &call, &fresh), &started);
        // Where the stage read no work item, the `start` is refused. The unit
        // waits for no stage here, so the refusal has no second paragraph that
        // names one.
        let no_work_items = repo_state(&[], None);
        let without_work_items = Context::<TestStage> { repo: &no_work_items, ..fresh };
        prop_assert_eq!(
            answer_call(None, Target::Start, &call, &without_work_items),
            Err(Refusal { text: render_text(&NoWorkItemTemplate), next: Vec::new() })
        );

        // 5. call the drawn step
        let expected = if named == at && at == TestStep::List {
            Ok(Answer { step: at, arrival: Arrival::Repeat })
        } else {
            let text = render_text(&CallNotOfferedTemplate {
                stage: "test",
                current_step: TestStage::definition(at).name,
                call: TestStage::definition(named).name,
            });
            let refusal = Refusal { text, next: next.clone() };
            // The line feed ends the last line of the refusal's text. The
            // section starts with a line feed of its own, which gives the
            // empty line above its heading.
            prop_assert_eq!(
                format_refusal(&refusal, work_unit_number),
                format!("{}\n{}", refusal.text, next_section(&printed).unwrap_or_default())
            );
            Err(refusal)
        };
        prop_assert_eq!(
            answer_call(Some(current_step), Target::Step(named), &RunState::default(), &cx),
            expected
        );

        // 6. call the drawn step without a run
        let name = TestStage::definition(named).name;
        prop_assert_eq!(parse_target::<TestStage>(name), Ok(Target::Step(named)));
        let expected = if named == TestStep::Inspect {
            Err(Refusal { text: not_built_text("test", "inspect"), next: Vec::new() })
        } else {
            Ok(Answer { step: named, arrival: Arrival::Stateless })
        };
        prop_assert_eq!(
            answer_call(None, Target::Step(named), &RunState::default(), &cx),
            expected
        );
    }
}

/// The step that a run is at, with what `CurrentStep` borrows.
struct RunAt {
    step: TestStep,
    next: Vec<NextCommand<TestStage>>,
    last_call: StepCall,
    commands_to_itself: Vec<StepCall>,
}

/// Returns a run at `step`, which offers `next` and which `last_call` led to.
/// The step printed no command to itself.
fn run_at(step: TestStep, next: Vec<NextCommand<TestStage>>, last_call: StepCall) -> RunAt {
    RunAt {
        step,
        next,
        last_call,
        commands_to_itself: Vec::new(),
    }
}

/// One case of
/// `calls_are_held_against_the_run_step_and_an_optional_option_is_printed_in_square_brackets`:
/// its name, the step that the run is at with the commands that it offers,
/// the step that the call names with its options, and the expected answer.
/// For a refusal, the case holds only the refusal's text.
type HeldCase = (
    &'static str,
    RunAt,
    TestStep,
    Vec<(String, String)>,
    Result<Answer<TestStage>, String>,
);

/// Returns the answer that a refused `call` gets where the run is at
/// `current_step`: an `Err` with the refusal's text. `call` is a step's name
/// and the options after it.
fn refused(current_step: &str, call: &str) -> Result<Answer<TestStage>, String> {
    Err(render_text(&CallNotOfferedTemplate {
        stage: "test",
        current_step,
        call,
    }))
}

// The cases of calls that the property above never sends, since it sends
// each offered command's own call and calls with no option.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per call that the property never sends"
)]
fn calls_are_held_against_the_run_step_and_an_optional_option_is_printed_in_square_brackets() {
    let repo = repo_state(&["a", "b"], None);
    let state = state_at("a", "", "");
    let none = Capabilities::default();
    let cx = Context::<TestStage> {
        repo: &repo,
        state: &state,
        capabilities: &none,
        current_stage: None,
    };
    // The test stage has no command from `Reply` to itself, and none that leaves
    // an option to the agent as optional, so the test builds both.
    let review_again = vec![command(
        "review again",
        Target::Step(TestStep::Reply),
        vec![filled("work-item", "a")],
    )];
    // The option `approved` is the agent's, and the command does not
    // require it.
    let show_with_a_note = vec![command(
        "show with a note",
        Target::Step(TestStep::Show),
        vec![
            filled("work-item", "a"),
            NextOption {
                name: "approved",
                value: OptionValue::Unfilled(Need::Optional),
                choices: Vec::new(),
            },
        ],
    )];
    // A session reads the option in square brackets, behind the unit and
    // the option that the transition filled. No command of the test stage
    // leaves an option to the agent as optional, so the test prints this one.
    let a_step = StepContent {
        title: "Title",
        texts: Vec::new(),
        next: show_with_a_note.clone(),
    };
    assert_eq!(
        format_step(&a_step, Some(41), None),
        "# test: Title\n\n## Next\n\n- show with a note: `katai step test show --work-unit 41 --work-item a [--approved <approved>]`\n"
    );
    let transition = |step, label| {
        Ok(Answer {
            step,
            arrival: Arrival::Transition { label },
        })
    };
    let repeat = |step| {
        Ok(Answer {
            step,
            arrival: Arrival::Repeat,
        })
    };
    let of_a = [("work-item", "a")];
    let at_reply = |last_call| {
        run_at(
            TestStep::Reply,
            content(TestStep::Reply, &cx).next,
            last_call,
        )
    };
    let at_ask = || {
        run_at(
            TestStep::Ask,
            content(TestStep::Ask, &cx).next,
            step_call("ask", &[("work-item", "a"), ("approved", "b")]),
        )
    };
    let cases: Vec<HeldCase> = vec![
        // Calls of a step that the run is not at, with options that match no
        // command of the content.
        (
            "an offered step with values of no command",
            at_reply(step_call("reply", &of_a)),
            TestStep::Show,
            call(&[("work-item", "b")]),
            refused("reply", "show --work-item b"),
        ),
        (
            "a refused call with two options names both, in the order of the names",
            at_reply(step_call("reply", &of_a)),
            TestStep::Show,
            call(&[("work-item", "b"), ("approved", "b")]),
            refused("reply", "show --approved b --work-item b"),
        ),
        (
            "a call that leaves out the answer that the command requires",
            at_ask(),
            TestStep::Work,
            call(&[("work-item", "a")]),
            refused("ask", "work --work-item a"),
        ),
        // The session sends the command back to `Ask` once it recorded the
        // order of the milestones. The settings of `cx` then give the order,
        // and the commands of the run no longer hold that command.
        (
            "the command back to a step whose setting is recorded by now is a repeat",
            RunAt {
                commands_to_itself: vec![step_call("ask", &of_a)],
                ..at_ask()
            },
            TestStep::Ask,
            call(&of_a),
            repeat(TestStep::Ask),
        ),
        (
            "a call of the run's step that leaves out an option of the last call",
            at_ask(),
            TestStep::Ask,
            call(&of_a),
            refused("ask", "ask --work-item a"),
        ),
        (
            "a call of the run's step with another value than the last call",
            run_at(
                TestStep::Reply,
                review_again.clone(),
                step_call("reply", &of_a),
            ),
            TestStep::Reply,
            call(&[("work-item", "b")]),
            refused("reply", "reply --work-item b"),
        ),
        // The call of the two rows below matches the command from `Reply` to
        // itself. Only the last call tells a lost answer from the next review.
        (
            "the command of a step to itself, where it was the last call",
            run_at(
                TestStep::Reply,
                review_again.clone(),
                step_call("reply", &of_a),
            ),
            TestStep::Reply,
            call(&of_a),
            repeat(TestStep::Reply),
        ),
        (
            "the command of a step to itself, after a start with its options",
            run_at(TestStep::Reply, review_again, step_call("start", &of_a)),
            TestStep::Reply,
            call(&of_a),
            transition(TestStep::Reply, "review again"),
        ),
        (
            "the step that a start printed, with the options of the start",
            at_reply(step_call("start", &of_a)),
            TestStep::Reply,
            call(&of_a),
            repeat(TestStep::Reply),
        ),
        (
            "the step that a start printed, with an option that the start had not",
            at_reply(step_call("start", &[])),
            TestStep::Reply,
            call(&of_a),
            refused("reply", "reply --work-item a"),
        ),
        // Calls of a command that leaves an option to the agent as optional.
        (
            "an option that the command leaves to the agent, given",
            run_at(
                TestStep::Reply,
                show_with_a_note.clone(),
                step_call("reply", &of_a),
            ),
            TestStep::Show,
            call(&[("work-item", "a"), ("approved", "b")]),
            transition(TestStep::Show, "show with a note"),
        ),
        // The case above fails if `answer_call` compares the text of an option that
        // the command leaves to the agent. The case below fails if it requires such
        // an option although the command says that it is optional.
        (
            "an option that the command leaves to the agent as optional, left out",
            run_at(TestStep::Reply, show_with_a_note, step_call("reply", &of_a)),
            TestStep::Show,
            call(&[("work-item", "a")]),
            transition(TestStep::Show, "show with a note"),
        ),
    ];
    for (name, at, target, options, expected) in cases {
        let sent = parse_call(Target::<TestStage>::Step(target), &options)
            .expect("a test sends a valid call");
        let current_step = CurrentStep {
            step: at.step,
            next: &at.next,
            last_call: &at.last_call,
            commands_to_itself: &at.commands_to_itself,
        };
        // Only a `start` reads the context, so one serves every case.
        let actual =
            answer_call(Some(current_step), Target::Step(target), &sent, &cx).map_err(|r| r.text);
        assert_eq!(actual, expected, "{name}");
    }
}

// The text that a session reads

proptest! {
    #[test]
    fn the_frame_stands_above_the_title_in_its_order(
        s in built_step(),
        work_unit_number in proptest::option::of(any::<u32>()),
        ownership in proptest::sample::select(vec![Ownership::Own, Ownership::Shared]),
        // No text of the stages has a word of this form.
        checkout in "/zq[0-9]{6}",
        repository_full_name in "zq[0-9]{6}/zq[0-9]{6}",
    ) {
        let repo = repo_state(&["a", "b"], None);
        let state = state_at("a", "", "");
        // With the handover, `Preview` and `Show` have two texts of their own.
        let handover: Capabilities = [Capability::Handover].into_iter().collect();
        let cx = Context::<TestStage> { repo: &repo, state: &state, capabilities: &handover, current_stage: None };
        let content = content(s, &cx);
        let frame = FrameValues {
            checkout: &checkout,
            repository_full_name: &repository_full_name,
            ownership,
        };
        let framed = format_step(&content, work_unit_number, Some(&frame));
        let bare = format_step(&content, work_unit_number, None);

        // The text explains both words of the ownership, so it always holds
        // them. Only the sentence on this repository has the word before a
        // colon.
        let ownership_part = match ownership {
            Ownership::Own => "is `own`:",
            Ownership::Shared => "is `shared`:",
        };
        let title = format!("# test: {}\n", content.title);
        let mut parts = vec![
            format!("`{checkout}`"),
            format!("`{repository_full_name}`"),
            ownership_part.to_owned(),
        ];
        // The part on the unit names the number twice: in the sentence that says
        // which unit the run works on, and in the option to pass.
        parts.extend(
            work_unit_number
                .into_iter()
                .flat_map(|n| [n.to_string(), format!("`--work-unit {n}`")]),
        );
        parts.extend([TestStage::frame(), title.clone()]);
        parts.extend(content.texts.iter().cloned());
        prop_assert_eq!(first_out_of_order(&framed, &parts), None, "{}", framed);
        // Only the part on the unit and the commands name `--work-unit`, and
        // both do so only where there is a unit.
        prop_assert_eq!(framed.contains("--work-unit"), work_unit_number.is_some());
        // The frame changes nothing below it.
        prop_assert!(bare.starts_with(&title), "{}", bare);
        prop_assert!(framed.ends_with(&bare), "{}", framed);
    }
}

/// Draws a name that no call takes as its target: a text with a digit,
/// `open`, which is the word that `start` replaced, the start of a target's
/// name, or a target's name with one letter more. No name of the test stage
/// is the start of another, and none is another with one letter more.
fn unknown_target_name() -> impl Strategy<Value = String> {
    let start_of_a_name = (target(), any::<proptest::sample::Index>())
        .prop_map(|((_, name), i)| name[..=i.index(name.len() - 1)].to_owned());
    let one_letter_more =
        (target(), "[a-z]").prop_map(|((_, name), letter)| format!("{name}{letter}"));
    prop_oneof![
        "[a-z]{1,8}[0-9]",
        Just("open".to_owned()),
        start_of_a_name,
        one_letter_more,
    ]
}

/// Draws a call that does not parse. Returns what `parse_target` or
/// `parse_call` gives for it, the error that it has to give, and the parts
/// that the text of that error has to hold, in their order. The parts are the
/// values of the error and, for an option with listed words, those words.
fn drawn_call_error() -> impl Strategy<Value = (Result<(), CallError>, CallError, Vec<String>)> {
    // No option of the test stage has a digit in its name. No slug and no
    // choice has an uppercase letter, and neither is empty.
    let unknown = || "[a-z]{1,8}[0-9]";
    let junk = || "[A-Z]{0,8}";
    let parse_work = |options: &[(&str, &str)]| parse_call(WORK, &call(options)).map(|_| ());
    prop_oneof![
        unknown_target_name().prop_map(|name| {
            let parts = vec!["`test`".to_owned(), format!("`{name}`")];
            let actual = parse_target::<TestStage>(&name).map(|_| ());
            (
                actual,
                CallError::UnknownStep {
                    stage: "test",
                    name,
                },
                parts,
            )
        }),
        (target(), unknown(), ".{0,8}").prop_map(|((target, name), option, value)| {
            let parts = vec![
                format!("`{name}`"),
                format!("`--{option}`"),
                format!("`{value}`"),
            ];
            let actual = parse_call(target, &call(&[(&option, &value)])).map(|_| ());
            (
                actual,
                CallError::UnknownOption {
                    target: name,
                    option,
                    value,
                },
                parts,
            )
        }),
        // The word of a choice is a slug too, so each of the options takes it.
        (
            proptest::sample::select(vec!["work-item", "approved", "choice"]),
            choice(),
            choice(),
        )
            .prop_map(move |(option, first, second)| {
                // The template of a value that does not fit has the same fields,
                // and only this word shows that the text is the right one.
                let parts = vec![
                    format!("`--{option}` twice"),
                    format!("`{}`", second.word()),
                ];
                (
                    parse_work(&[(option, first.word()), (option, second.word())]),
                    CallError::DuplicateOption {
                        option: option.to_owned(),
                        value: second.to_text(),
                    },
                    parts,
                )
            }),
        choice().prop_map(move |c| {
            (
                parse_work(&[("choice", c.word())]),
                CallError::MissingOption {
                    option: "work-item",
                },
                vec!["`--work-item`".to_owned()],
            )
        }),
        junk().prop_map(move |value| {
            let parts = vec!["`--work-item`".to_owned(), format!("`{value}`")];
            (
                parse_work(&[("work-item", &value)]),
                CallError::InvalidValue {
                    option: "work-item",
                    value,
                    choices: Vec::new(),
                },
                parts,
            )
        }),
        // No option of `start` is required, and a value of one that does not
        // parse is refused all the same.
        junk().prop_map(|value| {
            let parts = vec!["`--start-at`".to_owned(), format!("`{value}`")];
            let start = Target::<TestStage>::Start;
            (
                parse_call(start, &call(&[("start-at", &value)])).map(|_| ()),
                CallError::InvalidValue {
                    option: "start-at",
                    value,
                    choices: Vec::new(),
                },
                parts,
            )
        }),
        junk().prop_map(move |value| {
            let listed = "\n\n- `first`\n- `second`\n- `third`\n".to_owned();
            let parts = vec!["`--choice`".to_owned(), format!("`{value}`"), listed];
            (
                parse_work(&[("choice", &value)]),
                CallError::InvalidValue {
                    option: "choice",
                    value,
                    choices: vec!["first", "second", "third"],
                },
                parts,
            )
        }),
    ]
}

proptest! {
    #[test]
    fn an_error_of_a_call_names_its_values_and_shows_the_commands(
        (actual, error, parts) in drawn_call_error(),
        at in proptest::option::of(built_step()),
        work_unit_number in proptest::option::of(any::<u32>()),
    ) {
        prop_assert_eq!(actual.as_ref(), Err(&error));

        let repo = repo_state(&["a", "b"], None);
        let state = state_at("a", "", "");
        let none = Capabilities::default();
        let cx = Context::<TestStage> { repo: &repo, state: &state, capabilities: &none, current_stage: None };
        let content = at.map(|s| content(s, &cx));
        let next = content.as_ref().map_or(&[][..], |c| &c.next);

        let text = format_call_error(&error, next, work_unit_number);
        prop_assert_eq!(first_out_of_order(&text, &parts), None, "{}", text);
        // The section is the one that the step prints itself. Without a run,
        // and at a step without a command, both sides have none.
        let printed = content.as_ref().map(|c| format_step(c, work_unit_number, None));
        prop_assert_eq!(next_section(&text), printed.as_deref().and_then(next_section));
    }
}

// A stage whose definition has a defect in each step that leads somewhere,
// except one step whose transitions a value tells apart and one that is not
// built

/// The steps of `BrokenStage`. Each step whose name starts with `To` leads
/// somewhere and holds one defect, except `ToToldApart`, whose transitions
/// can be told apart. The others are the steps they lead to, except
/// `NotBuilt`, a step that is not built and that a run starts at, and
/// `AsksForModel`, whose text asks for a setting that no repository may give.
/// The list of steps lacks `Unlisted`, and `NamedStart` is named `start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrokenStep {
    ToGated,
    ToUnlisted,
    ToMismatch,
    ToComputed,
    ToSkipped,
    ToNamedStart,
    ToConflicting,
    ToStartConflicting,
    ToMixedConflicting,
    ToToldApart,
    AsksForModel,
    Accepting,
    TakesWord,
    NotBuilt,
    Skipped,
    NamedStart,
    Gated,
    Unlisted,
}

/// A stage whose definition holds a defect in each step that leads
/// somewhere, except `ToToldApart`, which pins that no defect is found, and
/// `NotBuilt`, whose transition its content leaves out. The text of
/// `AsksForModel` holds a defect too. The stage's repository state is the
/// initial step of a run, and its list of keys names `word` twice.
struct BrokenStage;

const WORD: StateKey<String> = StateKey::for_run("word");
// A second key of the name of `WORD`, which the list of the stage's keys
// holds beside `WORD`. It has another type, which plays no part, because
// `check_key_names` compares only the names.
const WORD_AS_SLUG: StateKey<Slug> = StateKey::for_run("word");

const BROKEN_STATE_KEYS: &[&UntypedKey<StateScope>] =
    &[WORD.untyped_key(), WORD_AS_SLUG.untyped_key()];

const WORD_OPTIONS: &[CommandOption] = &[CommandOption {
    key: WORD.untyped_key(),
    source: Source::Transition,
}];

const WORD_FROM_AGENT_OPTIONS: &[CommandOption] = &[CommandOption {
    key: WORD.untyped_key(),
    source: Source::Agent(Need::Optional),
}];

const WORD_PARAMS: &[Parameter] = &[Parameter {
    key: WORD.untyped_key(),
    need: Need::Optional,
}];

/// Returns a transition labeled `label` to `to` that shows `options` and
/// whose values are empty.
fn broken_transition(
    label: &'static str,
    to: Destination<BrokenStage>,
    options: &'static [CommandOption],
) -> StepTransition<BrokenStage> {
    StepTransition {
        label,
        to,
        options,
        values: |_| Some(RunState::default()),
    }
}

/// Returns a transition labeled `label` to the step `to` that fills `word`
/// with `x`.
fn word_transition(label: &'static str, to: BrokenStep) -> StepTransition<BrokenStage> {
    StepTransition {
        label,
        to: Destination::Fixed(to),
        options: WORD_OPTIONS,
        values: |_| {
            let mut state = RunState::default();
            state.insert(&WORD, "x".to_owned());
            Some(state)
        },
    }
}

/// Returns the definition named `name` with `transitions`.
fn definition_with(
    name: &'static str,
    transitions: Vec<StepTransition<BrokenStage>>,
) -> StepDefinition<BrokenStage> {
    StepDefinition {
        transitions,
        ..broken_definition(name, None, &[], None)
    }
}

/// Returns the definition of `ToConflicting`. "aside" stands between the two
/// transitions that conflict, so that a check of neighbours alone misses
/// them.
fn to_conflicting_definition() -> StepDefinition<BrokenStage> {
    let to = |s| Destination::Fixed(s);
    definition_with(
        "to-conflicting",
        vec![
            broken_transition("go", to(BrokenStep::Accepting), &[]),
            broken_transition("aside", to(BrokenStep::TakesWord), &[]),
            broken_transition("go too", to(BrokenStep::Accepting), &[]),
        ],
    )
}

/// Returns the definition of `ToStartConflicting`.
fn to_start_conflicting_definition() -> StepDefinition<BrokenStage> {
    definition_with(
        "to-start-conflicting",
        vec![
            broken_transition("go", Destination::Start, &[]),
            broken_transition("go too", Destination::Start, &[]),
        ],
    )
}

/// Returns the definition of `ToMixedConflicting`. "go" leaves `word` to the
/// agent and "go too" fills it, so a call that carries `word` matches both.
fn to_mixed_conflicting_definition() -> StepDefinition<BrokenStage> {
    definition_with(
        "to-mixed-conflicting",
        vec![
            broken_transition(
                "go",
                Destination::Fixed(BrokenStep::TakesWord),
                WORD_FROM_AGENT_OPTIONS,
            ),
            word_transition("go too", BrokenStep::TakesWord),
        ],
    )
}

/// Returns the definition of `ToToldApart`, whose two transitions to one
/// step differ in `word`, which "go" fills and "go too" does not show.
fn to_told_apart_definition() -> StepDefinition<BrokenStage> {
    definition_with(
        "to-told-apart",
        vec![
            word_transition("go", BrokenStep::TakesWord),
            broken_transition("go too", Destination::Fixed(BrokenStep::TakesWord), &[]),
        ],
    )
}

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
        params: &[],
        texts: StepTexts::Built {
            own: |_| Vec::new(),
            shared_rules: &[],
        },
        transitions: to
            .map(|s| StepTransition {
                label: "go",
                to: Destination::Fixed(s),
                options,
                // Each defect of these transitions is found before the
                // value of an option is read, so the values hold none.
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

/// Returns the definition of `ToComputed`, whose transition has the word
/// `gated` among its values and a destination computed from that word. The
/// run holds no word, so only
/// a destination computed from the transition's values leads to `Gated`,
/// whose guard fails. One computed from the run's own state would lead to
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

impl StageDefinition for BrokenStage {
    type Step = BrokenStep;
    type RepoState = BrokenStep;

    const NAME: &'static str = "broken";

    // `Gated` comes last, so no step from it on has a guard that passes.
    // `NamedStart` follows `Skipped`, so a run that skips `Skipped` lands on
    // it.
    const STEPS: &'static [BrokenStep] = &[
        BrokenStep::ToGated,
        BrokenStep::ToUnlisted,
        BrokenStep::ToMismatch,
        BrokenStep::ToComputed,
        BrokenStep::ToSkipped,
        BrokenStep::ToNamedStart,
        BrokenStep::ToConflicting,
        BrokenStep::ToStartConflicting,
        BrokenStep::ToMixedConflicting,
        BrokenStep::ToToldApart,
        BrokenStep::AsksForModel,
        BrokenStep::Accepting,
        BrokenStep::TakesWord,
        BrokenStep::NotBuilt,
        BrokenStep::Skipped,
        BrokenStep::NamedStart,
        BrokenStep::Gated,
    ];

    const STARTS_WORK_UNIT: bool = false;

    const START_PARAMS: &'static [Parameter] = &[];

    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>] = BROKEN_STATE_KEYS;

    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>] = &[];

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
            BrokenStep::ToSkipped => {
                broken_definition("to-skipped", Some(BrokenStep::Skipped), &[], None)
            }
            BrokenStep::ToNamedStart => {
                broken_definition("to-named-start", Some(BrokenStep::NamedStart), &[], None)
            }
            BrokenStep::ToConflicting => to_conflicting_definition(),
            BrokenStep::ToStartConflicting => to_start_conflicting_definition(),
            BrokenStep::ToMixedConflicting => to_mixed_conflicting_definition(),
            BrokenStep::ToToldApart => to_told_apart_definition(),
            BrokenStep::AsksForModel => StepDefinition {
                texts: StepTexts::Built {
                    own: |_| vec![format_missing_setting(JUDGE_MODEL.untyped_key())],
                    shared_rules: &[],
                },
                ..broken_definition("asks-for-model", None, &[], None)
            },
            BrokenStep::Accepting => broken_definition("accepting", None, &[], None),
            // The transitions that show `word` lead here, and a target that
            // accepts no option would make the mixed and told-apart cases
            // find `OptionNotAccepted` in place of the case's own outcome.
            BrokenStep::TakesWord => StepDefinition {
                params: WORD_PARAMS,
                ..broken_definition("takes-word", None, &[], None)
            },
            // `StepTexts::NotBuilt` asks for an empty list of transitions, and
            // this step has a transition all the same. So the test on the content of a step that is
            // not built sees that the content leaves the command out.
            BrokenStep::NotBuilt => StepDefinition {
                texts: StepTexts::NotBuilt,
                ..broken_definition("not-built", Some(BrokenStep::Accepting), &[], None)
            },
            BrokenStep::Skipped => broken_definition("skipped", None, &[], Some(|_| false)),
            BrokenStep::NamedStart => broken_definition("start", None, &[], None),
            BrokenStep::Gated => broken_definition("gated", None, &[], Some(|_| false)),
            BrokenStep::Unlisted => broken_definition("unlisted", None, &[], None),
        }
    }

    // No test prints a step of this stage.
    fn frame() -> String {
        String::new()
    }

    fn initial(cx: &Context<Self>) -> Result<BrokenStep, Refusal<Self>> {
        Ok(*cx.repo)
    }

    fn derive_state(_: Target<Self>, _: &BrokenStep, state: RunState) -> RunState {
        state
    }
}

// This is a call of `start` whose initial step is not built.
// `the_step_engine_answers_each_shape_and_each_printed_command_takes_its_transition_and_others_are_refused_and_a_step_without_a_command_ends_after_its_texts`
// checks the calls that name such a step.
#[test]
fn a_step_that_is_not_built_is_refused() {
    let call = RunState::default();
    // The first step of the test stage is built, so the test runs on
    // `BrokenStage`, whose repository state is its initial step.
    let cx = Context::<BrokenStage> {
        repo: &BrokenStep::NotBuilt,
        state: &call,
        capabilities: &Capabilities::default(),
        current_stage: None,
    };
    assert_eq!(
        answer_call(None, Target::Start, &call, &cx),
        Err(Refusal {
            text: not_built_text("broken", "not-built"),
            next: Vec::new(),
        })
    );
}

#[test]
fn the_content_of_a_step_that_is_not_built_has_no_text_and_no_command() {
    let cx = Context::<BrokenStage> {
        repo: &BrokenStep::NotBuilt,
        state: &RunState::default(),
        capabilities: &Capabilities::default(),
        current_stage: None,
    };
    // The definition of this step has a transition, which its content leaves
    // out.
    assert_eq!(
        content(BrokenStep::NotBuilt, &cx),
        StepContent {
            title: "not-built",
            texts: Vec::new(),
            next: Vec::new(),
        }
    );
}

proptest! {
    #[test]
    fn a_refused_call_shows_its_values_as_a_shell_takes_them(
        // Any text with a space and without a NUL byte. The `s` flag lets the
        // pattern draw a line feed too.
        word in "(?s)[^\0]{0,8} [^\0]{0,8}",
    ) {
        let mut call = RunState::default();
        call.insert(&WORD, word.clone());
        let none = Capabilities::default();
        let cx = Context::<BrokenStage> {
            repo: &BrokenStep::Accepting,
            state: &call,
            capabilities: &none,
            current_stage: None,
        };
        // The run refuses the call, because `Accepting` offers no command and the
        // call names another step, so it repeats nothing either.
        let at_accepting = CurrentStep {
            step: BrokenStep::Accepting,
            next: &[],
            last_call: &step_call("start", &[]),
            commands_to_itself: &[],
        };
        let refusal =
            answer_call(Some(at_accepting), Target::Step(BrokenStep::TakesWord), &call, &cx)
                .unwrap_err();

        // We render the template with a marker as the call and split the text
        // at the marker. That gives the words before and after the call, so
        // the test holds no copy of them.
        let marked = render_text(&CallNotOfferedTemplate {
            stage: "broken",
            current_step: "accepting",
            call: "MARKER",
        });
        let (before, after) = marked.split_once("MARKER").expect("the text shows the call");
        let shown = refusal
            .text
            .strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after));
        prop_assert_eq!(
            shown.and_then(shlex::split),
            Some(vec!["takes-word".to_owned(), "--word".to_owned(), word])
        );
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per defect of a stage's definition"
)]
fn stage_defects_panic() {
    let no_enabled_step = StageDefect::NoEnabledStep {
        stage: "broken",
        from: "gated",
    };
    let unlisted_step = StageDefect::UnlistedStep {
        stage: "broken",
        step: "unlisted",
    };
    let reserved_name = StageDefect::ReservedStepName { stage: "broken" };
    let conflicting = |step, first, second| StageDefect::ConflictingTransitions {
        stage: "broken",
        step,
        first,
        second,
    };
    let conflict = conflicting("to-conflicting", "go", "go too");
    let start_conflict = conflicting("to-start-conflicting", "go", "go too");
    let mixed_conflict = conflicting("to-mixed-conflicting", "go", "go too");
    // Each case holds a name, the initial step, the step whose content the
    // case asks for, and the defect that it expects, or `None` where the
    // case expects no panic. The step is `None` where the case asks what
    // `start` answers.
    let cases = [
        (
            "an initial step from which no step has a passing guard",
            BrokenStep::Gated,
            None,
            Some(&no_enabled_step),
        ),
        (
            "an initial step that the list of steps lacks",
            BrokenStep::Unlisted,
            None,
            Some(&unlisted_step),
        ),
        (
            "an initial step that is a step named start",
            BrokenStep::NamedStart,
            None,
            Some(&reserved_name),
        ),
        // `Skipped` is no step named `start`, so this case passes only where
        // `start` skips it and checks the name of the step after it.
        (
            "an initial step whose skip lands on a step named start",
            BrokenStep::Skipped,
            None,
            Some(&reserved_name),
        ),
        // From this case on, each case asks for a content and gives
        // `ToGated` as its initial step, which `content` does not read.
        (
            "a destination from which no step has a passing guard",
            BrokenStep::ToGated,
            Some(BrokenStep::ToGated),
            Some(&no_enabled_step),
        ),
        // This case fails where the destination is computed from the run's
        // state in place of the transition's values, or where its skip is
        // left out.
        (
            "a computed destination from which no step has a passing guard",
            BrokenStep::ToGated,
            Some(BrokenStep::ToComputed),
            Some(&no_enabled_step),
        ),
        (
            "a destination that the list of steps lacks",
            BrokenStep::ToGated,
            Some(BrokenStep::ToUnlisted),
            Some(&unlisted_step),
        ),
        (
            "an option that the target does not accept",
            BrokenStep::ToGated,
            Some(BrokenStep::ToMismatch),
            Some(&StageDefect::OptionNotAccepted {
                stage: "broken",
                transition: "go",
                option: "word",
            }),
        ),
        // `Skipped` is no step named `start`, so this case passes only where
        // the engine checks the name of the step after the skip, which
        // `ToNamedStart` cannot show.
        (
            "a destination whose skip lands on a step named start",
            BrokenStep::ToGated,
            Some(BrokenStep::ToSkipped),
            Some(&reserved_name),
        ),
        (
            "a destination that is a step named start",
            BrokenStep::ToGated,
            Some(BrokenStep::ToNamedStart),
            Some(&reserved_name),
        ),
        (
            "two transitions to one step that show the same values",
            BrokenStep::ToGated,
            Some(BrokenStep::ToConflicting),
            Some(&conflict),
        ),
        (
            "two transitions back to start that show the same values",
            BrokenStep::ToGated,
            Some(BrokenStep::ToStartConflicting),
            Some(&start_conflict),
        ),
        (
            "a transition that fills a value which the other leaves to the agent",
            BrokenStep::ToGated,
            Some(BrokenStep::ToMixedConflicting),
            Some(&mixed_conflict),
        ),
        (
            "a text that asks for a setting which only the user may give",
            BrokenStep::ToGated,
            Some(BrokenStep::AsksForModel),
            Some(&StageDefect::NotARepositorySetting {
                setting: JUDGE_MODEL.untyped_key().name,
            }),
        ),
        // The transition that fills `word` stands first. `Reply` of the test
        // stage has two such transitions in the other order, so a check that
        // depends on the order of the two commands fails here or there. The
        // case expects the labels of both commands in `content`.
        (
            "two transitions told apart by a value, the one with the value first",
            BrokenStep::ToGated,
            Some(BrokenStep::ToToldApart),
            None,
        ),
    ];
    let none = Capabilities::default();
    let state = RunState::default();
    for (name, initial, step, expected) in cases {
        let cx = Context::<BrokenStage> {
            repo: &initial,
            state: &state,
            capabilities: &none,
            current_stage: None,
        };
        // The closure only reads the context, which a panic leaves as it was.
        // It returns the labels of the commands that `content` answers,
        // which only a case that expects no defect reads.
        let outcome = catch_unwind(AssertUnwindSafe(|| match step {
            None => {
                let _ = answer_call(None, Target::Start, &RunState::default(), &cx);
                Vec::new()
            }
            Some(s) => content(s, &cx)
                .next
                .iter()
                .map(|c| c.label)
                .collect::<Vec<_>>(),
        }));
        match (outcome, expected) {
            (Ok(labels), None) => assert_eq!(labels, ["go", "go too"], "{name}"),
            (Err(panic), Some(defect)) => assert_eq!(
                panic.downcast_ref::<String>(),
                Some(&defect.to_string()),
                "{name}"
            ),
            (Ok(_), Some(_)) => panic!("{name}: expected a panic"),
            (Err(panic), None) => panic!(
                "{name}: expected no panic, got {:?}",
                panic.downcast_ref::<String>()
            ),
        }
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
        first in drawn_slug(),
        later in drawn_slug(),
        choice in choice(),
        approved in drawn_slug(),
        start_at in drawn_slug(),
        selection in proptest::option::of(drawn_selection()),
    ) {
        // A run passes Work, Preview, Show and Report, and then a call of
        // `start` starts a new run.
        //
        // 1. Work reports `later`, a work item other than the run's, and its
        //    choice. The choice of a call has step scope, so the run keeps
        //    it only among the choices per work item.
        // 2. Preview and then Show each record themselves as the step shown
        //    last for the work item.
        // 3. Report reports a work item as approved, which holds for that
        //    step only.
        // 4. `start` keeps none of the run's state, derives nothing, and
        //    keeps the work item to start at that the call names, and the
        //    selection where the call names one.

        // A work item equal to the run's could not show that the call
        // replaces the run's work item.
        prop_assume!(first != later);
        // The repository holds work items and a selection, so that a stage
        // could derive a value from each at `start`.
        let repo = repo_state(&[first.as_str(), later.as_str()], Some("first and later"));
        let mut recorded = RunState::default();
        recorded.insert(&WORK_ITEM, first);

        // 1. work
        let worked = state_of_call(
            TestStep::Work,
            &repo,
            recorded,
            &[("work-item", later.as_str()), ("choice", &choice.to_text())],
        );
        prop_assert_eq!(worked.get(&WORK_ITEM), Some(&later));
        prop_assert_eq!(worked.get(&CHOICE), Some(&choice));
        prop_assert_eq!(worked.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));
        let kept = worked.after_step();
        prop_assert_eq!(kept.get(&CHOICE), None);
        prop_assert_eq!(kept.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));

        // 2. preview, then show
        let kept = state_of_call(TestStep::Preview, &repo, kept, &[("work-item", later.as_str())])
            .after_step();
        // The stage records the step shown last by its name.
        let preview = Slug::parse("preview").expect("`preview` is a slug");
        prop_assert_eq!(
            kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)),
            Some(&preview)
        );
        let kept = state_of_call(TestStep::Show, &repo, kept, &[("work-item", later.as_str())])
            .after_step();
        let show = Slug::parse("show").expect("`show` is a slug");
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

        // 3. report
        let reported = state_of_call(
            TestStep::Report,
            &repo,
            kept,
            &[("work-item", later.as_str()), ("approved", approved.as_str())],
        );
        prop_assert_eq!(reported.get(&APPROVED), Some(&approved));
        let kept = reported.after_step();
        prop_assert_eq!(kept.get(&APPROVED), None);
        prop_assert_eq!(kept.get(&WORK_ITEM), Some(&later));
        prop_assert_eq!(kept.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

        // 4. start
        let mut options = vec![("start-at", start_at.as_str())];
        if let Some(s) = &selection {
            options.push(("selection", s.as_str()));
        }
        let named = parse_call::<TestStage>(Target::Start, &call(&options))
            .expect("a test sends a valid call");
        // The first three assertions pin that `call_state` drops the kept
        // work item, choices and step shown last at `start`. The other four
        // pin that the test stage derives nothing there, also from the
        // options that the call names. A selection comes back as the call
        // gave it, also the empty text and a text with a space at an end.
        let started = call_state::<TestStage>(Target::Start, &repo, kept.clone(), named);
        prop_assert_eq!(started.get(&WORK_ITEM), None);
        prop_assert_eq!(started.get(&CHOICES), None);
        prop_assert_eq!(started.get(&LAST_SHOWN), None);
        prop_assert_eq!(started.get(&START_AT), Some(&start_at));
        prop_assert_eq!(started.get(&SELECTION), selection.as_ref());
        prop_assert_eq!(started.get(&CHOICE), None);
        prop_assert_eq!(started.get(&APPROVED), None);
        // A call of `start` without options parses, and sees no value of any
        // key, so a derivation of any of them at `start` fails the property.
        let empty = parse_call::<TestStage>(Target::Start, &call(&[]))
            .expect("`start` takes a call without options");
        let bare = call_state::<TestStage>(Target::Start, &repo, kept, empty);
        prop_assert_eq!(bare.get(&WORK_ITEM), None);
        prop_assert_eq!(bare.get(&START_AT), None);
        prop_assert_eq!(bare.get(&SELECTION), None);
        prop_assert_eq!(bare.get(&CHOICE), None);
        prop_assert_eq!(bare.get(&CHOICES), None);
        prop_assert_eq!(bare.get(&LAST_SHOWN), None);
        prop_assert_eq!(bare.get(&APPROVED), None);
    }
}

// A run state as recorded texts

/// A value, or none, for each of the seven keys of the test stage.
#[derive(Clone, Debug)]
struct TestStageValues {
    work_item: Option<Slug>,
    start_at: Option<Slug>,
    selection: Option<String>,
    choice: Option<Choice>,
    choices: Option<PerWorkItem<Choice>>,
    last_shown: Option<PerWorkItem<Slug>>,
    approved: Option<Slug>,
}

/// Draws a value per work item for up to three work items, each value from
/// `value`.
fn drawn_per_work_item<T: Token>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = PerWorkItem<T>> {
    prop::collection::btree_map(drawn_slug(), value, 0..=3).prop_map(|m| {
        m.into_iter()
            .fold(PerWorkItem::default(), |all, (i, v)| all.with(i, v))
    })
}

/// Draws a value or none for each key of the test stage.
fn drawn_test_stage_values() -> impl Strategy<Value = TestStageValues> {
    (
        prop::option::of(drawn_slug()),
        prop::option::of(drawn_slug()),
        // A selection is any text.
        prop::option::of(drawn_value_text()),
        prop::option::of(choice()),
        prop::option::of(drawn_per_work_item(choice())),
        // The step shown last is recorded as a slug, so its value is any
        // slug, also one with a digit or a hyphen.
        prop::option::of(drawn_per_work_item(drawn_slug())),
        prop::option::of(drawn_slug()),
    )
        .prop_map(
            |(work_item, start_at, selection, choice, choices, last_shown, approved)| {
                TestStageValues {
                    work_item,
                    start_at,
                    selection,
                    choice,
                    choices,
                    last_shown,
                    approved,
                }
            },
        )
}

/// Returns the map of recorded texts that holds each pair of `texts` whose
/// text is present, by the pair's name.
fn recorded(texts: Vec<(&str, Option<String>)>) -> BTreeMap<String, String> {
    texts
        .into_iter()
        .filter_map(|(name, text)| text.map(|t| (name.to_owned(), t)))
        .collect()
}

/// Draws one key of the test stage with the text of a value of it: the
/// key's name, the key's scope and the text.
fn drawn_test_stage_value() -> impl Strategy<Value = (&'static str, StateScope, String)> {
    // The scope beside each name is written out here and not read from the
    // key, so that a test which uses it does not compute it from the key.
    prop_oneof![
        drawn_slug().prop_map(|v| ("work-item", StateScope::Run, v.to_text())),
        drawn_slug().prop_map(|v| ("start-at", StateScope::Run, v.to_text())),
        drawn_value_text().prop_map(|v| ("selection", StateScope::Run, v)),
        choice().prop_map(|v| ("choice", StateScope::Step, v.to_text())),
        drawn_per_work_item(choice()).prop_map(|v| ("choices", StateScope::Run, v.to_text())),
        drawn_per_work_item(shown_step()).prop_map(|v| (
            "last-shown",
            StateScope::Run,
            v.to_text()
        )),
        drawn_slug().prop_map(|v| ("approved", StateScope::Step, v.to_text())),
    ]
}

/// Draws a name that no key of the test stage has.
fn drawn_unknown_name() -> impl Strategy<Value = String> {
    "[a-z-]{1,10}".prop_filter("the name of a key of the test stage", |n| {
        TestStage::STATE_KEYS.iter().all(|k| k.name != n)
    })
}

/// Draws a word that is no choice.
fn drawn_word_that_is_no_choice() -> impl Strategy<Value = String> {
    "[a-z]{0,8}".prop_filter("a choice", |w| Choice::parse(w).is_none())
}

/// One mistake in the text of a value per work item.
#[derive(Clone, Debug)]
enum PerWorkItemMistake {
    SecondValue(Choice),
    NoEqualsSign,
    NoSlug(String),
    NoChoice(String),
}

/// Draws the text of a value of `choices` in which one pair has a mistake.
fn drawn_malformed_choices() -> impl Strategy<Value = String> {
    // The text holds no `,` or `=`, so its pair splits where the test means.
    // Its one character outside a slug makes sure that it is no slug.
    let no_slug = prop_oneof![
        Just(String::new()),
        "[a-z0-9-]{0,4}[^a-z0-9,=-][a-z0-9-]{0,4}"
    ];
    let mistake = prop_oneof![
        choice().prop_map(PerWorkItemMistake::SecondValue),
        Just(PerWorkItemMistake::NoEqualsSign),
        no_slug.prop_map(PerWorkItemMistake::NoSlug),
        drawn_word_that_is_no_choice().prop_map(PerWorkItemMistake::NoChoice),
    ];
    (
        prop::collection::btree_map(drawn_slug(), choice(), 1..=3),
        any::<prop::sample::Index>(),
        mistake,
    )
        .prop_map(|(choices, at, mistake)| {
            let choices: Vec<_> = choices.into_iter().collect();
            let mut pairs: Vec<_> = choices
                .iter()
                .map(|(i, v)| format!("{i}={}", v.to_text()))
                .collect();
            let at = at.index(choices.len());
            let (i, v) = &choices[at];
            match mistake {
                PerWorkItemMistake::SecondValue(second) => {
                    pairs.push(format!("{i}={}", second.to_text()));
                }
                PerWorkItemMistake::NoEqualsSign => pairs[at] = i.to_text(),
                PerWorkItemMistake::NoSlug(t) => pairs[at] = format!("{t}={}", v.to_text()),
                PerWorkItemMistake::NoChoice(w) => pairs[at] = format!("{i}={w}"),
            }
            pairs.join(",")
        })
}

proptest! {
    #[test]
    fn a_run_state_reads_back_from_its_texts_with_each_value_in_its_scope(
        v in drawn_test_stage_values(),
    ) {
        let mut state = RunState::default();
        if let Some(x) = &v.work_item { state.insert(&WORK_ITEM, x.clone()); }
        if let Some(x) = &v.start_at { state.insert(&START_AT, x.clone()); }
        if let Some(x) = &v.selection { state.insert(&SELECTION, x.clone()); }
        if let Some(x) = &v.choice { state.insert(&CHOICE, *x); }
        if let Some(x) = &v.choices { state.insert(&CHOICES, x.clone()); }
        if let Some(x) = &v.last_shown { state.insert(&LAST_SHOWN, x.clone()); }
        if let Some(x) = &v.approved { state.insert(&APPROVED, x.clone()); }
        // The test names the keys of each scope itself, `choice` and
        // `approved` for step scope, so the split is not computed from the
        // keys' own scope.
        let run_values = recorded(vec![
            ("work-item", v.work_item.as_ref().map(TextSerializable::to_text)),
            ("start-at", v.start_at.as_ref().map(TextSerializable::to_text)),
            ("selection", v.selection.clone()),
            ("choices", v.choices.as_ref().map(TextSerializable::to_text)),
            ("last-shown", v.last_shown.as_ref().map(TextSerializable::to_text)),
        ]);
        let step_values = recorded(vec![
            ("choice", v.choice.as_ref().map(TextSerializable::to_text)),
            ("approved", v.approved.as_ref().map(TextSerializable::to_text)),
        ]);
        prop_assert_eq!(&state.to_texts(StateScope::Run), &run_values);
        prop_assert_eq!(&state.to_texts(StateScope::Step), &step_values);

        let read = parse_run_state::<TestStage>(&run_values, &step_values).unwrap();
        // Each value comes back under the typed key that the test inserted
        // it with.
        prop_assert_eq!(read.get(&WORK_ITEM), v.work_item.as_ref());
        prop_assert_eq!(read.get(&START_AT), v.start_at.as_ref());
        prop_assert_eq!(read.get(&SELECTION), v.selection.as_ref());
        prop_assert_eq!(read.get(&CHOICE), v.choice.as_ref());
        prop_assert_eq!(read.get(&CHOICES), v.choices.as_ref());
        prop_assert_eq!(read.get(&LAST_SHOWN), v.last_shown.as_ref());
        prop_assert_eq!(read.get(&APPROVED), v.approved.as_ref());
        // A read that gave a value the other scope fails here.
        prop_assert_eq!(&read.to_texts(StateScope::Run), &run_values);
        prop_assert_eq!(&read.to_texts(StateScope::Step), &step_values);
        // The values of run scope are what the run keeps after a step.
        let kept = read.after_step();
        prop_assert_eq!(&kept.to_texts(StateScope::Run), &run_values);
        prop_assert!(kept.to_texts(StateScope::Step).is_empty());
    }

    #[test]
    fn recorded_texts_that_do_not_read_are_refused(
        unknown in drawn_unknown_name(),
        text in drawn_value_text(),
        word in drawn_word_that_is_no_choice(),
        malformed in drawn_malformed_choices(),
        misplaced in drawn_test_stage_value(),
    ) {
        let none = BTreeMap::new();
        let one = |name: &str, text: &str| BTreeMap::from([(name.to_owned(), text.to_owned())]);

        prop_assert_eq!(
            parse_run_state::<TestStage>(&one(&unknown, &text), &none).err(),
            Some(RecordedValueError::UnknownKey {
                stage: "test",
                name: unknown,
                text,
            })
        );
        prop_assert_eq!(
            parse_run_state::<TestStage>(&none, &one("choice", &word)).err(),
            Some(RecordedValueError::InvalidValue {
                stage: "test",
                name: "choice",
                text: word,
            })
        );
        // One wrong pair refuses the whole text.
        prop_assert_eq!(
            parse_run_state::<TestStage>(&one("choices", &malformed), &none).err(),
            Some(RecordedValueError::InvalidValue {
                stage: "test",
                name: "choices",
                text: malformed,
            })
        );
        // The value goes into the map of the scope that its key does not
        // have, and the error names the scope of that map.
        let (name, scope, text) = misplaced;
        let (failed, other) = match scope {
            StateScope::Run => (
                parse_run_state::<TestStage>(&none, &one(name, &text)),
                StateScope::Step,
            ),
            StateScope::Step => (
                parse_run_state::<TestStage>(&one(name, &text), &none),
                StateScope::Run,
            ),
        };
        prop_assert_eq!(
            failed.err(),
            Some(RecordedValueError::WrongScope {
                stage: "test",
                name,
                scope: other,
                text,
            })
        );
    }
}

#[test]
fn two_keys_of_one_name_panic_when_a_run_state_is_read_back() {
    // This test is an example, because the defect is one fixed definition
    // and no drawn input.
    let defect = StageDefect::DuplicateKeyName {
        stage: "broken",
        name: "word",
    };
    // The read panics before it looks at a text. `word` is a key of run
    // scope and stands among the values of step scope here, so a read that
    // looked at the text first would fail with `WrongScope` and not panic.
    let none = BTreeMap::new();
    let misplaced = BTreeMap::from([("word".to_owned(), "x".to_owned())]);
    let outcome = catch_unwind(|| parse_run_state::<BrokenStage>(&none, &misplaced));
    match outcome {
        Err(panic) => assert_eq!(panic.downcast_ref::<String>(), Some(&defect.to_string())),
        Ok(read) => panic!("expected a panic, got {read:?}"),
    }
}
