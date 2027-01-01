//! The work items of a unit and the statuses that a step earns, as the
//! event of a step carries them. A step gives a status by being called, so
//! the event of the step carries the status before the session does the work
//! of that step. `doc/stages.md` says which step gives each status, and what
//! the brief and the lessons of a unit are. The file also has the event that
//! says what happened to a work item between two steps, and the one that puts a
//! wrong status right.

use std::collections::BTreeSet;
use std::fmt;

#[cfg(test)]
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Event, EventKind, FIRST_VERSION, KindVersion, NoPreviousVersion, WorkUnitLog};
use crate::slug::Slug;
#[cfg(test)]
use crate::slug::drawn_slug;
use crate::word_enum::{UnknownWordError, WordEnum, parse_word};

/// How far a work item has come (ADR-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum WorkItemStatus {
    /// Its plan is being written or waits for the owner.
    Draft,
    /// The owner approved its plan or left that review out. A work item returns
    /// to this status where the merge withdraws the owner's approval of its
    /// pull request.
    Approved,
    /// The owner approved the review of its pull request or left it out, or the
    /// pull request was merged outside the stages. The merge stage still has to
    /// close the ticket of such a work item.
    Reviewed,
    /// Its pull request was merged, and the merge stage did what follows, such as
    /// closing its ticket.
    Merged,
}

impl WordEnum for WorkItemStatus {
    /// The statuses in the order in which a work item passes them.
    const ALL: &'static [Self] = &[Self::Draft, Self::Approved, Self::Reviewed, Self::Merged];

    // serde writes and reads a status through this word, so a line of the log
    // and `katai status` name it alike.
    fn word(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Approved => "approved",
            Self::Reviewed => "reviewed",
            Self::Merged => "merged",
        }
    }
}

impl TryFrom<String> for WorkItemStatus {
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "status of a work item")
    }
}

impl From<WorkItemStatus> for String {
    fn from(s: WorkItemStatus) -> Self {
        s.word().to_owned()
    }
}

/// How far the brief of a unit has come (ADR-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum BriefStatus {
    /// The seed stage reached the step that writes the brief.
    Seeded,
    /// The plan stage reported the approved plans.
    Planned,
}

impl WordEnum for BriefStatus {
    /// The statuses in the order in which a brief passes them.
    const ALL: &'static [Self] = &[Self::Seeded, Self::Planned];

    fn word(self) -> &'static str {
        match self {
            Self::Seeded => "seeded",
            Self::Planned => "planned",
        }
    }
}

impl TryFrom<String> for BriefStatus {
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "status of a brief")
    }
}

impl From<BriefStatus> for String {
    fn from(s: BriefStatus) -> Self {
        s.word().to_owned()
    }
}

/// How far the lessons of a unit have come (ADR-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum LessonsStatus {
    /// The build stage reached its report with every work item reviewed,
    /// and the lessons are not written yet.
    Waiting,
    /// The retrospective reached the step that records the lessons.
    Recorded,
}

impl WordEnum for LessonsStatus {
    /// The statuses in the order in which the lessons pass them.
    const ALL: &'static [Self] = &[Self::Waiting, Self::Recorded];

    fn word(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Recorded => "recorded",
        }
    }
}

impl TryFrom<String> for LessonsStatus {
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "status of the lessons")
    }
}

impl From<LessonsStatus> for String {
    fn from(s: LessonsStatus) -> Self {
        s.word().to_owned()
    }
}

/// A work item of a unit as an event lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkItem {
    pub slug: Slug,
    /// The ticket as its tracker writes it, such as `#116`, or `None` for a
    /// work item without one. It is text, because a tracker other than
    /// GitHub has other keys, such as `ABC-12`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    /// `None` until the plan stage reaches the step that writes the plan of
    /// the work item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<WorkItemStatus>,
}

/// A list of work items is refused, because two of them have the slug
/// `slug`.
#[derive(Debug)]
pub struct DuplicateWorkItem {
    pub slug: Slug,
}

