//! The stage `setup`, which settles the settings that a stage needs. The session
//! takes the values that it is confident of and asks the owner for the rest
//! (ADR-32). Its first step is declared and not built, so that a stage can already
//! name `setup` as the stage that settles its settings.

use askama::Template;

use crate::repository_state::RepositoryState;
use crate::stage_settings::SettingDefinition;
use crate::steps::{
    CallTarget, Parameter, Refusal, RunState, StageDefinition, StateScope, StepContext,
    StepDefinition, not_built_definition, render_text,
};
use crate::typed_key::UntypedKey;

/// The steps of `setup`, of which only the first is declared so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupStep {
    Detect,
}

/// The stage `setup`. It names no property of the repository until its steps are
/// built, so nothing is read for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupStage;

/// The stage's own part of the introduction to a run.
#[derive(Template)]
#[template(path = "setup/frame.md")]
struct FrameTemplate;

impl StageDefinition for SetupStage {
    type Step = SetupStep;
    // No other stage runs before `setup`, so it names itself. A `start` of it is
    // not checked for a missing setting, because `lacks_setup_setting` leaves out
    // the stage named `setup` (ADR-19).
    type SetupStage = Self;

    const NAME: &'static str = "setup";
    const STEPS: &'static [SetupStep] = &[SetupStep::Detect];
    // `setup` typed alone makes a unit of its own (ADR-26).
    const STARTS_WORK_UNIT: bool = true;
    const START_PARAMS: &'static [Parameter] = &[];
    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>] = &[];
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>] = &[];

    fn step_definition(s: SetupStep) -> StepDefinition<Self> {
        match s {
            // The step lists no transition, because the step `confirm`, which it
            // leads to, is not declared yet.
            SetupStep::Detect => not_built_definition(
                "detect",
                "Read what the repository says about each setting",
                &[],
                Vec::new(),
            ),
        }
    }

    fn frame() -> String {
        render_text(&FrameTemplate)
    }

    fn initial_step(_: &StepContext) -> Result<SetupStep, Refusal<Self>> {
        Ok(SetupStep::Detect)
    }

    fn derive_state(_: CallTarget<Self>, _: Option<&RepositoryState>, state: RunState) -> RunState {
        state
    }
}
