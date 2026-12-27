//! The seed, the stage that turns the owner's words or the backlog into a
//! brief, the file that says what a unit is to do. A step that is not built is
//! declared with its name, so that a transition can lead to it. Of those steps
//! only `breakdown` lists its transition. No call brings a run to `breakdown`
//! yet. To try `clarify`, write the events of a run at `breakdown` into the log
//! of a unit, as the test of the seed does.

use askama::Template;

use crate::setup::SetupStage;
use crate::stage_settings::SettingDefinition;
use crate::steps::{
    ASKING_RULES, CallTarget, Context, Destination, Parameter, Refusal, RunState, StageDefinition,
    StateScope, StepDefinition, StepTexts, StepTransition, not_built_definition, render_text,
};
use crate::typed_key::UntypedKey;

#[cfg(test)]
mod tests;

/// The steps of the seed, in the order that a run passes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedStep {
    Intake,
    Backlog,
    Triage,
    Select,
    Research,
    Breakdown,
    Clarify,
    Brief,
}

/// The seed. Its repository state, which is what a stage reads of the
/// repository for a call, is empty, because no built step reads anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedStage;

/// The stage's own part of the introduction to a run.
#[derive(Template)]
#[template(path = "seed/frame.md")]
struct FrameTemplate;

/// The text of `clarify`, without a value.
#[derive(Template)]
#[template(path = "seed/steps/clarify.md")]
struct ClarifyTemplate;

/// Returns the transition labeled `label` to the step `to`. A run always offers
/// it, and its command shows no option.
fn transition_to(label: &'static str, to: SeedStep) -> StepTransition<SeedStage> {
    StepTransition {
        label,
        to: Destination::Fixed(to),
        options: &[],
        // `None` would leave the transition out. The empty state offers it and
        // passes no value on.
        values: |_| Some(RunState::default()),
    }
}

/// Returns the definition of `clarify`, which puts the open design choices of
/// the unit to the owner.
fn clarify_definition() -> StepDefinition<SeedStage> {
    StepDefinition {
        name: "clarify",
        title: "Put the open choices to the owner",
        // No option passes an answer of the owner to katai. The session keeps
        // the answers until the step `brief` writes them (ADR-10).
        params: &[],
        texts: StepTexts::Built {
            own: |_| vec![render_text(&ClarifyTemplate)],
            shared_rules: ASKING_RULES,
        },
        transitions: vec![
            // An answer of the owner can change what a work item is, and the work
            // is then cut again.
            transition_to("a new direction", SeedStep::Breakdown),
            transition_to("settled", SeedStep::Brief),
        ],
        guard: None,
    }
}

impl StageDefinition for SeedStage {
    type Step = SeedStep;
    type RepoState = ();
    type SetupStage = SetupStage;

    const NAME: &'static str = "seed";
    // A run that skips a step goes on to the next one in this order.
    const STEPS: &'static [SeedStep] = &[
        SeedStep::Intake,
        SeedStep::Backlog,
        SeedStep::Triage,
        SeedStep::Select,
        SeedStep::Research,
        SeedStep::Breakdown,
        SeedStep::Clarify,
        SeedStep::Brief,
    ];
    // A seed that is started without a unit makes one (ADR-26).
    const STARTS_WORK_UNIT: bool = true;
    const START_PARAMS: &'static [Parameter] = &[];
    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>] = &[];
    // The list names the settings that a built step reads, and no built step
    // reads one yet. Some settings are asked at `setup`. If the list names one of
    // those and it is missing, a `start` runs `setup` first, so the owner would be
    // asked for a setting that no step reads (ADR-19).
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>] = &[];

    fn step_definition(s: SeedStep) -> StepDefinition<Self> {
        let not_built = |name, title| not_built_definition(name, title, &[], Vec::new());
        match s {
            SeedStep::Intake => not_built("intake", "Read what the owner typed"),
            SeedStep::Backlog => not_built("backlog", "Find candidate work"),
            SeedStep::Triage => not_built("triage", "Size the candidates"),
            SeedStep::Select => not_built("select", "Let the owner choose"),
            SeedStep::Research => not_built("research", "Load what the unit rests on"),
            // The step is not built and has its transition all the same, so that
            // a run which a prepared log put here can go on (ADR-10).
            SeedStep::Breakdown => not_built_definition(
                "breakdown",
                "Cut the work into work items",
                &[],
                vec![transition_to("cut", SeedStep::Clarify)],
            ),
            SeedStep::Clarify => clarify_definition(),
            SeedStep::Brief => not_built("brief", "Write the brief"),
        }
    }

    fn frame() -> String {
        render_text(&FrameTemplate)
    }

    // `intake` is not built, so each `start` of the seed is refused with the
    // line of that step until it is (ADR-10).
    fn initial_step(_: &Context<Self>) -> Result<SeedStep, Refusal<Self>> {
        Ok(SeedStep::Intake)
    }

    // The seed declares no key of a value yet, so there is none to derive.
    fn derive_state(_: CallTarget<Self>, (): &(), state: RunState) -> RunState {
        state
    }
}