impl fmt::Display for DuplicateWorkItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the list names the work item `{}` twice", self.slug)
    }
}

/// All work items of a unit, in the merge order that held when the list was written. The
/// order can change after that. The lines `Base:` of the plans hold the present one, so
/// nothing is decided from the order here (ADR-40). Each slug is there once, because the
/// read model finds a work item by its slug. Only `try_from` builds one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<WorkItem>", into = "Vec<WorkItem>")]
pub struct WorkItems(Vec<WorkItem>);

impl TryFrom<Vec<WorkItem>> for WorkItems {
    type Error = DuplicateWorkItem;

    /// Refuses a list that names one slug twice, with that slug.
    fn try_from(items: Vec<WorkItem>) -> Result<Self, Self::Error> {
        let mut seen = BTreeSet::new();
        match items.iter().find(|i| !seen.insert(&i.slug)) {
            Some(i) => Err(DuplicateWorkItem {
                slug: i.slug.clone(),
            }),
            None => Ok(Self(items)),
        }
    }
}

impl From<WorkItems> for Vec<WorkItem> {
    fn from(w: WorkItems) -> Self {
        w.0
    }
}

impl WorkItems {
    /// Returns the work items in the order of the list.
    pub fn as_slice(&self) -> &[WorkItem] {
        &self.0
    }
}

/// Why a text is no id of a commit.
#[derive(Debug)]
pub struct NotACommitId {
    pub text: String,
}

impl fmt::Display for NotACommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no id of a commit, which has 40 or 64 hex digits in lower case",
            self.text
        )
    }
}

/// The id of a commit, as git prints it in full: 40 hex digits in lower case,
/// or 64 in a repository that uses SHA-256.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CommitId(String);

impl TryFrom<String> for CommitId {
    type Error = NotACommitId;

    /// Refuses a text of another length or with another character, such as an
    /// abbreviated id.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let is_hex = s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if matches!(s.len(), 40 | 64) && is_hex {
            Ok(Self(s))
        } else {
            Err(NotACommitId { text: s })
        }
    }
}

impl From<CommitId> for String {
    fn from(c: CommitId) -> Self {
        c.0
    }
}

impl CommitId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the first seven digits, for a line that a person reads and for the
    /// name of the worktree that katai makes for the readers of a change. Two commits can have the same ones, so whoever
    /// looks for a commit compares the whole id.
    pub fn abbreviated(&self) -> &str {
        // git abbreviates to seven digits in a small repository.
        &self.0[..7]
    }
}

/// Counts of findings are refused, because `open` is more than `total`.
#[derive(Debug)]
pub struct MoreOpenFindingsThanFindings {
    pub total: u32,
    pub open: u32,
}

impl fmt::Display for MoreOpenFindingsThanFindings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} findings of checks are open, and there are only {}",
            self.open, self.total
        )
    }
}

/// The two counts as a line of the log holds them, before they are compared.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCheckFindingCounts {
    total: u32,
    open: u32,
}

/// How many findings the checks of a work item have, and how many of them are open.
/// A finding is what a reader, the subagent that runs a check, reports in its
/// answer as wrong or as a question. A claim that the reader could not break is no
/// finding and is not counted. A finding is open until a line below the answer
/// closes it. A line with the word `question` only says that the owner decides, and the
/// finding stays open until a second line says what the owner's answer led to (ADR-18).
/// There are never more open findings than findings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawCheckFindingCounts")]
pub struct CheckFindingCounts {
    total: u32,
    open: u32,
}

impl TryFrom<RawCheckFindingCounts> for CheckFindingCounts {
    type Error = MoreOpenFindingsThanFindings;

    fn try_from(r: RawCheckFindingCounts) -> Result<Self, Self::Error> {
        let RawCheckFindingCounts { total, open } = r;
        if open <= total {
            Ok(Self { total, open })
        } else {
            Err(MoreOpenFindingsThanFindings { total, open })
        }
    }
}

