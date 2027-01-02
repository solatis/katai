//! The step engine, and the types by which a stage declares its definition
//! (ADR-10).
//!
//! A stage's definition is a state machine, and the step engine is the code
//! that reads it and answers a call. A run is the calls that a session makes
//! of the steps of one stage, from a call of `start` on.
//!
//! A stage names its steps as one enum and declares each option that a
//! session reports as a typed key. For each step it gives:
//! - The step's texts. Each text is filled in from a template of its own.
//! - Its transitions. A transition is a way the step can end, and has the
//!   command that the session runs next.
//! - A guard. A run skips the step where its guard fails.
//!
//! A call names a step, or `start`, which starts a run. A call whose step
//! and options parse answers with a step or with a refusal, the reason why
//! the stage says no to it.
//!
//! The step engine answers which texts a step has and which commands end it,
//! for the run state, the capabilities of the calling session and the way in
//! which it waits for its subagents. The module `format` writes such an answer as
//! the text that a session reads.
//!
//! A run keeps each value under the name of its key, in a map of the same
//! form, `RunState`, whatever its stage.
//!
//! A definition that breaks a rule of the step engine, such as two keys of
//! one name, is a defect of katai's code, which no session can mend. The step
//! engine returns no error for it and panics with one sentence that names the
//! defect (ADR-10).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use askama::Template;

use crate::adapter::{Capability, SubagentWaitMethod};
use crate::event::{BriefStatus, DeferredStart, LessonsStatus, RecordedCall, WorkItems};
use crate::read_model::{RunStep, WorkUnit};
use crate::repository_state::{RepositoryProperty, RepositoryState};
use crate::slug::Slug;
use crate::stage_settings::{
    AskPolicy, LayeredSettings, SettingDefinition, SettingScope, allowed_setting_keys,
    describe_expected_value,
};
use crate::typed_key::{
    DynValue, KeyLookupError, TextSerializable, TypedKey, UntypedKey, find_keys_by_name,
};
use crate::word_enum::WordEnum;
use crate::workflow::WorkflowStage;

pub mod format;
#[cfg(test)]
pub mod test_stage;
#[cfg(test)]
pub(crate) mod tests;

// The run state and its keys

/// A value of the run state whose text has no comma, such as a slug or a
/// listed word. `PerWorkItem` joins the texts of its values with commas and
/// splits them there again. A text may contain `=`, because each pair splits
/// at its first `=` and a slug has none.
pub trait CommaFree: TextSerializable {}

impl CommaFree for Slug {}

/// Parses `<slug>=<value>`, the value of one work item, or returns `None` where
/// the slug or the value does not parse.
pub fn parse_work_item_pair<T: TextSerializable>(text: &str) -> Option<(Slug, T)> {
    // A slug has no `=`, so the first one ends it, and the value can hold more.
    let (work_item, value) = text.split_once('=')?;
    Some((Slug::parse(work_item)?, T::parse(value)?))
}

/// A value of the run state that keeps one value per work item, under the
/// slug of the work item (ADR-10). Its text is `<slug>=<value>` per work
/// item, joined by commas, as `a=first,b=second`, and the empty text has no
/// work item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerWorkItem<T>(BTreeMap<Slug, T>);

impl<T> Default for PerWorkItem<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T> PerWorkItem<T> {
    /// Returns the value of work item `i`, or `None` where it has none.
    pub fn get(&self, i: &Slug) -> Option<&T> {
        self.0.get(i)
    }

    /// Returns these values with `v` as the value of work item `i`.
    #[must_use]
    pub fn with(mut self, i: Slug, v: T) -> Self {
        self.0.insert(i, v);
        self
    }
}

impl<T: CommaFree> TextSerializable for PerWorkItem<T> {
    fn parse(text: &str) -> Option<Self> {
        let mut values = BTreeMap::new();
        if text.is_empty() {
            return Some(Self(values));
        }
        // A pair that does not parse refuses the whole text.
        for pair in text.split(',') {
            let (i, v) = parse_work_item_pair(pair)?;
            // A second value of one work item would replace the first
            // without a word, so the text is refused instead.
            if values.insert(i, v).is_some() {
                return None;
            }
        }
        Some(Self(values))
    }

    fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|(i, v)| format!("{}={}", i.as_str(), v.to_text()))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// The scope of a value of the run state, which says how long a run keeps
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateScope {
    /// The run keeps the value for the rest of the run, until a later call
    /// reports a new one.
    Run,
    /// The value holds only for the step that the call names, such as the
    /// work item that a call reports as approved.
    Step,
}

/// The key of one value of type `T` in the run state. Its attributes are the
/// value's scope. Where an option of a call reports the value, the option has
/// the key's name.
pub type StateKey<T> = TypedKey<T, StateScope>;

impl<T: TextSerializable> TypedKey<T, StateScope> {
    /// Returns the key of a value named `name` that the run keeps after the
    /// step.
    pub const fn for_run(name: &'static str) -> Self {
        Self::new(name, StateScope::Run)
    }

    /// Returns the key of a value named `name` that holds for one step.
    pub const fn for_step(name: &'static str) -> Self {
        Self::new(name, StateScope::Step)
    }
}

/// The run state: the typed value of each key that a call reported or that
/// the stage's code derived, with the key's scope. The options of one call,
/// once `parse_call_options` has checked them, and a transition's values are
/// partial run states of this type.
#[derive(Debug, Default)]
pub struct RunState(BTreeMap<&'static str, (StateScope, Box<dyn DynValue>)>);

impl Clone for RunState {
    fn clone(&self) -> Self {
        Self(
            self.0
                .iter()
                .map(|(name, (scope, v))| (*name, (*scope, v.clone_box())))
                .collect(),
        )
    }
}

impl RunState {
    /// Returns the value of key `k`, or `None` where the run state has no
    /// such value.
    ///
    /// # Panics
    ///
    /// Panics where the value under the name of `k` has another type, which
    /// only two keys of one name and different types cause.
    pub fn get<T: TextSerializable>(&self, k: &StateKey<T>) -> Option<&T> {
        self.0
            .get(k.untyped_key().name)
            .map(|(_, v)| k.downcast(&**v))
    }

    /// Sets the value of key `k` to `v`, with the scope of `k`, as a stage's
    /// code does for a value that it derives.
    pub fn insert<T: TextSerializable>(&mut self, k: &StateKey<T>, v: T) {
        let k = k.untyped_key();
        self.0.insert(k.name, (k.attributes, Box::new(v)));
    }

    /// Returns this run state with each value of `call` laid over it, so
    /// that a value that the call reports replaces the run's.
    #[must_use]
    pub fn with_call(mut self, call: RunState) -> RunState {
        self.0.extend(call.0);
        self
    }

    /// Returns the run state that the run keeps after a step: each value of
    /// run scope, and no value of step scope.
    #[must_use]
    pub fn after_step(mut self) -> RunState {
        self.0.retain(|_, (scope, _)| *scope == StateScope::Run);
        self
    }

    /// Returns the text of each value of scope `scope`, by the name of its
    /// key, as an event records them. `parse_run_state` reads the texts
    /// back.
    pub fn to_texts(&self, scope: StateScope) -> BTreeMap<String, String> {
        self.0
            .iter()
            .filter(|(_, (s, _))| *s == scope)
            .map(|(name, (_, v))| ((*name).to_owned(), v.to_text()))
            .collect()
    }

    /// Returns the text of the value named `name`, as an option carries it,
    /// or `None` where the run state has no such value. An option of a
    /// command holds only the untyped part of its key, so the step engine
    /// fills the option's value by the key's name.
    fn text_of(&self, name: &str) -> Option<String> {
        self.0.get(name).map(|(_, v)| v.to_text())
    }
}

// What a call accepts and what a command shows

/// Whether a call must carry an option that it accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionRequirement {
    Required,
    Optional,
}

/// One option that a call of a step, or of `start`, accepts.
pub struct Parameter {
    pub key: &'static UntypedKey<StateScope>,
    pub requirement: OptionRequirement,
}

