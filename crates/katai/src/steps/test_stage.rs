//! Three stages for the tests: the test stage, and two plain stages, `setup` and
//! `later`, of which each has one step that is built. The plain stage `setup`
//! stands in the place of the real `setup` for the test stage. A plain stage
//! starts at the step that the default branch of the repository names, and at
//! `Only` where the branch names none.
//!
//! The test stage is a small stage whose definition has one step for each kind
//! of behavior that katai's stages need, such as a step that a run skips, a
//! destination computed from the run, a transition back to `start`, two
//! transitions to one step that a value of their commands tells apart, a step
//! that asks for a setting that is missing, a step that starts a subagent, and
//! `Inspect`, a step that is not built. A transition to the next stage leads to
//! the shared step `handover`, which has one more text for a session with the
//! capability `Handover`. The stage also refuses a run whose `start` gives no
//! work item. Where the unit waits for no stage, `Report` is the last step and
//! gives the unit every status of finished work.
//! Except for `Handover`, its steps stand for no step of a real stage. Each
//! one is named for what it does in the run.
//!
//! The module is test code and is in no build of katai. The tests run it
//! through the step engine, through the calls of the server and through a real
//! server.

use askama::Template;

use super::{
    ASKING_RULES, CallTarget, CommaFree, DeferredStartTransition, Destination, OptionDeclaration,
    OptionRequirement, OptionSource, Parameter, PerWorkItem, Refusal, RunState, SharedRules, Slug,
    StageDefinition, StateKey, StateScope, StepContext, StepDefinition, StepTexts, StepTransition,
    WorkUnitUpdate, format_current_stage, format_missing_setting, handover_definition,
    not_built_definition, render_text, step_named,
};
use crate::event::{BriefStatus, LessonsStatus, WorkItem, WorkItemStatus, WorkItems};
use crate::read_model::WorkUnit;
use crate::repository_state::{RepositoryProperty, RepositoryState};
use crate::settings::SubagentRole;
use crate::stage_settings::{BASE_BRANCH, JUDGE_MODEL, MILESTONE_ORDER, SettingDefinition};
use crate::subagents::{SubagentSpec, format_subagent_start, format_subagent_wait};
use crate::typed_key::{TextSerializable, UntypedKey};
use crate::word_enum::WordEnum;

// The plain stage

/// A stage with one step that is built. The step has no transition, and its one
/// way on leads back to a deferred start, which is the `start` of another stage
/// that found a setting missing and so ran `setup` first. The text of the step
/// names what the stage was given of the session: its capabilities, and how it
/// waits for its subagents.
/// The stage named `setup` makes a unit. The stage named `later` makes none, as
/// the later stages of the workflow do. No `start` of another stage leads to
/// `later`, so its step prints no command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlainStage<const IS_SETUP: bool>;

/// The steps of `PlainStage`. A run starts at `Only` and stays there. A start at
/// `NotBuilt` or `Unlisted` starts no run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlainStep {
    Only,
    /// A step whose texts are not built, so a start at it is refused.
    NotBuilt,
    /// A step that the stage's list of steps lacks, so a start at it finds a
    /// defect.
    Unlisted,
}

/// Returns the step that the default branch in `r` names, or `Only` where it
/// names none of the others, where the clone recorded none and where nothing was
/// read. The tests pick the first step in this way, so that a test sees whether
/// the state of a call reached the stage.
fn plain_step_of(r: Option<&RepositoryState>) -> PlainStep {
    match r.and_then(|r| r.default_branch.as_ref()) {
        Some(Ok(Some(branch))) => match branch.to_text().as_str() {
            "not-built" => PlainStep::NotBuilt,
            "unlisted" => PlainStep::Unlisted,
            _ => PlainStep::Only,
        },
        Some(Ok(None)) | None => PlainStep::Only,
        // A failed read gives the step that is not built, so that no stage of
        // this file takes a failure for an empty answer (ADR-24).
        Some(Err(_)) => PlainStep::NotBuilt,
    }
}

/// Returns the definition of a step of `PlainStage` that is built.
fn plain_definition<const IS_SETUP: bool>(
    name: &'static str,
) -> StepDefinition<PlainStage<IS_SETUP>> {
    StepDefinition {
        name,
        title: "The only step",
        params: &[],
        texts: StepTexts::Built {
            own: |cx| {
                vec![format!(
                    "The session has {:?} and waits by {:?}.",
                    cx.capabilities, cx.subagent_wait_method
                )]
            },
            shared_rules: &[],
        },
        transitions: Vec::new(),
        deferred_start: Some(DeferredStartTransition {
            label: "the settings are recorded",
            is_offered: |_| true,
        }),
        guard: None,
    }
}

