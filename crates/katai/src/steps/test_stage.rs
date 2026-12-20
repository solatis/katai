//! The test stage: a small stage whose definition has one step for each kind
//! of behavior that katai's stages need, such as a step that a run skips, a
//! destination computed from the run, a transition back to `start` and a
//! template that a capability adds. The tests of the step engine run on it.
//! Its steps stand for no step of a real stage. Each one is named for what
//! it does in the run.
//! It is part of the binary and not of the tests, because the server,
//! `katai serve`, is to offer it to a person who tries the steps by hand.
//! No command reaches it until `katai step` serves a stage.

use std::collections::BTreeMap;

use super::{
    CommandOption, Context, Destination, Need, Parameter, RunState, Source, Stage, StateKey,
    StateValue, StepDefinition, StepTransition, Target, ValueEnum, Visibility, step_named,
};
use crate::adapter::Capability;

/// The slug of a work item: lowercase ASCII letters, digits and hyphens,
/// and at least one of them, as `retry-backoff`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slug(String);

impl Slug {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl StateValue for Slug {
    fn parse(text: &str) -> Option<Self> {
        let valid = !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        valid.then(|| Self(text.to_owned()))
    }

    fn to_text(&self) -> String {
        self.0.clone()
    }
}

/// A value whose text holds no `,` and no `=`, such as a slug or the word of
/// a choice, so that a value per work item can join the texts of its values
/// and split them again.
pub trait Token: StateValue {}

impl Token for Slug {}

/// A value per work item, such as the choice of each work item. Its text is
/// `<slug>=<value>` per work item, joined by commas, as `a=first,b=second`,
/// and the empty text holds no work item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerWorkItem<T>(BTreeMap<Slug, T>);

impl<T> Default for PerWorkItem<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Token> PerWorkItem<T> {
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

impl<T: Token> StateValue for PerWorkItem<T> {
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
            .map(|(i, v)| format!("{}={}", i.0, v.to_text()))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// The owner's answer to `Ask`, given once per work item: one of three
/// listed words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    First,
    Second,
    Third,
}

impl ValueEnum for Choice {
    const ALL: &'static [Self] = &[Self::First, Self::Second, Self::Third];

    fn word(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
            Self::Third => "third",
        }
    }
}

impl Token for Choice {}

/// What the test stage read for a call: the work items in landing order,
/// which is the order in which a run works on them, the numbers of the
/// waiting units, which are the units whose work has not started, and the
/// owner's selection of work items, in the owner's words, where the owner
/// gave one. A unit is a set of work items that the owner does in one go.
pub struct RepoState {
    pub work_items: Vec<Slug>,
    pub units: Vec<u32>,
    pub selection: Option<String>,
}

pub const WORK_ITEM: StateKey<Slug> = StateKey::for_run("work-item");
pub const UNIT: StateKey<u32> = StateKey::for_run("unit");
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

/// The steps of the test stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStep {
    Stop,
    List,
    Ask,
    Work,
    Preview,
    Show,
    Reply,
    Report,
}

// The options that each step accepts. A stage declares each list as a
// `const` item, because a list written inside `definition` would borrow the
// temporary that `untyped_key()` returns.

const START_PARAMS: &[Parameter] = &[
    Parameter {
        key: UNIT.untyped_key(),
        need: Need::Optional,
    },
    Parameter {
        key: SELECTION.untyped_key(),
        need: Need::Optional,
    },
];

const WORK_ITEM_ONLY: &[Parameter] = &[Parameter {
    key: WORK_ITEM.untyped_key(),
    need: Need::Required,
}];

// The transitions of `Reply` that show `approved` lead to `Ask` and
// `Report`, and a run that skips `Ask` lands on `Work`. Each of the three
// accepts `approved`, and `Work` lists it among its own options.
const WORK_ITEM_AND_APPROVED: &[Parameter] = &[
    Parameter {
        key: WORK_ITEM.untyped_key(),
        need: Need::Required,
    },
    Parameter {
        key: APPROVED.untyped_key(),
        need: Need::Optional,
    },
];

const WORK_PARAMS: &[Parameter] = &[
    Parameter {
        key: WORK_ITEM.untyped_key(),
        need: Need::Required,
    },
    Parameter {
        key: CHOICE.untyped_key(),
        need: Need::Optional,
    },
    Parameter {
        key: APPROVED.untyped_key(),
        need: Need::Optional,
    },
];

// The options that each transition's command shows.

const WORK_ITEM_OPTIONS: &[CommandOption] = &[CommandOption {
    key: WORK_ITEM.untyped_key(),
    source: Source::Transition,
}];

const WORK_ITEM_AND_APPROVED_OPTIONS: &[CommandOption] = &[
    CommandOption {
        key: WORK_ITEM.untyped_key(),
        source: Source::Transition,
    },
    CommandOption {
        key: APPROVED.untyped_key(),
        source: Source::Transition,
    },
];

