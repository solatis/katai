use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    BriefStatus, Event, EventId, EventKind, FIRST_VERSION, KindVersion, LessonsStatus,
    NoPreviousVersion, RecordedEvent, WorkItems, WorkUnitLog,
};
use crate::files::ResolvedPath;
use crate::repository_state::RepositoryState;
use crate::slug::Slug;

/// The id of a run. A run is named by the id of the event that started it
/// (ADR-5), and this type keeps that id apart from the id of any other
/// event, so that the id of a step's event cannot stand for a run. Only
/// `started_by` and the read of a line build one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(EventId);

impl RunId {
    /// Returns the id of the run that the recorded event `e` started, or
    /// `None` where `e` starts no run.
    pub fn started_by(e: &RecordedEvent) -> Option<Self> {
        matches!(e.event, Event::RunStarted(_)).then_some(Self(e.id))
    }
}

/// The `start` of another stage that led to a run of `setup`, because a setting
/// of that stage was missing. The last step of `setup` prints the same `start`
/// again from it (ADR-10).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeferredStart {
    /// The name of the stage that was started, as `katai step <stage>` carries
    /// it.
    pub stage: String,
    /// The text of each option of the stage that the `start` carried, by its
    /// name. `--work-unit` is none of them.
    pub options: BTreeMap<String, String>,
}

/// A run of a stage started in the unit of the log. The id of this event
/// names the run in the events that follow (ADR-5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStarted {
    /// The stage's name, as `katai step <stage>` carries it.
    pub stage: String,
    /// The resolved path of the worktree that the run works in, which may
    /// be a linked worktree. The comment of `ResolvedPath` says who
    /// can build one.
    pub worktree: ResolvedPath,
    /// The `start` that led to this run, where it is a run of `setup` that the
    /// `start` of another stage started. It is `None` for every other run, also
    /// for one of `setup` that was started by its own name (ADR-26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deferred_start: Option<DeferredStart>,
}

impl KindVersion for RunStarted {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for RunStarted {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for RunStarted {
    const NAME: &'static str = "run_started";
    type Log = WorkUnitLog;
}

impl From<RunStarted> for Event {
    fn from(k: RunStarted) -> Self {
        Self::RunStarted(k)
    }
}

/// The call that led to a step, with each value in the form in which its key
/// writes it. A call of a step that equals it counts as the same call run again,
/// because its answer can have been lost. A real second pass with the same
/// options cannot be told from that (ADR-10). Two calls that equal it do not
/// count as a repeat. One is a `start`, because every `start` writes its step.
/// The other is a command in `commands_to_itself` once the run no longer offers
/// it. A call of that command gets the step's own text for the first time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordedCall {
    // A `start` and a call of the first step print one step, and only the
    // target tells the two calls apart.
    /// `start`, or the name of the step that the call named.
    pub target: String,
    /// The text of each option of the stage that the call carried, by its name.
    /// `--work-unit` is none of them.
    pub options: BTreeMap<String, String>,
}

/// What a step changed about the owner's review of a pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewChange {
    /// The message with the review went out.
    Shown,
    /// The owner asked for changes, so the review has to be shown again.
    ChangesRequested,
}

/// A change of the review of the pull request of the work item `work_item`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkItemReviewChange {
    pub work_item: Slug,
    pub change: ReviewChange,
}

/// A session invoked a step of a run, and the run is at that step from
/// this event on. The event says that the step's text was given, and not
/// that a session read it (ADR-26).
/// A stage declares a key for each value of its run state
/// (`steps::StateKey`), and the event holds each value as text under the
/// name of its key.
/// `work_items`, `brief_status`, `lessons_status` and `review_change` say what
/// the step changed about the unit. They are in this event, so that a step and
/// what it changed are one line, which a crash cannot separate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepInvoked {
    /// The run that the step belongs to. This is not the id of this
    /// event, which the line holds outside `data`.
    pub run: RunId,
    /// The run's stage, which the event of the run's start holds too, so
    /// that this line can be read without that one.
    pub stage: String,
    /// The step's name, as a command line carries it.
    pub step: String,
    /// The call that led to the step.
    pub call: RecordedCall,
    /// Each command from the step to itself that the step printed for this call,
    /// where it leaves no option to the agent. A step that asks for a missing
    /// setting prints one, for the session to run once the setting is recorded.
    /// By then the step no longer offers it, and a call of it gets the step's own
    /// text and writes the next event of the step (ADR-10).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands_to_itself: Vec<RecordedCall>,
    /// The text of each value that the run keeps after the step, by the
    /// name of its key. After a restart, the next step starts from `step`
    /// and these values.
    pub run_values: BTreeMap<String, String>,
    /// The text of each value that held for this call only, by the name
    /// of its key, such as the work item that the call reported as
    /// approved. The server needs them to print this step again.
    pub step_values: BTreeMap<String, String>,
    /// What katai read from the repository for the call that led to the step
    /// (ADR-24). Where the call read nothing, this is `None`, and the text of the
    /// step was made from the latest state that an earlier step of the run
    /// recorded. A repeat of the step uses the same state (ADR-10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_state: Option<RepositoryState>,
    /// Whether the server puts the frame, the introduction to a run, into the
    /// text of this call. A repeated call of the step writes no event, and
    /// prints the frame again where this is true (ADR-26).
    pub with_frame: bool,
    /// Every work item of the unit, where the step changed anything about them, or `None`
    /// where it changed nothing. A work item that the list leaves out is no longer part of
    /// the unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_items: Option<WorkItems>,
    /// The status that the step gave the brief, where it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief_status: Option<BriefStatus>,
    /// The status that the step gave the lessons, where it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lessons_status: Option<LessonsStatus>,
    /// What the step changed about the review of a pull request, where it changed anything.
    /// That the owner's approval was withdrawn is not here, because the status of the work
    /// item says it by going from `reviewed` back to `approved`.
    // Temporary: no step gives one until the stage `build` is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_change: Option<WorkItemReviewChange>,
}

