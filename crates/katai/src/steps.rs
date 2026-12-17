//! The typed table of steps that every stage declares (ADR-10). A stage
//! names its steps as one enum and declares each option that a session
//! reports as a typed key. For each step it gives the names of the parts
//! that make up the step's text, its outcomes, which are the ways the step
//! can end, each with the command that the session runs next, and the
//! situations in which a run skips the step.
//! A call names a step, or `open`, the entry of a run, which starts the run
//! at the step that the stage computes for it.
//! The table answers which parts a step takes and which commands end it,
//! for the run's facts and the capabilities of the calling session, and it
//! prints nothing.
//! A run keeps each fact under the name of its key, in a map of the same
//! form, `Facts`, whatever its stage. A key is declared once with its name
//! and its type, and a read through the key gives the value back as that
//! type.

use std::any::Any;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::marker::PhantomData;

use crate::adapter::Capabilities;

pub mod test_stage;
#[cfg(test)]
mod tests;

// Facts and their keys

/// A type that a fact may have. A session reports a fact as the text of an
/// option, which `parse` turns into the value, or into `None` where the
/// text is no value of the type. The caller builds the error with the
/// option's name.
/// `to_text` gives the text that `parse` turns back into the same value.
/// `choices` lists the words that a session picks from, and is empty for a
/// type without listed words.
pub trait FactValue: Any + Clone + fmt::Debug + Send + Sync {
    fn parse(text: &str) -> Option<Self>;
    fn to_text(&self) -> String;
    fn choices() -> Vec<&'static str> {
        Vec::new()
    }
}

/// An enum whose values a session picks by listed words, such as the
/// test stage's choice named `first` or `second`. `ALL` lists every value, and
/// `word` names each value in a `match`. The enum of the settings file's
/// keys, `settings::SettingsKey`, has the same form with its own `ALL` and
/// `name`, and does not implement this trait.
pub trait Choices: Copy + PartialEq + fmt::Debug + Send + Sync + 'static {
    const ALL: &'static [Self];
    fn word(self) -> &'static str;
}

impl<T: Choices> FactValue for T {
    fn parse(text: &str) -> Option<Self> {
        T::ALL.iter().copied().find(|v| v.word() == text)
    }

    fn to_text(&self) -> String {
        self.word().to_owned()
    }

    fn choices() -> Vec<&'static str> {
        T::ALL.iter().map(|v| v.word()).collect()
    }
}

impl FactValue for String {
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_owned())
    }

    fn to_text(&self) -> String {
        self.clone()
    }
}

impl FactValue for u32 {
    fn parse(text: &str) -> Option<Self> {
        text.parse().ok()
    }

    fn to_text(&self) -> String {
        self.to_string()
    }
}

/// A fact's value behind its key, whose type only the key knows.
trait AnyFact: Any + fmt::Debug + Send + Sync {
    fn to_text(&self) -> String;
    fn clone_box(&self) -> Box<dyn AnyFact>;
}

impl<T: FactValue> AnyFact for T {
    fn to_text(&self) -> String {
        FactValue::to_text(self)
    }

    fn clone_box(&self) -> Box<dyn AnyFact> {
        Box::new(self.clone())
    }
}

/// The scope of a fact, which says how long a run keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The run keeps the fact for the rest of the run, until a later call
    /// reports a new value.
    Run,
    /// The fact holds only for the step that the call names, such as the
    /// issue that a call reports as approved.
    Step,
}

/// The untyped part of a key: the option's name as a command line carries
/// it, the fact's scope, and the parse and the words of the fact's type. A
/// list of options holds this part, so that it can hold keys of different
/// types.
pub struct KeySpec {
    pub name: &'static str,
    pub scope: Scope,
    parse: fn(&str) -> Option<Box<dyn AnyFact>>,
    choices: fn() -> Vec<&'static str>,
}

/// Parses `text` as a value of `T`, behind the type that a list of options
/// holds.
fn parse_boxed<T: FactValue>(text: &str) -> Option<Box<dyn AnyFact>> {
    T::parse(text).map(|v| Box::new(v) as Box<dyn AnyFact>)
}

/// The key of one fact of type `T`, which a stage declares once, as a
/// `const` item. Two keys of one stage have different names, because the
/// run keeps each fact under its key's name.
pub struct Key<T> {
    spec: KeySpec,
    // `fn() -> T` ties the key to `T` without holding a `T`, so a key is
    // `Send` and `Sync` whatever `T` is.
    value: PhantomData<fn() -> T>,
}