impl<const IS_SETUP: bool> StageDefinition for PlainStage<IS_SETUP> {
    type Step = PlainStep;
    type SetupStage = PlainStage<true>;

    const NAME: &'static str = if IS_SETUP { "setup" } else { "later" };
    const STEPS: &'static [PlainStep] = &[PlainStep::Only, PlainStep::NotBuilt];
    const STARTS_WORK_UNIT: bool = IS_SETUP;
    const START_PARAMS: &'static [Parameter] = &[];
    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>] = &[];
    // The stage named `setup` declares a setting that is settled at `setup`. A
    // start of any other stage with such a setting missing leads to `setup`. A
    // test starts this one with the setting missing and expects its own step,
    // because a start of `setup` is not checked for missing settings.
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>] = if IS_SETUP {
        &[BASE_BRANCH.untyped_key()]
    } else {
        &[]
    };
    const REPOSITORY_PROPERTIES: &'static [RepositoryProperty] =
        &[RepositoryProperty::DefaultBranch];

    fn step_definition(s: PlainStep) -> StepDefinition<Self> {
        match s {
            PlainStep::Only => plain_definition("only"),
            PlainStep::NotBuilt => {
                not_built_definition("not-built", "The step without a text", &[], Vec::new())
            }
            PlainStep::Unlisted => plain_definition("unlisted"),
        }
    }

    fn frame() -> String {
        "The frame of the plain stage.".to_owned()
    }

    fn initial_step(cx: &StepContext) -> Result<PlainStep, Refusal<Self>> {
        Ok(plain_step_of(cx.repo_state))
    }

    fn derive_state(_: CallTarget<Self>, _: Option<&RepositoryState>, state: RunState) -> RunState {
        state
    }
}

// The test stage

/// The owner's answer to `Ask`, given once per work item: one of three
/// listed words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    First,
    Second,
    Third,
}

impl WordEnum for Choice {
    const ALL: &'static [Self] = &[Self::First, Self::Second, Self::Third];

    fn word(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
            Self::Third => "third",
        }
    }
}

impl CommaFree for Choice {}

/// Returns the work item `slug` without a ticket and without a status.
fn new_work_item(slug: Slug) -> WorkItem {
    WorkItem {
        slug,
        ticket: None,
        status: None,
    }
}

/// The slugs of the work items of a run, in the order in which the run works on them.
/// The option `work-items` carries them as `a,b,c`.
/// Each slug is there once. Only `parse` builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItemSlugs(Vec<Slug>);

impl WorkItemSlugs {
    /// Returns the slugs in the order of the run.
    pub fn as_slice(&self) -> &[Slug] {
        &self.0
    }
}

impl TextSerializable for WorkItemSlugs {
    /// Refuses a text with a part that is no slug, and a list that `WorkItems`
    /// refuses, which is one that names a slug twice.
    fn parse(text: &str) -> Option<Self> {
        let slugs: Vec<Slug> = text.split(',').map(Slug::parse).collect::<Option<_>>()?;
        let work_items: Vec<WorkItem> = slugs.iter().cloned().map(new_work_item).collect();
        WorkItems::try_from(work_items).ok()?;
        Some(Self(slugs))
    }

    fn to_text(&self) -> String {
        let slugs: Vec<&str> = self.0.iter().map(Slug::as_str).collect();
        slugs.join(",")
    }
}

/// The work items that the session gave at `start`. A `start` without work items
/// is refused.
pub const WORK_ITEMS: StateKey<WorkItemSlugs> = StateKey::for_run("work-items");
pub const WORK_ITEM: StateKey<Slug> = StateKey::for_run("work-item");
// Holds the work item that the owner asked the run to start at. No step
// reads it. The command back to `start` always carries it. The stage also takes
// a `start` without it, and such a call never equals that command.
pub const START_AT: StateKey<Slug> = StateKey::for_run("start-at");
// Holds the owner's selection of work items, in the owner's words, where the
// owner gave one.
pub const SELECTION: StateKey<String> = StateKey::for_run("selection");
// A call reports the choice of its work item for one step, and
// `derive_state` keeps it in `choices` under that work item, which the later
// steps read.
pub const CHOICE: StateKey<Choice> = StateKey::for_step("choice");
pub const CHOICES: StateKey<PerWorkItem<Choice>> = StateKey::for_run("choices");
// Each value is the name of the step that the run showed last for the work
// item, `preview` or `show`. A step's name has the form of a slug.
pub const LAST_SHOWN: StateKey<PerWorkItem<Slug>> = StateKey::for_run("last-shown");
pub const APPROVED: StateKey<Slug> = StateKey::for_step("approved");

