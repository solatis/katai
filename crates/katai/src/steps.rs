//! The step engine, and the types by which a stage declares its definition
//! (ADR-10). A stage's definition is a state machine, and the step engine is
//! the code that reads it and answers a call.
//! A run is the calls that a session makes of the steps of one stage, from a
//! call of `start` on.
//! A stage names its steps as one enum and declares each option that a
//! session reports as a typed key. For each step it gives the step's texts,
//! its transitions and a guard. Each text is filled in from a template of its
//! own. A transition is a way the step can end, and has the command that the
//! session runs next. A run skips the step where its guard fails.
//! A call names a step, or `start`, which starts a run. A call whose step
//! and options parse answers with a step or with a refusal, the reason why
//! the stage says no to it, and any other call fails with a `CallError`. A
//! call of `start` answers with the step that a run starts at, which the
//! stage computes.
//! The step engine answers which texts a step has and which commands end it,
//! for the run state and the capabilities of the calling session. The module
//! `format` writes such an answer as the text that a session reads.
//! A run keeps each value under the name of its key, in a map of the same
//! form, `RunState`, whatever its stage. The module `typed_key` says what a
//! key is.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use askama::Template;

use crate::adapter::Capabilities;
use crate::event::{BriefStatus, LessonsStatus, StepCall, StepInvoked, WorkItems};
use crate::slug::Slug;
use crate::stage_settings::{SettingDefinition, describe_expected_value, repository_setting_keys};
use crate::state::WorkUnit;
use crate::typed_key::{
    DynValue, KeyLookupError, TextSerializable, TypedKey, UntypedKey, find_keys_by_name,
};
use crate::word_enum::WordEnum;
use crate::workflow::WorkflowStage;

pub mod format;
pub mod test_stage;
#[cfg(test)]
pub(crate) mod tests;

// The run state and its keys

/// A value of the run state whose text has no comma, such as a slug or a
/// listed word. `PerWorkItem` joins the texts of its values with commas and
/// splits them there again. A text may contain `=`, because each pair splits
/// at its first `=` and a slug has none.
pub trait Token: TextSerializable {}

impl Token for Slug {}

/// A value of the run state that keeps one value per work item, under the
/// slug of the work item. Its text is `<slug>=<value>` per work item, joined
/// by commas, as `a=first,b=second`, and the empty text has no work item.
/// The type lives in the step engine, because the build and the merge both
/// keep such values, and no stage defines it for itself (ADR-10).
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