impl<T: FactValue> Key<T> {
    const fn new(name: &'static str, scope: Scope) -> Self {
        Self {
            spec: KeySpec {
                name,
                scope,
                parse: parse_boxed::<T>,
                choices: T::choices,
            },
            value: PhantomData,
        }
    }

    /// Returns the key of a fact named `name` that the run keeps after the
    /// step.
    pub const fn for_run(name: &'static str) -> Self {
        Self::new(name, Scope::Run)
    }

    /// Returns the key of a fact named `name` that holds for one step.
    pub const fn for_step(name: &'static str) -> Self {
        Self::new(name, Scope::Step)
    }

    /// Returns the untyped part of the key, which a list of options holds.
    pub const fn spec(&self) -> &KeySpec {
        &self.spec
    }
}

/// The facts of a run: the typed value of each key that a call reported or
/// that the stage's code derived, with the key's scope.
#[derive(Debug, Default)]
pub struct Facts(BTreeMap<&'static str, (Scope, Box<dyn AnyFact>)>);

impl Clone for Facts {
    fn clone(&self) -> Self {
        Self(
            self.0
                .iter()
                .map(|(name, (scope, v))| (*name, (*scope, v.clone_box())))
                .collect(),
        )
    }
}

impl Facts {
    /// Returns the value of key `k`, or `None` where the run has no such
    /// fact.
    ///
    /// # Panics
    ///
    /// Panics where the fact under the name of `k` has another type, which
    /// only two keys of one name and different types cause.
    pub fn get<T: FactValue>(&self, k: &Key<T>) -> Option<&T> {
        self.0.get(k.spec.name).map(|(_, v)| {
            let any: &dyn Any = &**v;
            // Each key of a stage has a name of its own, so the value under
            // a name has the type of the one key that names it.
            any.downcast_ref::<T>().unwrap_or_else(|| {
                panic!(
                    "the fact `{}` holds {v:?}, which is no value of the key's type",
                    k.spec.name
                )
            })
        })
    }

    /// Sets the fact of key `k` to `v`, with the scope of `k`, as a stage's
    /// code does for a fact that it derives.
    pub fn insert<T: FactValue>(&mut self, k: &Key<T>, v: T) {
        self.0.insert(k.spec.name, (k.spec.scope, Box::new(v)));
    }

    /// Returns these facts with each fact of `call` laid over them, so that
    /// a fact that the call reports replaces the run's.
    #[must_use]
    pub fn with_call(mut self, call: Facts) -> Facts {
        self.0.extend(call.0);
        self
    }

    /// Returns the facts that the run keeps after a step: each fact of run
    /// scope, and no fact of step scope.
    #[must_use]
    pub fn after_step(mut self) -> Facts {
        self.0.retain(|_, (scope, _)| *scope == Scope::Run);
        self
    }

    /// Returns the text of the fact named `name`, as an option carries it,
    /// or `None` where the run has no such fact. An option of a command
    /// holds only the untyped part of its key, so the table fills the
    /// option's value by the key's name.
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

/// One option that a call of a step, or of `open`, the entry of a run,
/// accepts.
pub struct Parameter {
    pub key: &'static KeySpec,
    pub need: Need,
}

/// Who fills an option that an outcome's command shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The run fills the option from the facts that the outcome carries,
    /// which a function of the outcome, its pick, returns. A command whose
    /// outcome carries no value for the option leaves it out, as a command
    /// that reports no approved issue.
    Run,
    /// The session fills the option in, and the need says whether this
    /// command requires it. For example, the outcome after a question
    /// requires the answer, while the step that it leads to also accepts a
    /// call without the answer where no question was asked.
    Session(Need),
}

/// One option that an outcome's command shows, and who fills it.
pub struct CommandOption {
    pub key: &'static KeySpec,
    pub source: Source,
}

/// Why the table refuses what a session's call sent. Each case carries the
/// name that caused it, and the value where the call sent one.
#[derive(Debug, PartialEq, Eq)]
pub enum CallError {
    /// The call names a step that the stage does not have, or one that only
    /// `open` prints, as the step that a run enters.
    NoStep { stage: &'static str, name: String },
    /// A call of the step, or of `open`, takes no option of that name.
    /// `step` is the name of what the call names.
    NotTaken {
        step: &'static str,
        option: String,
        value: String,
    },
    /// The call gives one option twice.
    Repeated { option: String, value: String },
    /// The call leaves out an option that the step requires.
    Missing { option: &'static str },
    /// The value is no value of the key's type. `choices` holds the words
    /// that a session may send, and is empty for a type without listed
    /// words.
    BadValue {
        option: &'static str,
        value: String,
        choices: Vec<&'static str>,
    },
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStep { stage, name } => {
                write!(
                    f,
                    "the stage `{stage}` has no step `{name}` that a call may name"
                )
            }
            Self::NotTaken {
                step,
                option,
                value,
            } => write!(
                f,
                "a call of `{step}` takes no option `--{option}`, which the call gives as `{value}`"
            ),
            Self::Repeated { option, value } => write!(
                f,
                "the call gives `--{option}` twice, the second time as `{value}`"
            ),
            Self::Missing { option } => write!(
                f,
                "the call leaves out `--{option}`, which the step requires"
            ),
            Self::BadValue {
                option,
                value,
                choices,
            } if choices.is_empty() => write!(f, "`--{option}` takes no value `{value}`"),
            Self::BadValue {
                option,
                value,
                choices,
            } => write!(
                f,
                "`--{option}` takes no value `{value}`, and takes one of {}",
                choices.join(", ")
            ),
        }
    }
}

impl Error for CallError {}

/// A defect of a stage's table, which the table finds while it answers.
#[derive(Debug, PartialEq, Eq)]
pub enum TableError {
    /// No step from `from` to the end of the stage's steps applies to the
    /// run.
    NoStepApplies {
        stage: &'static str,
        from: &'static str,
    },
    /// A destination or the entry names a step that the stage's list of
    /// steps lacks.
    NotListed {
        stage: &'static str,
        step: &'static str,
    },
    /// An outcome's command shows an option that its target does not
    /// accept. The target is the step that the outcome leads to after the
    /// skips, also where the step is computed, or `open`.
    NotAccepted {
        stage: &'static str,
        outcome: &'static str,
        option: &'static str,
    },
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStepApplies { stage, from } => write!(
                f,
                "no step of the stage `{stage}` from `{from}` on applies to the run"
            ),
            Self::NotListed { stage, step } => write!(
                f,
                "the stage `{stage}` leads to the step `{step}`, which its list of steps lacks"
            ),
            Self::NotAccepted {
                stage,
                outcome,
                option,
            } => write!(
                f,
                "the outcome `{outcome}` of the stage `{stage}` shows `--{option}`, which its target does not accept"
            ),
        }
    }
}