/// Who fills an option that a transition's command shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionSource {
    /// The transition fills the option from its values, which its function
    /// `values` returns. A command whose transition has no value for the
    /// option leaves it out, as a command that reports no approved work
    /// item.
    Transition,
    /// The agent fills the option in, and the requirement says whether this
    /// command requires it. For example, the transition after a question
    /// requires the answer, while the step that it leads to also accepts a
    /// call without the answer where no question was asked.
    Agent(OptionRequirement),
}

/// One option that a transition's command shows, and who fills it.
pub struct OptionDeclaration {
    pub key: &'static UntypedKey<StateScope>,
    pub source: OptionSource,
}

/// What is wrong in a call that a session sent. The step engine finds every
/// case but `MissingWorkUnit`, which the code that serves a call of a stage
/// finds (`src/stage_calls.rs`). Each case carries the name that caused it, or
/// the stage where the unit is missing, and the value where the call sent one.
/// `format::format_call_error` gives the text that the session reads.
#[derive(Debug, PartialEq, Eq)]
pub enum CallError {
    /// The call names a step that the stage does not have.
    UnknownStep { stage: &'static str, name: String },
    /// A call of the step, or of `start`, takes no option of that name.
    /// `target` is the name of the step that the call names, or `start`.
    UnknownOption {
        target: &'static str,
        option: String,
        value: String,
    },
    /// The call gives one option twice.
    DuplicateOption { option: String, value: String },
    /// The call leaves out an option that the step requires.
    MissingOption { option: &'static str },
    /// The call has to name its unit and does not. The text says where the
    /// number comes from, so that the session does not guess one.
    MissingWorkUnit { stage: &'static str },
    /// The value is no value of the key's type. `allowed_words` holds the
    /// words that a session may send, and is empty for a type without listed
    /// words.
    InvalidValue {
        option: &'static str,
        value: String,
        allowed_words: Vec<&'static str>,
    },
}

/// Why a recorded value cannot be read back for a stage. A log that an
/// older build wrote can hold such a value, so the read returns an error
/// and does not panic, and the caller decides what follows.
#[derive(Debug, PartialEq, Eq)]
pub enum RecordedValueError {
    /// No key of the stage's `STATE_KEYS` has this name. A key that the
    /// stage leaves out of that list gives this error too, for a value that
    /// the same build recorded.
    UnknownKey {
        stage: &'static str,
        name: String,
        text: String,
    },
    /// The text is no value of the type of the key of this name.
    InvalidValue {
        stage: &'static str,
        name: &'static str,
        text: String,
    },
    /// The key of this name has one scope, and the value was recorded
    /// among the values of the other. A build that changed the key's scope
    /// after the value was recorded gives this error.
    WrongScope {
        stage: &'static str,
        name: &'static str,
        /// The scope of the map that held the value.
        scope: StateScope,
        text: String,
    },
}

impl fmt::Display for RecordedValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKey { stage, name, text } => write!(
                f,
                "the stage `{stage}` has no key `{name}`, which is recorded as `{text}`"
            ),
            Self::InvalidValue { stage, name, text } => write!(
                f,
                "the key `{name}` of the stage `{stage}` takes no value `{text}`, which is recorded for it"
            ),
            Self::WrongScope {
                stage,
                name,
                scope,
                text,
            } => {
                let scope = match scope {
                    StateScope::Run => "the run keeps",
                    StateScope::Step => "hold for one step",
                };
                write!(
                    f,
                    "the key `{name}` of the stage `{stage}` is recorded as `{text}` among the values that {scope}, and it has the other scope"
                )
            }
        }
    }
}

impl Error for RecordedValueError {}

/// Why the step that an event recorded cannot be read back for a stage, as
/// after an update of katai that renamed a step or a value, or that made a step
/// require one more option.
#[derive(Debug, PartialEq, Eq)]
pub enum RecordedStepError {
    /// The stage has no step of this name.
    UnknownStep { stage: &'static str, name: String },
    /// The step requires this option, and the recorded call lacks it.
    MissingOption {
        stage: &'static str,
        step: String,
        option: &'static str,
    },
    /// A value of the step cannot be read back.
    RecordedValue(RecordedValueError),
}

impl fmt::Display for RecordedStepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownStep { stage, name } => write!(
                f,
                "the stage `{stage}` has no step `{name}`, at which the run is recorded"
            ),
            Self::MissingOption {
                stage,
                step,
                option,
            } => write!(
                f,
                "the step `{step}` of the stage `{stage}` requires the option `{option}`, which the recorded call lacks"
            ),
            Self::RecordedValue(e) => e.fmt(f),
        }
    }
}

impl Error for RecordedStepError {}

// A stage's definition

/// What a step changed about its unit, each `None` where it changed nothing. A
/// `StepInvoked` event holds the same three.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkUnitUpdate {
    pub work_items: Option<WorkItems>,
    pub brief_status: Option<BriefStatus>,
    pub lessons_status: Option<LessonsStatus>,
}

/// The definition of one stage (ADR-10).
/// What was read from the repository for a call has one form for every stage,
/// `RepositoryState`, and the stage names the properties of it that it needs.
/// Only `derive_work_unit_update` is given the read model of a unit, and the
/// step engine never calls it, so a stage that runs without a unit keeps its
/// default.
// The types that take the stage as a parameter, such as `CallTarget`, derive
// their traits, and a derive requires its trait of each parameter, so the
// stage type is `Copy`, `Eq` and `Debug`.
pub trait StageDefinition: Copy + Eq + fmt::Debug + Sized + 'static {
    // The type crosses threads, because the server serves a call of a stage
    // in a task of its own.
    type Step: Copy + Eq + fmt::Debug + Send + Sync + 'static;

    /// The stage that settles the missing settings of this one. It is
    /// `setup` for every stage of the workflow, and `setup` names itself. It is
    /// a type of the definition, so that the tests can put a stage of their own
    /// in the place of `setup` (ADR-10).
    type SetupStage: StageDefinition;

    /// The stage's name, as `katai step <stage>` carries it.
    const NAME: &'static str;

    /// Every step, in the order that a run passes them. Where the guard of a
    /// step fails, the run goes on to the next step in this order whose guard
    /// passes. Rust gives no list of an enum's values, so a step that this
    /// list lacks is found only where a destination or the initial step leads
    /// to it, and the step engine then panics.
    const STEPS: &'static [Self::Step];

    /// Whether a `start` that names no unit makes one. For any other stage
    /// such a call is an error (ADR-26).
    const STARTS_WORK_UNIT: bool;

    /// The options that a call of `start` accepts.
    const START_PARAMS: &'static [Parameter];

    /// Every key of the stage's run state, each once. The list holds each
    /// key of an option that a call accepts or a command shows, and each
    /// key of a value that the stage derives. A recorded value is read back
    /// through the key of its name in this list, so a value whose key the
    /// list lacks cannot be read back. Two keys of one name are a defect,
    /// for which `parse_run_state` panics.
    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>];

    /// The settings that the stage reads, also those that a step of it settles.
    /// A `start` checks the settings of this list that are settled at `setup`,
    /// with `lacks_setup_setting`, and runs `setup` first where one is missing
    /// (ADR-19). A step that looks up a setting outside the list can find it
    /// missing. No code finds such a lookup, so the author of a stage has to
    /// keep to the list.
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>];

    /// The properties of the repository that the stage reads. A stage that reads
    /// nothing keeps the default. A stage needs `PullRequests` where one of its
    /// texts names the stage that the unit waits for. From the end of the build
    /// until the lessons are recorded, that stage depends on the checks. The text
    /// can be that of a step, of a refusal or of `handover`.
    const REPOSITORY_PROPERTIES: &'static [RepositoryProperty] = &[];

    /// The steps for which the properties are read again. `start` always reads
    /// them. A step that judges a pull request belongs here, and so does
    /// `handover` in a stage that reads pull requests, because the checks can
    /// have changed while the owner answered. Any other step sees the latest
    /// state that the run recorded.
    const REPOSITORY_READ_STEPS: &'static [Self::Step] = &[];

    /// The stage's step `handover`, which a transition to the next stage leads
    /// to. It is `None` for a stage that hands its unit to no stage, such as
    /// `setup`.
    const HANDOVER_STEP: Option<Self::Step> = None;

    /// Returns the definition of step `s`.
    fn step_definition(s: Self::Step) -> StepDefinition<Self>;

    /// Returns the stage's own part of the frame, the introduction to a run.
    /// It is printed below the part that every stage shares.
    fn frame() -> String;

    /// Returns the step that a run starts at, before the steps whose guard
    /// fails are skipped, or the stage's refusal where it cannot run for
    /// what it read. A `start` asks it before it looks for a missing setting,
    /// so here and in a guard a setting that is settled at `setup` can be
    /// missing.
    fn initial_step(cx: &StepContext) -> Result<Self::Step, Refusal<Self>>;

    /// Returns `state` with the values that the stage derives for a call of
    /// `t` from `state` and from `repo_state`, the repository state that the
    /// context of the call has too. `state` is what the call sees before the
    /// stage adds to it: the run's state with the call's options laid over it,
    /// or the call's options alone for `start`.
    /// A stage derives, for example, which work item comes next from the pull
    /// requests that were read.
    fn derive_state(
        t: CallTarget<Self>,
        repo_state: Option<&RepositoryState>,
        state: RunState,
    ) -> RunState;

    /// Returns what changes about the unit `u` when a call reaches step `s`. `cx`
    /// is the context of that call. A stage that changes the work items starts from
    /// the list in `u` and not from the options of the call in `cx`, because the unit
    /// can have changed since the session got the command with these options. The
    /// program calls this once for each step that it records, and not for a repeat. A
    /// stage whose steps change nothing about a unit keeps this default (ADR-26).
    fn derive_work_unit_update(_s: Self::Step, _u: &WorkUnit, _cx: &StepContext) -> WorkUnitUpdate {
        WorkUnitUpdate::default()
    }
}