const STATE_KEYS: &[&UntypedKey<StateScope>] = &[
    WORK_ITEMS.untyped_key(),
    WORK_ITEM.untyped_key(),
    START_AT.untyped_key(),
    SELECTION.untyped_key(),
    CHOICE.untyped_key(),
    CHOICES.untyped_key(),
    LAST_SHOWN.untyped_key(),
    APPROVED.untyped_key(),
];

// The templates of the stage's texts. Most are named for their step, as
// `AskTemplate` for `Ask`. `TestFrameTemplate` gives the stage's part of the
// frame, and `NoWorkItemTemplate` the text of its refusal. The step `Handover`
// has none here, because every stage shares its texts.

/// The test stage's own part of the frame, the introduction to a run.
#[derive(Template)]
#[template(path = "test/frame.md")]
pub struct TestFrameTemplate;

/// The text of `List`, with the work items in the order of the run.
#[derive(Template)]
#[template(path = "test/steps/list.md")]
pub struct ListTemplate<'a> {
    pub work_items: &'a [Slug],
}

#[derive(Template)]
#[template(path = "test/steps/ask.md")]
pub struct AskTemplate<'a> {
    pub work_item: &'a Slug,
}

#[derive(Template)]
#[template(path = "test/steps/work.md")]
pub struct WorkTemplate<'a> {
    pub work_item: &'a Slug,
}

/// The prompt of the subagent that `RunSubagent` has the session start.
#[derive(Template)]
#[template(path = "test/tasks/subagent.md")]
pub struct SubagentTaskTemplate<'a> {
    pub work_item: &'a Slug,
}

#[derive(Template)]
#[template(path = "test/steps/preview.md")]
pub struct PreviewTemplate<'a> {
    pub work_item: &'a Slug,
}

#[derive(Template)]
#[template(path = "test/steps/show.md")]
pub struct ShowTemplate<'a> {
    pub work_item: &'a Slug,
}

#[derive(Template)]
#[template(path = "test/steps/reply.md")]
pub struct ReplyTemplate<'a> {
    pub work_item: &'a Slug,
}

#[derive(Template)]
#[template(path = "test/steps/report.md")]
pub struct ReportTemplate;

#[derive(Template)]
#[template(path = "test/refusals/no-work-item.md")]
pub struct NoWorkItemTemplate;

/// The steps of the test stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStep {
    List,
    Ask,
    Work,
    RunSubagent,
    Inspect,
    Preview,
    Show,
    Reply,
    Report,
    Handover,
}

// The options that each step accepts. A stage declares each list as a
// `const` item, because a list written inside `step_definition` would borrow
// the temporary that `untyped_key()` returns.

const START_PARAMS: &[Parameter] = &[
    // The option is optional, so that a call without it reaches the stage's
    // refusal of a run without a work item.
    Parameter {
        key: WORK_ITEMS.untyped_key(),
        requirement: OptionRequirement::Optional,
    },
    Parameter {
        key: START_AT.untyped_key(),
        requirement: OptionRequirement::Optional,
    },
    Parameter {
        key: SELECTION.untyped_key(),
        requirement: OptionRequirement::Optional,
    },
];

const WORK_ITEM_PARAMS: &[Parameter] = &[Parameter {
    key: WORK_ITEM.untyped_key(),
    requirement: OptionRequirement::Required,
}];

// The transitions of `Reply` that show `approved` lead to `Ask`, `Report`,
// `Preview` and `Show`, and a run that skips `Ask` lands on `Work`. Each of
// them accepts `approved`, and `Work` lists it among its own options.
const WORK_ITEM_AND_APPROVED_PARAMS: &[Parameter] = &[
    Parameter {
        key: WORK_ITEM.untyped_key(),
        requirement: OptionRequirement::Required,
    },
    Parameter {
        key: APPROVED.untyped_key(),
        requirement: OptionRequirement::Optional,
    },
];

const WORK_PARAMS: &[Parameter] = &[
    Parameter {
        key: WORK_ITEM.untyped_key(),
        requirement: OptionRequirement::Required,
    },
    Parameter {
        key: CHOICE.untyped_key(),
        requirement: OptionRequirement::Optional,
    },
    Parameter {
        key: APPROVED.untyped_key(),
        requirement: OptionRequirement::Optional,
    },
];

// The options that each transition's command shows.