impl KindVersion for StepInvoked {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for StepInvoked {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for StepInvoked {
    const NAME: &'static str = "step_invoked";
    type Log = WorkUnitLog;
}

impl From<StepInvoked> for Event {
    fn from(k: StepInvoked) -> Self {
        Self::StepInvoked(Box::new(k))
    }
}

/// A run ended. The unit's read model marks the run as ended from this event
/// on. The event says no reason for the end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunEnded {
    /// The run that ended.
    pub run: RunId,
    /// The run's stage, as in `StepInvoked`.
    pub stage: String,
}

impl KindVersion for RunEnded {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for RunEnded {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for RunEnded {
    const NAME: &'static str = "run_ended";
    type Log = WorkUnitLog;
}

impl From<RunEnded> for Event {
    fn from(k: RunEnded) -> Self {
        Self::RunEnded(k)
    }
}

/// Draws the name of a stage, of a step or of a key: a short word of
/// lowercase letters.
#[cfg(test)]
fn drawn_name() -> impl proptest::strategy::Strategy<Value = String> {
    "[a-z]{1,8}"
}

/// Draws the text of a recorded value: any short text, also an empty one
/// and one with a comma, `=` or a line feed.
#[cfg(test)]
pub fn drawn_value_text() -> impl proptest::strategy::Strategy<Value = String> {
    use proptest::prelude::*;
    // `.` draws no line feed, so the second pattern names one.
    prop_oneof![".{0,8}", "[a-z,=\n]{0,8}"]
}

/// Draws a map of recorded values, as `run_values` or `step_values` holds
/// one.
#[cfg(test)]
fn drawn_values() -> impl proptest::strategy::Strategy<Value = BTreeMap<String, String>> {
    proptest::collection::btree_map(drawn_name(), drawn_value_text(), 0..=3)
}

/// Draws the start of a run of any stage. Its deferred start is drawn too,
/// although only a run of `setup` has one.
#[cfg(test)]
pub fn drawn_run_started() -> impl proptest::strategy::Strategy<Value = RunStarted> {
    use proptest::prelude::*;
    let deferred_start = (drawn_name(), drawn_values())
        .prop_map(|(stage, options)| DeferredStart { stage, options });
    (
        drawn_name(),
        super::tests::a_resolved_path(),
        prop::option::of(deferred_start),
    )
        .prop_map(|(stage, worktree, deferred_start)| RunStarted {
            stage,
            worktree,
            deferred_start,
        })
}

/// Draws the id of a run that no event started.
#[cfg(test)]
fn drawn_run_id() -> impl proptest::strategy::Strategy<Value = RunId> {
    use proptest::prelude::*;
    super::tests::an_event_id().prop_map(RunId)
}

/// Draws a call of a step or of `start`. Its target is any word.
#[cfg(test)]
fn drawn_recorded_call() -> impl proptest::strategy::Strategy<Value = RecordedCall> {
    use proptest::prelude::*;
    (drawn_name(), drawn_values()).prop_map(|(target, options)| RecordedCall { target, options })
}

/// Draws a change of the review of any work item.
#[cfg(test)]
fn drawn_review_change() -> impl proptest::strategy::Strategy<Value = WorkItemReviewChange> {
    use super::work_item::drawn_work_item_slug;
    use proptest::prelude::*;
    let change = prop::sample::select(vec![ReviewChange::Shown, ReviewChange::ChangesRequested]);
    (drawn_work_item_slug(), change)
        .prop_map(|(work_item, change)| WorkItemReviewChange { work_item, change })
}

/// Draws a `StepInvoked` event of any run.
#[cfg(test)]
pub fn drawn_step_invoked() -> impl proptest::strategy::Strategy<Value = StepInvoked> {
    use super::work_item::{drawn_brief_status, drawn_lessons_status, drawn_work_items};
    use crate::repository_state::drawn_repository_state;
    use proptest::prelude::*;
    (
        drawn_run_id(),
        drawn_name(),
        drawn_name(),
        drawn_recorded_call(),
        prop::collection::vec(drawn_recorded_call(), 0..=2),
        drawn_values(),
        drawn_values(),
        prop::option::of(drawn_repository_state()),
        any::<bool>(),
        prop::option::of(drawn_work_items()),
        // A tuple of strategies has twelve parts at most.
        (
            prop::option::of(drawn_brief_status()),
            prop::option::of(drawn_lessons_status()),
            prop::option::of(drawn_review_change()),
        ),
    )
        .prop_map(
            |(
                run,
                stage,
                step,
                call,
                commands_to_itself,
                run_values,
                step_values,
                repo_state,
                with_frame,
                work_items,
                (brief_status, lessons_status, review_change),
            )| StepInvoked {
                run,
                stage,
                step,
                call,
                commands_to_itself,
                run_values,
                step_values,
                repo_state,
                with_frame,
                work_items,
                brief_status,
                lessons_status,
                review_change,
            },
        )
}

/// Draws a `RunEnded` event of any run.
#[cfg(test)]
pub fn drawn_run_ended() -> impl proptest::strategy::Strategy<Value = RunEnded> {
    use proptest::prelude::*;
    (drawn_run_id(), drawn_name()).prop_map(|(run, stage)| RunEnded { run, stage })
}