/// Says whether `settings` lacks, at every scope, a setting of `S` that is
/// settled at `setup`. It is never so for `setup` itself, because `setup` is
/// where these settings are settled (ADR-19).
pub fn lacks_setup_setting<S: StageDefinition>(settings: &LayeredSettings) -> bool {
    // The program knows `setup` by its name, as `workflow::runs_ended_by_start`
    // does. That `setup` names itself as its `SetupStage` could tell it too, but
    // then there would be two rules for what `setup` is.
    S::NAME != WorkflowStage::Setup.word()
        && S::SETTINGS
            .iter()
            .any(|s| s.attributes.ask_policy == AskPolicy::AtSetup && settings.is_missing(s))
}

/// What the step engine reads of the unit of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepContextWorkUnit {
    /// The number of the unit, which the text of `handover` writes into the
    /// command that starts the next stage.
    pub number: u32,
    /// The stage that the unit waits for, which a refusal and the text of
    /// `handover` name. It is `None` where the unit waits for no stage.
    pub current_stage: Option<WorkflowStage>,
}

/// The values that the functions of the step engine, such as `answer_start` and
/// `step_content`, are given for one call and its run. They do not change during
/// the call. To find the command of a next step, the step engine makes a second
/// context whose `state` also has the values that this command would report. The
/// capabilities of the calling session and its way to wait for a
/// subagent decide which texts a step has.
pub struct StepContext<'a> {
    /// The state that the call read, or the latest one that the run recorded, or
    /// `None` where there is neither.
    pub repo_state: Option<&'a RepositoryState>,
    /// The settings of the call, at every scope. They are no part of
    /// `repo_state`, because every stage reads settings, and the check of
    /// `start` reads them for any stage.
    pub settings: &'a LayeredSettings,
    pub state: &'a RunState,
    pub capabilities: &'a BTreeSet<Capability>,
    pub subagent_wait_method: &'a SubagentWaitMethod,
    /// The unit of the call. It is `None` where the call has no unit yet, such
    /// as a `start` that makes one.
    pub work_unit: Option<StepContextWorkUnit>,
    /// The `start` that led to the run, where it is a run of `setup` that the
    /// `start` of another stage started, and `None` for every other run.
    pub deferred_start: Option<&'a DeferredStart>,
}

/// Where a transition leads within the run of its stage.
pub enum Destination<S: StageDefinition> {
    /// Always to this step.
    Fixed(S::Step),
    /// To the step that the function gives for the context, such as the
    /// step that the run showed last.
    Computed(fn(&StepContext) -> S::Step),
    /// To the stage's step `handover`, which hands the unit to the stage that
    /// the workflow names next. The table of a stage in `doc/stages.md` names
    /// the next stage as the destination too, and not the step `handover`.
    NextStage,
    /// To what the next call, a call of `start`, answers: the initial step
    /// of a new run, or the stage's refusal.
    Start,
}

/// One way a step ends: its label, where it leads, the options that its
/// command shows, and its values. The session reads the labels and runs the
/// command whose label says how the step ended. `values` returns the values
/// that decide where the transition's command leads and that fill the
/// options it shows, or `None` where the run does not offer the transition.
/// One lookup decides both, so the two answers cannot disagree.
pub struct StepTransition<S: StageDefinition> {
    pub label: &'static str,
    pub to: Destination<S>,
    pub options: &'static [OptionDeclaration],
    pub values: fn(&StepContext) -> Option<RunState>,
}

/// The way from a step back to the `start` that led to `setup` (ADR-10). It is
/// for the last step of `setup`, and the table of `setup` in `doc/stages.md`
/// names the stage that was started as its destination. Its command is a call
/// of that stage and no call of this run, so it is no `StepTransition`. The
/// command has the label `label` and shows the options of that `start` alone.
/// A run of `setup` that the owner started by its name does not offer it,
/// because no `start` of another stage led there. For a run that such a
/// `start` led to, `is_offered` says whether the run offers it.
pub struct DeferredStartTransition {
    pub label: &'static str,
    pub is_offered: fn(&StepContext) -> bool,
}

/// A set of rules that stages share. A step lists the sets that it needs in
/// its definition, and the step engine adds their texts below the step's
/// own (ADR-27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedRules {
    /// The rules on what the session answers itself and on how it asks the owner
    /// (ADR-32). A step that lists them also lists `OwnerMessage`, because a
    /// question and a report of an answer are messages to the owner. The code
    /// does not check that, so the review of the stage does (ADR-27).
    Asking,
    /// The rules for any message to the owner, such as a report.
    OwnerMessage,
    /// The rules for closing the findings of a check: which forms a closing line has,
    /// and which findings are repaired, declined or put to the owner (ADR-18). A step
    /// that has checks made and closes their findings lists them.
    ClosingFindings,
}

/// The shared rules of a step that can meet a question for the owner, or that
/// shows something and waits for the owner's answer.
pub const ASKING_RULES: &[SharedRules] = &[SharedRules::Asking, SharedRules::OwnerMessage];

/// Holds the texts of a step, its own and those of the shared rules that it
/// needs, or says that katai does not have the step yet.
pub enum StepTexts {
    Built {
        /// Returns the step's own texts for a run, in the order in which a
        /// session reads them, with their values filled in.
        own: fn(&StepContext) -> Vec<String>,
        /// The shared rules that the step needs, whose texts stand below its
        /// own in this order. The list is empty where the step needs none, so
        /// that whoever writes a step decides it.
        shared_rules: &'static [SharedRules],
    },
    /// The step has its name, its title, its options and its guard, so that a
    /// transition can lead to it. A call that leads to the step is refused, so
    /// only a log that was prepared by hand puts a run at it. The step can list
    /// transitions, which such a run can take.
    NotBuilt,
}

/// One step of a stage: its name as a command line and the log carry it,
/// its title, the options that a call of it accepts, its texts, its
/// transitions, its way back to a deferred start, which is `None` for a step
/// that has none, and its guard, which is `None` for a step that a run never
/// skips (ADR-10).
pub struct StepDefinition<S: StageDefinition> {
    pub name: &'static str,
    pub title: &'static str,
    pub params: &'static [Parameter],
    pub texts: StepTexts,
    pub transitions: Vec<StepTransition<S>>,
    pub deferred_start: Option<DeferredStartTransition>,
    pub guard: Option<fn(&StepContext) -> bool>,
}