impl<T: Token> TextSerializable for PerWorkItem<T> {
    fn parse(text: &str) -> Option<Self> {
        let mut values = BTreeMap::new();
        if text.is_empty() {
            return Some(Self(values));
        }
        // A pair that does not split at `=`, or whose slug or value does not
        // parse, refuses the whole text.
        for pair in text.split(',') {
            let (i, v) = pair.split_once('=')?;
            // A second value of one work item would replace the first
            // without a word, so the text is refused instead.
            if values.insert(Slug::parse(i)?, T::parse(v)?).is_some() {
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
/// once `parse_call` has checked them, and a transition's values are partial
/// run states of this type. With `with_call`, the step engine lays a
/// transition's values and the options of a call of a step over the run's
/// state. The options of a call of `start` begin the state of a new run, and
/// the stage adds to them what it derives.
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
pub enum Need {
    Required,
    Optional,
}

/// One option that a call of a step, or of `start`, accepts.
pub struct Parameter {
    pub key: &'static UntypedKey<StateScope>,
    pub need: Need,
}

/// Who fills an option that a transition's command shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The transition fills the option from its values, which its function
    /// `values` returns. A command whose transition has no value for the
    /// option leaves it out, as a command that reports no approved work
    /// item.
    Transition,
    /// The agent fills the option in, and the need says whether this command
    /// requires it. For example, the transition after a question requires
    /// the answer, while the step that it leads to also accepts a call
    /// without the answer where no question was asked.
    Agent(Need),
}

/// One option that a transition's command shows, and who fills it.
pub struct CommandOption {
    pub key: &'static UntypedKey<StateScope>,
    pub source: Source,
}

/// Why what a session's call sent is wrong. The step engine finds every case but
/// `MissingWorkUnit`, which the running logs find. Each case carries the name
/// that caused it, or the stage where the unit is missing, and the value where
/// the call sent one.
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
    /// The value is no value of the key's type. `choices` holds the words
    /// that a session may send, and is empty for a type without listed
    /// words.
    InvalidValue {
        option: &'static str,
        value: String,
        choices: Vec<&'static str>,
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

/// A defect of a stage's definition, which the step engine finds while it
/// answers a call or reads a recorded run state back. The engine then
/// panics with it through
/// `panic_with_defect` (ADR-10).
#[derive(Debug)]
pub enum StageDefect {
    /// No step from `from` to the end of the stage's steps has a guard that
    /// the run passes.
    NoEnabledStep {
        stage: &'static str,
        from: &'static str,
    },
    /// A destination or the initial step names a step that the stage's list
    /// of steps lacks.
    UnlistedStep {
        stage: &'static str,
        step: &'static str,
    },
    /// A transition's command shows an option that its target does not
    /// accept. The target is `start`, or the step that the transition leads
    /// to once the steps whose guard fails are skipped. This also holds for
    /// a destination that computes the step from the run.
    OptionNotAccepted {
        stage: &'static str,
        transition: &'static str,
        option: &'static str,
    },
    /// Two transitions of `step` lead to one target, `start` or the step
    /// reached after the skipped steps. One call can match the commands of
    /// both by the rule of `call_matches`, so a call cannot tell which one
    /// the session took. `first` and `second` are their labels.
    ConflictingTransitions {
        stage: &'static str,
        step: &'static str,
        first: &'static str,
        second: &'static str,
    },
    /// A step is named `start`, which a call names as the start of a run,
    /// so no call can name the step.
    ReservedStepName { stage: &'static str },
    /// Two keys of the stage's `STATE_KEYS` have one name. A run keeps each
    /// value under its key's name, so a value of the second key would be
    /// read as a value of the first.
    DuplicateKeyName {
        stage: &'static str,
        name: &'static str,
    },
    /// A step asks for a missing setting that no repository may give, such as
    /// a model. The answer to a missing setting is kept for the repository.
    /// This case names no stage, because `format_missing_setting` gets only the
    /// setting.
    NotARepositorySetting { setting: &'static str },
}

impl fmt::Display for StageDefect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEnabledStep { stage, from } => write!(
                f,
                "no step of the stage `{stage}` from `{from}` on has a guard that the run passes"
            ),
            Self::UnlistedStep { stage, step } => write!(
                f,
                "the stage `{stage}` leads to the step `{step}`, which its list of steps lacks"
            ),
            Self::OptionNotAccepted {
                stage,
                transition,
                option,
            } => write!(
                f,
                "the transition `{transition}` of the stage `{stage}` shows `--{option}`, which its target does not accept"
            ),
            Self::ConflictingTransitions {
                stage,
                step,
                first,
                second,
            } => write!(
                f,
                "the transitions `{first}` and `{second}` of the step `{step}` of the stage `{stage}` lead to one target, and one call can match the commands of both"
            ),
            Self::ReservedStepName { stage } => write!(
                f,
                "the stage `{stage}` has a step named `start`, which a call names as the start of a run"
            ),
            Self::DuplicateKeyName { stage, name } => write!(
                f,
                "two keys of the run state of the stage `{stage}` are named `{name}`"
            ),
            Self::NotARepositorySetting { setting } => write!(
                f,
                "a step asks for the setting `{setting}`, which no repository may give"
            ),
        }
    }
}

// A stage's definition

/// What a step changed about its unit, each `None` where it changed nothing. A
/// `StepInvoked` event holds the same three.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkUnitUpdate {
    pub work_items: Option<WorkItems>,
    pub brief_status: Option<BriefStatus>,
    pub lessons_status: Option<LessonsStatus>,
}

/// The definition of one stage (ADR-10). It holds the steps and their order, the
/// options of `start`, the keys of the run state and the settings that the stage
/// reads. Its functions choose the step that a run starts at, derive values of
/// the run state, and say what a step changes about the unit.
/// `RepoState` is what the stage read from the repository for a call, such
/// as the work items of a unit. It is the stage's own type, so the step
/// engine requires no repository. Only `derive_work_unit_update` is given a
/// unit, and the step engine never calls it, so a stage that runs without a
/// unit keeps its default.
pub trait StageDefinition: Sized + 'static {
    // Both types cross threads, because the server serves a call of a stage
    // in a task of its own.
    type Step: Copy + Eq + fmt::Debug + Send + Sync + 'static;
    type RepoState: Send + Sync + 'static;

    /// The stage's name, as `katai step <stage>` carries it.
    const NAME: &'static str;

    /// Every step, in the order that a run passes them. A run passes a
    /// skipped step on to the next one in this order. Rust gives no list of
    /// an enum's values, so a step that this list lacks is found only where
    /// a destination or the initial step leads to it, and the step engine
    /// then panics with `StageDefect::UnlistedStep`.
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
    /// with which `parse_run_state` panics.
    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>];

    /// The settings that the stage reads, also those that a step of it asks
    /// for. A step looks up no other setting, because the check of `start`
    /// for a missing setting is to cover only these (ADR-19). `start` has no
    /// such check yet, and no code finds a lookup of another setting, so the
    /// author of a stage has to keep to the list.
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>];

    /// Returns the definition of step `s`.
    fn definition(s: Self::Step) -> StepDefinition<Self>;

    /// Returns the stage's own part of the frame, the introduction to a run.
    /// It is printed below the part that every stage shares.
    fn frame() -> String;

    /// Returns the step that a run starts at, before the steps whose guard
    /// fails are skipped, or the stage's refusal where it cannot run for
    /// what it read.
    fn initial(cx: &Context<Self>) -> Result<Self::Step, Refusal<Self>>;

    /// Returns `state` with the values that the stage derives for a call of
    /// `t` from `state` and from what the stage read. `state` is what the
    /// call sees before the stage adds to it: the run's state with the
    /// call's options laid over it, or the call's options alone for `start`.
    /// A stage derives, for example, the values per work item again from the
    /// unit's files that it read, at a `start` that picks a run up.
    fn derive_state(t: Target<Self>, repo: &Self::RepoState, state: RunState) -> RunState;

    /// Returns what the call that `cx` describes changes about the unit `u` by
    /// reaching step `s`. A stage that changes the work items changes the list in
    /// `u`, because the list that the caller read can be older. The program calls
    /// this once for each step that it records, and not for a repeat. A stage
    /// whose steps change nothing about a unit keeps this default (ADR-26).
    fn derive_work_unit_update(
        _s: Self::Step,
        _u: &WorkUnit,
        _cx: &Context<Self>,
    ) -> WorkUnitUpdate {
        WorkUnitUpdate::default()
    }
}

