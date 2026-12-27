//! The work items of a unit and the statuses that a step earns, as the
//! event of a step carries them. A step gives a status by being called, so
//! the event of the step carries the status before the session does the work
//! of that step. `doc/stages.md` says which step gives each status, and what
//! the brief and the lessons of a unit are.

use std::collections::BTreeSet;
use std::fmt;

#[cfg(test)]
use proptest::prelude::*;
use serde::{Deserialize, Serialize};

use crate::slug::Slug;
#[cfg(test)]
use crate::slug::drawn_slug;
use crate::word_enum::WordEnum;

/// Why a text is no status of a work item.
#[derive(Debug)]
pub struct NotAWorkItemStatus {
    pub text: String,
}

impl fmt::Display for NotAWorkItemStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no status of a work item, which is one of {}",
            self.text,
            WorkItemStatus::words().join(", ")
        )
    }
}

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
    /// Its pull request landed, and the merge stage did what follows, such as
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
    type Error = NotAWorkItemStatus;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::from_word(&s).ok_or(NotAWorkItemStatus { text: s })
    }
}

impl From<WorkItemStatus> for String {
    fn from(s: WorkItemStatus) -> Self {
        s.word().to_owned()
    }
}

/// How far the brief of a unit has come (ADR-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BriefStatus {
    /// The seed stage reached the step that writes the brief.
    Seeded,
    /// The plan stage reported the approved plans.
    Planned,
}

/// How far the lessons of a unit have come (ADR-26).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LessonsStatus {
    /// The build stage reached its report with every work item reviewed,
    /// and the lessons are not written yet.
    Waiting,
    /// The retrospective reached the step that records the lessons.
    Recorded,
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

/// All work items of a unit in landing order, which is the order in which
/// their pull requests land. Each slug is there once, because the read model
/// finds a work item by its slug. Only `try_from` builds one.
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
    /// Returns the work items in landing order.
    pub fn as_slice(&self) -> &[WorkItem] {
        &self.0
    }
}

#[cfg(test)]
pub fn drawn_work_item_status() -> impl Strategy<Value = WorkItemStatus> {
    prop::sample::select(WorkItemStatus::ALL)
}

#[cfg(test)]
pub fn drawn_brief_status() -> impl Strategy<Value = BriefStatus> {
    prop::sample::select(vec![BriefStatus::Seeded, BriefStatus::Planned])
}

#[cfg(test)]
pub fn drawn_lessons_status() -> impl Strategy<Value = LessonsStatus> {
    prop::sample::select(vec![LessonsStatus::Waiting, LessonsStatus::Recorded])
}

/// Draws a work item.
#[cfg(test)]
pub fn drawn_work_item() -> impl Strategy<Value = WorkItem> {
    let short_slug = prop::sample::select(vec!["a", "b", "c"])
        .prop_map(|t| Slug::try_from(t.to_owned()).expect("a letter is a slug"));
    (
        // Half of the draws take one of three short slugs, so that two
        // lists of one test often name the same work item.
        prop_oneof![short_slug, drawn_slug()],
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
