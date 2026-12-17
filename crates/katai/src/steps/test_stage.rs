//! The table of test steps: a small stage with one step for each kind of
//! behavior that katai's stages need, such as a step that a run skips, a
//! destination computed from the run, an outcome back to `open` and a part
//! that a capability adds. The tests of the table run on it.
//! Temporary: it is part of the binary and not of the tests, because the
//! server, `katai serve`, is to offer it to a person who tries the steps by
//! hand. No command reaches it until `katai step` serves a stage, and the
//! dead-code attributes on `mod steps` cover it until then.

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
/// a merge style, so that a value per issue can join the texts of its
/// values and split them again.
pub trait Token: FactValue {}

impl Token for Slug {}

/// A value per issue, such as the merge style of each issue. Its text is
/// `<slug>=<value>` per issue, joined by commas, as `a=squash,b=fast-forward`,
/// and the empty text holds no issue.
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

/// How an issue's pull request lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeStyle {
    FastForward,
    Squash,
    MergeCommit,
}

impl Choices for MergeStyle {
    const ALL: &'static [Self] = &[Self::FastForward, Self::Squash, Self::MergeCommit];

    fn word(self) -> &'static str {
        match self {
            Self::FastForward => "fast-forward",
            Self::Squash => "squash",
            Self::MergeCommit => "merge-commit",
        }
    }
}

impl Token for MergeStyle {}

/// What the test stage read for a call: the issues in landing order, the
/// numbers of the units whose build has not started, and the words with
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
// A call reports the merge style of its issue for one step, and
// `derive_facts` keeps it in `styles` under that issue, which the later
// steps read.
pub const MERGE_STYLE: Key<MergeStyle> = Key::for_step("merge-style");
pub const STYLES: Key<ByIssue<MergeStyle>> = Key::for_run("styles");
// Each value is the name of the review step that the run showed last for
// the issue. A step's name has the form of a slug.
pub const LAST_REVIEW: Key<ByIssue<Slug>> = Key::for_run("last-review");
pub const REVIEWED: Key<Slug> = Key::for_step("reviewed");

/// The steps of the test stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStep {
    Stop,
    Issues,
    AskStyle,
    Build,
    HowItWorks,
    Review,
    Answer,
    Message,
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

// The outcomes of `Answer` that show `reviewed` lead to `AskStyle` and
// `Message`, and a run that skips `AskStyle` lands on `Build`. Each of the
// three accepts `reviewed`, and `Build` lists it among its own options.
const ISSUE_AND_REVIEWED: &[Parameter] = &[
    Parameter {
        key: ISSUE.spec(),
        need: Need::Required,
    },
    Parameter {
        key: REVIEWED.spec(),
        need: Need::Optional,
    },
];

const BUILD_PARAMS: &[Parameter] = &[
    Parameter {
        key: ISSUE.spec(),
        need: Need::Required,
    },
    Parameter {
        key: MERGE_STYLE.spec(),
        need: Need::Optional,
    },
    Parameter {
        key: REVIEWED.spec(),
        need: Need::Optional,
    },
];

// The options that each outcome's command shows.

const SHOWS_ISSUE: &[CommandOption] = &[CommandOption {
    key: ISSUE.spec(),
    source: Source::Run,
}];

const SHOWS_ISSUE_AND_REVIEWED: &[CommandOption] = &[
    CommandOption {
        key: ISSUE.spec(),
        source: Source::Run,
    },
    CommandOption {
        key: REVIEWED.spec(),
        source: Source::Run,
    },
];

