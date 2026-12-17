//! The typed table of steps that every stage declares. A stage names its
//! steps as one enum, declares each option that a session reports as a
//! typed key, and gives each step its parts, its outcomes and the
//! situations in which a run skips it (ADR-10).
//! The table answers which parts a step takes and which commands end it,
//! for the run's facts and the capabilities of the calling session, and it
//! prints nothing.
//! A run's facts are one map from typed keys to values, so that one form
//! serves every stage.

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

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

/// An enum whose values a session picks by listed words, such as a merge
/// style named `fast-forward` or `squash`. `ALL` lists every value, and
/// `word` names each value in a `match`, as `SettingsKey` lists and names
/// the keys of the settings file.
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
    /// issue that a call reports as reviewed.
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
    /// or `None` where the run has no such fact.
    fn text_of(&self, name: &str) -> Option<String> {
        self.0.get(name).map(|(_, v)| v.to_text())
    }
}