/// What `answer_call`, `content` and the other functions of the step engine
/// read of a run: what the stage read from the repository, the run state, the
/// capabilities of the calling session, which decide the texts that a step
/// has, and the stage that the unit waits for.
pub struct Context<'a, S: StageDefinition> {
    pub repo: &'a S::RepoState,
    pub state: &'a RunState,
    pub capabilities: &'a Capabilities,
    /// The stage that the unit waits for, which a refusal names. `None` where
    /// the call has no unit yet, or the unit waits for no stage.
    pub current_stage: Option<WorkflowStage>,
}

/// Where a transition leads.
pub enum Destination<S: StageDefinition> {
    /// Always to this step.
    Fixed(S::Step),
    /// To the step that the function gives for the context, such as the
    /// step that the run showed last.
    Computed(fn(&Context<S>) -> S::Step),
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
    pub options: &'static [CommandOption],
    pub values: fn(&Context<S>) -> Option<RunState>,
}

/// A set of rules that stages share. A step lists the sets that it needs in
/// its definition, and the step engine adds their texts below the step's
/// own (ADR-27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedRules {
    /// The rules for asking the owner. A step that asks also lists
    /// `OwnerMessage`, because a question is a message to the owner. The code
    /// does not check that, so the review of the stage does (ADR-27).
    Asking,
    /// The rules for any message to the owner, such as a report.
    OwnerMessage,
}

/// Holds the texts of a step, its own and those of the shared rules that it
/// needs, or says that katai does not have the step yet.
pub enum StepTexts<S: StageDefinition> {
    Built {
        /// Returns the step's own texts for a run, in the order in which a
        /// session reads them, with their values filled in.
        own: fn(&Context<S>) -> Vec<String>,
        /// The shared rules that the step needs, whose texts stand below its
        /// own in this order. The list is empty where the step needs none, so
        /// that whoever writes a step decides it.
        shared_rules: &'static [SharedRules],
    },
    /// The step has its name, its title, its options and its guard, so that a
    /// transition can lead to it. Its list of transitions is empty, because a
    /// call that leads to the step is refused and no run is ever at it.
    NotBuilt,
}

/// One step of a stage: its name as a command line and the log carry it,
/// its title, the options that a call of it accepts, its texts, its
/// transitions, and its guard, which is `None` for a step that a run never
/// skips (ADR-10).
pub struct StepDefinition<S: StageDefinition> {
    pub name: &'static str,
    pub title: &'static str,
    pub params: &'static [Parameter],
    pub texts: StepTexts<S>,
    pub transitions: Vec<StepTransition<S>>,
    pub guard: Option<fn(&Context<S>) -> bool>,
}

/// Where a call leads: a step of the stage, or `start`, which starts a run.
pub enum Target<S: StageDefinition> {
    Step(S::Step),
    Start,
}

// A derive would require the stage type `S` itself to be `Clone`, `Debug`
// and `PartialEq`, and `StageDefinition` does not ask for them, so these
// impls bound only `S::Step`.
impl<S: StageDefinition> Clone for Target<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: StageDefinition> Copy for Target<S> {}

impl<S: StageDefinition> fmt::Debug for Target<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Step(s) => f.debug_tuple("Step").field(s).finish(),
            Self::Start => f.write_str("Start"),
        }
    }
}

impl<S: StageDefinition> PartialEq for Target<S> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Step(a), Self::Step(b)) => a == b,
            (Self::Start, Self::Start) => true,
            _ => false,
        }
    }
}

impl<S: StageDefinition> Eq for Target<S> {}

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

/// The rules for asking the owner.
#[derive(Template)]
#[template(path = "shared/rules/asking.md")]
struct AskingRulesTemplate;

/// The rules for a message to the owner.
#[derive(Template)]
#[template(path = "shared/rules/owner-message.md")]
struct OwnerMessageRulesTemplate;

impl SharedRules {
    /// Returns the text of the set.
    fn text(self) -> String {
        match self {
            Self::Asking => render_text(&AskingRulesTemplate),
            Self::OwnerMessage => render_text(&OwnerMessageRulesTemplate),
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

/// Returns the text with which a step asks the owner for the setting `s`, which
/// a repository may give, and keeps the answer for the repository (ADR-19). A
/// step that prints it lists both sets of shared rules, because it asks the
/// owner.
///
/// # Panics
///
/// Panics with `StageDefect::NotARepositorySetting` where a repository may not
/// give `s`, because the printed command would be refused.
pub fn format_missing_setting(s: &UntypedKey<SettingDefinition>) -> String {
    // `katai settings set` accepts the names of this same list, so the check
    // and the command agree on which setting is refused.
    if !repository_setting_keys().any(|k| k.name == s.name) {
        panic_with_defect(&StageDefect::NotARepositorySetting { setting: s.name });
    }
    render_text(&MissingSettingTemplate {
        setting: s.name,
        expected_value: &describe_expected_value(s),
    })
}

/// The reason why a stage says no to a call, which the call gets in place
/// of a step (ADR-10).
/// A refusal is no step and has no step definition. It has one text and the
/// commands with which the session can go on.
pub struct Refusal<S: StageDefinition> {
    /// The finished text, which gives the reason.
    pub text: String,
    /// The commands with which the session can go on. The text does not list
    /// them.
    pub next: Vec<NextCommand<S>>,
}

// `Debug` and `PartialEq` of `Refusal` are written by hand for the reason
// that the impls of `Target` give.
impl<S: StageDefinition> fmt::Debug for Refusal<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Refusal")
            .field("text", &self.text)
            .field("next", &self.next)
            .finish()
    }
}

impl<S: StageDefinition> PartialEq for Refusal<S> {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text && self.next == other.next
    }
}