const CHOICE_OPTIONS: &[CommandOption] = &[
    CommandOption {
        key: WORK_ITEM.untyped_key(),
        source: Source::Transition,
    },
    CommandOption {
        key: CHOICE.untyped_key(),
        source: Source::Agent(Need::Required),
    },
];

const UNIT_OPTIONS: &[CommandOption] = &[
    CommandOption {
        key: UNIT.untyped_key(),
        source: Source::Agent(Need::Required),
    },
    CommandOption {
        key: SELECTION.untyped_key(),
        source: Source::Transition,
    },
];

/// The test stage.
pub struct TestStage;

/// Returns run state that holds only work item `i`.
fn work_item_state(i: &Slug) -> RunState {
    let mut state = RunState::default();
    state.insert(&WORK_ITEM, i.clone());
    state
}

/// Returns the run's work item as the values of a transition, or `None`,
/// which leaves the transition out, where the run has none.
fn work_item_values(cx: &Context<TestStage>) -> Option<RunState> {
    cx.state.get(&WORK_ITEM).map(work_item_state)
}

/// Returns the first work item that the stage read from the repository as
/// the values of a transition, or `None` where it read none.
fn first_work_item_values(cx: &Context<TestStage>) -> Option<RunState> {
    cx.repo.work_items.first().map(work_item_state)
}

/// Returns the work item after `current` in landing order, or `None` where
/// `current` is the last.
fn work_item_after<'a>(cx: &'a Context<TestStage>, current: &Slug) -> Option<&'a Slug> {
    let work_items = &cx.repo.work_items;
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
fn next_work_item_values(cx: &Context<TestStage>) -> Option<RunState> {
    let current = cx.state.get(&WORK_ITEM)?;
    work_item_after(cx, current).map(|next| state_after_approval(next, current))
}

/// Returns the run's work item as the values of a transition, with that
/// work item as approved, or `None` where another work item follows.
fn last_approved_values(cx: &Context<TestStage>) -> Option<RunState> {
    let current = cx.state.get(&WORK_ITEM)?;
    work_item_after(cx, current)
        .is_none()
        .then(|| state_after_approval(current, current))
}

/// Returns the owner's selection of work items as the values of a
/// transition, which are empty where the owner gave none. Returns `None`
/// where fewer than two units wait, because the owner then has no unit to
/// choose. No step of the test stage reads the selection. The transition
/// passes it so that a command has an option that its transition may have
/// no value for.
fn selection_values(cx: &Context<TestStage>) -> Option<RunState> {
    if cx.repo.units.len() < 2 {
        return None;
    }
    let mut state = RunState::default();
    if let Some(words) = &cx.repo.selection {
        state.insert(&SELECTION, words.clone());
    }
    Some(state)
}

/// Says whether the run's work item has no choice yet. Each transition that
/// leads to `Ask` passes a work item, so a run without one does not reach
/// this guard.
fn lacks_choice(cx: &Context<TestStage>) -> bool {
    let choice = cx
        .state
        .get(&WORK_ITEM)
        .and_then(|i| cx.state.get(&CHOICES).and_then(|c| c.get(i)));
    choice.is_none()
}

/// Returns the step, `Preview` or `Show`, that the run showed last for its
/// work item, or `Show`, the step that `Work` leads to, where it showed
/// neither.
fn last_shown(cx: &Context<TestStage>) -> TestStep {
    cx.state
        .get(&WORK_ITEM)
        .and_then(|i| cx.state.get(&LAST_SHOWN).and_then(|l| l.get(i)))
        .and_then(|s| step_named::<TestStage>(s.as_str()))
        // A value of `last-shown` is any slug, also one that a run state
        // read back from elsewhere holds, and it may name any step.
        .filter(|s| matches!(s, TestStep::Preview | TestStep::Show))
        .unwrap_or(TestStep::Show)
}