impl Error for TableError {}

// The table

/// The table of one stage: its steps in the order that a run passes them,
/// the row of each step, the options of `open`, the step that a run enters,
/// and the facts that the stage's code derives (ADR-10).
/// `Situation` is what the stage read from the repository for a call, such
/// as the issues of a unit. It is the stage's own type, so the table
/// requires no unit, no issue and no repository.
pub trait Stage: Sized + 'static {
    type Step: Copy + Eq + fmt::Debug + 'static;
    type Situation;

    /// The stage's name, as `katai step <stage>` carries it.
    const NAME: &'static str;

    /// Every step, in the order that a run passes them. A run passes a
    /// skipped step on to the next one in this order. Rust gives no list of
    /// an enum's values, so a step that this list lacks is found only where
    /// a destination or the entry leads to it, as `TableError::NotListed`.
    const STEPS: &'static [Self::Step];

    /// The options that a call of `open` accepts.
    const OPEN_PARAMS: &'static [Parameter];

    /// Returns the row of step `s`.
    fn row(s: Self::Step) -> StepRow<Self>;

    /// Returns the step that a run enters, before the steps that do not
    /// apply are skipped.
    fn entry(r: &Run<Self>) -> Self::Step;

    /// Returns `f` with the facts that the stage derives for a call of `t`
    /// from `f` and from what the stage read. `f` holds the facts that the
    /// call sees before the stage derives: the run's facts with the call's
    /// laid over them, or the call's alone for `open`. A stage derives, for
    /// example, the unit of a call of `open` where only one unit waits.
    fn derive_facts(t: Target<Self>, situation: &Self::Situation, f: Facts) -> Facts;
}

/// What `first_step`, `content` and the other questions to the table read
/// of a run: what the stage read, the run's facts and the capabilities of
/// the calling session, which decide the parts that a step shows.
pub struct Run<'a, S: Stage> {
    pub situation: &'a S::Situation,
    pub facts: &'a Facts,
    pub capabilities: &'a Capabilities,
}