/// The text of the refusal of a call that the run's step does not offer,
/// which every stage shares.
/// `current_step` is the step that the run is at. `call` is the step that
/// the call names, which is never `start`, and after it each option of the
/// call that this step accepts, in the order of the names and with its value
/// quoted for a shell, as `show --work-item b`.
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

/// The text of the refusal of a `start` in the unit of `setup` typed alone,
/// which every stage shares.
#[derive(Template)]
#[template(path = "shared/refusals/setup-work-unit.md")]
pub struct SetupWorkUnitTemplate {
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

/// The sentence of a stage's refusal at `start` that names the stage which
/// the unit waits for.
#[derive(Template)]
#[template(path = "shared/refusals/current-stage.md")]
struct CurrentStageTemplate<'a> {
    current_stage: &'a str,
}

/// Returns the sentence of a refusal at `start` that names the stage which the
/// unit waits for, or `None` where it waits for none. A stage puts it below
/// its own reason, so no text of a stage names another stage (ADR-10).
pub fn format_current_stage<S: StageDefinition>(cx: &Context<S>) -> Option<String> {
    cx.current_stage.map(|s| {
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
        .find(|s| S::definition(*s).name == name)
}

/// Returns the target that a call names by `name`: `start`, or a step of
/// `S`. Fails with `CallError::UnknownStep` for any other name.
/// Whether the run allows the target is `answer_call`'s answer.
pub fn parse_target<S: StageDefinition>(name: &str) -> Result<Target<S>, CallError> {
    if name == START {
        return Ok(Target::Start);
    }
    step_named::<S>(name)
        .map(Target::Step)
        .ok_or_else(|| CallError::UnknownStep {
            stage: S::NAME,
            name: name.to_owned(),
        })
}

/// Returns the name of target `t`, as a command line carries it.
fn target_name<S: StageDefinition>(t: Target<S>) -> &'static str {
    match t {
        Target::Step(s) => S::definition(s).name,
        Target::Start => START,
    }
}

/// Returns the options that a call of target `t` accepts.
fn params_of<S: StageDefinition>(t: Target<S>) -> &'static [Parameter] {
    match t {
        Target::Step(s) => S::definition(s).params,
        Target::Start => S::START_PARAMS,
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
        .find(|p| p.need == Need::Required && !is_given(p.key.name))
        .map(|p| p.key.name)
}

/// Checks the options of a call of target `t` against the keys that `t`
/// accepts, and returns the call's run state. Each option is a name, as
/// `work-item`, and the text of its value.
/// Fails with the `CallError` of the first option that `t` does not accept,
/// that comes twice or whose value does not parse, and then with the first
/// option that `t` requires and the call left out.
pub fn parse_call<S: StageDefinition>(
    t: Target<S>,
    options: &[(String, String)],
) -> Result<RunState, CallError> {
    // The call's options are checked one by one against what `t` accepts,
    // and the run state is complete only when every required option is
    // there.
    //
    // 1. We parse each option of the call through the key that `t` accepts
    //    under its name.
    // 2. We refuse the call where an option that `t` requires is missing,
    //    which only the whole call shows.
    let params = params_of(t);
    let mut state = RunState::default();

    // 1. parse each option
    let keys: Vec<_> = params.iter().map(|p| p.key).collect();
    for found in find_keys_by_name(&keys, options) {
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
            choices: (key.choices)(),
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

/// Panics with the sentence of defect `e`. A defect of a stage's
/// definition is a fault of katai's code, which no session can mend, so no
/// caller handles it (ADR-10).
fn panic_with_defect(e: &StageDefect) -> ! {
    panic!("{e}")
}

/// Panics with `DuplicateKeyName` where two keys of `S::STATE_KEYS` have
/// one name.
fn check_key_names<S: StageDefinition>() {
    let mut names = BTreeSet::new();
    for k in S::STATE_KEYS {
        if !names.insert(k.name) {
            panic_with_defect(&StageDefect::DuplicateKeyName {
                stage: S::NAME,
                name: k.name,
            });
        }
    }
}

/// Reads the recorded values of a run of stage `S` back into a run state.
/// `run_values` holds the texts of the values of run scope by the name of
/// each key, and `step_values` those of step scope, as a `StepInvoked`
/// event holds them.
/// Fails with `UnknownKey` for a name that no key of `S::STATE_KEYS` has,
/// with `InvalidValue` for a text that is no value of its key's type, and
/// with `WrongScope` for a value in the map of the scope that its key does
/// not have.
///
/// # Panics
///
/// Panics with `DuplicateKeyName` where two keys of `S::STATE_KEYS` have
/// one name.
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

/// Reads the step of stage `S` that the event `e` recorded back, and returns it
/// with the run state that it was printed with. That state has the values of
/// both scopes. Fails with `UnknownStep` for a step that `S` lacks, with
/// `MissingOption` where the recorded call of the step lacks an option that the
/// step requires, and with `RecordedValue` as `parse_run_state` fails.
///
/// # Panics
///
/// Panics as `parse_run_state` does.
pub fn parse_recorded_step<S: StageDefinition>(
    e: &StepInvoked,
) -> Result<(S::Step, RunState), RecordedStepError> {
    let step = step_named::<S>(&e.step).ok_or_else(|| RecordedStepError::UnknownStep {
        stage: S::NAME,
        name: e.step.clone(),
    })?;
    // The text of a step can rely on each option that the step requires, and
    // would panic without it. A `start` carries none of these options, so
    // nothing is required of it.
    let params = S::definition(step).params;
    let missing = find_missing_option(params, |name| e.call.options.contains_key(name));
    if let Some(option) = missing.filter(|_| e.call.target != START) {
        return Err(RecordedStepError::MissingOption {
            stage: S::NAME,
            step: e.step.clone(),
            option,
        });
    }
    let state = parse_run_state::<S>(&e.run_values, &e.step_values)
        .map_err(RecordedStepError::RecordedValue)?;
    Ok((step, state))
}

/// Returns step `s` where its guard passes for the context, and else the
/// first step after it, in the order of `S::STEPS`, whose guard passes. A
/// step without a guard always passes.
/// Panics with `UnlistedStep` where `S::STEPS` lacks `s`, and with
/// `NoEnabledStep` where no step from `s` on passes.
fn first_enabled<S: StageDefinition>(s: S::Step, cx: &Context<S>) -> S::Step {
    let Some(at) = S::STEPS.iter().position(|x| *x == s) else {
        panic_with_defect(&StageDefect::UnlistedStep {
            stage: S::NAME,
            step: S::definition(s).name,
        })
    };
    S::STEPS[at..]
        .iter()
        .copied()
        .find(|x| S::definition(*x).guard.is_none_or(|guard| guard(cx)))
        .unwrap_or_else(|| {
            panic_with_defect(&StageDefect::NoEnabledStep {
                stage: S::NAME,
                from: S::definition(s).name,
            })
        })
}

/// Panics with `ReservedStepName` where step `s` is named `start`, because
/// a call of `start` starts a run, so no call can reach the step.
/// The engine checks only the steps that it reaches: the step that `start`
/// answers and the target of each command that `content` builds, so a step
/// named `start` that nothing leads to is not found.
fn check_name<S: StageDefinition>(s: S::Step) {
    if S::definition(s).name == START {
        panic_with_defect(&StageDefect::ReservedStepName { stage: S::NAME });
    }
}

/// The value of one option of a transition's command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionValue {
    /// The transition's value, which the agent copies into its call.
    Filled(String),
    /// The agent fills the value in where the need is `Required`, and may
    /// where it is `Optional`.
    Unfilled(Need),
}

/// One option of a transition's command: its name, its value, and the words
/// that the agent picks from, which are empty for a type without listed
/// words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextOption {
    pub name: &'static str,
    pub value: OptionValue,
    pub choices: Vec<&'static str>,
}

/// Returns the options of the command of transition `t`: each `Transition`
/// option that `t` shows and has a value for, with that value, and each
/// `Agent` option that it shows, with the need that the transition declares.
/// `params` are the options that the command's target accepts, and `values`
/// is the run state that the transition's `values` returned.
/// Panics with `OptionNotAccepted` for an option that `params` lack.
fn fill_options<S: StageDefinition>(
    t: &StepTransition<S>,
    params: &[Parameter],
    values: &RunState,
) -> Vec<NextOption> {
    let mut options = Vec::new();
    // Only the options that the command shows are checked. A command that
    // leaves out an option its target requires fails at the next call, in
    // `parse_call`.
    for command_option in t.options {
        if !params.iter().any(|p| p.key.name == command_option.key.name) {
            panic_with_defect(&StageDefect::OptionNotAccepted {
                stage: S::NAME,
                transition: t.label,
                option: command_option.key.name,
            });
        }
        let value = match command_option.source {
            Source::Agent(need) => OptionValue::Unfilled(need),
            // Only the transition's values fill the option. A value that an
            // earlier call left in the run stays out, because a call of a
            // step sees it in the run and `start` drops it.
            Source::Transition => match values.text_of(command_option.key.name) {
                Some(text) => OptionValue::Filled(text),
                // An option that the transition's values hold nothing for is
                // left out, so the agent never fills a value that only the
                // run knows.
                None => continue,
            },
        };
        options.push(NextOption {
            name: command_option.key.name,
            value,
            choices: (command_option.key.choices)(),
        });
    }
    options
}

/// The command of one transition that the run offers: its label, the step
/// that it leads to after the skipped steps, or `start`, and its options.
pub struct NextCommand<S: StageDefinition> {
    pub label: &'static str,
    pub target: Target<S>,
    pub options: Vec<NextOption>,
}

// `Clone`, `Debug` and `PartialEq` of `NextCommand`, and the impls of
// `StepContent`, are written by hand for the reason that the impls of
// `Target` give.
impl<S: StageDefinition> Clone for NextCommand<S> {
    fn clone(&self) -> Self {
        Self {
            label: self.label,
            target: self.target,
            options: self.options.clone(),
        }
    }
}

impl<S: StageDefinition> fmt::Debug for NextCommand<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NextCommand")
            .field("label", &self.label)
            .field("target", &self.target)
            .field("options", &self.options)
            .finish()
    }
}