/// Returns the definition of a step that is not built and that a run never
/// skips.
pub fn not_built_definition<S: StageDefinition>(
    name: &'static str,
    title: &'static str,
    params: &'static [Parameter],
    transitions: Vec<StepTransition<S>>,
) -> StepDefinition<S> {
    StepDefinition {
        name,
        title,
        params,
        texts: StepTexts::NotBuilt,
        transitions,
        deferred_start: None,
        guard: None,
    }
}

/// Where a call leads: a step of the stage, or `start`, which starts a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallTarget<S: StageDefinition> {
    Step(S::Step),
    Start,
}

/// Returns the text of template `t` with its values filled in.
///
/// # Panics
///
/// Panics with the name of the template's type where a value cannot be
/// printed, which is a fault of katai's code (ADR-27).
pub fn render_text(t: &impl Template) -> String {
    // No value of a stage fails to print, and the text is written into a
    // string, which cannot fail.
    t.render()
        .unwrap_or_else(|e| panic!("`{}` does not render: {e}", std::any::type_name_of_val(t)))
}

/// The rules on what the session answers itself and on how it asks the owner.
#[derive(Template)]
#[template(path = "shared/rules/asking.md")]
pub struct AskingRulesTemplate;

/// The rules for a message to the owner.
#[derive(Template)]
#[template(path = "shared/rules/owner-message.md")]
pub struct OwnerMessageRulesTemplate;

/// The rules for closing the findings of a check.
#[derive(Template)]
#[template(path = "shared/rules/closing-findings.md")]
pub struct ClosingFindingsRulesTemplate;

impl SharedRules {
    /// Returns the text of the set.
    fn text(self) -> String {
        match self {
            Self::Asking => render_text(&AskingRulesTemplate),
            Self::OwnerMessage => render_text(&OwnerMessageRulesTemplate),
            Self::ClosingFindings => render_text(&ClosingFindingsRulesTemplate),
        }
    }
}

/// The text by which a step asks for a setting that is missing.
#[derive(Template)]
#[template(path = "shared/missing-setting.md")]
struct MissingSettingTemplate<'a> {
    setting: &'a str,
    expected_value: &'a str,
}

/// Returns the text with which a step asks for the setting `s`, which a
/// repository may give. The session finds the value or asks the owner for it
/// (ADR-32), and keeps it for the repository (ADR-19). A step that prints the
/// text lists `ASKING_RULES`, because the session may have to ask.
///
/// # Panics
///
/// Panics where a repository may not give `s`, as it may not give a model,
/// because the printed command would be refused. The panic's message names
/// the setting and no stage, because this function gets only the setting.
pub fn format_missing_setting(s: &UntypedKey<SettingDefinition>) -> String {
    // `katai settings set` accepts the names of this same list for a repository,
    // so the check and the command agree on which setting is refused.
    assert!(
        allowed_setting_keys(SettingScope::Repository).any(|k| k.name == s.name),
        "a step asks for the setting `{}`, which no repository may give",
        s.name
    );
    render_text(&MissingSettingTemplate {
        setting: s.name,
        expected_value: &describe_expected_value(s),
    })
}

/// The text of `handover` for every session. `current_stage` is the name of
/// the stage that the unit waits for, as a command carries it.
#[derive(Template)]
#[template(path = "shared/handover.md")]
struct HandoverTemplate<'a> {
    current_stage: &'a str,
    work_unit_number: u32,
}

/// The text that `handover` adds where the coding agent can start a fresh session.
/// katai does not know whether this session has the tool for it, so the text also
/// says what a session without the tool does.
#[derive(Template)]
#[template(path = "shared/handover-fresh-session.md")]
struct HandoverFreshSessionTemplate;

/// Returns the texts of `handover` for a run: the text for every session, and
/// below it the text on a fresh session where the coding agent can start one.
///
/// # Panics
///
/// Panics where the unit waits for no stage, and where the run has no unit.
fn handover_texts<S: StageDefinition>(cx: &StepContext) -> Vec<String> {
    // A call of a step names its unit, and no `start` leads to this step, so
    // only a defect prints it without one.
    let unit = cx.work_unit.unwrap_or_else(|| {
        panic!(
            "the step `handover` of the stage `{}` is printed for a run without a unit",
            S::NAME
        )
    });
    // A stage offers the way to the next stage only where one exists, and
    // `call_stage` refuses a repeat of this step once the work is done. So only a
    // defect of the stage's definition prints it for a unit that waits for none.
    let current_stage = unit.current_stage.unwrap_or_else(|| {
        panic!(
            "the step `handover` of the stage `{}` is printed for a unit that waits for no stage",
            S::NAME
        )
    });
    let mut texts = vec![render_text(&HandoverTemplate {
        current_stage: current_stage.word(),
        work_unit_number: unit.number,
    })];
    // A template holds no condition (ADR-27), so the capability picks the text
    // here.
    if cx.capabilities.contains(&Capability::Handover) {
        texts.push(render_text(&HandoverFreshSessionTemplate));
    }
    texts
}

/// Returns the definition of `handover`, the step by which a stage hands its
/// unit to the next stage. A stage that hands over returns it for the step that
/// its `HANDOVER_STEP` names.
pub fn handover_definition<S: StageDefinition>() -> StepDefinition<S> {
    StepDefinition {
        name: "handover",
        title: "Hand the unit over to the next stage",
        params: &[],
        texts: StepTexts::Built {
            own: handover_texts::<S>,
            // The step asks the owner nothing and tells the owner nothing.
            shared_rules: &[],
        },
        // The text for every session ends with the command that starts the next
        // stage. That command belongs to a run of another stage, so this run
        // offers none.
        transitions: Vec::new(),
        deferred_start: None,
        guard: None,
    }
}

/// The reason why a stage says no to a call, which the call gets in place
/// of a step (ADR-10).
/// A refusal is no step and has no step definition. It has one text and the
/// commands with which the session can go on.
#[derive(Debug, PartialEq)]
pub struct Refusal<S: StageDefinition> {
    /// The finished text, which gives the reason.
    pub text: String,
    /// The commands with which the session can go on. The text does not list
    /// them.
    pub next_commands: Vec<NextCommand<S>>,
}

/// The text of the refusal of a call that the run's step does not offer,
/// which every stage shares.
/// `current_step` is the step that the run is at. `call` is the step that the
/// call names, which is never `start`, with every option of the call after it,
/// in the order of the names and each value quoted for a shell, as
/// `show --work-item b`.
#[derive(Template)]
#[template(path = "shared/errors/call-not-offered.md")]
pub struct CallNotOfferedTemplate<'a> {
    pub stage: &'a str,
    pub current_step: &'a str,
    pub call: &'a str,
}

/// The text of the refusal of a call that leads to a step that is not built,
/// which every stage shares. It is one line.
#[derive(Template)]
#[template(path = "shared/errors/step-not-built.md")]
pub struct StepNotBuiltTemplate<'a> {
    pub stage: &'a str,
    pub step: &'a str,
}

/// The text of the refusal of a call in a finished unit, which every stage
/// shares.
#[derive(Template)]
#[template(path = "shared/refusals/work-unit-finished.md")]
pub struct WorkUnitFinishedTemplate {
    pub work_unit_number: u32,
}

/// The text of the refusal of a call at `handover` in a unit that is not finished
/// and whose work is done, which every stage shares.
#[derive(Template)]
#[template(path = "shared/refusals/no-next-stage.md")]
pub struct NoNextStageTemplate {
    pub work_unit_number: u32,
}

/// The text of the refusal of a `start` in the unit of `setup` typed alone,
/// which every stage shares.
#[derive(Template)]
#[template(path = "shared/refusals/setup-alone.md")]
pub struct SetupAloneTemplate {
    pub work_unit_number: u32,
}

/// The text of the refusal of a call of a step in a unit where no unfinished
/// run of the stage is at a step, which every stage shares.
#[derive(Template)]
#[template(path = "shared/refusals/no-unfinished-run.md")]
pub struct NoUnfinishedRunTemplate<'a> {
    pub stage: &'a str,
    pub work_unit_number: u32,
}