/// Where an outcome leads.
pub enum Destination<S: Stage> {
    /// Always to this step.
    Fixed(S::Step),
    /// To the step that the function gives for the run, such as the review
    /// that the run showed last.
    Computed(fn(&Run<S>) -> S::Step),
    /// To the run's entry again, which the next call computes.
    Open,
}

/// One way a step ends: its label, where it leads, the options that its
/// command shows, and the pick. The session reads the labels and runs the
/// command whose label says how the step ended. The pick returns the facts
/// that the outcome's command carries, or `None` where the outcome does not
/// apply in the run.
pub struct Outcome<S: Stage> {
    pub label: &'static str,
    pub to: Destination<S>,
    pub shows: &'static [CommandOption],
    pub pick: fn(&Run<S>) -> Option<Facts>,
}

/// Whether a call may name a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    /// Only `open` prints the step, as the step that says that nothing is
    /// left to do.
    EntryOnly,
}

/// One step of a stage: its name as a command line and the log carry it,
/// its title, whether a call may name it, the options that a call of it
/// accepts, the parts of its text for a run, its outcomes, and the test of
/// whether it applies, which is `None` for a step that always applies
/// (ADR-10). `parts` returns the names of the parts, each the name of a
/// text of the step, in the order of the text.
pub struct StepRow<S: Stage> {
    pub name: &'static str,
    pub title: &'static str,
    pub visibility: Visibility,
    pub params: &'static [Parameter],
    pub parts: fn(&Run<S>) -> Vec<&'static str>,
    pub outcomes: Vec<Outcome<S>>,
    pub applies: Option<fn(&Run<S>) -> bool>,
}

/// Where a call leads: a step of the stage, or `open`, the run's entry.
pub enum Target<S: Stage> {
    Step(S::Step),
    Open,
}

// A derive would require the stage type `S` itself to be `Clone`, `Debug`
// and `PartialEq`, and `Stage` does not ask for them, so these impls bound
// only `S::Step`.
impl<S: Stage> Clone for Target<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: Stage> Copy for Target<S> {}

impl<S: Stage> fmt::Debug for Target<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Step(s) => f.debug_tuple("Step").field(s).finish(),
            Self::Open => f.write_str("Open"),
        }
    }
}

impl<S: Stage> PartialEq for Target<S> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Step(a), Self::Step(b)) => a == b,
            (Self::Open, Self::Open) => true,
            _ => false,
        }
    }
}

impl<S: Stage> Eq for Target<S> {}

// Asking the table

/// The name by which a call names the entry of a run, as
/// `katai step <stage> open`.
const OPEN: &str = "open";

/// Returns the step of `S` named `name`, public or entry-only, as the log
/// may carry the step that a run printed, or `None` where `S` has no such
/// step.
pub fn step_named<S: Stage>(name: &str) -> Option<S::Step> {
    S::STEPS.iter().copied().find(|s| S::row(*s).name == name)
}

/// Returns the target that a call names by `name`: `open`, or a public step
/// of `S`. Fails with `CallError::NoStep` for any other name, the name of
/// an entry-only step included.
pub fn parse_target<S: Stage>(name: &str) -> Result<Target<S>, CallError> {
    if name == OPEN {
        return Ok(Target::Open);
    }
    step_named::<S>(name)
        .filter(|s| S::row(*s).visibility == Visibility::Public)
        .map(Target::Step)
        .ok_or_else(|| CallError::NoStep {
            stage: S::NAME,
            name: name.to_owned(),
        })
}

/// Returns the name of target `t`, as a command line carries it.
fn target_name<S: Stage>(t: Target<S>) -> &'static str {
    match t {
        Target::Step(s) => S::row(s).name,
        Target::Open => OPEN,
    }
}

/// Returns the options that a call of target `t` accepts.
fn params_of<S: Stage>(t: Target<S>) -> &'static [Parameter] {
    match t {
        Target::Step(s) => S::row(s).params,
        Target::Open => S::OPEN_PARAMS,
    }
}