impl<S: StageDefinition> PartialEq for NextCommand<S> {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && self.target == other.target && self.options == other.options
    }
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
fn unfilled_options<S: StageDefinition>(c: &NextCommand<S>) -> BTreeMap<&'static str, Need> {
    c.options
        .iter()
        .filter_map(|o| match &o.value {
            OptionValue::Filled(_) => None,
            OptionValue::Unfilled(need) => Some((o.name, *need)),
        })
        .collect()
}

/// Returns the call of target `t` in the form in which the event of a step
/// keeps it. `call` holds the call's options as `parse_call` returned them.
pub fn build_step_call<S: StageDefinition>(t: Target<S>, call: &RunState) -> StepCall {
    StepCall {
        target: target_name(t).to_owned(),
        options: call
            .0
            .iter()
            .map(|(name, (_, v))| ((*name).to_owned(), v.to_text()))
            .collect(),
    }
}

/// Returns each command of `next` that leads from step `s` to itself and leaves
/// no option to the agent, as the call that a session makes of it. `next` holds
/// the commands that `s` prints.
pub fn commands_to_itself<S: StageDefinition>(
    s: S::Step,
    next: &[NextCommand<S>],
) -> Vec<StepCall> {
    // A command that leaves an option to the agent stands for many calls, so no
    // single call can be kept for it.
    next.iter()
        .filter(|c| c.target == Target::Step(s) && unfilled_options(c).is_empty())
        .map(|c| StepCall {
            target: target_name(c.target).to_owned(),
            options: filled_options(c),
        })
        .collect()
}