impl CheckFindingCounts {
    /// Counts `open` findings that are open and `closed` other ones.
    pub fn from_open_and_closed(open: u32, closed: u32) -> Self {
        Self {
            total: open + closed,
            open,
        }
    }

    pub fn total(self) -> u32 {
        self.total
    }

    pub fn open(self) -> u32 {
        self.open
    }
}

/// What happened to a work item, with the commit that it concerns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkItemActivity {
    /// Work on it started. `commit` is the head of its branch at that moment.
    Started { commit: CommitId },
    /// The tasks of its checks were written, each of which tells a reader what to
    /// check. The readers read the code at `commit`. For checks of the change it is the
    /// head of the branch, and for checks of the plan the commit of the unit's base
    /// branch. `findings` counts those of the checks that were answered before.
    ChecksPrepared {
        commit: CommitId,
        findings: CheckFindingCounts,
    },
    /// An answer to the check `check` was submitted. `commit` is the one that its
    /// reader read. Any slug is taken, because a log can name a check that this
    /// katai does not have.
    CheckAnswerSubmitted {
        commit: CommitId,
        check: Slug,
        findings: CheckFindingCounts,
    },
    /// Its branch was pushed, with `commit` as its head. `findings` is `None` where its
    /// checks are not prepared yet.
    Pushed {
        commit: CommitId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        findings: Option<CheckFindingCounts>,
    },
}

/// Something happened to a work item outside a step. The event changes no
/// status and no holder, and katai decides nothing from it, so a lost event does
/// no harm. It is there for `katai status` and for a person who reads the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkItemActivityRecorded {
    pub work_item: Slug,
    pub activity: WorkItemActivity,
}

impl KindVersion for WorkItemActivityRecorded {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkItemActivityRecorded {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for WorkItemActivityRecorded {
    const NAME: &'static str = "work_item_activity_recorded";
    type Log = WorkUnitLog;
}

impl From<WorkItemActivityRecorded> for Event {
    fn from(k: WorkItemActivityRecorded) -> Self {
        Self::WorkItemActivityRecorded(k)
    }
}

/// The status that a correction gives, with what it is a status of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StatusCorrection {
    Brief(BriefStatus),
    Lessons(LessonsStatus),
    WorkItem {
        work_item: Slug,
        status: WorkItemStatus,
    },
}

/// What a correction did to the unit beside the status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleChange {
    /// The corrected status completed the work of a unit in flight, which is one
    /// that is neither finished nor archived.
    Finished,
    /// The corrected status left open work in a finished unit, which is in
    /// flight again.
    Reopened,
}

/// A wrong status was put right by a command, on the owner's word, and not by a
/// step that earned it. `meta` names the session where one ran the command, and
/// no session where the owner ran it in a terminal. The status and what it does
/// to the unit are one event, so that no crash leaves one without the other
/// (ADR-26).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusCorrected {
    pub correction: StatusCorrection,
    /// `None` where the unit stays in flight, or stays archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle_change: Option<LifecycleChange>,
}