/// The end of a stage's refusal at `start`. It names the stage which the unit
/// waits for, and says what the session does next.
#[derive(Template)]
#[template(path = "shared/refusals/current-stage.md")]
struct CurrentStageTemplate<'a> {
    current_stage: &'a str,
}

/// Returns the end of a refusal at `start`, which names the stage that the unit
/// waits for and says what the session does next. Returns `None` where the run
/// has no unit, and where its unit waits for no stage. The refusal then says
/// only why the stage cannot run. A stage puts the text below its own reason, so
/// no text of a stage names another stage (ADR-10).
pub fn format_current_stage(cx: &StepContext) -> Option<String> {
    cx.work_unit.and_then(|u| u.current_stage).map(|s| {
        render_text(&CurrentStageTemplate {
            current_stage: s.word(),
        })
    })
}

// The step engine

/// The name by which a call names `start`, as `katai step <stage> start`.
const START: &str = "start";

/// Returns the step of `S` whose name is `name`, or `None` where `S` has no
/// such step.
pub fn step_named<S: StageDefinition>(name: &str) -> Option<S::Step> {
    S::STEPS
        .iter()
        .copied()
        .find(|s| S::step_definition(*s).name == name)
}

/// Returns the target that a call names by `name`: `start`, or a step of
/// `S`. Fails with `CallError::UnknownStep` for any other name.
/// Whether the run allows a step is `answer_step`'s answer.
pub fn parse_target<S: StageDefinition>(name: &str) -> Result<CallTarget<S>, CallError> {
    if name == START {
        return Ok(CallTarget::Start);
    }
    step_named::<S>(name)
        .map(CallTarget::Step)
        .ok_or_else(|| CallError::UnknownStep {
            stage: S::NAME,
            name: name.to_owned(),
        })
}

/// Returns the properties of the repository that a command reads before it sends
/// a call of `target` to the stage `S`. The set is empty where the call reads
/// nothing, also for a target that the stage does not have.
pub fn required_repository_properties<S: StageDefinition>(
    target: &str,
) -> BTreeSet<RepositoryProperty> {
    let of_stage = S::REPOSITORY_PROPERTIES.iter().copied();
    match parse_target::<S>(target) {
        // The properties of `setup` are read too, because only the server finds
        // out whether the `start` leads to `setup`.
        Ok(CallTarget::Start) => {
            let of_setup = <S::SetupStage as StageDefinition>::REPOSITORY_PROPERTIES;
            of_stage.chain(of_setup.iter().copied()).collect()
        }
        Ok(CallTarget::Step(s)) if S::REPOSITORY_READ_STEPS.contains(&s) => of_stage.collect(),
        // Nothing is read for any other step. Nothing is read for a target that
        // the stage does not have either, because the server refuses that call.
        Ok(CallTarget::Step(_)) | Err(_) => BTreeSet::new(),
    }
}

/// Returns the name of target `t`, as a command line carries it.
fn target_name<S: StageDefinition>(t: CallTarget<S>) -> &'static str {
    match t {
        CallTarget::Step(s) => S::step_definition(s).name,
        CallTarget::Start => START,
    }
}

/// Returns the options that a call of target `t` accepts.
fn params_of<S: StageDefinition>(t: CallTarget<S>) -> &'static [Parameter] {
    match t {
        CallTarget::Step(s) => S::step_definition(s).params,
        CallTarget::Start => S::START_PARAMS,
    }
}

/// Returns the name of the first option of `params` that is required and for
/// which `is_given` does not hold.
fn find_missing_option(
    params: &[Parameter],
    is_given: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    params
        .iter()
        .find(|p| p.requirement == OptionRequirement::Required && !is_given(p.key.name))
        .map(|p| p.key.name)
}

/// Checks the options of a call of target `t` against the keys that `t`
/// accepts, and returns the call's run state. Each option is a name, as
/// `work-item`, and the text of its value.
/// Fails with the `CallError` of the first option that `t` does not accept,
/// that comes twice or whose value does not parse, and then with the first
/// option that `t` requires and the call left out.
pub fn parse_call_options<S: StageDefinition>(
    t: CallTarget<S>,
    options: &[(String, String)],
) -> Result<RunState, CallError> {
    // We build the run state of the call one option at a time, and then check the
    // call as a whole.
    //
    // 1. We parse each option through the key of its name.
    // 2. We refuse the call where an option that `t` requires is missing,
    //    which only the whole call shows.
    let params = params_of(t);
    let mut state = RunState::default();

    // 1. parse each option
    let find_key = |name: &str| params.iter().map(|p| p.key).find(|k| k.name == name);
    for found in find_keys_by_name(find_key, options) {
        let (key, text) = found.map_err(|e| match e {
            KeyLookupError::UnknownKey { name, value } => CallError::UnknownOption {
                target: target_name(t),
                option: name,
                value,
            },
            KeyLookupError::DuplicateKey { name, value } => CallError::DuplicateOption {
                option: name,
                value,
            },
        })?;
        let v = (key.parse)(text).ok_or_else(|| CallError::InvalidValue {
            option: key.name,
            value: text.to_owned(),
            allowed_words: (key.allowed_words)(),
        })?;
        // The attributes of a key of the run state are its scope.
        state.0.insert(key.name, (key.attributes, v));
    }

    // 2. require the options
    match find_missing_option(params, |name| state.0.contains_key(name)) {
        Some(option) => Err(CallError::MissingOption { option }),
        None => Ok(state),
    }
}

/// Panics where two keys of `S::STATE_KEYS` have one name.
fn check_key_names<S: StageDefinition>() {
    let mut names = BTreeSet::new();
    for k in S::STATE_KEYS {
        let is_new = names.insert(k.name);
        assert!(
            is_new,
            "two keys of the run state of the stage `{}` are named `{}`",
            S::NAME,
            k.name
        );
    }
}

/// Reads the recorded values of a run of stage `S` back into a run state.
/// `run_values` holds the texts of the values of run scope by the name of
/// each key, and `step_values` those of step scope, as a `StepInvoked`
/// event holds them.
///
/// Fails with `UnknownKey` or `InvalidValue` as `RecordedValueError` says,
/// and with `WrongScope` for a value in the map of the scope that its key
/// does not have.
///
/// # Panics
///
/// Panics where two keys of `S::STATE_KEYS` have one name.
pub fn parse_run_state<S: StageDefinition>(
    run_values: &BTreeMap<String, String>,
    step_values: &BTreeMap<String, String>,
) -> Result<RunState, RecordedValueError> {
    // The check comes before the first lookup. A lookup by name finds the
    // first of two keys of one name, and would parse a value of the second
    // key with the first key's type.
    check_key_names::<S>();
    let mut state = RunState::default();
    for (scope, texts) in [
        (StateScope::Run, run_values),
        (StateScope::Step, step_values),
    ] {
        for (name, text) in texts {
            let key = S::STATE_KEYS
                .iter()
                .find(|k| k.name == name)
                .ok_or_else(|| RecordedValueError::UnknownKey {
                    stage: S::NAME,
                    name: name.clone(),
                    text: text.clone(),
                })?;
            // The read refuses a value whose map and key differ in scope.
            // If it took the map's scope, a value of one call would stay
            // in every later step, or the run would drop a value that it
            // keeps.
            if key.attributes != scope {
                return Err(RecordedValueError::WrongScope {
                    stage: S::NAME,
                    name: key.name,
                    scope,
                    text: text.clone(),
                });
            }
            let v = (key.parse)(text).ok_or_else(|| RecordedValueError::InvalidValue {
                stage: S::NAME,
                name: key.name,
                text: text.clone(),
            })?;
            state.0.insert(key.name, (key.attributes, v));
        }
    }
    Ok(state)
}