/// Says whether a call whose options have the texts `texts` matches command
/// `c`. It does where the call, leaving out the options that `c` leaves to
/// the agent, holds exactly the options that `c` filled with the same texts,
/// and holds each option that `c` requires of the agent. A call that carries
/// an option that `c` neither fills nor leaves to the agent does not match.
/// It takes texts, not a `RunState`, so that `commands_conflict` can build
/// a candidate call from the texts of two commands without a value of a
/// key's type.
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
        && unfilled
            .iter()
            .all(|(name, need)| *need == Need::Optional || texts.contains_key(*name))
}

/// Says whether one call can match both `a` and `b`, two commands to the
/// same target, by the rule of `call_matches`.
fn commands_conflict<S: StageDefinition>(a: &NextCommand<S>, b: &NextCommand<S>) -> bool {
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
        for (name, need) in unfilled_options(c) {
            if need == Need::Required {
                call.entry(name.to_owned()).or_default();
            }
        }
    }
    call_matches(a, &call) && call_matches(b, &call)
}

/// Panics with `ConflictingTransitions` where two commands of step `s`
/// lead to one target and one call can match both.
/// `next` holds the commands in the order of the step's transitions.
fn check_distinct<S: StageDefinition>(s: S::Step, next: &[NextCommand<S>]) {
    // Each command meets each one after it, so the defect names the earlier
    // transition first.
    for (i, a) in next.iter().enumerate() {
        for b in &next[i + 1..] {
            if a.target == b.target && commands_conflict(a, b) {
                panic_with_defect(&StageDefect::ConflictingTransitions {
                    stage: S::NAME,
                    step: S::definition(s).name,
                    first: a.label,
                    second: b.label,
                });
            }
        }
    }
}

/// Which way a call that the stage did not refuse took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// The call named `start` and matched no command that leads there, as
    /// the first call of a run does.
    Start,
    /// The step that the run is at is printed again. The call is the last one
    /// again, names the run's step with the options of the `start` that led
    /// there, or is a command to itself that the event of the step keeps and that
    /// the run offers no more.
    Repeat,
    /// The call matched the command of the transition with this label.
    Transition { label: &'static str },
    /// The call named a step, and no run held it, as a call of the
    /// codebase analysis, which keeps no run.
    Stateless,
}

/// What a call answers where the stage does not refuse it: the step that
/// the call prints, and which way the call took.
pub struct Answer<S: StageDefinition> {
    pub step: S::Step,
    pub arrival: Arrival,
}

// `Debug` and `PartialEq` of `Answer` are written by hand for the reason that
// the impls of `Target` give.
impl<S: StageDefinition> fmt::Debug for Answer<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("step", &self.step)
            .field("arrival", &self.arrival)
            .finish()
    }
}

impl<S: StageDefinition> PartialEq for Answer<S> {
    fn eq(&self, other: &Self) -> bool {
        self.step == other.step && self.arrival == other.arrival
    }
}

/// The step that a run is at, with the commands that the run offers there,
/// which `answer_call` holds a call against. The caller passes as `next` the
/// commands that `content` returned for `step` and the recorded run state,
/// which is what the run kept after its last step, such as its work item.
/// The run state of a call of `start` is another one. It holds the options of
/// that call and what the stage derives from them, and it can lack the work
/// item, so `content` can panic when it gets that state for `step`.
pub struct CurrentStep<'a, S: StageDefinition> {
    pub step: S::Step,
    pub next: &'a [NextCommand<S>],
    /// The call that led to this step.
    pub last_call: &'a StepCall,
    /// The commands to itself that this step printed, as its event holds them.
    pub commands_to_itself: &'a [StepCall],
}

