//! The tests of the step engine. Most run on the test stage, and the tests of
//! a defective definition run on `BrokenStage`. The functions of the step
//! engine touch nothing outside the process, so the tests are unit tests of
//! these functions.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use clap::Parser as _;
use proptest::prelude::*;

use super::format::{
    FrameValues, StepPreamble, WorkUnitFrameTemplate, format_call_error, format_refusal,
    format_step,
};
use super::test_stage::{
    APPROVED, AskTemplate, CHOICE, CHOICES, Choice, LAST_SHOWN, ListTemplate, NoWorkItemTemplate,
    PlainStage, PreviewTemplate, ReplyTemplate, ReportTemplate, SELECTION, START_AT, ShowTemplate,
    SubagentTaskTemplate, TestStage, TestStep, WORK_ITEM, WORK_ITEMS, WorkItemSlugs, WorkTemplate,
};
use super::{
    AcceptedCall, AskingRulesTemplate, CallError, CallKind, CallNotOfferedTemplate, CallTarget,
    CommaFree, Context, ContextWorkUnit, CurrentStep, Destination, FilledBy,
    HandoverFreshSessionTemplate, HandoverTemplate, Need, NextCommand, NextCommandOption,
    OptionDeclaration, OptionValue, OwnerMessageRulesTemplate, Parameter, PerWorkItem,
    RecordedValueError, Refusal, RunState, Slug, StageDefinition, StateKey, StateScope,
    StepContent, StepDefinition, StepNotBuiltTemplate, StepTexts, StepTransition, answer_call,
    commands_to_itself, format_missing_setting, handover_definition, not_built_definition,
    parse_call_options, parse_run_state, parse_target, render_text, run_state_for_call,
    step_content,
};
use crate::adapter::{Capability, SubagentWaitMethod};
use crate::event::tests::{checkout_path_of, drawn_value_text, resolved_path_of};
use crate::event::{AgentSession, RecordedCall};
use crate::files::repository_settings_path;
use crate::read_model::{LastHolder, LastHolderStep};
use crate::repository_state::{RepositoryState, build_repository_state};
use crate::slug::drawn_slug;
use crate::stage_settings::{
    JUDGE_MODEL, LayeredSettings, MILESTONE_ORDER, SettingDefinition, SettingScope,
    allowed_setting_keys, describe_expected_value, parse_setting_assignments,
};
use crate::subagents::{
    SubagentModelTemplate, SubagentStartTemplate, SubagentWaitByWakeTemplate,
    SubagentWaitToolTemplate,
};
use crate::typed_key::{TextSerializable, UntypedKey};
use crate::word_enum::WordEnum;
use crate::workflow::WorkflowStage;
use crate::{Cli, Command, SettingsCommand};

mod stage_templates;

fn choice() -> impl Strategy<Value = Choice> {
    proptest::sample::select(Choice::ALL)
}

/// Draws the target of a call, `start` or a step of the test stage, with the
/// word that a call names it by.
fn target() -> impl Strategy<Value = (CallTarget<TestStage>, &'static str)> {
    let steps = TestStage::STEPS
        .iter()
        .map(|s| (CallTarget::Step(*s), TestStage::step_definition(*s).name));
    proptest::sample::select(
        std::iter::once((CallTarget::Start, "start"))
            .chain(steps)
            .collect::<Vec<_>>(),
    )
}

fn step() -> impl Strategy<Value = TestStep> {
    proptest::sample::select(TestStage::STEPS)
}

/// Returns the steps of the test stage whose definition has texts, as
/// `StepTexts::Built`. Calls bring a run to each of them and to no other step,
/// and no test puts a run of the test stage at another one.
fn built_steps() -> Vec<TestStep> {
    TestStage::STEPS
        .iter()
        .copied()
        .filter(|s| !matches!(TestStage::step_definition(*s).texts, StepTexts::NotBuilt))
        .collect()
}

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