/// Returns the templates of a step that shows the owner the work: the
/// template named `base`, and after it the template `handover` where the
/// session can be handed over to a fresh one. `Preview` and `Show` are the
/// steps of this stage whose text has a template that a capability adds.
fn show_templates(base: &'static str, cx: &Context<TestStage>) -> Vec<&'static str> {
    let mut templates = vec![base];
    if cx.capabilities.contains(Capability::Handover) {
        templates.push("handover");
    }
    templates
}

/// Returns the definition of a public step that a run never skips.
fn public_definition(
    name: &'static str,
    title: &'static str,
    params: &'static [Parameter],
    templates: fn(&Context<TestStage>) -> Vec<&'static str>,
    transitions: Vec<StepTransition<TestStage>>,
) -> StepDefinition<TestStage> {
    StepDefinition {
        name,
        title,
        visibility: Visibility::Public,
        params,
        templates,
        transitions,
        guard: None,
    }
}

/// Returns the definition of `List`, which is the initial step of a run
/// where the stage read work items from the repository.
fn list_definition() -> StepDefinition<TestStage> {
    StepDefinition {
        name: "list",
        title: "The work items of this run",
        visibility: Visibility::Internal,
        params: &[],
        templates: |_| vec!["list"],
        transitions: vec![
            StepTransition {
                label: "work on the first work item",
                to: Destination::Fixed(TestStep::Ask),
                options: WORK_ITEM_OPTIONS,
                values: first_work_item_values,
            },
            StepTransition {
                label: "the owner named the unit",
                to: Destination::Start,
                options: UNIT_OPTIONS,
                values: selection_values,
            },
        ],
        guard: None,
    }
}

/// Returns the definition of `Reply`, which acts on the owner's reply to
/// what `Preview` or `Show` showed.
fn reply_definition() -> StepDefinition<TestStage> {
    public_definition(
        "reply",
        "Act on the owner's reply",
        WORK_ITEM_ONLY,
        |_| vec!["reply"],
        vec![
            StepTransition {
                label: "the owner approved, and a work item follows",
                to: Destination::Fixed(TestStep::Ask),
                options: WORK_ITEM_AND_APPROVED_OPTIONS,
                values: next_work_item_values,
            },
            StepTransition {
                label: "the owner asked for changes",
                to: Destination::Computed(last_shown),
                options: WORK_ITEM_OPTIONS,
                values: work_item_values,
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

impl Stage for TestStage {
    type Step = TestStep;
    type RepoState = RepoState;

    const NAME: &'static str = "test";

    const STEPS: &'static [TestStep] = &[
        TestStep::Stop,
        TestStep::List,
        TestStep::Ask,
        TestStep::Work,
        TestStep::Preview,
        TestStep::Show,
        TestStep::Reply,
        TestStep::Report,
    ];

    const START_PARAMS: &'static [Parameter] = START_PARAMS;

    fn definition(s: TestStep) -> StepDefinition<Self> {
        match s {
            TestStep::Stop => StepDefinition {
                name: "stop",
                title: "No work item to work on",
                visibility: Visibility::Internal,
                params: &[],
                templates: |_| vec!["stop"],
                transitions: Vec::new(),
                guard: None,
            },
            TestStep::List => list_definition(),
            TestStep::Ask => StepDefinition {
                name: "ask",
                title: "Ask for a choice",
                visibility: Visibility::Public,
                params: WORK_ITEM_AND_APPROVED,
                templates: |_| vec!["ask"],
                transitions: vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Work),
                    options: CHOICE_OPTIONS,
                    values: work_item_values,
                }],
                guard: Some(lacks_choice),
            },
            TestStep::Work => public_definition(
                "work",
                "Work on the work item",
                WORK_PARAMS,
                |_| vec!["work"],
                vec![StepTransition {
                    label: "the work is done",
                    to: Destination::Fixed(TestStep::Show),
                    options: WORK_ITEM_OPTIONS,
                    values: work_item_values,
                }],
            ),
            // A run reaches this step by its name, or through the computed
            // transition of `Reply` where the run showed it last.
            TestStep::Preview => public_definition(
                "preview",
                "Show a preview",
                WORK_ITEM_ONLY,
                |cx| show_templates("preview", cx),
                vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    options: WORK_ITEM_OPTIONS,
                    values: work_item_values,
                }],
            ),
            TestStep::Show => public_definition(
                "show",
                "Show the work",
                WORK_ITEM_ONLY,
                |cx| show_templates("show", cx),
                vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    options: WORK_ITEM_OPTIONS,
                    values: work_item_values,
                }],
            ),
            TestStep::Reply => reply_definition(),
            TestStep::Report => public_definition(
                "report",
                "Post the report",
                WORK_ITEM_AND_APPROVED,
                |_| vec!["report"],
                Vec::new(),
            ),
        }
    }

    fn initial(cx: &Context<Self>) -> TestStep {
        if cx.repo.work_items.is_empty() {
            TestStep::Stop
        } else {
            TestStep::List
        }
    }

    /// Derives the unit of a call of `start` where only one unit waits. For a
    /// call of a step, it keeps the call's choice under the call's work
    /// item, and records `Preview` or `Show` as the step shown last for the
    /// work item.
    fn derive_state(t: Target<Self>, repo: &RepoState, mut state: RunState) -> RunState {
        match t {
            Target::Start => {
                // With one waiting unit, the owner need not name it.
                if let ([u], None) = (repo.units.as_slice(), state.get(&UNIT)) {
                    state.insert(&UNIT, *u);
                }
            }
            Target::Step(s) => {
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
                    let shown = Slug(Self::definition(s).name.to_owned());
                    let last = state.get(&LAST_SHOWN).cloned().unwrap_or_default();
                    state.insert(&LAST_SHOWN, last.with(i, shown));
                }
            }
        }
        state
    }
}