impl KindVersion for StatusCorrected {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for StatusCorrected {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for StatusCorrected {
    const NAME: &'static str = "status_corrected";
    type Log = WorkUnitLog;
}

impl From<StatusCorrected> for Event {
    fn from(k: StatusCorrected) -> Self {
        Self::StatusCorrected(k)
    }
}

#[cfg(test)]
pub fn drawn_work_item_status() -> impl Strategy<Value = WorkItemStatus> {
    prop::sample::select(WorkItemStatus::ALL)
}

#[cfg(test)]
pub fn drawn_brief_status() -> impl Strategy<Value = BriefStatus> {
    prop::sample::select(BriefStatus::ALL)
}

#[cfg(test)]
pub fn drawn_lessons_status() -> impl Strategy<Value = LessonsStatus> {
    prop::sample::select(LessonsStatus::ALL)
}

/// Draws the slug of a work item. Half of the draws take one of three short
/// slugs, so that two lists or events of one test often name the same work
/// item.
#[cfg(test)]
fn drawn_work_item_slug() -> impl Strategy<Value = Slug> {
    let short_slug = prop::sample::select(vec!["a", "b", "c"])
        .prop_map(|t| Slug::try_from(t.to_owned()).expect("a letter is a slug"));
    prop_oneof![short_slug, drawn_slug()]
}

/// Draws a work item.
#[cfg(test)]
pub fn drawn_work_item() -> impl Strategy<Value = WorkItem> {
    (
        drawn_work_item_slug(),
        prop::option::of("#[0-9]{1,4}|[A-Z]{2,4}-[0-9]{1,4}"),
        prop::option::of(drawn_work_item_status()),
    )
        .prop_map(|(slug, ticket, status)| WorkItem {
            slug,
            ticket,
            status,
        })
}

/// Draws the work items of a unit: up to four with different slugs, in a
/// drawn order.
#[cfg(test)]
pub fn drawn_work_items() -> impl Strategy<Value = WorkItems> {
    prop::collection::vec(drawn_work_item(), 0..=4).prop_map(|mut items| {
        // Of the drawn work items with one slug, the first stays.
        let mut seen = BTreeSet::new();
        items.retain(|i| seen.insert(i.slug.clone()));
        WorkItems::try_from(items).expect("each slug is there once")
    })
}

/// Draws the id of a commit, with the length of SHA-1 or of SHA-256.
#[cfg(test)]
fn drawn_commit_id() -> impl Strategy<Value = CommitId> {
    "[0-9a-f]{40}|[0-9a-f]{64}"
        .prop_map(|t| CommitId::try_from(t).expect("the pattern draws an id of a commit"))
}

/// Draws counts of any size, with at most as many open findings as findings.
#[cfg(test)]
fn drawn_check_finding_counts() -> impl Strategy<Value = CheckFindingCounts> {
    any::<u32>()
        .prop_flat_map(|total| (Just(total), 0..=total))
        .prop_map(|(total, open)| CheckFindingCounts { total, open })
}

/// Draws an event that says what happened to any work item.
#[cfg(test)]
pub fn drawn_work_item_activity_recorded() -> impl Strategy<Value = WorkItemActivityRecorded> {
    let started = drawn_commit_id().prop_map(|commit| WorkItemActivity::Started { commit });
    let prepared = (drawn_commit_id(), drawn_check_finding_counts())
        .prop_map(|(commit, findings)| WorkItemActivity::ChecksPrepared { commit, findings });
    let submitted = (
        drawn_commit_id(),
        drawn_slug(),
        drawn_check_finding_counts(),
    )
        .prop_map(
            |(commit, check, findings)| WorkItemActivity::CheckAnswerSubmitted {
                commit,
                check,
                findings,
            },
        );
    let pushed = (
        drawn_commit_id(),
        prop::option::of(drawn_check_finding_counts()),
    )
        .prop_map(|(commit, findings)| WorkItemActivity::Pushed { commit, findings });
    let activity = prop_oneof![started, prepared, submitted, pushed];
    (drawn_work_item_slug(), activity).prop_map(|(work_item, activity)| WorkItemActivityRecorded {
        work_item,
        activity,
    })
}

/// Draws a correction of any status, with any change of the unit or none.
#[cfg(test)]
pub fn drawn_status_corrected() -> impl Strategy<Value = StatusCorrected> {
    let correction = prop_oneof![
        drawn_brief_status().prop_map(StatusCorrection::Brief),
        drawn_lessons_status().prop_map(StatusCorrection::Lessons),
        (drawn_work_item_slug(), drawn_work_item_status())
            .prop_map(|(work_item, status)| StatusCorrection::WorkItem { work_item, status }),
    ];
    let change = prop::sample::select(vec![LifecycleChange::Finished, LifecycleChange::Reopened]);
    (correction, prop::option::of(change)).prop_map(|(correction, lifecycle_change)| {
        StatusCorrected {
            correction,
            lifecycle_change,
        }
    })
}