// `Clone` and `Copy` of `CurrentStep` are written by hand for the reason that
// the impls of `Target` give.
impl<S: StageDefinition> Clone for CurrentStep<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: StageDefinition> Copy for CurrentStep<'_, S> {}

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

/// Returns `answer`, or the refusal of its step where the step is not built.
fn refuse_not_built<S: StageDefinition>(answer: Answer<S>) -> Result<Answer<S>, Refusal<S>> {
    let definition = S::definition(answer.step);
    match definition.texts {
        StepTexts::Built { .. } => Ok(answer),
        StepTexts::NotBuilt => Err(Refusal {
            text: render_text(&StepNotBuiltTemplate {
                stage: S::NAME,
                step: definition.name,
            }),
            // The text is one line with no command below it (ADR-10). Where
            // the run offers the refused call, its commands would send the
            // session here again.
            next: Vec::new(),
        }),
    }
}

/// Says whether the call `sent`, which matches no command of the run, prints the
/// run's step `r` again. It does in two cases, and in neither does the call
/// disagree with the run (ADR-10):
///
/// - A `start` led to the step, and the call names the step with the options of
///   that `start`. A session can do so because the text of a `start` shows the
///   step and not the `start`.
/// - The step printed the call as a command to itself, and the run no longer
///   offers it. A step that asked for a missing setting prints such a command,
///   and offers it no more once the setting is recorded.
fn repeats_current_step<S: StageDefinition>(r: &CurrentStep<'_, S>, sent: &StepCall) -> bool {
    let of_the_start = StepCall {
        target: S::definition(r.step).name.to_owned(),
        options: r.last_call.options.clone(),
    };
    (r.last_call.target == START && *sent == of_the_start) || r.commands_to_itself.contains(sent)
}

/// Returns the refusal of the call `sent`, which the run's step `r` does not
/// offer, with the commands of the run.
fn refuse_not_offered<S: StageDefinition>(r: &CurrentStep<'_, S>, sent: &StepCall) -> Refusal<S> {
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
            current_step: S::definition(r.step).name,
            call: &call_text,
        }),
        next: r.next.to_vec(),
    }
}

/// Returns what a call of target `t` answers: a step with the way that the
/// call took, or the stage's refusal (ADR-10).
/// `current_step` is the step that the run is at with its commands and the
/// call that led there, or `None` where no run holds the call.
/// `call` holds the call's options as `parse_call` returned them.
/// `cx` is the context of the call, whose run state is what `call_state`
/// returned for it.
/// A call of `start` gets the stage's refusal, or the stage's initial step
/// or the first step after it whose guard passes. A call of a step gets
/// that step where there is no run. In a run it gets the step where it is the
/// run's last call again, where it holds the options of a command of the run
/// that leads to the step (`call_matches`), or where it prints the run's own
/// step again (`repeats_current_step`). Any other call in a run gets a refusal
/// with the text of `CallNotOfferedTemplate` and the commands of the run.
/// A call that leads to a step that is not built is refused, whichever way it
/// took, with the text of `StepNotBuiltTemplate` and no command.
/// Panics as `first_enabled` does, and as `check_name` does for the step
/// of `start`.
pub fn answer_call<S: StageDefinition>(
    current_step: Option<CurrentStep<'_, S>>,
    t: Target<S>,
    call: &RunState,
    cx: &Context<S>,
) -> Result<Answer<S>, Refusal<S>> {
    // The function compares the call with the last one and with the commands of
    // the run, answers by the target, and then refuses a step that katai does
    // not have yet.
    //
    // 1. We compare the call with the last one, and then find the command of
    //    the run that it matches, if any. The last call comes first, because a
    //    review can lead to the next review, and a call whose answer was lost
    //    would else count as a second review. A `start` is not compared with
    //    the last call, because it begins the stage's steps again each time.
    // 2. We answer `start` with the stage's initial step or its refusal.
    // 3. We answer a step by the first case that applies: the last call or a
    //    matching command, no run, or a call that prints the run's own step
    //    again. We refuse any other call, also one of the run's own step, so
    //    that a session never believes that a value counted which katai
    //    dropped.
    // 4. We refuse the answer where its step is not built. This comes last, so
    //    that a call that the run does not offer gets that reason, and so that
    //    every way to a step passes it.

    // 1. compare with the last call and the commands
    // Where `next` came from `content`, `check_distinct` lets at most one
    // command to a target match a call, so the first match is the only one.
    let sent = build_step_call(t, call);
    let taken = current_step.and_then(|r| {
        if t != Target::Start && sent == *r.last_call {
            return Some(Arrival::Repeat);
        }
        r.next
            .iter()
            .find(|c| c.target == t && call_matches(c, &sent.options))
            .map(|c| Arrival::Transition { label: c.label })
    });

    let answer = match t {
        // 2. answer start
        // `?` returns the stage's refusal as the answer. A refusal is no
        // step, so no guard skips it and no step name is checked.
        Target::Start => {
            let s = first_enabled(S::initial(cx)?, cx);
            check_name::<S>(s);
            Answer {
                step: s,
                arrival: taken.unwrap_or(Arrival::Start),
            }
        }
        // 3. answer a step
        Target::Step(s) => match (taken, current_step) {
            (Some(arrival), _) => Answer { step: s, arrival },
            (None, None) => Answer {
                step: s,
                arrival: Arrival::Stateless,
            },
            // The commands come before this case. A `start` can print a step
            // that leads to itself, and the first call of that command then
            // takes the transition, although it has the options of the `start`.
            (None, Some(r)) if repeats_current_step(&r, &sent) => Answer {
                step: s,
                arrival: Arrival::Repeat,
            },
            (None, Some(r)) => return Err(refuse_not_offered(&r, &sent)),
        },
    };

    // 4. refuse a step that is not built
    refuse_not_built(answer)
}