/// Checks the options of a call of target `t` against the keys that `t`
/// accepts, and returns the call's facts. Each option is a name, as
/// `issue`, and the text of its value.
/// Fails with the `CallError` of the first option that `t` does not accept,
/// that comes twice or whose value does not parse, and then with the first
/// option that `t` requires and the call left out.
pub fn parse_call<S: Stage>(
    t: Target<S>,
    options: &[(String, String)],
) -> Result<Facts, CallError> {
    // The call's options are checked one by one against what `t` accepts,
    // and the facts are complete only when every required option is there.
    //
    // 1. We parse each option of the call through the key that `t` accepts
    //    under its name.
    // 2. We refuse the call where an option that `t` requires is missing,
    //    which only the whole call shows.
    let params = params_of(t);
    let mut facts = Facts::default();

    // 1. parse each option
    for (name, text) in options {
        let Some(p) = params.iter().find(|p| p.key.name == name) else {
            return Err(CallError::NotTaken {
                step: target_name(t),
                option: name.clone(),
                value: text.clone(),
            });
        };
        // A second value would replace the first without a word, so the
        // call is refused instead.
        if facts.0.contains_key(p.key.name) {
            return Err(CallError::Repeated {
                option: name.clone(),
                value: text.clone(),
            });
        }
        let v = (p.key.parse)(text).ok_or_else(|| CallError::BadValue {
            option: p.key.name,
            value: text.clone(),
            choices: (p.key.choices)(),
        })?;
        facts.0.insert(p.key.name, (p.key.scope, v));
    }

    // 2. require the options
    let missing = params
        .iter()
        .find(|p| p.need == Need::Required && !facts.0.contains_key(p.key.name));
    if let Some(p) = missing {
        return Err(CallError::Missing { option: p.key.name });
    }
    Ok(facts)
}

/// Returns step `s` where its row applies to the run, and else the first
/// step after it, in the order of `S::STEPS`, that applies.
/// Fails with `NotListed` where `S::STEPS` lacks `s`, and with
/// `NoStepApplies` where no step from `s` on applies.
fn first_applying<S: Stage>(s: S::Step, r: &Run<S>) -> Result<S::Step, TableError> {
    let at = S::STEPS
        .iter()
        .position(|x| *x == s)
        .ok_or(TableError::NotListed {
            stage: S::NAME,
            step: S::row(s).name,
        })?;
    S::STEPS[at..]
        .iter()
        .copied()
        .find(|x| S::row(*x).applies.is_none_or(|applies| applies(r)))
        .ok_or(TableError::NoStepApplies {
            stage: S::NAME,
            from: S::row(s).name,
        })
}

/// Returns the step that a run enters: the stage's entry, or the first step
/// after it that applies. Fails as `first_applying` does.
pub fn first_step<S: Stage>(r: &Run<S>) -> Result<S::Step, TableError> {
    first_applying(S::entry(r), r)
}

/// The value of one option of an outcome's command.
#[derive(Debug, PartialEq, Eq)]
pub enum OptionValue {
    /// The run's value, which the session copies into its call.
    Filled(String),
    /// The session fills the value in where the need is `Required`, and may
    /// where it is `Optional`.
    Unfilled(Need),
}

/// One option of an outcome's command: its name, its value, and the words
/// that the session picks from, which are empty for a type without listed
/// words.
#[derive(Debug, PartialEq, Eq)]
pub struct NextOption {
    pub name: &'static str,
    pub value: OptionValue,
    pub choices: Vec<&'static str>,
}

/// Returns one option of a command for each option that outcome `o` shows:
/// the value that the pick carried for a `Run` option, and the need that
/// the outcome declares for a `Session` option. `params` are the options
/// that the command's target accepts, and `carried` holds the facts that
/// the outcome's pick carried.
/// Fails with `NotAccepted` for an option that `params` lack.
fn fill_options<S: Stage>(
    o: &Outcome<S>,
    params: &[Parameter],
    carried: &Facts,
) -> Result<Vec<NextOption>, TableError> {
    let mut options = Vec::new();
    // Only the options that the command shows are checked. A command that
    // leaves out an option its target requires fails at the next call, in
    // `parse_call`.
    for shown in o.shows {
        if !params.iter().any(|p| p.key.name == shown.key.name) {
            return Err(TableError::NotAccepted {
                stage: S::NAME,
                outcome: o.label,
                option: shown.key.name,
            });
        }
        let value = match shown.source {
            Source::Session(need) => OptionValue::Unfilled(need),
            // A `Run` option that the pick did not carry is left out, so the
            // session never fills a value that only the run knows. A value
            // that an earlier call left in the run stays out too, because the
            // next call of a step sees it in the run, and `open` drops it.
            Source::Run => match carried.text_of(shown.key.name) {
                Some(text) => OptionValue::Filled(text),
                None => continue,
            },
        };
        options.push(NextOption {
            name: shown.key.name,
            value,
            choices: (shown.key.choices)(),
        });
    }
    Ok(options)
}