const SHOWS_MERGE_STYLE: &[CommandOption] = &[
    CommandOption {
        key: ISSUE.spec(),
        source: Source::Run,
    },
    CommandOption {
        key: MERGE_STYLE.spec(),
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
/// `reviewed` as the issue that the owner approved.
fn facts_after_review(issue: &Slug, reviewed: &Slug) -> Facts {
    let mut f = issue_facts(issue);
    f.insert(&REVIEWED, reviewed.clone());
    f
}

/// Carries the issue after the run's issue, and reports the run's issue as
/// reviewed. Leaves the outcome out where no issue follows.
fn carry_next_issue(r: &Run<TestStage>) -> Option<Facts> {
    let current = r.facts.get(&ISSUE)?;
    issue_after(r, current).map(|next| facts_after_review(next, current))
}

/// Carries the run's issue and reports it as reviewed. Leaves the outcome
/// out where another issue follows.
fn carry_last_reviewed(r: &Run<TestStage>) -> Option<Facts> {
    let current = r.facts.get(&ISSUE)?;
    issue_after(r, current)
        .is_none()
        .then(|| facts_after_review(current, current))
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

/// Says whether the run's issue has no merge style yet. Each outcome that
/// leads to `AskStyle` carries an issue, so a run without one does not
/// reach this test.
fn lacks_style(r: &Run<TestStage>) -> bool {
    let style = r
        .facts
        .get(&ISSUE)
        .and_then(|i| r.facts.get(&STYLES).and_then(|s| s.get(i)));
    style.is_none()
}

/// Returns the review that the run showed last for its issue, or `Review`
/// where it showed none.
fn last_review(r: &Run<TestStage>) -> TestStep {
    r.facts
        .get(&ISSUE)
        .and_then(|i| r.facts.get(&LAST_REVIEW).and_then(|l| l.get(i)))
        .and_then(|s| step_named::<TestStage>(s.as_str()))
        .unwrap_or(TestStep::Review)
}

/// Returns the parts of a review step named `base`, with the part on the
/// handover after it for a session that can be handed over. The two review
/// steps are the steps of this table whose text has a part that a
/// capability adds.
fn review_parts(base: &'static str, r: &Run<TestStage>) -> Vec<&'static str> {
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

/// Returns the row of `Issues`, which the entry prints where the run has
/// issues.
fn issues_row() -> StepRow<TestStage> {
    StepRow {
        name: "issues",
        title: "The issues of this run",
        visibility: Visibility::EntryOnly,
        params: &[],
        parts: |_| vec!["issues"],
        outcomes: vec![
            Outcome {
                label: "build the first issue",
                to: Destination::Fixed(TestStep::AskStyle),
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

/// Returns the row of `Answer`, which acts on the owner's answer to a
/// review.
fn answer_row() -> StepRow<TestStage> {
    public_row(
        "answer",
        "Act on the owner's answer",
        ISSUE_ONLY,
        |_| vec!["answer"],
        vec![
            Outcome {
                label: "the owner approved, and an issue follows",
                to: Destination::Fixed(TestStep::AskStyle),
                shows: SHOWS_ISSUE_AND_REVIEWED,
                pick: carry_next_issue,
            },
            Outcome {
                label: "the owner asked for changes",
                to: Destination::Computed(last_review),
                shows: SHOWS_ISSUE,
                pick: carry_issue,
            },
            Outcome {
                label: "the owner approved the last issue",
                to: Destination::Fixed(TestStep::Message),
                shows: SHOWS_ISSUE_AND_REVIEWED,
                pick: carry_last_reviewed,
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
        TestStep::Issues,
        TestStep::AskStyle,
        TestStep::Build,
        TestStep::HowItWorks,
        TestStep::Review,
        TestStep::Answer,
        TestStep::Message,
    ];

    const OPEN_PARAMS: &'static [Parameter] = OPEN_PARAMS;

    fn row(s: TestStep) -> StepRow<Self> {
        match s {
            TestStep::Stop => StepRow {
                name: "stop",
                title: "Nothing to build",
                visibility: Visibility::EntryOnly,
                params: &[],
                parts: |_| vec!["stop"],
                outcomes: Vec::new(),
                applies: None,
            },
            TestStep::Issues => issues_row(),
            TestStep::AskStyle => StepRow {
                name: "ask-style",
                title: "Ask for the merge style",
                visibility: Visibility::Public,
                params: ISSUE_AND_REVIEWED,
                parts: |_| vec!["ask-style"],
                outcomes: vec![Outcome {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Build),
                    shows: SHOWS_MERGE_STYLE,
                    pick: carry_issue,
                }],
                applies: Some(lacks_style),
            },
            TestStep::Build => public_row(
                "build",
                "Build the issue",
                BUILD_PARAMS,
                |_| vec!["build"],
                vec![Outcome {
                    label: "the build is done",
                    to: Destination::Fixed(TestStep::Review),
                    shows: SHOWS_ISSUE,
                    pick: carry_issue,
                }],
            ),
            // A run reaches this step by its name, or through the computed
            // outcome of `Answer` where the run showed it last.
            TestStep::HowItWorks => public_row(
                "how-it-works",
                "Show how it works",
                ISSUE_ONLY,
                |r| review_parts("how-it-works", r),
                vec![Outcome {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Answer),
                    shows: SHOWS_ISSUE,
                    pick: carry_issue,
                }],
            ),
            TestStep::Review => public_row(
                "review",
                "Show the review",
                ISSUE_ONLY,
                |r| review_parts("review", r),
                vec![Outcome {
                    label: "the owner answered",
                    to: Destination::Fixed(TestStep::Answer),
                    shows: SHOWS_ISSUE,
                    pick: carry_issue,
                }],
            ),
            TestStep::Answer => answer_row(),
            TestStep::Message => public_row(
                "message",
                "Post the message",
                ISSUE_AND_REVIEWED,
                |_| vec!["message"],
                Vec::new(),
            ),
        }
    }

    fn entry(r: &Run<Self>) -> TestStep {
        if r.situation.issues.is_empty() {
            TestStep::Stop
        } else {
            TestStep::Issues
        }
    }

    /// Derives the unit of a call of `open` where only one unit waits. For a
    /// call of a step, it keeps the call's merge style under the call's
    /// issue, and records a review step as the review shown last for the
    /// issue. The two facts of a step do not depend on each other.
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
                // The merge style holds for one call, and the run keeps it
                // under the issue that the call was for.
                if let (Some(i), Some(m)) = (&issue, f.get(&MERGE_STYLE).copied()) {
                    let styles = f.get(&STYLES).cloned().unwrap_or_default();
                    f.insert(&STYLES, styles.with(i.clone(), m));
                }
                // `last_review` reads this for the outcome back to a review.
                // The review that the run showed last is the review step
                // that it called last, so the call records it.
                if let (Some(i), TestStep::HowItWorks | TestStep::Review) = (issue, s) {
                    let shown = Slug(Self::row(s).name.to_owned());
                    let last = f.get(&LAST_REVIEW).cloned().unwrap_or_default();
                    f.insert(&LAST_REVIEW, last.with(i, shown));
                }
            }
        }
        f
    }
}