const WORK_ITEM_OPTIONS: &[OptionDeclaration] = &[OptionDeclaration {
    key: WORK_ITEM.untyped_key(),
    source: OptionSource::Transition,
}];

const WORK_ITEM_AND_APPROVED_OPTIONS: &[OptionDeclaration] = &[
    OptionDeclaration {
        key: WORK_ITEM.untyped_key(),
        source: OptionSource::Transition,
    },
    OptionDeclaration {
        key: APPROVED.untyped_key(),
        source: OptionSource::Transition,
    },
];

const CHOICE_OPTIONS: &[OptionDeclaration] = &[
    OptionDeclaration {
        key: WORK_ITEM.untyped_key(),
        source: OptionSource::Transition,
    },
    OptionDeclaration {
        key: CHOICE.untyped_key(),
        source: OptionSource::Agent(OptionRequirement::Required),
    },
];

const START_AT_OPTIONS: &[OptionDeclaration] = &[
    // A `start` drops what the run recorded, so the command carries the work
    // items over to the new run.
    OptionDeclaration {
        key: WORK_ITEMS.untyped_key(),
        source: OptionSource::Transition,
    },
    OptionDeclaration {
        key: START_AT.untyped_key(),
        source: OptionSource::Agent(OptionRequirement::Required),
    },
    OptionDeclaration {
        key: SELECTION.untyped_key(),
        source: OptionSource::Transition,
    },
];

/// The test stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestStage;

/// Returns run state that holds only work item `i`.
fn work_item_state(i: &Slug) -> RunState {
    let mut state = RunState::default();
    state.insert(&WORK_ITEM, i.clone());
    state
}

/// Returns the run's work item as the values of a transition, or `None`,
/// which leaves the transition out, where the run has none.
fn work_item_values(cx: &StepContext) -> Option<RunState> {
    cx.state.get(&WORK_ITEM).map(work_item_state)
}

/// Returns the work items of the run in its order, or none where its `start` gave none.
fn work_items_of_run<'a>(cx: &'a StepContext) -> &'a [Slug] {
    cx.state
        .get(&WORK_ITEMS)
        .map_or(&[], WorkItemSlugs::as_slice)
}

/// Returns the first work item of the run as the values of a transition, or
/// `None` where the run has none.
fn first_work_item_values(cx: &StepContext) -> Option<RunState> {
    work_items_of_run(cx).first().map(work_item_state)
}

/// Returns the work item after `current` in the order of the run, or `None` where
/// `current` is the last. The run always has `current`, because a command that
/// carries a work item carries one of the run's.
fn work_item_after<'a>(cx: &'a StepContext, current: &Slug) -> Option<&'a Slug> {
    let work_items = work_items_of_run(cx);
    let at = work_items.iter().position(|i| i == current)?;
    work_items.get(at + 1)
}

/// Returns run state that holds `work_item` as the work item of the next
/// call and `approved` as the work item that the owner approved.
fn state_after_approval(work_item: &Slug, approved: &Slug) -> RunState {
    let mut state = work_item_state(work_item);
    state.insert(&APPROVED, approved.clone());
    state
}

/// Returns the work item after the run's as the values of a transition,
/// with the run's work item as approved, or `None` where no work item
/// follows.
fn next_work_item_values(cx: &StepContext) -> Option<RunState> {
    let current = cx.state.get(&WORK_ITEM)?;
    work_item_after(cx, current).map(|next| state_after_approval(next, current))
}

/// Returns the run's work item as the values of a transition, with that
/// work item as approved, or `None` where the run has no work item.
fn approved_with_remarks_values(cx: &StepContext) -> Option<RunState> {
    let current = cx.state.get(&WORK_ITEM)?;
    Some(state_after_approval(current, current))
}

/// Returns the run's work item as the values of a transition, with that
/// work item as approved, or `None` where another work item follows.
fn last_approved_values(cx: &StepContext) -> Option<RunState> {
    let current = cx.state.get(&WORK_ITEM)?;
    work_item_after(cx, current)
        .is_none()
        .then(|| state_after_approval(current, current))
}

/// Returns the values of the transition that picks the work item to start at:
/// the work items of the run, and the owner's selection where the run has one.
/// Returns `None` where the run has fewer than two work items, because it then
/// has no other one to start at.
fn start_at_values(cx: &StepContext) -> Option<RunState> {
    let work_items = cx.state.get(&WORK_ITEMS)?;
    if work_items.as_slice().len() < 2 {
        return None;
    }
    let mut state = RunState::default();
    state.insert(&WORK_ITEMS, work_items.clone());
    // No step of the test stage reads the selection. The transition passes
    // it so that a command has an option that its transition may have no
    // value for.
    if let Some(words) = cx.state.get(&SELECTION) {
        state.insert(&SELECTION, words.clone());
    }
    Some(state)
}