/// Returns the command of transition `t` for the context, or `None` where
/// its values leave it out.
/// Panics with `UnlistedStep` or `NoEnabledStep` for the destination's step,
/// with `ReservedStepName` for a step named `start`, and with
/// `OptionNotAccepted` for an option that the command shows and the target
/// does not accept.
fn next_command<S: StageDefinition>(
    t: &StepTransition<S>,
    cx: &Context<S>,
) -> Option<NextCommand<S>> {
    // A transition's command is found from its values: they decide where the
    // command leads and fill its options.
    //
    // 1. We ask the transition for its values, and leave the transition out
    //    where it gives none.
    // 2. We lay those values over the run state, so that the destination and
    //    the guards see them, such as the work item that the transition is
    //    for. The values are therefore computed before the destination is
    //    found.
    // 3. We find the target: `start`, or the first step from the
    //    destination's step on whose guard passes. A step named `start`
    //    there is a defect, because no call can name it.
    // 4. We give each option that the command shows the transition's value
    //    or the need that it declares, against the options that the target
    //    accepts.

    // 1. ask for the values
    let values = (t.values)(cx)?;

    // 2. lay the values over the run state
    let state = cx.state.clone().with_call(values.clone());
    let next = Context {
        repo: cx.repo,
        state: &state,
        capabilities: cx.capabilities,
        current_stage: cx.current_stage,
    };

    // 3. find the target
    let target = match t.to {
        Destination::Start => Target::Start,
        Destination::Fixed(s) => Target::Step(first_enabled(s, &next)),
        Destination::Computed(to) => Target::Step(first_enabled(to(&next), &next)),
    };
    if let Target::Step(s) = target {
        check_name::<S>(s);
    }

    // 4. fill the options
    let options = fill_options(t, params_of(target), &values);
    Some(NextCommand {
        label: t.label,
        target,
        options,
    })
}

/// What the step engine answers for a step: its title, its finished texts in
/// the order in which a session reads them, and the command of each
/// transition that the run offers, in the order of the definition's
/// transitions.
pub struct StepContent<S: StageDefinition> {
    pub title: &'static str,
    pub texts: Vec<String>,
    pub next: Vec<NextCommand<S>>,
}

impl<S: StageDefinition> fmt::Debug for StepContent<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepContent")
            .field("title", &self.title)
            .field("texts", &self.texts)
            .field("next", &self.next)
            .finish()
    }
}

impl<S: StageDefinition> PartialEq for StepContent<S> {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title && self.texts == other.texts && self.next == other.next
    }
}

/// Returns the content of step `s` for the context: its title, its own texts
/// and after them those of its shared rules, and the command of each
/// transition that the run offers. A step that is not built has no text and
/// no command here.
/// Checks each transition that the run offers, in order, and panics with the
/// first `StageDefect` that it finds. It then panics with
/// `ConflictingTransitions` where two of the step's commands cannot be told
/// apart. A transition that the run does not offer is not checked.
/// A text can also panic where the run state lacks a value that the text
/// names. The caller passes a state that has each value which the step
/// requires: what a call of `s` sees after `parse_call` checked it, or the
/// recorded run state where the run is at `s`.
pub fn content<S: StageDefinition>(s: S::Step, cx: &Context<S>) -> StepContent<S> {
    let definition = S::definition(s);
    let StepTexts::Built { own, shared_rules } = definition.texts else {
        // `answer_call` refuses each call that leads to a step that is not
        // built, so no run is at one and only a test asks for this content.
        return StepContent {
            title: definition.title,
            texts: Vec::new(),
            next: Vec::new(),
        };
    };
    // A transition whose values leave it out gives no command.
    let next: Vec<_> = definition
        .transitions
        .iter()
        .filter_map(|t| next_command(t, cx))
        .collect();
    check_distinct(s, &next);
    let mut texts = own(cx);
    texts.extend(shared_rules.iter().map(|r| r.text()));
    StepContent {
        title: definition.title,
        texts,
        next,
    }
}

/// Returns the run state that a call of target `t` sees. For a step it is
/// the `recorded` run state, which is what the run kept after its last step,
/// with the state of `call` laid over it. For `start`, which begins a run or
/// picks one up, it is the state of `call` alone. The stage then adds what it
/// derives from that state and from `repo`. At a `start` that picks a run up,
/// `repo` is what the unit's files and events hold now. After the step,
/// `RunState::after_step` gives what the run keeps.
pub fn call_state<S: StageDefinition>(
    t: Target<S>,
    repo: &S::RepoState,
    recorded: RunState,
    call: RunState,
) -> RunState {
    let seen = match t {
        // The recorded state is dropped, so that a stale work item or stale
        // choices cannot steer the initial step and its skips. What still
        // holds comes back only through the stage's derivation.
        Target::Start => call,
        Target::Step(_) => recorded.with_call(call),
    };
    S::derive_state(t, repo, seen)
}