/// The command of one outcome that applies: its label, the step that it
/// leads to after the skipped steps, or `open`, and its options.
pub struct NextCommand<S: Stage> {
    pub label: &'static str,
    pub target: Target<S>,
    pub options: Vec<NextOption>,
}

// `Debug` and `PartialEq` of `NextCommand` and `StepContent` are written by
// hand for the reason that the impls of `Target` give.
impl<S: Stage> fmt::Debug for NextCommand<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NextCommand")
            .field("label", &self.label)
            .field("target", &self.target)
            .field("options", &self.options)
            .finish()
    }
}

impl<S: Stage> PartialEq for NextCommand<S> {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && self.target == other.target && self.options == other.options
    }
}

/// Returns the command of outcome `o` for the run, or `None` where its pick
/// leaves it out.
/// Fails with the `TableError` of a target that `S::STEPS` lacks, of a
/// destination from which no step applies, or of an option that the
/// command shows and the target does not accept.
fn next_command<S: Stage>(
    o: &Outcome<S>,
    r: &Run<S>,
) -> Result<Option<NextCommand<S>>, TableError> {
    // An outcome's command is found from its pick: the facts that it
    // carries decide where the command leads and fill its options.
    //
    // 1. We ask the outcome's pick for the facts that its command carries,
    //    and leave the outcome out where it gives none.
    // 2. We lay those facts over the run's, so that the destination and the
    //    skips see the facts that the outcome carries, such as the issue
    //    that it is for. The pick therefore runs before the destination is
    //    found.
    // 3. We find the target: `open`, or the first step from the
    //    destination's step on that applies.
    // 4. We give each option that the command shows the value that the pick
    //    carries or the need that the outcome declares, against the options
    //    that the target accepts.

    // 1. ask the pick
    let Some(carried) = (o.pick)(r) else {
        return Ok(None);
    };

    // 2. lay the facts over the run's
    let facts = r.facts.clone().with_call(carried.clone());
    let next = Run {
        situation: r.situation,
        facts: &facts,
        capabilities: r.capabilities,
    };

    // 3. find the target
    let target = match o.to {
        Destination::Open => Target::Open,
        Destination::Fixed(s) => Target::Step(first_applying(s, &next)?),
        Destination::Computed(to) => Target::Step(first_applying(to(&next), &next)?),
    };

    // 4. fill the options
    let options = fill_options(o, params_of(target), &carried)?;
    Ok(Some(NextCommand {
        label: o.label,
        target,
        options,
    }))
}

/// What the table answers for a step: its title, the names of its parts in
/// order, and the command of each outcome that applies.
pub struct StepContent<S: Stage> {
    pub title: &'static str,
    pub parts: Vec<&'static str>,
    pub next: Vec<NextCommand<S>>,
}

impl<S: Stage> fmt::Debug for StepContent<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StepContent")
            .field("title", &self.title)
            .field("parts", &self.parts)
            .field("next", &self.next)
            .finish()
    }
}

impl<S: Stage> PartialEq for StepContent<S> {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title && self.parts == other.parts && self.next == other.next
    }
}

/// Returns the content of step `s` for the run: its title, the parts that
/// its row gives for the facts and the capabilities, and the command of
/// each outcome that applies.
/// Fails with the first `TableError` of an outcome.
pub fn content<S: Stage>(s: S::Step, r: &Run<S>) -> Result<StepContent<S>, TableError> {
    let row = S::row(s);
    let next = row
        .outcomes
        .iter()
        // An outcome whose pick leaves it out gives no command, and the
        // first error of an outcome ends the answer.
        .filter_map(|o| next_command(o, r).transpose())
        .collect::<Result<_, _>>()?;
    Ok(StepContent {
        title: row.title,
        parts: (row.parts)(r),
        next,
    })
}

/// Returns the facts that a call of target `t` sees. For a step they are
/// the run's `recorded` facts with the facts of `call` laid over them. For
/// `open`, which starts a new run, they are the facts of `call` alone. The
/// stage then adds what it derives from them and from `situation`. After
/// the step, `Facts::after_step` gives what the run keeps.
pub fn call_facts<S: Stage>(
    t: Target<S>,
    situation: &S::Situation,
    recorded: Facts,
    call: Facts,
) -> Facts {
    let seen = match t {
        // The recorded facts are dropped, so that a stale issue or merge
        // style cannot steer the entry of the new run and its skips.
        Target::Open => call,
        Target::Step(_) => recorded.with_call(call),
    };
    S::derive_facts(t, situation, seen)
}