/// Returns the values of the transition to the next stage, which are empty, or
/// `None` where the unit waits for no stage.
fn next_stage_values(cx: &StepContext) -> Option<RunState> {
    cx.work_unit
        .and_then(|u| u.current_stage)
        .map(|_| RunState::default())
}

/// Says whether the run's work item has no choice yet. Each transition that
/// leads to `Ask` passes a work item, so a run without one does not reach
/// this guard.
fn lacks_choice(cx: &StepContext) -> bool {
    let choice = cx
        .state
        .get(&WORK_ITEM)
        .and_then(|i| cx.state.get(&CHOICES).and_then(|c| c.get(i)));
    choice.is_none()
}

/// Returns the step, `Preview` or `Show`, that the run showed last for its
/// work item, or `Show`, the step that `Work` leads to, where it showed
/// neither.
fn last_shown(cx: &StepContext) -> TestStep {
    cx.state
        .get(&WORK_ITEM)
        .and_then(|i| cx.state.get(&LAST_SHOWN).and_then(|l| l.get(i)))
        .and_then(|s| step_named::<TestStage>(s.as_str()))
        // A value of `last-shown` is any slug, also one read back from a log
        // that an older build wrote, so it may name any step.
        .filter(|s| matches!(s, TestStep::Preview | TestStep::Show))
        .unwrap_or(TestStep::Show)
}

/// Returns the run's work item, which the text of a step names. Panics where
/// the run has no work item.
fn work_item<'a>(cx: &'a StepContext) -> &'a Slug {
    // Each step whose text names the work item requires the option, so a
    // call without it fails in `parse_call_options`.
    cx.state
        .get(&WORK_ITEM)
        .expect("a step whose text names the work item requires it")
}

/// Says whether no scope gives the order of the milestones. The test stage
/// does nothing with the order. `Ask` asks for it so that a step exists that
/// finds a setting missing.
fn lacks_milestone_order(cx: &StepContext) -> bool {
    cx.settings.is_missing(MILESTONE_ORDER.untyped_key())
}

/// Returns the text of `Ask`: the one that asks for the order of the
/// milestones where it is missing, and else the step's own.
fn ask_text(cx: &StepContext) -> String {
    if lacks_milestone_order(cx) {
        format_missing_setting(MILESTONE_ORDER.untyped_key())
    } else {
        render_text(&AskTemplate {
            work_item: work_item(cx),
        })
    }
}

/// Returns the definition of `Ask`, which asks the owner for the choice of
/// the run's work item. It offers one of its two transitions at a time.
fn ask_definition() -> StepDefinition<TestStage> {
    StepDefinition {
        name: "ask",
        title: "Ask for a choice",
        params: WORK_ITEM_AND_APPROVED_PARAMS,
        texts: StepTexts::Built {
            own: |cx| vec![ask_text(cx)],
            shared_rules: ASKING_RULES,
        },
        transitions: vec![
            // The text on the missing setting stands in place of the step's
            // own, so the only way on is back to this step (ADR-19).
            StepTransition {
                label: "the setting is recorded",
                to: Destination::Fixed(TestStep::Ask),
                options: WORK_ITEM_OPTIONS,
                // Once the setting is recorded, the run no longer offers this
                // transition. The event of the step keeps its command, so the
                // step engine still answers the call, as a resumption.
                values: |cx| work_item_values(cx).filter(|_| lacks_milestone_order(cx)),
            },
            StepTransition {
                label: "the owner answered",
                to: Destination::Fixed(TestStep::Work),
                options: CHOICE_OPTIONS,
                values: |cx| work_item_values(cx).filter(|_| !lacks_milestone_order(cx)),
            },
        ],
        deferred_start: None,
        guard: Some(lacks_choice),
    }
}

const NO_SHARED_RULES: &[SharedRules] = &[];

/// Returns the definition of a step that a run never skips. `own` returns
/// the step's own texts.
fn unguarded_definition(
    name: &'static str,
    title: &'static str,
    params: &'static [Parameter],
    own: fn(&StepContext) -> Vec<String>,
    shared_rules: &'static [SharedRules],
    transitions: Vec<StepTransition<TestStage>>,
) -> StepDefinition<TestStage> {
    StepDefinition {
        name,
        title,
        params,
        texts: StepTexts::Built { own, shared_rules },
        transitions,
        deferred_start: None,
        guard: None,
    }
}