/// Returns a value per work item that holds the pairs of `paired_draws`.
fn per_work_item<T: CommaFree>(work_items: &[Slug], draws: &[Option<T>]) -> PerWorkItem<T> {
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

impl CommaFree for Assignment {}

/// Returns the options of a call, each a name and the text of its value.
fn call(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

/// Returns the call of `target` with `options`, as the event of a step keeps it.
fn recorded_call(target: &str, options: &[(&str, &str)]) -> RecordedCall {
    RecordedCall {
        target: target.to_owned(),
        options: call(options).into_iter().collect(),
    }
}

const WORK: CallTarget<TestStage> = CallTarget::Step(TestStep::Work);

/// Returns settings in which the repository gives the order of the milestones,
/// the one setting that a step of the test stage asks for.
pub(crate) fn milestone_order_given() -> LayeredSettings {
    let order = ("milestone_order".to_owned(), "by number".to_owned());
    let update = parse_setting_assignments(&[order]).expect("the value is a text");
    update.repository_settings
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

fn slug_of(t: &str) -> Slug {
    Slug::parse(t).expect("a test names a valid slug")
}

/// Returns the value of the option `work-items` that names `slugs` in their
/// order. Panics where `slugs` is empty or names a slug twice.
fn work_item_slugs(slugs: &[Slug]) -> WorkItemSlugs {
    let slugs: Vec<&str> = slugs.iter().map(Slug::as_str).collect();
    WorkItemSlugs::parse(&slugs.join(",")).expect("a test names each work item once")
}

/// Draws the work items of a run: one to three different slugs, in a drawn
/// landing order.
fn drawn_landing_order() -> impl Strategy<Value = Vec<Slug>> {
    proptest::collection::btree_set(drawn_slug(), 1..4)
        .prop_map(|slugs| slugs.into_iter().collect::<Vec<_>>())
        .prop_shuffle()
}

/// Returns the run state of a run with the work items `a` and `b` that is at
/// `work_item`, with the choices `choices` and the steps shown last
/// `last_shown`, each as the text of a value per work item.
fn state_at(work_item: &str, choices: &str, last_shown: &str) -> RunState {
    let mut state = RunState::default();
    state.insert(&WORK_ITEMS, work_item_slugs(&[slug_of("a"), slug_of("b")]));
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
fn filled(name: &'static str, text: &str) -> NextCommandOption {
    NextCommandOption {
        name,
        value: OptionValue::Filled(text.to_owned()),
        allowed_words: Vec::new(),
    }
}

/// Returns the command `label` to `target` with `options`.
fn command(
    label: &'static str,
    target: CallTarget<TestStage>,
    options: Vec<NextCommandOption>,
) -> NextCommand<TestStage> {
    NextCommand {
        label,
        target,
        options,
    }
}

/// Returns the text of the refusal of a call that leads to `step`, a step of
/// `stage` that is not built.
pub(crate) fn not_built_text(stage: &str, step: &str) -> String {
    render_text(&StepNotBuiltTemplate { stage, step })
}

/// Returns `own`, the texts of a step that asks the owner, with the rules for
/// asking and for writing to the owner below them.
fn with_asking_rules(mut own: Vec<String>) -> Vec<String> {
    own.push(render_text(&AskingRulesTemplate));
    own.push(render_text(&OwnerMessageRulesTemplate));
    own
}

/// What a test gave a run, as plain values that it keeps beside the run state:
/// the work items in landing order, the owner's selection, the work item that
/// the run is at, and the choice and the step shown last of each work item that
/// has one. A run as a `start` left it has only the first two.
/// `expected_content` reads these values and not the run state. A guard and a
/// destination of the test stage look up a value per work item in the run state.
/// If that lookup gave the value of another work item, an expected content that
/// used it too would be wrong in the same way, and no test would fail.
#[derive(Default)]
struct GivenRun {
    work_items: Vec<Slug>,
    selection: Option<String>,
    work_item: Option<Slug>,
    choices: BTreeMap<Slug, Choice>,
    last_shown: BTreeMap<Slug, Slug>,
}

/// Returns the target of a command that leads to `Ask` for `work_item`: `Work`
/// where `run` has a choice for that work item, because a run skips `Ask`
/// then, and else `Ask`. The work item is the one that the command carries,
/// which can be another than the run's own.
fn ask_unless_chosen(run: &GivenRun, work_item: &Slug) -> CallTarget<TestStage> {
    CallTarget::Step(if run.choices.contains_key(work_item) {
        TestStep::Work
    } else {
        TestStep::Ask
    })
}

/// Returns the commands that `List` has to offer in the run `run`. Panics where
/// `run` has no work item.
fn expected_list_commands(run: &GivenRun) -> Vec<NextCommand<TestStage>> {
    let first = run
        .work_items
        .first()
        .expect("a run at `List` has a work item");
    let mut next_commands = vec![command(
        "work on the first work item",
        ask_unless_chosen(run, first),
        vec![filled("work-item", first.as_str())],
    )];
    // With one work item the run has no other work item to start at, so the
    // command back to `start` is left out.
    if run.work_items.len() > 1 {
        let slugs: Vec<&str> = run.work_items.iter().map(Slug::as_str).collect();
        let mut options = vec![
            filled("work-items", &slugs.join(",")),
            // The command requires the work item that the owner picked, although
            // `start` also takes a call without one.
            NextCommandOption {
                name: "start-at",
                value: OptionValue::Unfilled(Need::Required),
                allowed_words: Vec::new(),
            },
        ];
        // The command shows the selection of the run where it has one.
        let selection = run.selection.as_deref();
        options.extend(selection.map(|words| filled("selection", words)));
        next_commands.push(command(
            "the owner picked the work item to start at",
            CallTarget::Start,
            options,
        ));
    }
    next_commands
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
        let choice = NextCommandOption {
            name: "choice",
            value: OptionValue::Unfilled(Need::Required),
            allowed_words: vec!["first", "second", "third"],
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

/// Returns the commands that `Work` has to offer at `work_item`. One of them
/// leads to `Inspect`, although that step is not built.
fn expected_work_commands(work_item: &Slug) -> Vec<NextCommand<TestStage>> {
    let to = |label, s| {
        let of_work_item = filled("work-item", work_item.as_str());
        command(label, CallTarget::Step(s), vec![of_work_item])
    };
    vec![
        to("the work is done", TestStep::Show),
        to("the work goes to a subagent", TestStep::RunSubagent),
        to("the work needs an inspection", TestStep::Inspect),
    ]
}

/// Returns the texts that `RunSubagent` has to print at `work_item`, for a
/// session that waits by `wait_method`, and without a model from the owner.
fn expected_run_subagent_texts(
    work_item: &Slug,
    can_pass_model: bool,
    wait_method: &SubagentWaitMethod,
) -> Vec<String> {
    let start = render_text(&SubagentStartTemplate {
        name: "katai-test-subagent",
        prompt: &render_text(&SubagentTaskTemplate { work_item }),
    });
    let model = can_pass_model.then(|| {
        render_text(&SubagentModelTemplate {
            model_and_effort: "your own model at your own effort",
        })
    });
    let wait = match wait_method {
        SubagentWaitMethod::WakeOnEnd => render_text(&SubagentWaitByWakeTemplate),
        SubagentWaitMethod::Tool(tool) => render_text(&SubagentWaitToolTemplate { tool }),
    };
    std::iter::once(start).chain(model).chain([wait]).collect()
}

/// Returns the commands that `Reply` has to offer in the run `run` at
/// `work_item`.
fn expected_reply_commands(run: &GivenRun, work_item: &Slug) -> Vec<NextCommand<TestStage>> {
    // The changes lead back to the step that the run showed last for its
    // work item, and to `Show` where it showed none yet.
    let shown = run.last_shown.get(work_item);
    let back = CallTarget::Step(if shown.is_some_and(|s| s.as_str() == "preview") {
        TestStep::Preview
    } else {
        TestStep::Show
    });
    let of_work_item = || filled("work-item", work_item.as_str());
    let approved = || filled("approved", work_item.as_str());
    let mut following = run.work_items.iter().skip_while(|i| *i != work_item);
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
            CallTarget::Step(TestStep::Report),
            vec![of_work_item(), approved()],
        ),
    };
    vec![
        // The changes and the remarks lead to one step with one work item.
        // `step_content` panics where one call could match two commands, and
        // it does not here, because only one of the two shows `approved`.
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
/// The function works the content out from what a test gave the run: the values
/// of `run`, the number of the unit and the stage that it waits for in
/// `work_unit`, whether the session can be handed over, whether a scope gives
/// the order of the milestones, whether the session can pass the model of a
/// subagent, and how it waits for one. It reads no transition, guard or
/// destination of the stage's definition and no run state, so that a mistake in
/// one of them, or in a lookup of the run state, shows as a difference to
/// `step_content`.
/// The texts come from the templates themselves, so a comparison shows that a
/// step uses its own template with the right values, and not how the text is
/// worded.
/// Panics for `Inspect`, because no run of the test stage is at it, for a step
/// that names the work item where `run` has none, and for `Handover` where
/// `work_unit` lacks the unit or its stage.
fn expected_content(
    at: TestStep,
    run: &GivenRun,
    work_unit: Option<ContextWorkUnit>,
    has_handover: bool,
    has_milestone_order: bool,
    can_pass_model: bool,
    wait_method: &SubagentWaitMethod,
) -> StepContent<TestStage> {
    let work_item = || {
        run.work_item
            .as_ref()
            .expect("a run at a step that names the work item holds it")
    };
    let to_reply = || {
        let of_work_item = filled("work-item", work_item().as_str());
        let reply = CallTarget::Step(TestStep::Reply);
        vec![command("the owner answered", reply, vec![of_work_item])]
    };
    let current_stage = work_unit.and_then(|u| u.current_stage);
    let (title, texts, next_commands) = match at {
        TestStep::List => {
            let work_items = &run.work_items;
            let text = render_text(&ListTemplate { work_items });
            let next_commands = expected_list_commands(run);
            ("The work items of this run", vec![text], next_commands)
        }
        TestStep::Ask => {
            let (own, next_commands) = expected_ask(run, work_item(), has_milestone_order);
            (
                "Ask for a choice",
                with_asking_rules(vec![own]),
                next_commands,
            )
        }
        TestStep::Work => {
            let work_item = work_item();
            let text = render_text(&WorkTemplate { work_item });
            let next_commands = expected_work_commands(work_item);
            ("Work on the work item", vec![text], next_commands)
        }
        TestStep::RunSubagent => {
            let work_item = work_item();
            let texts = expected_run_subagent_texts(work_item, can_pass_model, wait_method);
            let ended = command(
                "the subagent has ended",
                CallTarget::Step(TestStep::Show),
                vec![filled("work-item", work_item.as_str())],
            );
            ("Give the work to a subagent", texts, vec![ended])
        }
        TestStep::Inspect => panic!("no run of the test stage is at `Inspect`"),
        TestStep::Preview => {
            let work_item = work_item();
            let text = render_text(&PreviewTemplate { work_item });
            ("Show a preview", with_asking_rules(vec![text]), to_reply())
        }
        TestStep::Show => {
            let work_item = work_item();
            let text = render_text(&ShowTemplate { work_item });
            ("Show the work", with_asking_rules(vec![text]), to_reply())
        }
        TestStep::Reply => {
            let work_item = work_item();
            let text = render_text(&ReplyTemplate { work_item });
            let next_commands = expected_reply_commands(run, work_item);
            ("Act on the owner's reply", vec![text], next_commands)
        }
        // The text of `Report` names no value of the run, and only the rules
        // for writing to the owner follow it.
        TestStep::Report => {
            let texts = vec![
                render_text(&ReportTemplate),
                render_text(&OwnerMessageRulesTemplate),
            ];
            // The way to the next stage is there only where one exists.
            let to_next_stage = current_stage.map(|_| {
                command(
                    "the unit waits for another stage",
                    CallTarget::Step(TestStep::Handover),
                    Vec::new(),
                )
            });
            (
                "Post the report",
                texts,
                to_next_stage.into_iter().collect(),
            )
        }
        TestStep::Handover => {
            let every_session = render_text(&HandoverTemplate {
                current_stage: current_stage
                    .expect("a unit at `Handover` waits for a stage")
                    .word(),
                work_unit_number: work_unit.expect("a run at `Handover` has a unit").number,
            });
            // The text on a fresh session stands below the one for every session.
            let fresh_session = has_handover.then(|| render_text(&HandoverFreshSessionTemplate));
            let texts = std::iter::once(every_session).chain(fresh_session);
            (
                "Hand the unit over to the next stage",
                texts.collect(),
                Vec::new(),
            )
        }
    };
    StepContent {
        title,
        texts,
        next_commands,
        deferred_start_command: None,
    }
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
    for s in allowed_setting_keys(SettingScope::Repository) {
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
) -> (CallTarget<TestStage>, RunState) {
    let (target, options) = read_command(command, work_unit_number, start_at);
    let target = parse_target(&target).expect("the command names a step");
    // `--work-unit` is no option of the stage, so this fails for a command
    // that carries one where the run has no unit.
    let call = parse_call_options(target, &options).expect("a command shows a valid call");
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
/// the test stage in each run. The rarest shapes take four draws at once, such
/// as a run at `List` as a `start` left it with one work item and no selection,
/// and come in about one case of 100.
const CASES_FOR_EACH_SHAPE: u32 = 2048;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_FOR_EACH_SHAPE))]
    #[test]
    fn the_step_engine_answers_each_shape_and_each_printed_command_takes_its_transition_and_others_are_refused_and_a_step_without_a_command_ends_after_its_texts(
        at in built_step(),
        work_items in drawn_landing_order(),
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
        number in any::<u32>(),
        has_work_unit in any::<bool>(),
        stage in proptest::sample::select(WorkflowStage::ALL),
        waits_for_stage in any::<bool>(),
        has_handover in any::<bool>(),
        has_milestone_order in any::<bool>(),
        can_pass_model in any::<bool>(),
        wait_tool in proptest::option::of("[a-z_]{1,12}"),
    ) {
        // The test asks for the content of a drawn step, prints it, sends
        // each printed command back as a call, sends each again with a
        // change, and then calls `start` and a drawn step, the step also
        // where there is no run. The drawn values vary the texts of the step
        // and the commands that the run offers.
        let mut state = RunState::default();
        // Each value of the run state goes into `given` as a plain value too,
        // which `expected_content` reads.
        let mut given = GivenRun::default();
        // The run keeps the work items and the selection of the `start` that
        // began it, and the command back to `start` shows both.
        state.insert(&WORK_ITEMS, work_item_slugs(&work_items));
        given.work_items.clone_from(&work_items);
        if let Some(words) = &selection {
            state.insert(&SELECTION, words.clone());
        }
        given.selection = selection;
        // After a `start`, a run is at no work item yet, and it has no choice and
        // no step shown last. Each step but `List` requires the work item, so
        // only a run at `List` can be as the `start` left it.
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
        // Without the order of the milestones, `Ask` offers only "the setting is
        // recorded", which leads back to it, or to `Work` where the work item has
        // a choice.
        let settings = if has_milestone_order {
            milestone_order_given()
        } else {
            LayeredSettings::default()
        };
        // A session that can be handed over gets a second text at `Handover`, and
        // one that can pass the model of a subagent gets one more at `RunSubagent`.
        let capabilities: BTreeSet<Capability> = [
            has_handover.then_some(Capability::Handover),
            can_pass_model.then_some(Capability::SubagentModelOverride),
        ]
        .into_iter()
        .flatten()
        .collect();
        let wait_method =
            wait_tool.map_or(SubagentWaitMethod::WakeOnEnd, SubagentWaitMethod::Tool);
        // `Handover` panics without a unit that waits for a stage, so a run there
        // always has both. At every other step each can be absent, and `Report`
        // offers its command only where both are there.
        let is_at_handover = at == TestStep::Handover;
        let work_unit = (has_work_unit || is_at_handover).then_some(ContextWorkUnit {
            number,
            current_stage: (waits_for_stage || is_at_handover).then_some(stage),
        });
        let work_unit_number = work_unit.map(|u| u.number);
        let cx = Context {
            repo_state: None,
            settings: &settings,
            state: &state,
            capabilities: &capabilities,
            subagent_wait_method: &wait_method,
            work_unit,
            deferred_start: None,
        };
        let content = step_content(at, &cx);

        // The content equals the one that `expected_content` works out from
        // the drawn values: the title, each text, and each command with its
        // label, its target and its options, in their order.
        // `expected_content` takes the choice and the step shown last of a
        // work item from the draws, so a run state that answers with the value
        // of another work item shows here.
        prop_assert_eq!(
            &content,
            &expected_content(
                at,
                &given,
                work_unit,
                has_handover,
                has_milestone_order,
                can_pass_model,
                &wait_method,
            )
        );

        let next_commands = &content.next_commands;
        // No command to a step itself shows `approved`, so none of those that
        // the test sends is the last call. The last call sent again would be
        // answered as a repeat, and the test expects a transition. `Reply` does
        // not accept `approved`. That does no harm, because the program only
        // compares the last call with others and does not parse it.
        let work_item = current.get(&work_items).as_str();
        let at_name = TestStage::step_definition(at).name;
        let last_call = match at {
            TestStep::List => recorded_call("start", &[]),
            // The command to `Handover` has no option.
            TestStep::Handover => recorded_call(at_name, &[]),
            _ => recorded_call(at_name, &[("work-item", work_item), ("approved", work_item)]),
        };
        let current_step = CurrentStep {
            step: at,
            next_commands,
            last_call: &last_call,
            commands_to_itself: &commands_to_itself(at, next_commands),
        };

        // The step is printed. `Handover` offers no command, and neither does
        // `Report` where the unit waits for no stage. The text of such a step has
        // no heading "Next" and ends after the last of its texts. A content
        // without texts, such as that of a step that is not built, ends after its
        // title.
        let printed = format_step(&content, work_unit_number, None);
        // A session copies the command at the end of `Handover` as it stands.
        if is_at_handover {
            let start = format!("`katai step {} start --work-unit {number}`", stage.word());
            prop_assert!(printed.contains(&start), "{}", printed);
        }
        // `expected_content` renders the same templates, so it cannot show that
        // one of them lost its value. A session needs the subagent's name to
        // start it, and the name of the tool to wait with it.
        if at == TestStep::RunSubagent {
            prop_assert!(printed.contains("`katai-test-subagent`"), "{}", printed);
            if let SubagentWaitMethod::Tool(tool) = &wait_method {
                prop_assert!(printed.contains(&format!("`{tool}`")), "{}", printed);
            }
        }
        prop_assert_eq!(next_section(&printed).is_some(), !next_commands.is_empty());
        if next_commands.is_empty() {
            let title = format!("# test: {}\n", content.title);
            prop_assert_eq!(&printed, &format!("{title}\n{}\n", content.texts.join("\n\n")));
            let title_alone: StepContent<TestStage> = StepContent {
                title: content.title,
                texts: Vec::new(),
                next_commands: Vec::new(),
                deferred_start_command: None,
            };
            prop_assert_eq!(format_step(&title_alone, work_unit_number, None), title);
        }
        // The printed text has one entry under "Next" for each label, in the
        // order of the step's transitions, and nothing beside them.
        let labels: Vec<_> = next_commands.iter().map(|c| c.label).collect();
        let commands = printed_commands(&printed, &labels);

        // Each printed command is split as a shell does, its open options are
        // filled, and the call is answered.
        for (c, command) in next_commands.iter().zip(&commands) {
            let (target, call) = sent_call(command, work_unit_number, &start_at);
            prop_assert_eq!(target, c.target);
            let answer = answer_call(Some(current_step), target, &call, &cx);
            let step = match target {
                CallTarget::Step(s) => s,
                CallTarget::Start => TestStep::List,
            };
            if step == TestStep::Inspect {
                // The call to `Inspect` is refused with one line and no
                // command, because the step is not built.
                let line = not_built_text("test", "inspect");
                prop_assert_eq!(line.lines().count(), 1);
                let refusal = Refusal { text: line.clone(), next_commands: Vec::new() };
                prop_assert_eq!(format_refusal(&refusal, work_unit_number), format!("{line}\n"));
                prop_assert_eq!(answer, Err(refusal));
            } else {
                // Each other call takes the transition of its label, since no
                // two commands to one step match one call.
                prop_assert_eq!(
                    answer,
                    Ok(AcceptedCall { step, call_kind: CallKind::Transition { label: c.label } })
                );
            }
        }

        // Each command to a step is sent again with another work item or
        // without an option that it requires, and each changed call is refused
        // with the commands of the run.
        let not_offered = |call: &str| {
            render_text(&CallNotOfferedTemplate { stage: "test", current_step: at_name, call })
        };
        // The work items in one word with an x behind them. The word is longer
        // than each work item, so the run has none of this name.
        let joined: String = work_items.iter().map(Slug::as_str).collect();
        let absent = slug_of(&(joined + "x"));
        // No `start` is refused with the commands of the run, so no command to
        // `start` is sent with a change.
        let to_a_step =
            next_commands.iter().zip(&commands).filter(|(c, _)| c.target != CallTarget::Start);
        for (c, command) in to_a_step {
            let (word, options) = read_command(command, work_unit_number, &start_at);
            // Each option that a command to a step fills holds a work item of the
            // run. The calls here have one work item in all of these options,
            // also `absent`. A call that then differs from the command is one
            // that the run does not offer. It is no other command of the run
            // either, because two commands to one step differ in whether they
            // carry `approved`.
            let is_filled = |n: &str| {
                c.options.iter().any(|o| o.name == n && matches!(o.value, OptionValue::Filled(_)))
            };
            let replaced = work_items.iter().chain([&absent]).map(|i| {
                let changed = |(n, v): &(String, String)| {
                    (n.clone(), if is_filled(n) { i.to_text() } else { v.clone() })
                };
                options.iter().map(changed).collect::<Vec<_>>()
            });
            // The call without an option that the command requires of the agent.
            let required =
                c.options.iter().filter(|o| o.value == OptionValue::Unfilled(Need::Required));
            let shortened =
                required.map(|o| options.iter().filter(|(n, _)| n != o.name).cloned().collect());
            for mut sent in replaced.chain(shortened).filter(|sent| *sent != options) {
                // The call carries the last name first, and the refusal has to
                // write the options in the order of their names.
                sent.sort_by(|a, b| b.cmp(a));
                let call =
                    parse_call_options(c.target, &sent).expect("a changed command is a valid call");
                let written = sent
                    .iter()
                    .rev()
                    .fold(word.clone(), |text, (n, v)| format!("{text} --{n} {v}"));
                let answer = answer_call(Some(current_step), c.target, &call, &cx);
                let refusal =
                    Refusal { text: not_offered(&written), next_commands: next_commands.clone() };
                prop_assert_eq!(answer, Err(refusal));
            }
        }

        // A `start` with the work items alone matches no command of the test
        // stage, since "the owner picked the work item to start at" requires
        // `start-at`. So the call is answered as one that no command led to,
        // although a run exists. The answer is `List`, the initial step for the
        // drawn work items, which are never empty. A `start` sees only the state
        // of its own call, and it gets the same answer where there is no run.
        let mut call = RunState::default();
        call.insert(&WORK_ITEMS, work_item_slugs(&work_items));
        let started = Ok(AcceptedCall { step: TestStep::List, call_kind: CallKind::Start });
        let fresh = Context { state: &call, ..cx };
        prop_assert_eq!(
            &answer_call(Some(current_step), CallTarget::Start, &call, &fresh),
            &started
        );
        prop_assert_eq!(&answer_call(None, CallTarget::Start, &call, &fresh), &started);
        // A `start` that gives no work item is refused with the stage's reason
        // alone and no command. The call has no unit here, so the refusal has no
        // second paragraph that names a stage.
        let empty_call = RunState::default();
        let without_work_items =
            Context { state: &empty_call, work_unit: None, ..fresh };
        prop_assert_eq!(
            answer_call::<TestStage>(None, CallTarget::Start, &empty_call, &without_work_items),
            Err(Refusal { text: render_text(&NoWorkItemTemplate), next_commands: Vec::new() })
        );

        // The drawn step is called with no option. Each command that leads to
        // a step carries the work item, except the one from `Report` to
        // `Handover`, so the call matches no other.
        let next_stage = next_commands.iter().find(|c| c.target == CallTarget::Step(TestStep::Handover));
        let expected = if named == at && (at == TestStep::List || is_at_handover) {
            // `List` is answered again by way of `Repeat` where the run is at
            // it, because the last call is then a `start` without options. At
            // `Handover` the call is the last one again.
            Ok(AcceptedCall { step: at, call_kind: CallKind::Repeat })
        } else if let Some(c) = next_stage.filter(|_| named == TestStep::Handover) {
            Ok(AcceptedCall { step: named, call_kind: CallKind::Transition { label: c.label } })
        } else {
            // Any other call is refused with the commands that the run's step
            // itself prints, also one of the run's own step.
            let text = not_offered(TestStage::step_definition(named).name);
            let refusal = Refusal { text, next_commands: next_commands.clone() };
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
            answer_call(Some(current_step), CallTarget::Step(named), &RunState::default(), &cx),
            expected
        );

        // The drawn step is called where no run holds the call. A call names
        // the step by its name, also `List`, which no command leads to.
        let name = TestStage::step_definition(named).name;
        prop_assert_eq!(parse_target::<TestStage>(name), Ok(CallTarget::Step(named)));
        let expected: Result<AcceptedCall<TestStage>, _> = if named == TestStep::Inspect {
            // The call of `Inspect` is refused, because the step is not built.
            Err(Refusal { text: not_built_text("test", "inspect"), next_commands: Vec::new() })
        } else {
            // The step is the answer, also where the run's work item has a
            // choice and a run would skip `Ask`.
            Ok(AcceptedCall { step: named, call_kind: CallKind::WithoutRun })
        };
        prop_assert_eq!(
            answer_call(None, CallTarget::Step(named), &RunState::default(), &cx),
            expected
        );
    }
}

/// The step that a run is at, with what `CurrentStep` borrows.
struct RunAt {
    step: TestStep,
    next_commands: Vec<NextCommand<TestStage>>,
    last_call: RecordedCall,
    commands_to_itself: Vec<RecordedCall>,
}

/// Returns a run at `step`, which offers `next_commands` and which `last_call`
/// led to. The step printed no command to itself.
fn run_at(
    step: TestStep,
    next_commands: Vec<NextCommand<TestStage>>,
    last_call: RecordedCall,
) -> RunAt {
    RunAt {
        step,
        next_commands,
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
    Result<AcceptedCall<TestStage>, String>,
);

/// Returns the answer that a refused `call` gets where the run is at
/// `current_step`: an `Err` with the refusal's text. `call` is a step's name
/// and the options after it.
fn refused(current_step: &str, call: &str) -> Result<AcceptedCall<TestStage>, String> {
    Err(render_text(&CallNotOfferedTemplate {
        stage: "test",
        current_step,
        call,
    }))
}

// The cases of calls that the property above never sends, since it sends each
// offered command's call, also with one change, and calls with no option.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per call that the property never sends"
)]
fn calls_are_held_against_the_run_step_and_an_optional_option_is_printed_in_square_brackets() {
    let state = state_at("a", "", "");
    let none: BTreeSet<Capability> = BTreeSet::new();
    let cx = Context {
        repo_state: None,
        settings: &milestone_order_given(),
        state: &state,
        capabilities: &none,
        subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
        work_unit: None,
        deferred_start: None,
    };
    // The test stage has no command from `Reply` to itself, and none that leaves
    // an option to the agent as optional, so the test builds both.
    let review_again = vec![command(
        "review again",
        CallTarget::Step(TestStep::Reply),
        vec![filled("work-item", "a")],
    )];
    // The option `approved` is the agent's, and the command does not
    // require it.
    let show_with_a_note = vec![command(
        "show with a note",
        CallTarget::Step(TestStep::Show),
        vec![
            filled("work-item", "a"),
            NextCommandOption {
                name: "approved",
                value: OptionValue::Unfilled(Need::Optional),
                allowed_words: Vec::new(),
            },
        ],
    )];
    // A session reads the option in square brackets, behind the unit and
    // the option that the transition filled. No command of the test stage
    // leaves an option to the agent as optional, so the test prints this one.
    let a_step = StepContent {
        title: "Title",
        texts: Vec::new(),
        next_commands: show_with_a_note.clone(),
        deferred_start_command: None,
    };
    assert_eq!(
        format_step(&a_step, Some(41), None),
        "# test: Title\n\n## Next\n\n- show with a note: `katai step test show --work-unit 41 --work-item a [--approved <approved>]`\n"
    );
    let transition = |step, label| {
        Ok(AcceptedCall {
            step,
            call_kind: CallKind::Transition { label },
        })
    };
    let repeat = |step| {
        Ok(AcceptedCall {
            step,
            call_kind: CallKind::Repeat,
        })
    };
    let resumption = |step| {
        Ok(AcceptedCall {
            step,
            call_kind: CallKind::Resumption,
        })
    };
    let of_a = [("work-item", "a")];
    let at_reply = |last_call| {
        run_at(
            TestStep::Reply,
            step_content(TestStep::Reply, &cx).next_commands,
            last_call,
        )
    };
    let at_ask = || {
        run_at(
            TestStep::Ask,
            step_content(TestStep::Ask, &cx).next_commands,
            recorded_call("ask", &[("work-item", "a"), ("approved", "b")]),
        )
    };
    let cases: Vec<HeldCase> = vec![
        // The session sends the command back to `Ask` once it recorded the
        // order of the milestones. The settings of `cx` then give the order,
        // and the commands of the run no longer hold that command.
        (
            "the command back to a step whose setting is recorded by now gets the step's own text",
            RunAt {
                commands_to_itself: vec![recorded_call("ask", &of_a)],
                ..at_ask()
            },
            TestStep::Ask,
            call(&of_a),
            resumption(TestStep::Ask),
        ),
        // The session sent the command back once before, while the order was
        // still missing, so the command is the last call too.
        (
            "the same command, where it was the last call",
            RunAt {
                last_call: recorded_call("ask", &of_a),
                commands_to_itself: vec![recorded_call("ask", &of_a)],
                ..at_ask()
            },
            TestStep::Ask,
            call(&of_a),
            resumption(TestStep::Ask),
        ),
        // `Ask` printed no command to itself, and the last call also held
        // `approved`, so a call of `ask` with the work item alone is refused.
        (
            "a call of the run's step that leaves out an option of the last call",
            at_ask(),
            TestStep::Ask,
            call(&of_a),
            refused("ask", "ask --work-item a"),
        ),
        // The command from `Reply` to itself and the last call both hold the
        // work item `a`, and the call holds `b`, so it is refused.
        (
            "a call of the run's step with another value than the last call",
            run_at(
                TestStep::Reply,
                review_again.clone(),
                recorded_call("reply", &of_a),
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
                recorded_call("reply", &of_a),
            ),
            TestStep::Reply,
            call(&of_a),
            repeat(TestStep::Reply),
        ),
        (
            "the command of a step to itself, after a start with its options",
            run_at(TestStep::Reply, review_again, recorded_call("start", &of_a)),
            TestStep::Reply,
            call(&of_a),
            transition(TestStep::Reply, "review again"),
        ),
        (
            "the step that a start printed, with the options of the start",
            at_reply(recorded_call("start", &of_a)),
            TestStep::Reply,
            call(&of_a),
            repeat(TestStep::Reply),
        ),
        (
            "the step that a start printed, with an option that the start had not",
            at_reply(recorded_call("start", &[])),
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
                recorded_call("reply", &of_a),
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
            run_at(
                TestStep::Reply,
                show_with_a_note,
                recorded_call("reply", &of_a),
            ),
            TestStep::Show,
            call(&[("work-item", "a")]),
            transition(TestStep::Show, "show with a note"),
        ),
    ];
    for (name, at, target, options, expected) in cases {
        let sent = parse_call_options(CallTarget::<TestStage>::Step(target), &options)
            .expect("a test sends a valid call");
        let current_step = CurrentStep {
            step: at.step,
            next_commands: &at.next_commands,
            last_call: &at.last_call,
            commands_to_itself: &at.commands_to_itself,
        };
        // Only a `start` reads the context, so one serves every case.
        let actual = answer_call(Some(current_step), CallTarget::Step(target), &sent, &cx)
            .map_err(|r| r.text);
        assert_eq!(actual, expected, "{name}");
    }
}

// The text that a session reads

/// Returns the unit `number`, which waits for a stage. Every step of the test
/// stage can be printed in it, also `Handover`.
fn waiting_work_unit(number: u32) -> ContextWorkUnit {
    ContextWorkUnit {
        number,
        current_stage: Some(WorkflowStage::Build),
    }
}

proptest! {
    #[test]
    fn the_frame_stands_above_the_title_in_its_order(
        s in built_step(),
        number in any::<u32>(),
        prints_work_unit in any::<bool>(),
        // No text of the stages has a word of this form.
        checkout in "/zq[0-9]{6}",
        repository_display_name in "zq[0-9]{6}/zq[0-9]{6}",
        local_note_path in "/zq[0-9]{6}/note.md",
        artifacts_folder in "/zq[0-9]{6}/artifacts",
        // The session that held the unit before, where there was one, with its
        // last step there, where it had one.
        earlier in prop::option::of((
            "zq[0-9]{6}",
            "zq[0-9]{6}",
            prop::option::of(("zq[0-9]{6}", "zq[0-9]{6}", "/zq[0-9]{6}")),
        )),
    ) {
        let state = state_at("a", "", "");
        // With the capability, `Handover` has two texts of its own.
        let capabilities: BTreeSet<Capability> = [Capability::Handover].into_iter().collect();
        let work_unit = Some(waiting_work_unit(number));
        let cx = Context {
            repo_state: None,
            settings: &milestone_order_given(),
            state: &state,
            capabilities: &capabilities,
            subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
            work_unit,
            deferred_start: None,
        };
        let work_unit_number = prints_work_unit.then_some(number);
        let content = step_content::<TestStage>(s, &cx);
        let frame = FrameValues {
            checkout: &checkout,
            repository_display_name: &repository_display_name,
            local_note_path: local_note_path.clone(),
            work_unit: work_unit_number.map(|n| WorkUnitFrameTemplate {
                work_unit_number: n,
                artifacts_folder: artifacts_folder.clone(),
            }),
        };
        let earlier_holder = earlier.as_ref().map(|(agent, session, step)| LastHolder {
            session: AgentSession::new(agent.clone(), session.clone()).key(),
            is_released: false,
            last_event_at: "2026-12-08T10:41:07Z".parse().unwrap(),
            last_step: step.as_ref().map(|(stage, step, folder)| LastHolderStep {
                stage: stage.clone(),
                step: step.clone(),
                working_folder: Some(resolved_path_of(folder)),
            }),
        });
        let preamble = StepPreamble { frame, earlier_holder: earlier_holder.as_ref() };
        let framed = format_step(&content, work_unit_number, Some(&preamble));
        let bare = format_step(&content, work_unit_number, None);

        let title = format!("# test: {}\n", content.title);
        let mut parts = vec![
            format!("`{checkout}`"),
            format!("`{repository_display_name}`"),
            format!("`{local_note_path}`"),
        ];
        // The part on the unit names the number twice: in the sentence that says
        // which unit the run works on, and in the option to pass. The folder of
        // the artifacts comes after both.
        parts.extend(work_unit_number.into_iter().flat_map(|n| {
            [
                n.to_string(),
                format!("`--work-unit {n}`"),
                format!("`{artifacts_folder}`"),
            ]
        }));
        parts.push(TestStage::frame());
        // The notice on the earlier session comes last above the title.
        parts.extend(earlier.into_iter().flat_map(|(agent, session, step)| {
            let missing = || "not recorded".to_owned();
            let (stage, step, folder) = step.unwrap_or_else(|| (missing(), missing(), missing()));
            [agent, session, "2026-12-08T10:41:07Z".to_owned(), stage, step, folder]
                .map(|value| format!("`{value}`"))
        }));
        parts.push(title.clone());
        parts.extend(content.texts.iter().cloned());
        prop_assert_eq!(first_out_of_order(&framed, &parts), None, "{}", framed);
        // The part on the unit and the commands name `--work-unit` only where
        // the step is printed with a unit. The own text of `Handover` always
        // does.
        prop_assert_eq!(
            framed.contains("--work-unit"),
            prints_work_unit || s == TestStep::Handover
        );
        // The frame changes nothing below it.
        prop_assert!(bare.starts_with(&title), "{}", bare);
        prop_assert!(framed.ends_with(&bare), "{}", framed);
    }
}

/// Draws a name that no call takes as its target: a text with a digit,
/// `open`, which a session could take for `start`, the start of a target's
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
/// `parse_call_options` gives for it, the error that it has to give, and the
/// parts that the text of that error has to hold, in their order. The parts are
/// the values of the error and, for an option with listed words, those words.
fn drawn_call_error() -> impl Strategy<Value = (Result<(), CallError>, CallError, Vec<String>)> {
    // No option of the test stage has a digit in its name. No slug and no
    // choice has an uppercase letter, and neither is empty.
    let unknown = || "[a-z]{1,8}[0-9]";
    let junk = || "[A-Z]{0,8}";
    let parse_work = |o: &[(&str, &str)]| parse_call_options(WORK, &call(o)).map(|_| ());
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
            let actual = parse_call_options(target, &call(&[(&option, &value)])).map(|_| ());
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
                    allowed_words: Vec::new(),
                },
                parts,
            )
        }),
        // No option of `start` is required, and a value of one that does not
        // parse is refused all the same.
        junk().prop_map(|value| {
            let parts = vec!["`--start-at`".to_owned(), format!("`{value}`")];
            let start = CallTarget::<TestStage>::Start;
            (
                parse_call_options(start, &call(&[("start-at", &value)])).map(|_| ()),
                CallError::InvalidValue {
                    option: "start-at",
                    value,
                    allowed_words: Vec::new(),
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
                    allowed_words: vec!["first", "second", "third"],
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
        number in any::<u32>(),
        prints_work_unit in any::<bool>(),
    ) {
        prop_assert_eq!(actual.as_ref(), Err(&error));

        let state = state_at("a", "", "");
        let none: BTreeSet<Capability> = BTreeSet::new();
        let work_unit = Some(waiting_work_unit(number));
        let cx = Context {
            repo_state: None,
            settings: &milestone_order_given(),
            state: &state,
            capabilities: &none,
            subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
            work_unit,
            deferred_start: None,
        };
        let work_unit_number = prints_work_unit.then_some(number);
        let content = at.map(|s| step_content::<TestStage>(s, &cx));
        let next_commands = content.as_ref().map_or(&[][..], |c| &c.next_commands);

        let text = format_call_error(&error, next_commands, work_unit_number);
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
/// `NotBuilt`, a step that is not built and that a run starts at,
/// `AsksForModel`, whose text asks for a setting that no repository may give,
/// and `Handover`, the shared step, whose text needs a unit that waits for a
/// stage.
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
    ToNextStage,
    ToTwoDeferredStarts,
    AsksForModel,
    Handover,
    Accepting,
    TakesWord,
    NotBuilt,
    Skipped,
    NamedStart,
    Gated,
    Unlisted,
}

/// A stage whose definition holds the defects that `BrokenStep` names. The
/// default branch of its repository state names the initial step of a run, and
/// its list of keys names `word` twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BrokenStage;

const WORD: StateKey<String> = StateKey::for_run("word");
// A second key of the name of `WORD`, which the list of the stage's keys
// holds beside `WORD`. It has another type, which plays no part, because
// `check_key_names` compares only the names.
const WORD_AS_SLUG: StateKey<Slug> = StateKey::for_run("word");

const BROKEN_STATE_KEYS: &[&UntypedKey<StateScope>] =
    &[WORD.untyped_key(), WORD_AS_SLUG.untyped_key()];

const WORD_OPTIONS: &[OptionDeclaration] = &[OptionDeclaration {
    key: WORD.untyped_key(),
    filled_by: FilledBy::Transition,
}];

const WORD_FROM_AGENT_OPTIONS: &[OptionDeclaration] = &[OptionDeclaration {
    key: WORD.untyped_key(),
    filled_by: FilledBy::Agent(Need::Optional),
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
    options: &'static [OptionDeclaration],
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
    options: &'static [OptionDeclaration],
    guard: Option<fn(&Context) -> bool>,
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
fn gated_by_word(cx: &Context) -> BrokenStep {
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
    type SetupStage = PlainStage<true>;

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
        BrokenStep::ToNextStage,
        BrokenStep::ToTwoDeferredStarts,
        BrokenStep::AsksForModel,
        BrokenStep::Handover,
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

    fn step_definition(s: BrokenStep) -> StepDefinition<Self> {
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
            // The stage keeps the default of `HANDOVER_STEP`, so the engine
            // finds no step for this transition.
            BrokenStep::ToNextStage => definition_with(
                "to-next-stage",
                vec![broken_transition("go", Destination::NextStage, &[])],
            ),
            BrokenStep::ToTwoDeferredStarts => definition_with(
                "to-two-deferred-starts",
                ["one", "two"]
                    .map(|label| broken_transition(label, Destination::DeferredStart, &[]))
                    .into(),
            ),
            BrokenStep::AsksForModel => StepDefinition {
                texts: StepTexts::Built {
                    own: |_| vec![format_missing_setting(JUDGE_MODEL.untyped_key())],
                    shared_rules: &[],
                },
                ..broken_definition("asks-for-model", None, &[], None)
            },
            BrokenStep::Handover => handover_definition(),
            BrokenStep::Accepting => broken_definition("accepting", None, &[], None),
            // The transitions that show `word` lead here, and a target that
            // accepts no option would make the mixed and told-apart cases
            // panic for an option that it does not accept, in place of the
            // case's own outcome.
            BrokenStep::TakesWord => StepDefinition {
                params: WORD_PARAMS,
                ..broken_definition("takes-word", None, &[], None)
            },
            // The step has a transition, so the test on the content of a step
            // that is not built sees that the content holds its command.
            BrokenStep::NotBuilt => not_built_definition(
                "not-built",
                "not-built",
                &[],
                vec![broken_transition(
                    "go",
                    Destination::Fixed(BrokenStep::Accepting),
                    &[],
                )],
            ),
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

    // The stage reads the default branch and does not name that property. Its
    // tests make the repository state themselves, and no command reads for it.
    fn initial_step(cx: &Context) -> Result<BrokenStep, Refusal<Self>> {
        Ok(broken_step_of(cx.repo_state))
    }

    fn derive_state(_: CallTarget<Self>, _: Option<&RepositoryState>, state: RunState) -> RunState {
        state
    }
}

/// Returns the step of `BrokenStage` that the default branch in `r` names.
/// Panics where it names none.
fn broken_step_of(r: Option<&RepositoryState>) -> BrokenStep {
    let Some(Ok(Some(branch))) = r.and_then(|r| r.default_branch.as_ref()) else {
        panic!("a test of `BrokenStage` names no first step: {r:?}")
    };
    let name = branch.to_string();
    // The list of steps lacks `Unlisted`.
    BrokenStage::STEPS
        .iter()
        .copied()
        .chain([BrokenStep::Unlisted])
        .find(|s| BrokenStage::step_definition(*s).name == name)
        .unwrap_or_else(|| panic!("`BrokenStage` has no step `{name}`"))
}

/// Returns the repository state with which a run of `BrokenStage` starts at `s`.
/// Its default branch has the name of that step, which `initial_step` looks up.
fn starting_at(s: BrokenStep) -> RepositoryState {
    build_repository_state(BrokenStage::step_definition(s).name)
}

// This is a call of `start` whose initial step is not built.
// `the_step_engine_answers_each_shape_and_each_printed_command_takes_its_transition_and_others_are_refused_and_a_step_without_a_command_ends_after_its_texts`
// checks the calls that name such a step.
#[test]
fn a_step_that_is_not_built_is_refused() {
    let call = RunState::default();
    // The first step of the test stage is built, so the test runs on
    // `BrokenStage`, whose repository state names its initial step.
    let cx = Context {
        repo_state: Some(&starting_at(BrokenStep::NotBuilt)),
        settings: &LayeredSettings::default(),
        state: &call,
        capabilities: &BTreeSet::new(),
        subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
        work_unit: None,
        deferred_start: None,
    };
    assert_eq!(
        answer_call::<BrokenStage>(None, CallTarget::Start, &call, &cx),
        Err(Refusal {
            text: not_built_text("broken", "not-built"),
            next_commands: Vec::new(),
        })
    );
}

#[test]
fn the_content_of_a_step_that_is_not_built_has_no_text_and_the_command_of_its_transition() {
    let cx = Context {
        repo_state: None,
        settings: &LayeredSettings::default(),
        state: &RunState::default(),
        capabilities: &BTreeSet::new(),
        subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
        work_unit: None,
        deferred_start: None,
    };
    assert_eq!(
        step_content::<BrokenStage>(BrokenStep::NotBuilt, &cx),
        StepContent {
            title: "not-built",
            texts: Vec::new(),
            next_commands: vec![NextCommand {
                label: "go",
                target: CallTarget::Step(BrokenStep::Accepting),
                options: Vec::new(),
            }],
            deferred_start_command: None,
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
        let none: BTreeSet<Capability> = BTreeSet::new();
        let cx = Context {
            repo_state: None,
            settings: &LayeredSettings::default(),
            state: &call,
            capabilities: &none,
            subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
            work_unit: None,
            deferred_start: None,
        };
        // The run refuses the call, because `Accepting` offers no command and the
        // call names another step, so it repeats nothing either.
        let at_accepting = CurrentStep::<BrokenStage> {
            step: BrokenStep::Accepting,
            next_commands: &[],
            last_call: &recorded_call("start", &[]),
            commands_to_itself: &[],
        };
        let refusal =
            answer_call(Some(at_accepting), CallTarget::Step(BrokenStep::TakesWord), &call, &cx)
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
    let no_enabled_step =
        "no step of the stage `broken` from `gated` on has a guard that the run passes".to_owned();
    let unlisted_step =
        "the stage `broken` leads to the step `unlisted`, which its list of steps lacks".to_owned();
    let option_not_accepted =
        "the transition `go` of the stage `broken` shows `--word`, which its target does not accept"
            .to_owned();
    let reserved_name =
        "the stage `broken` has a step named `start`, which a call names as the start of a run"
            .to_owned();
    let conflicting = |step: &str, first: &str, second: &str| {
        format!(
            "the transitions `{first}` and `{second}` of the step `{step}` of the stage `broken` lead to one target, and one call can match the commands of both"
        )
    };
    let conflict = conflicting("to-conflicting", "go", "go too");
    let start_conflict = conflicting("to-start-conflicting", "go", "go too");
    let mixed_conflict = conflicting("to-mixed-conflicting", "go", "go too");
    let not_a_repository_setting = format!(
        "a step asks for the setting `{}`, which no repository may give",
        JUDGE_MODEL.untyped_key().name
    );
    let no_handover_step =
        "the stage `broken` has a transition to the next stage and names no step `handover`"
            .to_owned();
    let two_deferred_starts = "the step `to-two-deferred-starts` of the stage `broken` has two transitions to the stage that was started"
        .to_owned();
    let handover_without_unit =
        "the step `handover` of the stage `broken` is printed for a run without a unit".to_owned();
    let handover_without_stage =
        "the step `handover` of the stage `broken` is printed for a unit that waits for no stage"
            .to_owned();
    // Each case holds a name, the initial step, the step whose content the
    // case asks for, and the sentence of the panic that it expects, or
    // `None` where the case expects no panic. The step is `None` where the
    // case asks what `start` answers.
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
        // `ToGated` as its initial step, which `step_content` does not read.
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
            Some(&option_not_accepted),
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
            "a text that asks for a setting which only the owner may give",
            BrokenStep::ToGated,
            Some(BrokenStep::AsksForModel),
            Some(&not_a_repository_setting),
        ),
        (
            "a transition to the next stage in a stage that names no step handover",
            BrokenStep::ToGated,
            Some(BrokenStep::ToNextStage),
            Some(&no_handover_step),
        ),
        (
            "two transitions of one step to the stage that was started",
            BrokenStep::ToGated,
            Some(BrokenStep::ToTwoDeferredStarts),
            Some(&two_deferred_starts),
        ),
        // The transition that fills `word` stands first. `Reply` of the test
        // stage has two such transitions in the other order, so a check that
        // depends on the order of the two commands fails here or there. The
        // case expects the labels of both commands in `step_content`.
        (
            "two transitions told apart by a value, the one with the value first",
            BrokenStep::ToGated,
            Some(BrokenStep::ToToldApart),
            None,
        ),
        (
            "the step handover in a run without a unit",
            BrokenStep::ToGated,
            Some(BrokenStep::Handover),
            Some(&handover_without_unit),
        ),
    ];
    // Only the case below has a unit, because no step but `handover` reads it.
    // It is chained on, so that the other rows need no field for the unit.
    let cases = cases
        .map(|(name, initial, step, expected)| (name, initial, step, None, expected))
        .into_iter()
        .chain([(
            "the step handover for a unit that waits for no stage",
            BrokenStep::ToGated,
            Some(BrokenStep::Handover),
            Some(ContextWorkUnit {
                number: 1,
                current_stage: None,
            }),
            Some(&handover_without_stage),
        )]);
    let none: BTreeSet<Capability> = BTreeSet::new();
    let state = RunState::default();
    for (name, initial, step, work_unit, expected) in cases {
        let repo = starting_at(initial);
        let cx = Context {
            repo_state: Some(&repo),
            settings: &LayeredSettings::default(),
            state: &state,
            capabilities: &none,
            subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
            work_unit,
            deferred_start: None,
        };
        // The closure only reads the context, which a panic leaves as it was.
        // It returns the labels of the commands that `step_content` answers,
        // which only a case that expects no defect reads.
        let outcome = catch_unwind(AssertUnwindSafe(|| match step {
            None => {
                let start = CallTarget::<BrokenStage>::Start;
                let _ = answer_call(None, start, &RunState::default(), &cx);
                Vec::new()
            }
            Some(s) => step_content::<BrokenStage>(s, &cx)
                .next_commands
                .iter()
                .map(|c| c.label)
                .collect::<Vec<_>>(),
        }));
        match (outcome, expected) {
            (Ok(labels), None) => assert_eq!(labels, ["go", "go too"], "{name}"),
            (Err(panic), Some(sentence)) => {
                assert_eq!(panic.downcast_ref::<String>(), Some(sentence), "{name}");
            }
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
/// the call sees in a run whose recorded state is `recorded`. The call has no
/// repository state, because the test stage derives no value from one.
fn state_of_call(step: TestStep, recorded: RunState, options: &[(&str, &str)]) -> RunState {
    let t = CallTarget::<TestStage>::Step(step);
    let call = parse_call_options(t, &call(options)).expect("a test sends a valid call");
    run_state_for_call(t, None, recorded, call)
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

        // A work item equal to the run's could not show that the call of
        // Work replaces the run's work item.
        prop_assume!(first != later);
        let work_items = work_item_slugs(&[first.clone(), later.clone()]);
        let mut recorded = RunState::default();
        recorded.insert(&WORK_ITEMS, work_items.clone());
        recorded.insert(&WORK_ITEM, first);

        // The call of Work reports `later`, a work item other than the
        // run's, and its choice.
        let worked = state_of_call(
            TestStep::Work,
            recorded,
            &[("work-item", later.as_str()), ("choice", &choice.to_text())],
        );
        prop_assert_eq!(worked.get(&WORK_ITEM), Some(&later));
        prop_assert_eq!(worked.get(&CHOICE), Some(&choice));
        prop_assert_eq!(worked.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));
        // The choice of a call has step scope, so the run keeps it only
        // among the choices per work item.
        let kept = worked.after_step();
        prop_assert_eq!(kept.get(&CHOICE), None);
        prop_assert_eq!(kept.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));

        // Preview and then Show each record themselves as the step shown
        // last for the work item.
        let kept = state_of_call(TestStep::Preview, kept, &[("work-item", later.as_str())])
            .after_step();
        // The stage records the step shown last by its name.
        let preview = Slug::parse("preview").expect("`preview` is a slug");
        prop_assert_eq!(
            kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)),
            Some(&preview)
        );
        let kept = state_of_call(TestStep::Show, kept, &[("work-item", later.as_str())])
            .after_step();
        let show = Slug::parse("show").expect("`show` is a slug");
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

        // The call of Report reports a work item as approved, which holds
        // for that step only.
        let reported = state_of_call(
            TestStep::Report,
            kept,
            &[("work-item", later.as_str()), ("approved", approved.as_str())],
        );
        prop_assert_eq!(reported.get(&APPROVED), Some(&approved));
        let kept = reported.after_step();
        prop_assert_eq!(kept.get(&APPROVED), None);
        prop_assert_eq!(kept.get(&WORK_ITEMS), Some(&work_items));
        prop_assert_eq!(kept.get(&WORK_ITEM), Some(&later));
        prop_assert_eq!(kept.get(&CHOICES).and_then(|m| m.get(&later)), Some(&choice));
        prop_assert_eq!(kept.get(&LAST_SHOWN).and_then(|m| m.get(&later)), Some(&show));

        // A call of `start` keeps the work item to start at that it names,
        // and the selection where it names one.
        let mut options = vec![("start-at", start_at.as_str())];
        if let Some(s) = &selection {
            options.push(("selection", s.as_str()));
        }
        let named = parse_call_options::<TestStage>(CallTarget::Start, &call(&options))
            .expect("a test sends a valid call");
        let started =
            run_state_for_call::<TestStage>(CallTarget::Start, None, kept.clone(), named);
        // `run_state_for_call` drops the kept work items, work item, choices and
        // step shown last at `start`.
        prop_assert_eq!(started.get(&WORK_ITEMS), None);
        prop_assert_eq!(started.get(&WORK_ITEM), None);
        prop_assert_eq!(started.get(&CHOICES), None);
        prop_assert_eq!(started.get(&LAST_SHOWN), None);
        // The test stage derives nothing at `start`, also from the options that
        // the call names. A selection comes back as the call gave it, also the
        // empty text and a text with a space at an end.
        prop_assert_eq!(started.get(&START_AT), Some(&start_at));
        prop_assert_eq!(started.get(&SELECTION), selection.as_ref());
        prop_assert_eq!(started.get(&CHOICE), None);
        prop_assert_eq!(started.get(&APPROVED), None);
        // A call of `start` without options parses, and sees no value of any
        // key, so a derivation of any of them at `start` fails the property.
        let empty = parse_call_options::<TestStage>(CallTarget::Start, &call(&[]))
            .expect("`start` takes a call without options");
        let bare = run_state_for_call::<TestStage>(CallTarget::Start, None, kept, empty);
        prop_assert_eq!(bare.get(&WORK_ITEMS), None);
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

/// Draws a value per work item for up to three work items, each value from
/// `value`.
fn drawn_per_work_item<T: CommaFree>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = PerWorkItem<T>> {
    prop::collection::btree_map(drawn_slug(), value, 0..=3).prop_map(|m| {
        m.into_iter()
            .fold(PerWorkItem::default(), |all, (i, v)| all.with(i, v))
    })
}

/// Draws a name that no key of the test stage has.
fn drawn_unknown_name() -> impl Strategy<Value = String> {
    "[a-z-]{1,10}".prop_filter("the name of a key of the test stage", |n| {
        TestStage::STATE_KEYS.iter().all(|k| k.name != n)
    })
}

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
    fn a_run_state_reads_back_from_its_texts_with_each_value_in_its_scope_and_one_recorded_text_that_does_not_read_is_refused(
        work_items in prop::option::of(drawn_landing_order()),
        work_item in prop::option::of(drawn_slug()),
        start_at in prop::option::of(drawn_slug()),
        // A selection is any text.
        selection in prop::option::of(drawn_value_text()),
        choice in prop::option::of(choice()),
        choices in prop::option::of(drawn_per_work_item(choice())),
        // The step shown last is recorded as a slug, so its value is any
        // slug, also one with a digit or a hyphen. The name of a step that
        // a run shows is drawn as often as another slug.
        last_shown in prop::option::of(drawn_per_work_item(prop_oneof![drawn_slug(), shown_step()])),
        approved in prop::option::of(drawn_slug()),
        // A name that no key of the test stage has, and the text that is
        // recorded under it.
        unknown in drawn_unknown_name(),
        unknown_text in drawn_value_text(),
        word in drawn_word_that_is_no_choice(),
        malformed in drawn_malformed_choices(),
    ) {
        // A run state holds each drawn value under its typed key.
        let work_items = work_items.map(|slugs| work_item_slugs(&slugs));
        let mut state = RunState::default();
        if let Some(x) = &work_items { state.insert(&WORK_ITEMS, x.clone()); }
        if let Some(x) = &work_item { state.insert(&WORK_ITEM, x.clone()); }
        if let Some(x) = &start_at { state.insert(&START_AT, x.clone()); }
        if let Some(x) = &selection { state.insert(&SELECTION, x.clone()); }
        if let Some(x) = &choice { state.insert(&CHOICE, *x); }
        if let Some(x) = &choices { state.insert(&CHOICES, x.clone()); }
        if let Some(x) = &last_shown { state.insert(&LAST_SHOWN, x.clone()); }
        if let Some(x) = &approved { state.insert(&APPROVED, x.clone()); }

        // The state writes the text of each value among the values of its
        // key's scope. The scope beside each name is written out here and not
        // read from the key, so the split is not computed from the keys' own
        // scope.
        let texts: Vec<(&'static str, StateScope, String)> = [
            // The run keeps these after the step.
            ("work-items", StateScope::Run, work_items.as_ref().map(TextSerializable::to_text)),
            ("work-item", StateScope::Run, work_item.as_ref().map(TextSerializable::to_text)),
            ("start-at", StateScope::Run, start_at.as_ref().map(TextSerializable::to_text)),
            ("selection", StateScope::Run, selection.clone()),
            ("choices", StateScope::Run, choices.as_ref().map(TextSerializable::to_text)),
            ("last-shown", StateScope::Run, last_shown.as_ref().map(TextSerializable::to_text)),
            // These hold for one step.
            ("choice", StateScope::Step, choice.as_ref().map(TextSerializable::to_text)),
            ("approved", StateScope::Step, approved.as_ref().map(TextSerializable::to_text)),
        ]
        .into_iter()
        .filter_map(|(name, scope, text)| Some((name, scope, text?)))
        .collect();
        let values_of = |scope: StateScope| -> BTreeMap<String, String> {
            texts
                .iter()
                .filter(|(_, s, _)| *s == scope)
                .map(|(name, _, text)| ((*name).to_owned(), text.clone()))
                .collect()
        };
        let (run_values, step_values) = (values_of(StateScope::Run), values_of(StateScope::Step));
        prop_assert_eq!(&state.to_texts(StateScope::Run), &run_values);
        prop_assert_eq!(&state.to_texts(StateScope::Step), &step_values);

        // The read gives each value back under the typed key that the test
        // inserted it with.
        let read = parse_run_state::<TestStage>(&run_values, &step_values).unwrap();
        prop_assert_eq!(read.get(&WORK_ITEMS), work_items.as_ref());
        prop_assert_eq!(read.get(&WORK_ITEM), work_item.as_ref());
        prop_assert_eq!(read.get(&START_AT), start_at.as_ref());
        prop_assert_eq!(read.get(&SELECTION), selection.as_ref());
        prop_assert_eq!(read.get(&CHOICE), choice.as_ref());
        prop_assert_eq!(read.get(&CHOICES), choices.as_ref());
        prop_assert_eq!(read.get(&LAST_SHOWN), last_shown.as_ref());
        prop_assert_eq!(read.get(&APPROVED), approved.as_ref());
        // A read that gave a value the other scope fails here.
        prop_assert_eq!(&read.to_texts(StateScope::Run), &run_values);
        prop_assert_eq!(&read.to_texts(StateScope::Step), &step_values);
        // The values of run scope are what the run keeps after a step.
        let kept = read.after_step();
        prop_assert_eq!(&kept.to_texts(StateScope::Run), &run_values);
        prop_assert!(kept.to_texts(StateScope::Step).is_empty());

        // One text that does not read refuses the read of all the texts.
        let with = |values: &BTreeMap<String, String>, name: &str, text: &str| {
            let mut changed = values.clone();
            changed.insert(name.to_owned(), text.to_owned());
            changed
        };
        // Each such text is refused among the drawn values, which read, and
        // then as the only recorded text.
        let none = BTreeMap::new();
        for (valid_run, valid_step) in [(&run_values, &step_values), (&none, &none)] {
            // A name that no key of the stage has, in the map of each scope.
            let unknown_key = || RecordedValueError::UnknownKey {
                stage: "test",
                name: unknown.clone(),
                text: unknown_text.clone(),
            };
            let changed = with(valid_run, &unknown, &unknown_text);
            prop_assert_eq!(
                parse_run_state::<TestStage>(&changed, valid_step).err(),
                Some(unknown_key())
            );
            let changed = with(valid_step, &unknown, &unknown_text);
            prop_assert_eq!(
                parse_run_state::<TestStage>(valid_run, &changed).err(),
                Some(unknown_key())
            );
            // A word that is no choice, as the choice of the step.
            let changed = with(valid_step, "choice", &word);
            prop_assert_eq!(
                parse_run_state::<TestStage>(valid_run, &changed).err(),
                Some(RecordedValueError::InvalidValue {
                    stage: "test",
                    name: "choice",
                    text: word.clone(),
                })
            );
            // One wrong pair refuses the whole text of the choices.
            let changed = with(valid_run, "choices", &malformed);
            prop_assert_eq!(
                parse_run_state::<TestStage>(&changed, valid_step).err(),
                Some(RecordedValueError::InvalidValue {
                    stage: "test",
                    name: "choices",
                    text: malformed.clone(),
                })
            );
            // Each drawn value in its turn stands in the map of the scope
            // that its key does not have, and the error names the scope of
            // that map.
            for &(name, scope, ref text) in &texts {
                let (mut misplaced_run, mut misplaced_step) =
                    (valid_run.clone(), valid_step.clone());
                let (own, other, scope_of_other) = match scope {
                    StateScope::Run => (&mut misplaced_run, &mut misplaced_step, StateScope::Step),
                    StateScope::Step => (&mut misplaced_step, &mut misplaced_run, StateScope::Run),
                };
                own.remove(name);
                other.insert(name.to_owned(), text.clone());
                prop_assert_eq!(
                    parse_run_state::<TestStage>(&misplaced_run, &misplaced_step).err(),
                    Some(RecordedValueError::WrongScope {
                        stage: "test",
                        name,
                        scope: scope_of_other,
                        text: text.clone(),
                    })
                );
            }
        }
    }
}

#[test]
fn two_keys_of_one_name_panic_when_a_run_state_is_read_back() {
    // This test is an example, because the defect is one fixed definition
    // and no drawn input.
    let sentence = "two keys of the run state of the stage `broken` are named `word`".to_owned();
    // The read panics before it looks at a text. `word` is a key of run
    // scope and stands among the values of step scope here, so a read that
    // looked at the text first would fail with `WrongScope` and not panic.
    let none = BTreeMap::new();
    let misplaced = BTreeMap::from([("word".to_owned(), "x".to_owned())]);
    let outcome = catch_unwind(|| parse_run_state::<BrokenStage>(&none, &misplaced));
    match outcome {
        Err(panic) => assert_eq!(panic.downcast_ref::<String>(), Some(&sentence)),
        Ok(read) => panic!("expected a panic, got {read:?}"),
    }
}