/// Reads the step of stage `S` that `s` recorded back, and returns it with the
/// run state that it was printed with. That state has the values of both
/// scopes. Fails with `UnknownStep` for a step that `S` lacks, with
/// `MissingOption` where the recorded call of the step lacks an option that the
/// step requires, and with `RecordedValue` as `parse_run_state` fails.
///
/// # Panics
///
/// Panics as `parse_run_state` does.
pub fn parse_recorded_step<S: StageDefinition>(
    s: &RunStep,
) -> Result<(S::Step, RunState), RecordedStepError> {
    let step = step_named::<S>(&s.step).ok_or_else(|| RecordedStepError::UnknownStep {
        stage: S::NAME,
        name: s.step.clone(),
    })?;
    // The text of a step can rely on each option that the step requires, and
    // would panic without it. A `start` carries none of these options, so
    // nothing is required of it.
    let params = S::step_definition(step).params;
    let missing = find_missing_option(params, |name| s.call.options.contains_key(name));
    if let Some(option) = missing.filter(|_| s.call.target != START) {
        return Err(RecordedStepError::MissingOption {
            stage: S::NAME,
            step: s.step.clone(),
            option,
        });
    }
    let state = parse_run_state::<S>(&s.run_values, &s.step_values)
        .map_err(RecordedStepError::RecordedValue)?;
    Ok((step, state))
}

/// Returns step `s` where its guard passes for the context, and else the
/// first step after it, in the order of `S::STEPS`, whose guard passes. A
/// step without a guard always passes.
/// Panics where `S::STEPS` lacks `s`, and where no step from `s` on passes.
fn first_step_passing_guard<S: StageDefinition>(s: S::Step, cx: &StepContext) -> S::Step {
    let Some(at) = S::STEPS.iter().position(|x| *x == s) else {
        panic!(
            "the stage `{}` leads to the step `{}`, which its list of steps lacks",
            S::NAME,
            S::step_definition(s).name
        )
    };
    S::STEPS[at..]
        .iter()
        .copied()
        .find(|x| S::step_definition(*x).guard.is_none_or(|guard| guard(cx)))
        .unwrap_or_else(|| {
            panic!(
                "no step of the stage `{}` from `{}` on has a guard that the run passes",
                S::NAME,
                S::step_definition(s).name
            )
        })
}

/// Panics where step `s` is named `start`, because a call of `start` starts
/// a run, so no call can reach the step.
/// The engine checks only the steps that it reaches, so a step named `start`
/// that nothing leads to is not found.
fn check_step_name<S: StageDefinition>(s: S::Step) {
    assert!(
        S::step_definition(s).name != START,
        "the stage `{}` has a step named `start`, which a call names as the start of a run",
        S::NAME
    );
}

/// The value of one option of a transition's command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionValue {
    /// The transition's value, which the agent copies into its call.
    Filled(String),
    /// The agent fills the value in where the requirement is `Required`, and may
    /// where it is `Optional`.
    Unfilled(OptionRequirement),
}

/// One option of a transition's command: its name, its value, and the words
/// that the agent picks from, which are empty for a type without listed
/// words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextCommandOption {
    pub name: &'static str,
    pub value: OptionValue,
    pub allowed_words: Vec<&'static str>,
}

/// Returns the options of the command of transition `t`: each `Transition`
/// option that `t` shows and has a value for, with that value, and each
/// `Agent` option that it shows, with the requirement that the transition
/// declares. `params` are the options that the command's target accepts, and
/// `values` is the run state that the transition's `values` returned.
/// Panics for an option that `t` shows and `params` lack.
fn fill_options<S: StageDefinition>(
    t: &StepTransition<S>,
    params: &[Parameter],
    values: &RunState,
) -> Vec<NextCommandOption> {
    let mut options = Vec::new();
    // Only the options that the command shows are checked. A command that
    // leaves out an option its target requires fails at the next call, in
    // `parse_call_options`.
    for declaration in t.options {
        assert!(
            params.iter().any(|p| p.key.name == declaration.key.name),
            "the transition `{}` of the stage `{}` shows `--{}`, which its target does not accept",
            t.label,
            S::NAME,
            declaration.key.name
        );
        let value = match declaration.source {
            OptionSource::Agent(requirement) => OptionValue::Unfilled(requirement),
            // Only the transition's values fill the option. A value that an
            // earlier call left in the run stays out, because a call of a
            // step sees it in the run and `start` drops it.
            OptionSource::Transition => match values.text_of(declaration.key.name) {
                Some(text) => OptionValue::Filled(text),
                // An option that the transition's values hold nothing for is
                // left out, so the agent never fills a value that only the
                // run knows.
                None => continue,
            },
        };
        options.push(NextCommandOption {
            name: declaration.key.name,
            value,
            allowed_words: (declaration.key.allowed_words)(),
        });
    }
    options
}

/// The command of one transition that the run offers: its label, the step
/// that it leads to after the skipped steps, or `start`, and its options.
#[derive(Clone, Debug, PartialEq)]
pub struct NextCommand<S: StageDefinition> {
    pub label: &'static str,
    pub target: CallTarget<S>,
    pub options: Vec<NextCommandOption>,
}

/// Returns the name and the text of each option that command `c` filled.
/// They tell `c` apart from another command to the same target.
fn filled_options<S: StageDefinition>(c: &NextCommand<S>) -> BTreeMap<String, String> {
    c.options
        .iter()
        .filter_map(|o| match &o.value {
            OptionValue::Filled(text) => Some((o.name.to_owned(), text.clone())),
            OptionValue::Unfilled(_) => None,
        })
        .collect()
}

/// Returns the name of each option that command `c` leaves to the agent,
/// with whether `c` requires it.
fn unfilled_options<S: StageDefinition>(
    c: &NextCommand<S>,
) -> BTreeMap<&'static str, OptionRequirement> {
    c.options
        .iter()
        .filter_map(|o| match &o.value {
            OptionValue::Filled(_) => None,
            OptionValue::Unfilled(requirement) => Some((o.name, *requirement)),
        })
        .collect()
}

/// Returns the call of target `t` in the form in which the event of a step
/// keeps it. `call` holds the call's options as `parse_call_options` returned
/// them.
pub fn build_recorded_call<S: StageDefinition>(t: CallTarget<S>, call: &RunState) -> RecordedCall {
    RecordedCall {
        target: target_name(t).to_owned(),
        options: call
            .0
            .iter()
            .map(|(name, (_, v))| ((*name).to_owned(), v.to_text()))
            .collect(),
    }
}

/// Returns each command of `next_commands` that leads from step `s` to itself
/// and leaves no option to the agent, as the call that a session makes of it.
/// `next_commands` holds the commands that `s` prints.
pub fn commands_to_itself<S: StageDefinition>(
    s: S::Step,
    next_commands: &[NextCommand<S>],
) -> Vec<RecordedCall> {
    // A command that leaves an option to the agent stands for many calls, so no
    // single call can be kept for it.
    next_commands
        .iter()
        .filter(|c| c.target == CallTarget::Step(s) && unfilled_options(c).is_empty())
        .map(|c| RecordedCall {
            target: target_name(c.target).to_owned(),
            options: filled_options(c),
        })
        .collect()
}

/// Says whether a call whose options have the texts `texts` matches command
/// `c`. It does where the call, leaving out the options that `c` leaves to
/// the agent, holds exactly the options that `c` filled with the same texts,
/// and holds each option that `c` requires of the agent.
// `texts` is a map of texts and no `RunState`, so that
// `commands_are_ambiguous` can build a candidate call from the texts of two
// commands without a value of a key's type.
fn call_matches<S: StageDefinition>(c: &NextCommand<S>, texts: &BTreeMap<String, String>) -> bool {
    let unfilled = unfilled_options(c);
    // An option that the agent fills may hold any value, so its text tells
    // no two commands apart and is left out of the comparison.
    let sent: BTreeMap<_, _> = texts
        .iter()
        .filter(|(name, _)| !unfilled.contains_key(name.as_str()))
        .map(|(name, text)| (name.clone(), text.clone()))
        .collect();
    sent == filled_options(c)
        && unfilled.iter().all(|(name, requirement)| {
            *requirement == OptionRequirement::Optional || texts.contains_key(*name)
        })
}