/// Returns the definition of `List`, the step that a run starts at.
/// No transition leads to this step, so within a run only `start` reaches
/// it, and a run at another step refuses a call of `list`. Where there is no
/// run, `answer_step_without_run` accepts a call of `list`.
fn list_definition() -> StepDefinition<TestStage> {
    unguarded_definition(
        "list",
        "The work items of this run",
        // A call of `list` with the options of the `start` that led here prints
        // the step again, so it takes the same options.
        START_PARAMS,
        |cx| {
            vec![render_text(&ListTemplate {
                work_items: work_items_of_run(cx),
            })]
        },
        NO_SHARED_RULES,
        vec![
            StepTransition {
                label: "work on the first work item",
                to: Destination::Fixed(TestStep::Ask),
                options: WORK_ITEM_OPTIONS,
                values: first_work_item_values,
            },
            StepTransition {
                label: "the owner picked the work item to start at",
                to: Destination::Start,
                options: START_AT_OPTIONS,
                values: start_at_values,
            },
        ],
    )
}

/// Returns the texts of `RunSubagent`: the start of one subagent, and the wait.
fn format_run_subagent(cx: &StepContext) -> Vec<String> {
    let prompt = render_text(&SubagentTaskTemplate {
        work_item: work_item(cx),
    });
    let spec = SubagentSpec {
        name: "katai-test-subagent",
        role: SubagentRole::Judge,
        prompt: &prompt,
    };
    let mut texts = format_subagent_start(&spec, cx.settings, cx.capabilities);
    texts.push(format_subagent_wait(cx.subagent_wait_method));
    texts
}

/// Returns the definition of `Reply`, which acts on the owner's reply to
/// what `Preview` or `Show` showed.
fn reply_definition() -> StepDefinition<TestStage> {
    unguarded_definition(
        "reply",
        "Act on the owner's reply",
        WORK_ITEM_PARAMS,
        |cx| {
            vec![render_text(&ReplyTemplate {
                work_item: work_item(cx),
            })]
        },
        NO_SHARED_RULES,
        // A session takes the first command whose label fits. An approval with
        // remarks also fits the labels of the plain approvals, so it stands
        // above them.
        vec![
            StepTransition {
                label: "the owner asked for changes",
                to: Destination::Computed(last_shown),
                options: WORK_ITEM_OPTIONS,
                values: work_item_values,
            },
            // This transition leads where the one above leads, and its
            // command differs only by `approved`, which tells a call of the
            // two apart.
            StepTransition {
                label: "the owner approved with remarks",
                to: Destination::Computed(last_shown),
                options: WORK_ITEM_AND_APPROVED_OPTIONS,
                values: approved_with_remarks_values,
            },
            StepTransition {
                label: "the owner approved, and a work item follows",
                to: Destination::Fixed(TestStep::Ask),
                options: WORK_ITEM_AND_APPROVED_OPTIONS,
                values: next_work_item_values,
            },
            StepTransition {
                label: "the owner approved the last work item",
                to: Destination::Fixed(TestStep::Report),
                options: WORK_ITEM_AND_APPROVED_OPTIONS,
                values: last_approved_values,
            },
        ],
    )
}

/// Returns the refusal of a run whose `start` gave no work item, which leaves
/// the stage nothing to work on. Where the unit waits for a stage, the text below
/// the reason names that stage and says what the session does next.
fn no_work_item_refusal(cx: &StepContext) -> Refusal<TestStage> {
    let parts: Vec<String> = std::iter::once(render_text(&NoWorkItemTemplate))
        .chain(format_current_stage(cx))
        .collect();
    Refusal {
        text: parts.join("\n\n"),
        // The commands of `List` start work on a work item, and the run has
        // none, so no command of the stage would help the session.
        next_commands: Vec::new(),
    }
}

/// Returns the work items of the unit `u`, each with the status that
/// `new_status` gives for its earlier one. Where `u` has none yet, they are
/// those of the run.
fn work_items_with_status(
    u: &WorkUnit,
    cx: &StepContext,
    new_status: fn(Option<WorkItemStatus>) -> WorkItemStatus,
) -> WorkItems {
    // The summary has each work item with its latest status alone, and `u.work_items`
    // has all its statuses.
    let mut work_items = u.summary().work_items;
    if work_items.is_empty() {
        let of_run = work_items_of_run(cx).iter().cloned();
        work_items = of_run.map(new_work_item).collect();
    }
    for w in &mut work_items {
        w.status = Some(new_status(w.status));
    }
    WorkItems::try_from(work_items).expect("neither the unit nor the run lists a slug twice")
}

