//! The table of test steps: a small stage with one step for each kind of
//! behavior that katai's stages need, such as a step that a run skips, a
//! destination computed from the run, a transition back to `open` and a
//! template that a capability adds. The tests of the table run on it.
//! Its steps stand for no step of a real stage: each one is named for what
//! it does in the run.
//! It is part of the binary and not of the tests, because the server,
//! `katai serve`, is to offer it to a person who tries the steps by hand.
//! No command reaches it until `katai step` serves a stage.

use std::collections::BTreeMap;

use super::{
    Choices, CommandOption, Context, Destination, Need, Parameter, RunState, Source, Stage,
    StateKey, StateValue, StepDefinition, StepTransition, Target, Visibility, step_named,
};
use crate::adapter::Capability;

/// The slug of an issue: lowercase ASCII letters, digits and hyphens, and
/// at least one of them, as `retry-backoff`.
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
/// a choice, so that a value per issue can join the texts of its values and
/// split them again.
pub trait Token: StateValue {}

impl Token for Slug {}

/// A value per issue, such as the choice of each issue. Its text is
/// `<slug>=<value>` per issue, joined by commas, as `a=first,b=second`, and
/// the empty text holds no issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerIssue<T>(BTreeMap<Slug, T>);

impl<T> Default for PerIssue<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Token> PerIssue<T> {
    /// Returns the value of issue `i`, or `None` where it has none.
    pub fn get(&self, i: &Slug) -> Option<&T> {
        self.0.get(i)
    }

    /// Returns these values with `v` as the value of issue `i`.
    #[must_use]
    pub fn with(mut self, i: Slug, v: T) -> Self {
        self.0.insert(i, v);
        self
    }
}

