//! The table of test steps: a small stage with one step for each kind of
//! behavior that katai's stages need, such as a step that a run skips, a
//! destination computed from the run, an outcome back to `open` and a part
//! that a capability adds. The tests of the table run on it.
//! Its steps stand for no step of a real stage: each one is named for what
//! it does in the run.
//! It is part of the binary and not of the tests, because the server,
//! `katai serve`, is to offer it to a person who tries the steps by hand.
//! No command reaches it until `katai step` serves a stage.

use std::collections::BTreeMap;

use super::{
    Choices, CommandOption, Destination, FactValue, Facts, Key, Need, Outcome, Parameter, Run,
    Source, Stage, StepRow, Target, Visibility, step_named,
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

impl FactValue for Slug {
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

/// A fact whose text holds no `,` and no `=`, such as a slug or the word of
/// a choice, so that a value per issue can join the texts of its values and
/// split them again.
pub trait Token: FactValue {}

impl Token for Slug {}

/// A value per issue, such as the choice of each issue. Its text is
/// `<slug>=<value>` per issue, joined by commas, as `a=first,b=second`, and
/// the empty text holds no issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByIssue<T>(BTreeMap<Slug, T>);

impl<T> Default for ByIssue<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Token> ByIssue<T> {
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

impl<T: Token> FactValue for ByIssue<T> {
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
/// numbers of the units whose work has not started, and the words with
/// which the owner named the issues, where the owner named them. A unit is
/// a set of issues that the owner does in one go.
pub struct Situation {
    pub issues: Vec<Slug>,
    pub units: Vec<u32>,
    pub named_issues: Option<String>,
}

pub const ISSUE: Key<Slug> = Key::for_run("issue");
pub const UNIT: Key<u32> = Key::for_run("unit");
pub const ISSUES: Key<String> = Key::for_run("issues");
// A call reports the choice of its issue for one step, and `derive_facts`
// keeps it in `choices` under that issue, which the later steps read.
pub const CHOICE: Key<Choice> = Key::for_step("choice");
pub const CHOICES: Key<ByIssue<Choice>> = Key::for_run("choices");
// Each value is the name of the step that the run showed last for the
// issue, `preview` or `show`. A step's name has the form of a slug.
pub const LAST_SHOWN: Key<ByIssue<Slug>> = Key::for_run("last-shown");
pub const APPROVED: Key<Slug> = Key::for_step("approved");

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
// `const` item, because a list written inside `row` would borrow the
// temporary that `spec()` returns.

const OPEN_PARAMS: &[Parameter] = &[
    Parameter {
        key: UNIT.spec(),
        need: Need::Optional,
    },
    Parameter {
        key: ISSUES.spec(),
        need: Need::Optional,
    },
];

const ISSUE_ONLY: &[Parameter] = &[Parameter {
    key: ISSUE.spec(),
    need: Need::Required,
}];

// The outcomes of `Reply` that show `approved` lead to `Ask` and `Report`,
// and a run that skips `Ask` lands on `Work`. Each of the three accepts
// `approved`, and `Work` lists it among its own options.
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

// The options that each outcome's command shows.

const SHOWS_ISSUE: &[CommandOption] = &[CommandOption {
    key: ISSUE.spec(),
    source: Source::Run,
}];

const SHOWS_ISSUE_AND_APPROVED: &[CommandOption] = &[
    CommandOption {
        key: ISSUE.spec(),
        source: Source::Run,
    },
    CommandOption {
        key: APPROVED.spec(),
        source: Source::Run,
    },
];

const SHOWS_CHOICE: &[CommandOption] = &[
    CommandOption {
        key: ISSUE.spec(),
        source: Source::Run,
    },
    CommandOption {
        key: CHOICE.spec(),
        source: Source::Session(Need::Required),
    },
];

const SHOWS_UNIT: &[CommandOption] = &[
    CommandOption {
        key: UNIT.spec(),
        source: Source::Session(Need::Required),
    },
    CommandOption {
        key: ISSUES.spec(),
        source: Source::Run,
    },
];

/// The test stage.
pub struct TestStage;

/// Returns facts that hold only issue `i`.
fn issue_facts(i: &Slug) -> Facts {
    let mut f = Facts::default();
    f.insert(&ISSUE, i.clone());
    f
}

/// Carries the run's issue, or leaves the outcome out where the run has
/// none.
fn carry_issue(r: &Run<TestStage>) -> Option<Facts> {
    r.facts.get(&ISSUE).map(issue_facts)
}

/// Carries the first issue of the run.
fn carry_first_issue(r: &Run<TestStage>) -> Option<Facts> {
    r.situation.issues.first().map(issue_facts)
}

/// Returns the issue after `current` in landing order, or `None` where
/// `current` is the last.
fn issue_after<'a>(r: &'a Run<TestStage>, current: &Slug) -> Option<&'a Slug> {
    let issues = &r.situation.issues;
    let at = issues.iter().position(|i| i == current)?;
    issues.get(at + 1)
}

/// Returns facts that carry `issue` as the issue of the next call and
/// `approved` as the issue that the owner approved.
fn facts_after_approval(issue: &Slug, approved: &Slug) -> Facts {
    let mut f = issue_facts(issue);
    f.insert(&APPROVED, approved.clone());
    f
}

/// Carries the issue after the run's issue, and reports the run's issue as
/// approved. Leaves the outcome out where no issue follows.
fn carry_next_issue(r: &Run<TestStage>) -> Option<Facts> {
    let current = r.facts.get(&ISSUE)?;
    issue_after(r, current).map(|next| facts_after_approval(next, current))
}

/// Carries the run's issue and reports it as approved. Leaves the outcome
/// out where another issue follows.
fn carry_last_approved(r: &Run<TestStage>) -> Option<Facts> {
    let current = r.facts.get(&ISSUE)?;
    issue_after(r, current)
        .is_none()
        .then(|| facts_after_approval(current, current))
}

/// Carries the owner's words for the issues where the owner named them.
/// Leaves the outcome out where fewer than two units wait, because the
/// owner then has no unit to choose.
fn carry_named_issues(r: &Run<TestStage>) -> Option<Facts> {
    if r.situation.units.len() < 2 {
        return None;
    }
    let mut f = Facts::default();
    if let Some(words) = &r.situation.named_issues {
        f.insert(&ISSUES, words.clone());
    }
    Some(f)
}

/// Says whether the run's issue has no choice yet. Each outcome that leads
/// to `Ask` carries an issue, so a run without one does not reach this
/// test.
fn lacks_choice(r: &Run<TestStage>) -> bool {
    let choice = r
        .facts
        .get(&ISSUE)
        .and_then(|i| r.facts.get(&CHOICES).and_then(|c| c.get(i)));
    choice.is_none()
}

/// Returns the step, `Preview` or `Show`, that the run showed last for its
/// issue, or `Show` where it showed neither.
fn last_shown(r: &Run<TestStage>) -> TestStep {
    r.facts
        .get(&ISSUE)
        .and_then(|i| r.facts.get(&LAST_SHOWN).and_then(|l| l.get(i)))
        .and_then(|s| step_named::<TestStage>(s.as_str()))
        .unwrap_or(TestStep::Show)
}

/// Returns the parts of a step named `base` that shows the owner the work,
/// with the part on the handover after it for a session that can be handed
/// over. `Preview` and `Show` are the steps of this table whose text has a
/// part that a capability adds.
fn show_parts(base: &'static str, r: &Run<TestStage>) -> Vec<&'static str> {
    let mut parts = vec![base];
    if r.capabilities.contains(Capability::Handover) {
        parts.push("handover");
    }
    parts
}

/// Returns the row of a public step that always applies.
fn public_row(
    name: &'static str,
    title: &'static str,
    params: &'static [Parameter],
    parts: fn(&Run<TestStage>) -> Vec<&'static str>,
    outcomes: Vec<Outcome<TestStage>>,
) -> StepRow<TestStage> {
    StepRow {
        name,
        title,
        visibility: Visibility::Public,
        params,
        parts,
        outcomes,
        applies: None,
    }
}

/// Returns the row of `List`, which the entry prints where the run has
/// issues.
fn list_row() -> StepRow<TestStage> {
    StepRow {
        name: "list",
        title: "The issues of this run",
        visibility: Visibility::EntryOnly,
        params: &[],
        parts: |_| vec!["list"],
        outcomes: vec![
            Outcome {
                label: "work on the first issue",
                to: Destination::Fixed(TestStep::Ask),
                shows: SHOWS_ISSUE,
                pick: carry_first_issue,
            },
            Outcome {
                label: "the owner named the unit",
                to: Destination::Open,
                shows: SHOWS_UNIT,
                pick: carry_named_issues,
            },
        ],
        applies: None,
    }
}

/// Returns the row of `Reply`, which acts on the owner's reply to what
/// `Preview` or `Show` showed.
fn reply_row() -> StepRow<TestStage> {
    public_row(
        "reply",
        "Act on the owner's reply",
        ISSUE_ONLY,
        |_| vec!["reply"],
        vec![
            Outcome {
                label: "the owner approved, and an issue follows",
                to: Destination::Fixed(TestStep::Ask),
                shows: SHOWS_ISSUE_AND_APPROVED,
                pick: carry_next_issue,
            },
            Outcome {
                label: "the owner asked for changes",
                to: Destination::Computed(last_shown),
                shows: SHOWS_ISSUE,
                pick: carry_issue,
            },
            Outcome {
                label: "the owner approved the last issue",
                to: Destination::Fixed(TestStep::Report),
                shows: SHOWS_ISSUE_AND_APPROVED,
                pick: carry_last_approved,
            },
        ],
    )
}

impl Stage for TestStage {
    type Step = TestStep;
    type Situation = Situation;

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

    fn row(s: TestStep) -> StepRow<Self> {
        match s {
            TestStep::Stop => StepRow {
                name: "stop",
                title: "No issue to work on",
                visibility: Visibility::EntryOnly,
                params: &[],
                parts: |_| vec!["stop"],
                outcomes: Vec::new(),
                applies: None,
            },
            TestStep::List => list_row(),
            TestStep::Ask => StepRow {
                name: "ask",
                title: "Ask for a choice",
                visibility: Visibility::Public,
                params: ISSUE_AND_APPROVED,
                parts: |_| vec!["ask"],
                outcomes: vec![Outcome {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Work),
                    shows: SHOWS_CHOICE,
                    pick: carry_issue,
                }],
                applies: Some(lacks_choice),
            },
            TestStep::Work => public_row(
                "work",
                "Work on the issue",
                WORK_PARAMS,
                |_| vec!["work"],
                vec![Outcome {
                    label: "the work is done",
                    to: Destination::Fixed(TestStep::Show),
                    shows: SHOWS_ISSUE,
                    pick: carry_issue,
                }],
            ),
            // A run reaches this step by its name, or through the computed
            // outcome of `Reply` where the run showed it last.
            TestStep::Preview => public_row(
                "preview",
                "Show a preview",
                ISSUE_ONLY,
                |r| show_parts("preview", r),
                vec![Outcome {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    shows: SHOWS_ISSUE,
                    pick: carry_issue,
                }],
            ),
            TestStep::Show => public_row(
                "show",
                "Show the work",
                ISSUE_ONLY,
                |r| show_parts("show", r),
                vec![Outcome {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Reply),
                    shows: SHOWS_ISSUE,
                    pick: carry_issue,
                }],
            ),
            TestStep::Reply => reply_row(),
            TestStep::Report => public_row(
                "report",
                "Post the report",
                ISSUE_AND_APPROVED,
                |_| vec!["report"],
                Vec::new(),
            ),
        }
    }

    fn entry(r: &Run<Self>) -> TestStep {
        if r.situation.issues.is_empty() {
            TestStep::Stop
        } else {
            TestStep::List
        }
    }

    /// Derives the unit of a call of `open` where only one unit waits. For a
    /// call of a step, it keeps the call's choice under the call's issue,
    /// and records `Preview` or `Show` as the step shown last for the issue.
    fn derive_facts(t: Target<Self>, situation: &Situation, mut f: Facts) -> Facts {
        match t {
            Target::Open => {
                // With one waiting unit, the owner need not name it.
                if let ([u], None) = (situation.units.as_slice(), f.get(&UNIT)) {
                    f.insert(&UNIT, *u);
                }
            }
            Target::Step(s) => {
                let issue = f.get(&ISSUE).cloned();
                // The choice holds for one call, and the run keeps it under
                // the issue that the call was for. The two facts of a step
                // below do not depend on each other.
                if let (Some(i), Some(c)) = (&issue, f.get(&CHOICE).copied()) {
                    let choices = f.get(&CHOICES).cloned().unwrap_or_default();
                    f.insert(&CHOICES, choices.with(i.clone(), c));
                }
                // `last_shown` reads this for the outcome back to the step
                // shown last. That is the step of the two that the run called
                // last, so the call records it.
                if let (Some(i), TestStep::Preview | TestStep::Show) = (issue, s) {
                    let shown = Slug(Self::row(s).name.to_owned());
                    let last = f.get(&LAST_SHOWN).cloned().unwrap_or_default();
                    f.insert(&LAST_SHOWN, last.with(i, shown));
                }
            }
        }
        f
    }
}