/// Returns the status of a work item after `Report` in a unit that waits for a
/// stage: `Reviewed` where it is reviewed already, because the test stage does not
/// withdraw a review, and else `Approved`. A merged one gets `Approved` too. No
/// run of the test stage leaves one in a unit that still waits for a stage,
/// because it merges the work items only where it finishes the unit.
fn approve_unless_reviewed(earlier: Option<WorkItemStatus>) -> WorkItemStatus {
    if earlier == Some(WorkItemStatus::Reviewed) {
        WorkItemStatus::Reviewed
    } else {
        WorkItemStatus::Approved
    }
}

impl StageDefinition for TestStage {
    type Step = TestStep;
    type SetupStage = PlainStage<true>;

    const NAME: &'static str = "test";

    const STEPS: &'static [TestStep] = &[
        TestStep::List,
        TestStep::Ask,
        TestStep::Work,
        TestStep::RunSubagent,
        TestStep::Inspect,
        TestStep::Preview,
        TestStep::Show,
        TestStep::Reply,
        TestStep::Report,
        TestStep::Handover,
    ];

    const STARTS_WORK_UNIT: bool = true;

    const START_PARAMS: &'static [Parameter] = START_PARAMS;

    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>] = STATE_KEYS;

    // Three settings of different kinds: three scopes may give the base
    // branch, only the owner gives the model of the role `judge`, and the
    // repository gives the order of the milestones. The first two are for
    // the stage `setup` to ask. No step looks the base branch up.
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>] = &[
        BASE_BRANCH.untyped_key(),
        JUDGE_MODEL.untyped_key(),
        MILESTONE_ORDER.untyped_key(),
    ];

    // The refusal of the stage and `Handover` name the stage that the unit waits
    // for.
    const REPOSITORY_PROPERTIES: &'static [RepositoryProperty] =
        &[RepositoryProperty::PullRequests];

    // No check changes what `Report` prints or gives the unit. It is here so that
    // a run can record a later state than that of its `start` before it reaches
    // `Handover`. A test then sees that `Handover` uses the later one where its
    // own call brings none.
    const REPOSITORY_READ_STEPS: &'static [TestStep] = &[TestStep::Report, TestStep::Handover];

    const HANDOVER_STEP: Option<TestStep> = Some(TestStep::Handover);

    fn step_definition(s: TestStep) -> StepDefinition<Self> {
        match s {
            TestStep::List => list_definition(),
            TestStep::Ask => ask_definition(),
            TestStep::Work => unguarded_definition(
                "work",
                "Work on the work item",
                WORK_PARAMS,
                |cx| {
                    vec![render_text(&WorkTemplate {
                        work_item: work_item(cx),
                    })]
                },
                &[SharedRules::ClosingFindings],
                vec![
                    StepTransition {
                        label: "the work is done",
                        to: Destination::Fixed(TestStep::Show),
                        options: WORK_ITEM_OPTIONS,
                        values: work_item_values,
                    },
                    StepTransition {
                        label: "the work goes to a subagent",
                        to: Destination::Fixed(TestStep::RunSubagent),
                        options: WORK_ITEM_OPTIONS,
                        values: work_item_values,
                    },
                    StepTransition {
                        label: "the work needs an inspection",
                        to: Destination::Fixed(TestStep::Inspect),
                        options: WORK_ITEM_OPTIONS,
                        values: work_item_values,
                    },
                ],
            ),
            TestStep::RunSubagent => unguarded_definition(
                "run-subagent",
                "Give the work to a subagent",
                WORK_ITEM_PARAMS,
                format_run_subagent,
                NO_SHARED_RULES,
                vec![StepTransition {
                    label: "the subagent has ended",
                    to: Destination::Fixed(TestStep::Show),
                    options: WORK_ITEM_OPTIONS,
                    values: work_item_values,
                }],
            ),
            // A run at `Work` offers this step, and a call that leads to it is
            // refused, as at a step of a real stage before its text is written.
            TestStep::Inspect => {
                not_built_definition("inspect", "Inspect the work", WORK_ITEM_PARAMS, Vec::new())
            }
            // The two computed transitions of `Reply` lead to the step that
            // the run showed last, which is this one or `Show`.
            TestStep::Preview => unguarded_definition(
                "preview",
                "Show a preview",
                WORK_ITEM_AND_APPROVED_PARAMS,
                |cx| {
                    vec![render_text(&PreviewTemplate {
                        work_item: work_item(cx),
                    })]
                },
                ASKING_RULES,
                vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    options: WORK_ITEM_OPTIONS,
                    values: work_item_values,
                }],
            ),
            TestStep::Show => unguarded_definition(
                "show",
                "Show the work",
                WORK_ITEM_AND_APPROVED_PARAMS,
                |cx| {
                    vec![render_text(&ShowTemplate {
                        work_item: work_item(cx),
                    })]
                },
                ASKING_RULES,
                vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    options: WORK_ITEM_OPTIONS,
                    values: work_item_values,
                }],
            ),
            TestStep::Reply => reply_definition(),
            TestStep::Report => unguarded_definition(
                "report",
                "Post the report",
                WORK_ITEM_AND_APPROVED_PARAMS,
                |_| vec![render_text(&ReportTemplate)],
                &[SharedRules::OwnerMessage],
                vec![StepTransition {
                    label: "the unit waits for another stage",
                    to: Destination::NextStage,
                    options: &[],
                    values: next_stage_values,
                }],
            ),
            TestStep::Handover => handover_definition(),
        }
    }

    fn frame() -> String {
        render_text(&TestFrameTemplate)
    }

    fn initial_step(cx: &StepContext) -> Result<TestStep, Refusal<Self>> {
        if work_items_of_run(cx).is_empty() {
            Err(no_work_item_refusal(cx))
        } else {
            Ok(TestStep::List)
        }
    }

    /// Keeps the call's choice under the call's work item for a call of a
    /// step, and records `Preview` or `Show` as the step shown last for the
    /// work item. A call of `start` gets nothing derived.
    fn derive_state(
        t: CallTarget<Self>,
        _: Option<&RepositoryState>,
        mut state: RunState,
    ) -> RunState {
        match t {
            // A real stage derives values from the pull requests here. No value
            // of the test stage comes from one, so it has nothing to derive.
            CallTarget::Start => {}
            CallTarget::Step(s) => {
                // The two blocks below each derive one value, and neither
                // reads what the other wrote, so their order is free.
                let work_item = state.get(&WORK_ITEM).cloned();
                // The choice holds for one call, and the run keeps it under
                // the work item that the call was for.
                if let (Some(i), Some(c)) = (&work_item, state.get(&CHOICE).copied()) {
                    let choices = state.get(&CHOICES).cloned().unwrap_or_default();
                    state.insert(&CHOICES, choices.with(i.clone(), c));
                }
                // `last_shown` reads this for the transition back to the
                // step shown last. That is the step of the two that the run
                // called last, so the call records it.
                if let (Some(i), TestStep::Preview | TestStep::Show) = (work_item, s) {
                    // The parse cannot fail, because the names of the two
                    // steps are slugs, which the test
                    // `a_run_keeps_run_scoped_state_and_drops_step_scoped_state`
                    // pins.
                    let shown = Slug::parse(Self::step_definition(s).name)
                        .expect("a step's name is a slug");
                    let last = state.get(&LAST_SHOWN).cloned().unwrap_or_default();
                    state.insert(&LAST_SHOWN, last.with(i, shown));
                }
            }
        }
        state
    }

    /// Gives the unit statuses at `Report`. A unit that waits for no stage gets
    /// every status of finished work, so that a run of the test stage alone
    /// reaches a finished unit. No step of a real stage earns all of them. A
    /// unit that waits for a stage gets a planned brief, and each work item that
    /// is not reviewed gets approved, as the last step of a real stage earns a
    /// status before it hands the unit over.
    fn derive_work_unit_update(s: TestStep, u: &WorkUnit, cx: &StepContext) -> WorkUnitUpdate {
        match s {
            // The guard sees the unit as it was before this call, so it asks
            // whether the unit waited for a stage then.
            TestStep::Report if next_stage_values(cx).is_some() => WorkUnitUpdate {
                // With these two statuses, a unit that had only a seeded brief
                // waits for the build after `Report` and not for the plan. So
                // `handover` shows whether it names the stage of the unit as
                // `Report` left it.
                work_items: Some(work_items_with_status(u, cx, approve_unless_reviewed)),
                brief_status: Some(BriefStatus::Planned),
                // The end of the build gives the lessons their first status.
                lessons_status: None,
            },
            TestStep::Report => WorkUnitUpdate {
                work_items: Some(work_items_with_status(u, cx, |_| WorkItemStatus::Merged)),
                brief_status: Some(BriefStatus::Planned),
                lessons_status: Some(LessonsStatus::Recorded),
            },
            _ => WorkUnitUpdate::default(),
        }
    }
}