impl<T: Token> StateValue for PerIssue<T> {
    fn parse(text: &str) -> Option<Self> {
        let mut values = BTreeMap::new();
        if text.is_empty() {
            return Some(Self(values));
        }
        // A pair that does not split at `=`, or whose slug or value does not
        // parse, refuses the whole text.
        for pair in text.split(',') {
            let (i, v) = pair.split_once('=')?;
            // A second value of one issue would replace the first without a
            // word, so the text is refused instead.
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

/// The owner's answer to `Ask`, given once per issue: one of three listed
/// words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    First,
    Second,
    Third,
}

impl Choices for Choice {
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

/// What the test stage read for a call: the issues in landing order, the
/// numbers of the units whose work has not started, and the owner's
/// selection of issues, in the owner's words, where the owner gave one. A
/// unit is a set of issues that the owner does in one go.
pub struct RepoState {
    pub issues: Vec<Slug>,
    pub units: Vec<u32>,
    pub selection: Option<String>,
}

pub const ISSUE: StateKey<Slug> = StateKey::for_run("issue");
pub const UNIT: StateKey<u32> = StateKey::for_run("unit");
pub const SELECTION: StateKey<String> = StateKey::for_run("selection");
// A call reports the choice of its issue for one step, and `derive_state`
// keeps it in `choices` under that issue, which the later steps read.
pub const CHOICE: StateKey<Choice> = StateKey::for_step("choice");
pub const CHOICES: StateKey<PerIssue<Choice>> = StateKey::for_run("choices");
// Each value is the name of the step that the run showed last for the
// issue, `preview` or `show`. A step's name has the form of a slug.
pub const LAST_SHOWN: StateKey<PerIssue<Slug>> = StateKey::for_run("last-shown");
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
// temporary that `spec()` returns.

const OPEN_PARAMS: &[Parameter] = &[
    Parameter {
        key: UNIT.spec(),
        need: Need::Optional,
    },
    Parameter {
        key: SELECTION.spec(),
        need: Need::Optional,
    },
];

const ISSUE_ONLY: &[Parameter] = &[Parameter {
    key: ISSUE.spec(),
    need: Need::Required,
}];

// The transitions of `Reply` that show `approved` lead to `Ask` and
// `Report`, and a run that skips `Ask` lands on `Work`. Each of the three
// accepts `approved`, and `Work` lists it among its own options.
const ISSUE_AND_APPROVED: &[Parameter] = &[
    Parameter {
        key: ISSUE.spec(),
        need: Need::Required,
    },
    Parameter {
        key: APPROVED.spec(),
        need: Need::Optional,
    },
];

const WORK_PARAMS: &[Parameter] = &[
    Parameter {
        key: ISSUE.spec(),
        need: Need::Required,
    },
    Parameter {
        key: CHOICE.spec(),
        need: Need::Optional,
    },
    Parameter {
        key: APPROVED.spec(),
        need: Need::Optional,
    },
];

// The options that each transition's command shows.

const ISSUE_OPTIONS: &[CommandOption] = &[CommandOption {
    key: ISSUE.spec(),
    source: Source::Transition,
}];

const ISSUE_AND_APPROVED_OPTIONS: &[CommandOption] = &[
    CommandOption {
        key: ISSUE.spec(),
        source: Source::Transition,
    },
    CommandOption {
        key: APPROVED.spec(),
        source: Source::Transition,
    },
];

const CHOICE_OPTIONS: &[CommandOption] = &[
    CommandOption {
        key: ISSUE.spec(),
        source: Source::Transition,
    },
    CommandOption {
        key: CHOICE.spec(),
        source: Source::Agent(Need::Required),
    },
];

const UNIT_OPTIONS: &[CommandOption] = &[
    CommandOption {
        key: UNIT.spec(),
        source: Source::Agent(Need::Required),
    },
    CommandOption {
        key: SELECTION.spec(),
        source: Source::Transition,
    },
];

/// The test stage.
pub struct TestStage;

/// Returns run state that holds only issue `i`.
fn issue_state(i: &Slug) -> RunState {
    let mut state = RunState::default();
    state.insert(&ISSUE, i.clone());
    state
}

/// Carries the run's issue, or leaves the transition out where the run has
/// none.
fn issue_values(cx: &Context<TestStage>) -> Option<RunState> {
    cx.state.get(&ISSUE).map(issue_state)
}

/// Carries the first issue of the run.
fn first_issue_values(cx: &Context<TestStage>) -> Option<RunState> {
    cx.repo.issues.first().map(issue_state)
}

/// Returns the issue after `current` in landing order, or `None` where
/// `current` is the last.
fn issue_after<'a>(cx: &'a Context<TestStage>, current: &Slug) -> Option<&'a Slug> {
    let issues = &cx.repo.issues;
    let at = issues.iter().position(|i| i == current)?;
    issues.get(at + 1)
}

/// Returns run state that carries `issue` as the issue of the next call and
/// `approved` as the issue that the owner approved.
fn state_after_approval(issue: &Slug, approved: &Slug) -> RunState {
    let mut state = issue_state(issue);
    state.insert(&APPROVED, approved.clone());
    state
}

/// Carries the issue after the run's issue, and reports the run's issue as
/// approved. Leaves the transition out where no issue follows.
fn next_issue_values(cx: &Context<TestStage>) -> Option<RunState> {
    let current = cx.state.get(&ISSUE)?;
    issue_after(cx, current).map(|next| state_after_approval(next, current))
}

/// Carries the run's issue and reports it as approved. Leaves the
/// transition out where another issue follows.
fn last_approved_values(cx: &Context<TestStage>) -> Option<RunState> {
    let current = cx.state.get(&ISSUE)?;
    issue_after(cx, current)
        .is_none()
        .then(|| state_after_approval(current, current))
}

/// Carries the owner's selection of issues where the owner gave one. Leaves
/// the transition out where fewer than two units wait, because the owner
/// then has no unit to choose.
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

/// Says whether the run's issue has no choice yet. Each transition that
/// leads to `Ask` carries an issue, so a run without one does not reach this
/// test.
fn lacks_choice(cx: &Context<TestStage>) -> bool {
    let choice = cx
        .state
        .get(&ISSUE)
        .and_then(|i| cx.state.get(&CHOICES).and_then(|c| c.get(i)));
    choice.is_none()
}

/// Returns the step, `Preview` or `Show`, that the run showed last for its
/// issue, or `Show` where it showed neither.
fn last_shown(cx: &Context<TestStage>) -> TestStep {
    cx.state
        .get(&ISSUE)
        .and_then(|i| cx.state.get(&LAST_SHOWN).and_then(|l| l.get(i)))
        .and_then(|s| step_named::<TestStage>(s.as_str()))
        .unwrap_or(TestStep::Show)
}

/// Returns the templates of a step named `base` that shows the owner the
/// work, with the template on the handover after it for a session that can
/// be handed over. `Preview` and `Show` are the steps of this table whose
/// text has a template that a capability adds.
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

/// Returns the definition of `List`, which the initial step prints where
/// the run has issues.
fn list_definition() -> StepDefinition<TestStage> {
    StepDefinition {
        name: "list",
        title: "The issues of this run",
        visibility: Visibility::Internal,
        params: &[],
        templates: |_| vec!["list"],
        transitions: vec![
            StepTransition {
                label: "work on the first issue",
                to: Destination::Fixed(TestStep::Ask),
                options: ISSUE_OPTIONS,
                values: first_issue_values,
            },
            StepTransition {
                label: "the owner named the unit",
                to: Destination::Open,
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
        ISSUE_ONLY,
        |_| vec!["reply"],
        vec![
            StepTransition {
                label: "the owner approved, and an issue follows",
                to: Destination::Fixed(TestStep::Ask),
                options: ISSUE_AND_APPROVED_OPTIONS,
                values: next_issue_values,
            },
            StepTransition {
                label: "the owner asked for changes",
                to: Destination::Computed(last_shown),
                options: ISSUE_OPTIONS,
                values: issue_values,
            },
            StepTransition {
                label: "the owner approved the last issue",
                to: Destination::Fixed(TestStep::Report),
                options: ISSUE_AND_APPROVED_OPTIONS,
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

    const OPEN_PARAMS: &'static [Parameter] = OPEN_PARAMS;

    fn definition(s: TestStep) -> StepDefinition<Self> {
        match s {
            TestStep::Stop => StepDefinition {
                name: "stop",
                title: "No issue to work on",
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
                params: ISSUE_AND_APPROVED,
                templates: |_| vec!["ask"],
                transitions: vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Work),
                    options: CHOICE_OPTIONS,
                    values: issue_values,
                }],
                guard: Some(lacks_choice),
            },
            TestStep::Work => public_definition(
                "work",
                "Work on the issue",
                WORK_PARAMS,
                |_| vec!["work"],
                vec![StepTransition {
                    label: "the work is done",
                    to: Destination::Fixed(TestStep::Show),
                    options: ISSUE_OPTIONS,
                    values: issue_values,
                }],
            ),
            // A run reaches this step by its name, or through the computed
            // transition of `Reply` where the run showed it last.
            TestStep::Preview => public_definition(
                "preview",
                "Show a preview",
                ISSUE_ONLY,
                |cx| show_templates("preview", cx),
                vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    options: ISSUE_OPTIONS,
                    values: issue_values,
                }],
            ),
            TestStep::Show => public_definition(
                "show",
                "Show the work",
                ISSUE_ONLY,
                |cx| show_templates("show", cx),
                vec![StepTransition {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    options: ISSUE_OPTIONS,
                    values: issue_values,
                }],
            ),
            TestStep::Reply => reply_definition(),
            TestStep::Report => public_definition(
                "report",
                "Post the report",
                ISSUE_AND_APPROVED,
                |_| vec!["report"],
                Vec::new(),
            ),
        }
    }

    fn initial(cx: &Context<Self>) -> TestStep {
        if cx.repo.issues.is_empty() {
            TestStep::Stop
        } else {
            TestStep::List
        }
    }

    /// Derives the unit of a call of `open` where only one unit waits. For a
    /// call of a step, it keeps the call's choice under the call's issue,
    /// and records `Preview` or `Show` as the step shown last for the issue.
    fn derive_state(t: Target<Self>, repo: &RepoState, mut state: RunState) -> RunState {
        match t {
            Target::Open => {
                // With one waiting unit, the owner need not name it.
                if let ([u], None) = (repo.units.as_slice(), state.get(&UNIT)) {
                    state.insert(&UNIT, *u);
                }
            }
            Target::Step(s) => {
                let issue = state.get(&ISSUE).cloned();
                // The choice holds for one call, and the run keeps it under
                // the issue that the call was for. The two values of a step
                // below do not depend on each other.
                if let (Some(i), Some(c)) = (&issue, state.get(&CHOICE).copied()) {
                    let choices = state.get(&CHOICES).cloned().unwrap_or_default();
                    state.insert(&CHOICES, choices.with(i.clone(), c));
                }
                // `last_shown` reads this for the transition back to the
                // step shown last. That is the step of the two that the run
                // called last, so the call records it.
                if let (Some(i), TestStep::Preview | TestStep::Show) = (issue, s) {
                    let shown = Slug(Self::definition(s).name.to_owned());
                    let last = state.get(&LAST_SHOWN).cloned().unwrap_or_default();
                    state.insert(&LAST_SHOWN, last.with(i, shown));
                }
            }
        }
        state
    }
}