/// Says whether one call can match both `a` and `b`, two commands to the
/// same target, by the rule of `call_matches`.
fn commands_are_ambiguous<S: StageDefinition>(a: &NextCommand<S>, b: &NextCommand<S>) -> bool {
    // The call that this builds holds the options that either command
    // filled, and each option that either requires of the agent, with any
    // text. Any call that matches both holds at least these, and an added
    // option only loses a match, so where this call does not match both, no
    // call does.
    let mut call = filled_options(a);
    for (name, text) in filled_options(b) {
        // Two texts for one option: no call holds both.
        if call.get(&name).is_some_and(|other| *other != text) {
            return false;
        }
        call.insert(name, text);
    }
    for c in [a, b] {
        for (name, requirement) in unfilled_options(c) {
            if requirement == OptionRequirement::Required {
                call.entry(name.to_owned()).or_default();
            }
        }
    }
    call_matches(a, &call) && call_matches(b, &call)
}

/// Panics where two commands of step `s` lead to one target and one call can
/// match both, because such a call cannot tell which of the two the session
/// took.
/// `next_commands` holds the commands in the order of the step's transitions.
fn check_commands_unambiguous<S: StageDefinition>(s: S::Step, next_commands: &[NextCommand<S>]) {
    // Each command meets each one after it, so the panic's message names the
    // earlier transition first.
    for (i, a) in next_commands.iter().enumerate() {
        for b in &next_commands[i + 1..] {
            let ambiguous = a.target == b.target && commands_are_ambiguous(a, b);
            assert!(
                !ambiguous,
                "the transitions `{}` and `{}` of the step `{}` of the stage `{}` lead to one target, and one call can match the commands of both",
                a.label,
                b.label,
                S::step_definition(s).name,
                S::NAME
            );
        }
    }
}

/// Which way a call of a step took in its run, where the stage did not refuse
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepCallKind {
    /// The step that the run is at is printed again. The call is the last one
    /// again, or names the run's step with the options of the `start` that led
    /// there.
    Repeat,
    /// The call is a command to itself that the event of the step keeps and that
    /// the run offers no more. The step asked for a missing setting, and the
    /// setting is recorded by now, so the call gets the step's own text for the
    /// first time.
    Resumption,
    /// The call matched the command of the transition with this label.
    Transition { label: &'static str },
}

/// The step that a run is at, which `answer_step` holds a call against.
/// `next_commands` holds the commands that the run offers there, as
/// `step_content` returned them for `step` and the recorded run state, which
/// has what the run kept, such as its work item. Never make `next_commands`
/// from the run state of a call of `start`: it can lack the work item, and a
/// text that names the work item then panics.
#[derive(Clone, Copy)]
pub struct CurrentStep<'a, S: StageDefinition> {
    pub step: S::Step,
    pub next_commands: &'a [NextCommand<S>],
    /// The call that led to this step.
    pub last_call: &'a RecordedCall,
    /// The commands to itself that this step printed, as its event holds them. A
    /// call of one that `next_commands` no longer holds is a `Resumption`.
    pub commands_to_itself: &'a [RecordedCall],
}

/// Returns the option `name` with the value `text` as a command line carries
/// it, as `--selection 'a and b'`, with the value quoted for a POSIX shell.
///
/// # Panics
///
/// Panics where `text` holds a NUL byte, with the option's name and the
/// value in its escaped form.
fn format_shell_option(name: &str, text: &str) -> String {
    // No command line can carry a NUL byte, so no call brings one. A stage
    // that fills an option from another source has to keep it out.
    let quoted = shlex::try_quote(text)
        .unwrap_or_else(|e| panic!("the value {text:?} of `--{name}` cannot be quoted: {e}"));
    format!("--{name} {quoted}")
}

/// Returns the refusal of a call that leads to step `s` where `s` is not built.
/// `current_step` is the step of the run that the call is held against, or
/// `None` for a call that is held against no run: a `start`, and a call of a
/// step that no run holds.
fn refuse_not_built<S: StageDefinition>(
    s: S::Step,
    current_step: Option<CurrentStep<'_, S>>,
) -> Result<(), Refusal<S>> {
    let definition = S::step_definition(s);
    match definition.texts {
        StepTexts::Built { .. } => Ok(()),
        StepTexts::NotBuilt => Err(Refusal {
            text: render_text(&StepNotBuiltTemplate {
                stage: S::NAME,
                step: definition.name,
            }),
            // Where the run is at the refused step, its commands lead on from
            // there. For every other call there are none (ADR-10). Where the run
            // offers the refused step, its commands would send the session here
            // again, and a `start` does not go on from the step of the run.
            next_commands: current_step
                .filter(|r| r.step == s)
                .map_or_else(Vec::new, |r| r.next_commands.to_vec()),
        }),
    }
}

/// Says whether the call `sent`, which matches no command of the run, prints the
/// run's step `r` again. It does where a `start` led to the step and the call
/// names the step with the options of that `start`. A session can do so because
/// the text of a `start` shows the step and not the `start` (ADR-10).
fn repeats_current_step<S: StageDefinition>(r: &CurrentStep<'_, S>, sent: &RecordedCall) -> bool {
    let of_the_start = RecordedCall {
        target: S::step_definition(r.step).name.to_owned(),
        options: r.last_call.options.clone(),
    };
    r.last_call.target == START && *sent == of_the_start
}

/// Returns the refusal of the call `sent`, which the run's step `r` does not
/// offer, with the commands of the run.
fn refuse_not_offered<S: StageDefinition>(
    r: &CurrentStep<'_, S>,
    sent: &RecordedCall,
) -> Refusal<S> {
    // The values are quoted, so the text shows the call as a shell takes it,
    // and a value with a space reads as one value.
    let options = sent
        .options
        .iter()
        .map(|(name, text)| format_shell_option(name, text));
    // A call without options is the step's name alone, so the sentence of the
    // refusal has no gap where they would stand.
    let call_text = std::iter::once(sent.target.clone())
        .chain(options)
        .collect::<Vec<_>>()
        .join(" ");
    Refusal {
        text: render_text(&CallNotOfferedTemplate {
            stage: S::NAME,
            current_step: S::step_definition(r.step).name,
            call: &call_text,
        }),
        next_commands: r.next_commands.to_vec(),
    }
}

/// Returns what a call of `start` answers: the first step from the stage's
/// initial step on whose guard passes, or the stage's refusal (ADR-10). The
/// call is held against no run, because a `start` begins the stage's steps
/// again each time.
///
/// `cx` is the context of the call, whose run state is what
/// `run_state_for_call` returned for it.
///
/// Panics as `first_step_passing_guard` does, and as `check_step_name` does
/// for the step that it answers.
pub fn answer_start<S: StageDefinition>(cx: &StepContext) -> Result<S::Step, Refusal<S>> {
    // A refusal is no step, so no guard skips it and no step name is checked.
    let s = first_step_passing_guard::<S>(S::initial_step(cx)?, cx);
    check_step_name::<S>(s);
    // The refusal of a step that is not built comes last, so that every way to
    // a step passes it.
    refuse_not_built(s, None)?;
    Ok(s)
}

/// Returns which way a call of step `s` takes in its run, or the stage's
/// refusal (ADR-10).
///
/// `r` is the step that the run is at with its commands, the call that led
/// there and the commands to itself that it printed.
/// `call` holds the call's options as `parse_call_options` returned them.
pub fn answer_step<S: StageDefinition>(
    r: CurrentStep<'_, S>,
    s: S::Step,
    call: &RunState,
) -> Result<StepCallKind, Refusal<S>> {
    // We first find out how the call fits the run, and then give the answer for
    // that case.
    //
    // 1. We look for the call among the commands to itself that the step printed
    //    and that the run offers no more. Then we compare it with the last call,
    //    and then we take the command of the run that it matches, if any. The
    //    last call comes before the commands, because a review can lead to the
    //    next review, and a call whose answer was lost would else count as a
    //    second review.
    // 2. We answer by the first case that applies: the way that step 1 found,
    //    or a call that prints the run's own step again. We refuse any other
    //    call, also one of the run's own step, so that a session never believes
    //    that a value counted which katai dropped.
    // 3. We refuse the answer where its step is not built. This comes last, so
    //    that a call that the run does not offer gets that reason, and so that
    //    every way to a step passes it.

    // 1. compare with the recorded calls and the commands
    let t = CallTarget::Step(s);
    let sent = build_recorded_call(t, call);
    // Where `next_commands` came from `step_content`,
    // `check_commands_unambiguous` lets at most one command to a target match a
    // call, so the first match is the only one.
    let offered = r
        .next_commands
        .iter()
        .find(|c| c.target == t && call_matches(c, &sent.options));
    // The first case comes before the comparison with the last call. Where a
    // session ran the command to itself before the setting was recorded, the
    // step asked for the setting again, and that command is now the last call
    // too. Run once more, it still has to get the step's own text.
    let taken = if offered.is_none() && r.commands_to_itself.contains(&sent) {
        Some(StepCallKind::Resumption)
    } else if sent == *r.last_call {
        Some(StepCallKind::Repeat)
    } else {
        offered.map(|c| StepCallKind::Transition { label: c.label })
    };

    // 2. answer the call
    let call_kind = match taken {
        Some(call_kind) => call_kind,
        // The commands come before this case. A `start` can print a step
        // that leads to itself, and the first call of that command then
        // takes the transition, although it has the options of the `start`.
        None if repeats_current_step(&r, &sent) => StepCallKind::Repeat,
        None => return Err(refuse_not_offered(&r, &sent)),
    };

    // 3. refuse a step that is not built
    refuse_not_built(s, Some(r))?;
    Ok(call_kind)
}

/// Returns the refusal of a call of step `s` that no run holds where `s` is
/// not built. Nothing else refuses such a call, because no run says which step
/// is current. It is a call of a stage that keeps no run, as the codebase
/// analysis (ADR-10).
pub fn answer_step_without_run<S: StageDefinition>(s: S::Step) -> Result<(), Refusal<S>> {
    refuse_not_built(s, None)
}

/// Returns the step `handover` of `S`.
///
/// # Panics
///
/// Panics where `S` names none, which is a defect of a stage that has a
/// transition to the next stage.
fn handover_step<S: StageDefinition>() -> S::Step {
    S::HANDOVER_STEP.unwrap_or_else(|| {
        panic!(
            "the stage `{}` has a transition to the next stage and names no step `handover`",
            S::NAME
        )
    })
}

/// Returns the command of transition `t` for the context, or `None` where
/// its values leave it out.
/// Panics where `t` leads to the next stage and the stage names no step
/// `handover`, where the stage's list of steps lacks the destination's step or
/// no step from it on has a guard that passes, where the step that the command
/// leads to is named `start`, and where the command shows an option that the
/// target does not accept.
fn next_command<S: StageDefinition>(
    t: &StepTransition<S>,
    cx: &StepContext,
) -> Option<NextCommand<S>> {
    // We get the values of the transition first, because the target and the
    // options of the command both depend on them.
    //
    // 1. We ask the transition for its values.
    // 2. We lay those values over the run state, so that the destination and
    //    the guards see them, such as the work item that the transition is
    //    for.
    // 3. We find the target: `start`, or the first step from the
    //    destination's step on whose guard passes. For the next stage, the
    //    destination's step is the stage's own `handover`. A step named
    //    `start` there is a defect, because no call can name it.
    // 4. We fill the options of the command.

    // 1. ask for the values
    let values = (t.values)(cx)?;

    // 2. lay the values over the run state
    let state = cx.state.clone().with_call(values.clone());
    let next = StepContext {
        repo_state: cx.repo_state,
        settings: cx.settings,
        state: &state,
        capabilities: cx.capabilities,
        subagent_wait_method: cx.subagent_wait_method,
        work_unit: cx.work_unit,
        deferred_start: cx.deferred_start,
    };

    // 3. find the target
    let enabled_from = |s| CallTarget::Step(first_step_passing_guard::<S>(s, &next));
    let target = match t.to {
        Destination::Start => CallTarget::Start,
        Destination::Fixed(s) => enabled_from(s),
        Destination::Computed(to) => enabled_from(to(&next)),
        // `handover` has no guard, but `first_step_passing_guard` also panics
        // where the stage's list of steps lacks it.
        Destination::NextStage => enabled_from(handover_step::<S>()),
    };
    if let CallTarget::Step(s) = target {
        check_step_name::<S>(s);
    }

    // 4. fill the options
    let options = fill_options(t, params_of(target), &values);
    Some(NextCommand {
        label: t.label,
        target,
        options,
    })
}

/// The command that leads from a step of `setup` back to the stage that was
/// started. It is a call of another stage and so no `NextCommand`. No call of
/// this run is held against it.
#[derive(Clone, Debug, PartialEq)]
pub struct DeferredStartCommand {
    pub label: &'static str,
    pub start: DeferredStart,
}

/// What the step engine answers for a step: its title, its finished texts in
/// the order in which a session reads them, and the command of each
/// transition that the run offers, in the order of the definition's
/// transitions. The command back to a deferred start stands apart from the
/// commands of the run.
#[derive(Debug, PartialEq)]
pub struct StepContent<S: StageDefinition> {
    pub title: &'static str,
    pub texts: Vec<String>,
    pub next_commands: Vec<NextCommand<S>>,
    pub deferred_start_command: Option<DeferredStartCommand>,
}

impl<S: StageDefinition> StepContent<S> {
    /// Says whether the step prints any command. The command back to a deferred
    /// start counts, because the stage that was started goes on after `setup`,
    /// so a step with that command alone is not the end of the unit's work
    /// (ADR-26).
    pub fn has_command(&self) -> bool {
        !self.next_commands.is_empty() || self.deferred_start_command.is_some()
    }
}

/// Returns the content of step `s` for the context: its title, its own texts
/// and after them those of its shared rules, and the command of each
/// transition that the run offers. A step that is not built has no text, and
/// the commands of its transitions.
///
/// Panics as `next_command` does for a transition that the run offers, and
/// where two of the step's commands lead to one target and one call can
/// match both. A transition that the run does not offer is not checked.
///
/// A text can also panic where the run state lacks a value that the text
/// names. The caller passes a state that has each value which the step
/// requires: what a call of `s` sees after `parse_call_options` checked it, or
/// the recorded run state where the run is at `s`.
pub fn step_content<S: StageDefinition>(s: S::Step, cx: &StepContext) -> StepContent<S> {
    let definition = S::step_definition(s);
    // A transition whose values leave it out gives no command.
    let next_commands: Vec<_> = definition
        .transitions
        .iter()
        .filter_map(|t| next_command(t, cx))
        .collect();
    check_commands_unambiguous(s, &next_commands);
    let deferred_start_command = definition
        .deferred_start
        .as_ref()
        .filter(|t| (t.is_offered)(cx))
        .zip(cx.deferred_start)
        .map(|(t, start)| DeferredStartCommand {
            label: t.label,
            start: start.clone(),
        });
    let texts = match definition.texts {
        StepTexts::Built { own, shared_rules } => own(cx)
            .into_iter()
            .chain(shared_rules.iter().map(|r| r.text()))
            .collect(),
        // No call prints this content, because `refuse_not_built` refuses each
        // call that leads to such a step. Its commands are read all the same. A
        // run that a prepared log put at the step goes on by them (ADR-10), and
        // a refusal or an error of a call there lists them.
        StepTexts::NotBuilt => Vec::new(),
    };
    StepContent {
        title: definition.title,
        texts,
        next_commands,
        deferred_start_command,
    }
}

/// Returns the run state that a call of target `t` sees. For a step it is
/// the `recorded` run state, which is what the run kept after its last step,
/// with the state of `call` laid over it. For `start` it is the state of
/// `call` alone. The stage then adds what it derives from that state and
/// from `repo_state`, the state of the call or of the run.
pub fn run_state_for_call<S: StageDefinition>(
    t: CallTarget<S>,
    repo_state: Option<&RepositoryState>,
    recorded: RunState,
    call: RunState,
) -> RunState {
    let seen = match t {
        // The recorded state is dropped, so that a stale work item or stale
        // choices cannot steer the initial step and its skips. What still
        // holds comes back only through the stage's derivation.
        CallTarget::Start => call,
        CallTarget::Step(_) => recorded.with_call(call),
    };
    S::derive_state(t, repo_state, seen)
}
