//! The read model is what the logs say, folded in memory. It says where
//! everything stands, and the program builds it from the logs alone.
//!
//! Each log is folded into a read model of its own, without a look at the
//! read model of another (ADR-5):
//! - The root log folds into the repositories, each known by the path of
//!   its main worktree.
//! - A unit's log folds into its unit.
//!
//! Each log also has a `LogCursor`, which holds the offset up to which the
//! log is folded into its read model. A read takes the lines after that
//! offset and applies each event to the read model. A query on the read
//! model is answered with a copy of only what it asks.
//!
//! The server's start catches each log up from its first line and opens it
//! for writes. For a unit it also looks whether each file that the unit's
//! events name is there.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::event::{
    AgentSession, AgentSessionKey, ArtifactManifest, BriefStatus, DeferredStart, Event, EventId,
    LessonsStatus, LifecycleChange, LineError, Log, RecordedCall, RecordedEvent, ReviewChange,
    RootLog, RunId, StatusCorrection, StepInvoked, WorkItem, WorkItemActivity,
    WorkItemReviewChange, WorkItemStatus, WorkItems, WorkUnitLog, artifact_manifest_of,
};
use crate::files::{
    FileError, MainWorktreePath, ResolvedPath, WorkUnitKey, claim_work_unit_folder,
    list_work_unit_folders, make_folder, paths_eq_ignore_case, root_log_path, work_unit_log_path,
    work_units_folder,
};
use crate::log::{
    EventBatch, LogError, MissingFile, OpenLog, Truncation, missing_files, open_log,
    read_events_after,
};
use crate::repository_state::RepositoryState;
use crate::slug::Slug;
use crate::word_enum::WordEnum;

#[cfg(test)]
pub(crate) mod tests;

/// A repository, as the first event of its main worktree names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    /// The name of its folder in the data folder, as `feed-518cce`.
    pub folder_name: String,
    /// Its main worktree, spelled as it was when it was recorded.
    pub main_worktree: MainWorktreePath,
}

/// The step that a run is at: what the latest event of a step of the run says
/// of the step itself. The work items and the statuses of that event are in
/// the `WorkUnit`, because a later step of another run may have changed them.
/// The repository state that the step was printed from is in the `Run`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunStep {
    /// The step's name, as a command line carries it.
    pub step: String,
    /// The call that led to the step.
    pub call: RecordedCall,
    /// Each command from the step to itself that the step printed for that
    /// call.
    pub commands_to_itself: Vec<RecordedCall>,
    /// The text of each value that the run keeps after the step, by the name
    /// of its key. The values of the step are recorded texts, because the fold
    /// knows no stage, and `steps::parse_run_state` reads them for a stage.
    pub run_values: BTreeMap<String, String>,
    /// The text of each value that held for that call only, by the name of its
    /// key.
    pub step_values: BTreeMap<String, String>,
    /// Whether the text of that call had the frame, the introduction to a run.
    pub with_frame: bool,
}

/// A run of a stage in a unit, as the events of the run built it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// The run's id, which is the id of the event that started the run
    /// (ADR-5).
    pub id: RunId,
    /// The stage's name.
    pub stage: String,
    /// The worktree that the run was started in. A session that picks the run up
    /// may work in another one. This field then stays as it is, and only the working
    /// folder in the events of that session shows the other worktree.
    pub worktree: ResolvedPath,
    /// The `start` of another stage that led to the run, where it is a run of
    /// `setup` that such a `start` started.
    pub deferred_start: Option<DeferredStart>,
    /// The step that the run is at with the values of that step, or `None`
    /// before the run's first step.
    pub current_step: Option<RunStep>,
    /// What katai last read from git and the code host for a step of the run, or
    /// `None` where it read nothing for any. The text of `current_step` was made
    /// from it, because a text can name what was read, such as the stage that the
    /// unit waits for.
    pub repo_state: Option<RepositoryState>,
    /// Whether an event ended the run.
    pub ended: bool,
}

/// A status with the time from which it held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedStatus<S> {
    pub status: S,
    /// The time of the event that changed the status to this one. Where a
    /// later event repeats the status, the time stays. Where one returns to
    /// it after another status, the read model gets a second `TimedStatus`.
    pub since: Timestamp,
}

/// Returns the latest of `statuses`, or `None` where there is none.
pub fn latest_status<S: Copy>(statuses: &[TimedStatus<S>]) -> Option<S> {
    statuses.last().map(|t| t.status)
}

/// A work item as the read model of its unit holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItemState {
    pub slug: Slug,
    pub ticket: Option<String>,
    /// The statuses that it went through, the latest last. An event that
    /// lists the work item without a status clears them. An event that
    /// leaves the work item out of its list drops it from the read model, and
    /// it has no earlier status where a later event lists it again.
    pub statuses: Vec<TimedStatus<WorkItemStatus>>,
    /// The latest thing that happened to it outside a step, or `None` where no
    /// event said so. It stays where an event lists the work item again, and
    /// goes where one leaves the work item out.
    pub latest_activity: Option<WorkItemActivity>,
    /// Whether the owner was shown the review of its present pull request.
    pub is_review_shown: bool,
}

/// The owner's review of the pull request of a work item. The two fields are apart, because
/// a repaired pull request can be shown again while its approval is still withdrawn.
// Temporary: only the tests read it until the server lists the work items of a unit.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no route answers with the reviews yet")
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItemReview {
    /// Whether the present pull request was shown to the owner.
    pub is_shown: bool,
    /// Whether the status went from `reviewed` back to `approved`.
    pub approval_withdrawn: bool,
}

/// Says whether the last of `statuses` withdrew the owner's approval of the pull request.
fn is_approval_withdrawn(statuses: &[TimedStatus<WorkItemStatus>]) -> bool {
    latest_status(statuses) == Some(WorkItemStatus::Approved)
        && statuses
            .iter()
            .any(|s| s.status == WorkItemStatus::Reviewed)
}

impl WorkItemState {
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no route answers with the reviews yet")
    )]
    pub fn review(&self) -> WorkItemReview {
        WorkItemReview {
            is_shown: self.is_review_shown,
            approval_withdrawn: is_approval_withdrawn(&self.statuses),
        }
    }
}

/// Where a unit stands as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkUnitLifecycleState {
    /// Work on it goes on or waits.
    InFlight,
    /// It was given up, and can be taken back.
    Archived,
    /// Its work is done: the event `WorkUnitFinished`, or a correction, said that
    /// every work item is merged and the lessons are recorded.
    Finished,
}

impl WorkUnitLifecycleState {
    /// The state in which a unit begins.
    pub const INITIAL: Self = Self::InFlight;
}

impl WordEnum for WorkUnitLifecycleState {
    const ALL: &'static [Self] = &[Self::InFlight, Self::Archived, Self::Finished];

    /// Returns the state in the words that a command prints. The answers of the
    /// server write `in-flight` with a hyphen, by the derive above.
    fn word(self) -> &'static str {
        match self {
            Self::InFlight => "in flight",
            Self::Archived => "archived",
            Self::Finished => "finished",
        }
    }
}

impl From<LifecycleChange> for WorkUnitLifecycleState {
    /// Returns the state in which the change `c` leaves the unit.
    fn from(c: LifecycleChange) -> Self {
        match c {
            LifecycleChange::Finished => Self::Finished,
            LifecycleChange::Reopened => Self::InFlight,
        }
    }
}

/// The last step of a `LastHolder` in the unit.
#[derive(Clone, Debug, PartialEq)]
pub struct LastHolderStep {
    pub stage: String,
    pub step: String,
    /// The folder in which the session invoked it, or `None` where the event
    /// names none. A later event of the session does not change it. When the
    /// session starts a stage in another unit, it releases this one, and the event
    /// of the release names the folder in which it works on the other unit.
    pub working_folder: Option<ResolvedPath>,
}

/// The session that held a unit last, with what it did there. Where a session
/// takes the unit back from another session, only what it does from then on
/// counts.
#[derive(Clone, Debug, PartialEq)]
pub struct LastHolder {
    pub session: AgentSessionKey,
    /// Whether the session let go of the unit. While it did not, it is the
    /// holder of the unit.
    pub is_released: bool,
    /// The time of the last event that it caused in the unit, or else of the
    /// event that gave it the unit.
    pub last_event_at: Timestamp,
    /// The last step that it invoked, or `None` where it invoked none.
    pub last_step: Option<LastHolderStep>,
}

/// A unit whose log holds the event that started it.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkUnit {
    /// The id of the event that started it.
    pub start_event_id: EventId,
    /// The session that took the unit last. It stays after that session let go
    /// of the unit. It is `None` where no session ever held the unit.
    pub last_holder: Option<LastHolder>,
    /// Whether the unit is in flight, archived or finished.
    pub lifecycle_state: WorkUnitLifecycleState,
    /// The unit's runs, in the order in which the log started them.
    pub runs: Vec<Run>,
    /// The work items of the latest event that lists them, in the order of that list.
    /// `WorkItems` says why this need not be the merge order.
    pub work_items: Vec<WorkItemState>,
    /// The statuses that the brief went through, the latest last.
    pub brief_statuses: Vec<TimedStatus<BriefStatus>>,
    /// The statuses that the lessons went through, the latest last.
    pub lessons_statuses: Vec<TimedStatus<LessonsStatus>>,
    /// The unit's artifacts, the files that its stages write, each with the
    /// copy by which the latest step named it. The next step compares the
    /// files on the disk with these copies.
    pub artifact_manifest: ArtifactManifest,
}

/// A run that has not ended, as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfinishedRun {
    pub stage: String,
    /// The name of the step that the run is at, or `None` before its first
    /// step.
    pub current_step: Option<String>,
}

/// What a list shows of a unit. It is not the whole unit, because a list
/// would then copy every run and every artifact. The answers to `katai status` and
/// to `katai work-unit list` carry it, so a field added here also reaches the
/// bodies of these two routes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkUnitSummary {
    /// The session that holds the unit, which gets the owner's replies in it, or
    /// `None` where no session does.
    pub holder: Option<AgentSessionKey>,
    /// Whether the unit is in flight, archived or finished.
    pub lifecycle_state: WorkUnitLifecycleState,
    /// The work items in the order of `WorkUnit::work_items`, each with its latest status.
    pub work_items: Vec<WorkItem>,
    /// The latest thing that happened to each work item outside a step. A work
    /// item without such an event is not in the map. The map stands beside the
    /// list, because an older command refuses an unknown field in an entry of
    /// the list and passes over one here (ADR-4). The answer of an older server
    /// lacks the map, and a command then reads an empty one.
    #[serde(default)]
    pub latest_activity: BTreeMap<Slug, WorkItemActivity>,
    /// The latest status of the brief, or `None` where no event gave one. The
    /// statuses in this summary are part of what decides which stage the unit
    /// waits for.
    pub brief_status: Option<BriefStatus>,
    pub lessons_status: Option<LessonsStatus>,
    /// The unfinished run that started last, or `None` where the unit has no
    /// run yet or every run ended.
    pub latest_unfinished_run: Option<UnfinishedRun>,
}

impl WorkUnit {
    /// Returns the session that holds the unit, which gets the owner's replies in
    /// it, or `None` where no session does.
    pub fn holder(&self) -> Option<&AgentSessionKey> {
        self.last_holder
            .as_ref()
            .filter(|h| !h.is_released)
            .map(|h| &h.session)
    }

    /// Returns the runs that have not ended, the one that started last first.
    pub fn unfinished_runs(&self) -> impl Iterator<Item = &Run> {
        self.runs.iter().rev().filter(|r| !r.ended)
    }

    /// Returns the run of `stage` that has not ended, or `None` where the
    /// unit has none.
    pub fn unfinished_run(&self, stage: &str) -> Option<&Run> {
        // The `start` of a stage picks an unfinished run of the stage up and
        // starts no second one (ADR-26). So a stage has one at most, with two
        // exceptions. The event that starts a run can reach the disk and then
        // fail to be read back, and the same `start` run again starts another.
        // The fold checks nothing, so a log that a person edited can hold
        // several too. The one that started last is then the run.
        self.unfinished_runs().find(|r| r.stage == stage)
    }

    /// Returns what a list shows of the unit.
    pub fn summary(&self) -> WorkUnitSummary {
        WorkUnitSummary {
            holder: self.holder().cloned(),
            lifecycle_state: self.lifecycle_state,
            work_items: self
                .work_items
                .iter()
                .map(|w| WorkItem {
                    slug: w.slug.clone(),
                    ticket: w.ticket.clone(),
                    status: latest_status(&w.statuses),
                })
                .collect(),
            latest_activity: self
                .work_items
                .iter()
                .filter_map(|w| Some((w.slug.clone(), w.latest_activity.clone()?)))
                .collect(),
            brief_status: latest_status(&self.brief_statuses),
            lessons_status: latest_status(&self.lessons_statuses),
            // A unit has a second unfinished run while `setup` runs for the
            // stage that led to it (ADR-26). `setup` started last, and the work
            // is there until it ends.
            latest_unfinished_run: self.unfinished_runs().next().map(|r| UnfinishedRun {
                stage: r.stage.clone(),
                current_step: r.current_step.as_ref().map(|s| s.step.clone()),
            }),
        }
    }
}

/// Returns the run of `u` whose id is `run`, or `None` where `u` holds no
/// such run.
fn run_mut(u: &mut WorkUnit, run: RunId) -> Option<&mut Run> {
    u.runs.iter_mut().find(|r| r.id == run)
}

/// Adds the status `s` to the end of `statuses`, with `at`, the time of its
/// event. It adds nothing where the latest status is `s` already.
fn add_status<S: PartialEq>(statuses: &mut Vec<TimedStatus<S>>, s: S, at: Timestamp) {
    if statuses.last().is_none_or(|latest| latest.status != s) {
        statuses.push(TimedStatus {
            status: s,
            since: at,
        });
    }
}

/// Adds the status `s` to `w`, as `add_status` does. Where it withdraws the owner's
/// approval, the review counts as not shown, because the repair is new code.
fn add_work_item_status(w: &mut WorkItemState, s: WorkItemStatus, at: Timestamp) {
    let count_before = w.statuses.len();
    add_status(&mut w.statuses, s, at);
    // Later events repeat the status `approved`. Only the one that brought it withdrew
    // the approval, and the repair can have been shown since.
    if w.statuses.len() > count_before && is_approval_withdrawn(&w.statuses) {
        w.is_review_shown = false;
    }
}

/// Returns the unit's work items after an event that lists `latest`.
/// `earlier` holds the work items before the event, and `at` is the event's
/// time. A work item that `latest` leaves out is dropped.
fn work_item_states(
    earlier: &[WorkItemState],
    latest: &WorkItems,
    at: Timestamp,
) -> Vec<WorkItemState> {
    latest
        .as_slice()
        .iter()
        .map(|i| {
            // The search goes by the slug, so a work item keeps its statuses, its
            // latest activity and its review where it only moved in the order or
            // got its ticket.
            let before = earlier.iter().find(|w| w.slug == i.slug);
            let mut state = WorkItemState {
                slug: i.slug.clone(),
                ticket: i.ticket.clone(),
                statuses: before.map_or_else(Vec::new, |w| w.statuses.clone()),
                latest_activity: before.and_then(|w| w.latest_activity.clone()),
                is_review_shown: before.is_some_and(|w| w.is_review_shown),
            };
            // A work item that `latest` lists without a status has none,
            // also where `earlier` gave it one, because the latest list
            // counts.
            match i.status {
                Some(s) => add_work_item_status(&mut state, s, at),
                None => state.statuses.clear(),
            }
            state
        })
        .collect()
}

/// Returns what the event `i` says of the step that its run is at from then
/// on.
fn run_step_of(i: &StepInvoked) -> RunStep {
    RunStep {
        step: i.step.clone(),
        call: i.call.clone(),
        commands_to_itself: i.commands_to_itself.clone(),
        run_values: i.run_values.clone(),
        step_values: i.step_values.clone(),
        with_frame: i.with_frame,
    }
}

/// Applies `c` to the review of the work item that it names.
fn apply_review_change(work_items: &mut [WorkItemState], c: &WorkItemReviewChange) {
    // A change for a work item that the unit does not have changes none, as an
    // activity of such a work item does.
    if let Some(w) = work_items.iter_mut().find(|w| w.slug == c.work_item) {
        w.is_review_shown = match c.change {
            ReviewChange::Shown => true,
            ReviewChange::ChangesRequested => false,
        };
    }
}

/// Applies to `u` what the step `i` changed about the unit: its work items,
/// the statuses of its brief and its lessons, and the review of a pull
/// request. `at` is the time of the step's event.
fn apply_step_changes(u: &mut WorkUnit, i: &StepInvoked, at: Timestamp) {
    // An event without the list says nothing of the work items, so they
    // stay, and an empty list drops them all.
    if let Some(latest) = &i.work_items {
        u.work_items = work_item_states(&u.work_items, latest, at);
    }
    if let Some(s) = i.brief_status {
        add_status(&mut u.brief_statuses, s, at);
    }
    if let Some(s) = i.lessons_status {
        add_status(&mut u.lessons_statuses, s, at);
    }
    // This comes after the work items, because the step can show the review of one whose
    // approval its status withdraws.
    if let Some(c) = &i.review_change {
        apply_review_change(&mut u.work_items, c);
    }
}

/// Applies the correction `c` to `u`, with `at`, the time of its event. Where `c`
/// names a work item that `u` does not have, it changes nothing. No command writes
/// such an event, because each checks the work item first. The command that
/// corrects a status also calls this function before it writes, on a copy of the
/// unit, to find out what the correction leads to.
pub(crate) fn apply_correction(u: &mut WorkUnit, c: &StatusCorrection, at: Timestamp) {
    match c {
        StatusCorrection::Brief(s) => add_status(&mut u.brief_statuses, *s, at),
        StatusCorrection::Lessons(s) => add_status(&mut u.lessons_statuses, *s, at),
        StatusCorrection::WorkItem { work_item, status } => {
            if let Some(w) = u.work_items.iter_mut().find(|w| w.slug == *work_item) {
                add_work_item_status(w, *status, at);
            }
        }
    }
}

/// Updates the last holder of `u` from the event `e`, where that session caused
/// it: the time of its last event and, where `e` invokes a step, its last step.
/// Changes nothing where `e` came from another session or from none.
fn update_last_holder(u: &mut WorkUnit, e: &RecordedEvent) {
    let session = e.meta.agent.as_ref().map(AgentSession::key);
    // An earlier session can still call a step, because a step checks no holder.
    // Its event does not count, because what is kept here is about the session
    // that took the unit last.
    let Some(h) = u
        .last_holder
        .as_mut()
        .filter(|h| Some(&h.session) == session.as_ref())
    else {
        return;
    };
    h.last_event_at = e.at;
    if let Event::StepInvoked(i) = &e.event {
        h.last_step = Some(LastHolderStep {
            stage: i.stage.clone(),
            step: i.step.clone(),
            working_folder: e.meta.working_folder.clone(),
        });
    }
}

/// Puts the unit of `s` into the state `l`. It changes nothing where the log
/// holds no event that started the unit.
fn set_lifecycle_state(s: &mut Option<WorkUnit>, l: WorkUnitLifecycleState) {
    if let Some(u) = s {
        u.lifecycle_state = l;
    }
}

/// Returns the repository whose main worktree is `main_worktree`, or `None` where
/// the root log names none.
fn repository_by_main_worktree<'a>(
    s: &'a [Repository],
    main_worktree: &MainWorktreePath,
) -> Option<&'a Repository> {
    s.iter()
        .find(|r| paths_eq_ignore_case(r.main_worktree.as_path(), main_worktree.as_path()))
}

/// A log whose events fold into a read model of its own, which only its
/// projection holds and which a query reads.
pub trait Folds: Log + Clone + Send + Sync + 'static {
    /// The read model of the log's events.
    type ReadModel: fmt::Debug + Send + 'static;
    /// A question that the projection answers on the read model.
    type Query: Send + 'static;
    /// The answer to a query: a copy of only what it asks.
    type Answer: Send + 'static;

    /// Applies one recorded event of the log to `s` and returns it. It
    /// writes no file and sends nothing. In the program only `apply_lines`
    /// calls it, so that every event reaches the read model from its log on
    /// the disk (ADR-5).
    fn apply(s: Self::ReadModel, e: &RecordedEvent) -> Self::ReadModel;

    /// Answers `q` on `s` with a copy of only what it asks.
    fn answer(s: &Self::ReadModel, q: &Self::Query) -> Self::Answer;
}

/// What a request asks of the root log.
#[derive(Debug)]
pub enum RootQuery {
    /// The repository whose main worktree is at this path, in any case of
    /// its letters. The answer has one entry at most.
    RepositoryByMainWorktree(MainWorktreePath),
    /// Every repository that katai recorded.
    AllRepositories,
}

/// What a request asks of a unit's log.
#[derive(Debug)]
pub enum WorkUnitQuery {
    /// The unit, where an event started it.
    WholeWorkUnit,
}

impl Folds for RootLog {
    /// The repositories that the root log names, in the order of their first
    /// lines. No answer depends on that order.
    type ReadModel = Vec<Repository>;
    type Query = RootQuery;
    type Answer = Vec<Repository>;

    fn apply(mut s: Vec<Repository>, e: &RecordedEvent) -> Vec<Repository> {
        match &e.event {
            // Two requests at one moment can both record a worktree. The
            // first line counts, so that both get one repository.
            Event::RepositorySeen(r) => {
                if repository_by_main_worktree(&s, &r.main_worktree).is_none() {
                    s.push(Repository {
                        folder_name: r.folder_name.clone(),
                        main_worktree: r.main_worktree.clone(),
                    });
                }
            }
            // An event of a unit's kind cannot come here, because the read
            // of the root log refuses such a line and the compiler refuses
            // such a write. The kinds are listed by name, so that a new kind
            // does not compile until it has a case.
            Event::WorkUnitStarted(_)
            | Event::WorkUnitAcquired(_)
            | Event::WorkUnitReleased(_)
            | Event::WorkUnitArchived(_)
            | Event::WorkUnitRestored(_)
            | Event::WorkUnitFinished(_)
            | Event::RunStarted(_)
            | Event::StepInvoked(_)
            | Event::RunEnded(_)
            | Event::WorkItemActivityRecorded(_)
            | Event::StatusCorrected(_) => {}
        }
        s
    }

    fn answer(s: &Vec<Repository>, q: &RootQuery) -> Vec<Repository> {
        match q {
            RootQuery::RepositoryByMainWorktree(c) => repository_by_main_worktree(s, c)
                .cloned()
                .into_iter()
                .collect(),
            RootQuery::AllRepositories => s.clone(),
        }
    }
}

impl Folds for WorkUnitLog {
    type ReadModel = Option<WorkUnit>;
    type Query = WorkUnitQuery;
    type Answer = Option<WorkUnit>;

    fn apply(mut s: Option<WorkUnit>, e: &RecordedEvent) -> Option<WorkUnit> {
        match &e.event {
            // Only the first event that starts the unit counts. A second
            // one changes nothing, so the id that a unit holds never
            // changes.
            Event::WorkUnitStarted(_) => {
                return s.or(Some(WorkUnit {
                    start_event_id: e.id,
                    last_holder: None,
                    lifecycle_state: WorkUnitLifecycleState::INITIAL,
                    runs: Vec::new(),
                    work_items: Vec::new(),
                    brief_statuses: Vec::new(),
                    lessons_statuses: Vec::new(),
                    artifact_manifest: ArtifactManifest::new(),
                }));
            }
            Event::WorkUnitAcquired(a) => {
                if let Some(u) = &mut s {
                    match &mut u.last_holder {
                        // The session that held the unit last takes it back, and
                        // what is known of it there still holds.
                        Some(h) if h.session == a.holder => h.is_released = false,
                        // The unit has one holder at a time, so the session
                        // replaces whichever one held it (ADR-22).
                        last => {
                            *last = Some(LastHolder {
                                session: a.holder.clone(),
                                is_released: false,
                                last_event_at: e.at,
                                last_step: None,
                            });
                        }
                    }
                }
            }
            Event::WorkUnitReleased(r) => {
                // Only the session that the event names lets go, so a release
                // that comes after another session took the unit changes
                // nothing.
                if let Some(u) = &mut s
                    && let Some(h) = &mut u.last_holder
                    && h.session == r.holder
                {
                    h.is_released = true;
                }
            }
            // The latest event that changes the lifecycle state counts, one of
            // these three or a correction, whatever the unit was before it. The
            // command that writes one checks whether the unit may change so, and
            // the fold does not.
            Event::WorkUnitArchived(_) => {
                set_lifecycle_state(&mut s, WorkUnitLifecycleState::Archived);
            }
            Event::WorkUnitRestored(_) => {
                set_lifecycle_state(&mut s, WorkUnitLifecycleState::InFlight);
            }
            Event::WorkUnitFinished(_) => {
                set_lifecycle_state(&mut s, WorkUnitLifecycleState::Finished);
            }
            Event::RunStarted(r) => {
                // The event of the unit's start is the first that a unit's
                // log gets. In a log without it, the read model has no unit
                // that could hold the run, and the run is dropped.
                if let (Some(u), Some(id)) = (&mut s, RunId::started_by(e)) {
                    // The id of this event names the run. The run joins
                    // the end also where a run of its stage has not ended.
                    u.runs.push(Run {
                        id,
                        stage: r.stage.clone(),
                        worktree: r.worktree.clone(),
                        deferred_start: r.deferred_start.clone(),
                        current_step: None,
                        repo_state: None,
                        ended: false,
                    });
                }
            }
            Event::StepInvoked(i) => {
                // An event whose run the unit does not have changes no run and
                // none of the unit's work items, because the check that refuses
                // an event belongs to the command that writes it (ADR-5).
                if let Some(u) = &mut s
                    && let Some(r) = run_mut(u, i.run)
                {
                    // The run is at this step from now on. The fold does
                    // not check whether the run has ended, because that
                    // check belongs to the command too.
                    r.current_step = Some(run_step_of(i));
                    // An event without a state leaves the earlier one, because
                    // its step was printed from that one.
                    if let Some(repo) = &i.repo_state {
                        r.repo_state = Some(repo.clone());
                    }
                    apply_step_changes(u, i, e.at);
                    // The artifacts belong to the unit and not to the run,
                    // because every stage works in one folder.
                    u.artifact_manifest = artifact_manifest_of(&e.files);
                }
            }
            // An event whose run the unit does not have changes no run, as at
            // `StepInvoked`.
            Event::RunEnded(n) => {
                if let Some(r) = s.as_mut().and_then(|u| run_mut(u, n.run)) {
                    r.ended = true;
                }
            }
            // An event for a work item that the unit does not have changes no
            // work item, for the reason that stands at `StepInvoked`.
            Event::WorkItemActivityRecorded(a) => {
                if let Some(u) = &mut s
                    && let Some(w) = u.work_items.iter_mut().find(|w| w.slug == a.work_item)
                {
                    w.latest_activity = Some(a.activity.clone());
                }
            }
            Event::StatusCorrected(c) => {
                if let Some(u) = &mut s {
                    apply_correction(u, &c.correction, e.at);
                }
                // A finish makes the unit finished, and a reopening puts it back in
                // flight.
                if let Some(change) = c.lifecycle_change {
                    set_lifecycle_state(&mut s, change.into());
                }
            }
            // An event of the root log's kind cannot come here, because the
            // read of a unit's log refuses such a line and the compiler
            // refuses such a write. The kind is listed by name, so that a
            // new kind does not compile until it has a case.
            Event::RepositorySeen(_) => {}
        }
        // This comes after the match, because the match may put another session
        // into `last_holder`, and the event counts for the one that is there now.
        if let Some(u) = &mut s {
            update_last_holder(u, e);
        }
        s
    }

    fn answer(s: &Option<WorkUnit>, q: &WorkUnitQuery) -> Option<WorkUnit> {
        match q {
            WorkUnitQuery::WholeWorkUnit => s.clone(),
        }
    }
}

/// Returns the number that the next unit of the repository whose folder is
/// named `repository_folder_name` asks for: one more than the highest of the
/// `known` units, the usable ones and the damaged ones, and 1 for a
/// repository without a unit.
///
/// # Panics
///
/// Panics where a known unit of that repository has the number `u32::MAX`.
/// The numbers start at 1, and no repository holds four billion units.
pub fn next_work_unit_number<'a>(
    known: impl IntoIterator<Item = &'a WorkUnitKey>,
    repository_folder_name: &str,
) -> u32 {
    known
        .into_iter()
        .filter(|u| u.repository_folder_name == repository_folder_name)
        .map(|u| u.number)
        .max()
        // A release build does not check a plain `+` and would give number 0
        // after the highest one.
        .map_or(1, |highest| {
            highest
                .checked_add(1)
                .expect("no known unit has the highest number there is")
        })
}

/// Takes the number of a new unit of the repository whose folder is named
/// `repository_folder_name`, by making the unit's folder, and returns the
/// unit's key, whose folder `work_unit_folder` names. The number is the
/// first free one after the highest of the `known` units. Fails as
/// `claim_work_unit_folder` does.
///
/// # Panics
///
/// Panics as `next_work_unit_number` and `claim_work_unit_folder` do.
pub fn claim_work_unit_number<'a>(
    data_folder: &Path,
    known: impl IntoIterator<Item = &'a WorkUnitKey>,
    repository_folder_name: &str,
) -> Result<WorkUnitKey, FileError> {
    let number = claim_work_unit_folder(
        &work_units_folder(data_folder, repository_folder_name),
        next_work_unit_number(known, repository_folder_name),
    )?;
    Ok(WorkUnitKey {
        repository_folder_name: repository_folder_name.to_owned(),
        number,
    })
}

/// A reader's position in one log: where the log lies, which log it is,
/// and how far a read model has applied the log.
#[derive(Debug)]
pub struct LogCursor<L> {
    path: PathBuf,
    log: L,
    /// The offset in bytes after the line feed of the last line that was
    /// applied, so that a read after it starts at a whole line.
    offset: u64,
    /// The number of lines before `offset`, so that a line that cannot be
    /// read is named by its line in the file.
    line_count: usize,
}

impl<L> LogCursor<L> {
    /// Returns the cursor of the log `log` at `path` that has applied none
    /// of its lines yet.
    pub(crate) fn new(path: PathBuf, log: L) -> Self {
        Self {
            path,
            log,
            offset: 0,
            line_count: 0,
        }
    }

    /// Returns the offset after the last line that the cursor applied.
    pub(crate) fn offset(&self) -> u64 {
        self.offset
    }
}

/// What `catch_up` gives beside the read model: the cursor moved past the
/// lines that it read, or the error of the read.
pub type CatchUpResult<L> = Result<LogCursor<L>, LogError>;

/// Applies each event of `lines`, the lines of the log of `c` after its
/// offset, to `m`, and returns the read model with the cursor moved past the
/// lines. It is the one way an event reaches a read model.
fn apply_lines<L: Folds>(
    m: L::ReadModel,
    c: &LogCursor<L>,
    lines: &EventBatch,
) -> (L::ReadModel, LogCursor<L>) {
    let m = lines.events.iter().fold(m, L::apply);
    let moved = LogCursor {
        path: c.path.clone(),
        log: c.log.clone(),
        offset: lines.offset,
        line_count: lines.line_count,
    };
    (m, moved)
}

/// Reads the lines of the log of `c` after its offset and applies each
/// event to `m`, and returns the read model with the cursor moved past the
/// lines. It looks for no file that an event names. Only a start does
/// that. Where the read fails, it returns `m` unchanged beside the error.
pub fn catch_up<L: Folds>(m: L::ReadModel, c: &LogCursor<L>) -> (L::ReadModel, CatchUpResult<L>) {
    // The events are applied only once the whole read succeeded, so a log
    // with a line that cannot be read changes nothing in the read model, and
    // its cursor stays where it was.
    match read_events_after(&c.path, &c.log, c.offset, c.line_count) {
        Ok(lines) => {
            let (m, moved) = apply_lines(m, c, &lines);
            (m, Ok(moved))
        }
        Err(e) => (m, Err(e)),
    }
}

/// A log as a load leaves it: its cursor, the read model that the cursor's
/// reads built, and the log open for writes at the cursor's offset.
#[derive(Debug)]
pub struct LoadedLog<L: Folds> {
    pub cursor: LogCursor<L>,
    pub read_model: L::ReadModel,
    pub writable_log: OpenLog<L>,
}

/// Opens the log of the cursor `c` for writes at the offset that `c`
/// reached, and returns it with `c` and its read model `m`, and with what
/// the open truncated after that offset, or `None` where nothing followed
/// it. Fails as `open_log` does.
pub(crate) fn open_log_at_cursor<L: Folds>(
    c: LogCursor<L>,
    m: L::ReadModel,
) -> Result<(LoadedLog<L>, Option<Truncation>), LogError> {
    let (writable_log, truncation) = open_log(&c.path, c.log.clone(), c.offset)?;
    Ok((
        LoadedLog {
            cursor: c,
            read_model: m,
            writable_log,
        },
        truncation,
    ))
}

/// Reads the lines of the log of `c` after its offset, as `catch_up` does,
/// and looks whether each file that an event of the lines names is there.
/// `c` has applied no line, so the one read holds every event of the log.
/// Returns the lines and each file that is gone. Fails as `read_events_after`
/// does.
fn read_events_and_find_missing_files<L: Log>(
    c: &LogCursor<L>,
) -> Result<(EventBatch, Vec<MissingFile>), LogError> {
    let lines = read_events_after(&c.path, &c.log, c.offset, c.line_count)?;
    let missing = missing_files(&c.path, &lines.events);
    Ok((lines, missing))
}

/// Every log as the start leaves it. `server::serve` hands each to its tasks.
#[derive(Debug)]
pub struct LoadedLogs {
    pub root_log: LoadedLog<RootLog>,
    /// Each unit that was started, with its log, and each damaged unit, with
    /// the error that damaged it. The error names the file, and for a line
    /// that cannot be read, the line and why. A damaged unit takes no command
    /// (ADR-5). The error is in an `Arc`, because the index of the units
    /// holds it and gives it to each list. A unit's folder whose log holds
    /// no `work_unit_started` is no unit here.
    pub work_units: BTreeMap<WorkUnitKey, Result<LoadedLog<WorkUnitLog>, Arc<LogError>>>,
}

/// What a start found that the owner should know. Only the server's start
/// reads it, once, to print its warnings. The first append makes it stale,
/// so it stays apart from the logs that the server runs on.
#[derive(Debug, Default)]
pub struct StartReport {
    /// Each end without a line feed that the open of a log truncated.
    pub truncations: Vec<Truncation>,
    /// Each file that an event of a log names and that is gone.
    pub missing_files: Vec<MissingFile>,
    /// Each unit's folder that has no log, or a log whose events start no
    /// unit, as after a crash at its first event.
    pub folders_without_work_unit: Vec<WorkUnitKey>,
}

/// What failed at a start.
#[derive(Debug)]
pub enum ReadModelError {
    /// The root log could not be read or opened for writes, holds a line
    /// that cannot be read, or has a data folder that could not be made.
    RootLog { source: LogError },
    /// A unit's log holds an event in a version that a newer katai
    /// wrote. The source names the file and the line.
    NewerVersion {
        work_unit: WorkUnitKey,
        source: LogError,
    },
    /// The units could not be listed.
    File(FileError),
}

impl fmt::Display for ReadModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RootLog { source } => {
                write!(f, "cannot load the root log: {source}")
            }
            Self::NewerVersion { work_unit, source } => write!(
                f,
                "a newer katai wrote the log of unit {} of {}: {source}",
                work_unit.number, work_unit.repository_folder_name
            ),
            Self::File(e) => write!(f, "{e}"),
        }
    }
}

impl Error for ReadModelError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::RootLog { source } | Self::NewerVersion { source, .. } => Some(source),
            Self::File(e) => Some(e),
        }
    }
}

/// Looks for the log of the unit `u` in `data_folder`, catches it up from
/// its first line and opens it at its end, and takes what it finds into
/// what the start has built so far, the logs `l` and the report `r`. It
/// makes no log, so a folder that a claim left without one stays as it is.
/// Fails with `NewerVersion`.
fn load_work_unit(
    data_folder: &Path,
    (mut l, mut r): (LoadedLogs, StartReport),
    u: WorkUnitKey,
) -> Result<(LoadedLogs, StartReport), ReadModelError> {
    // We read the whole log before we open it for writes, and report what is
    // missing or broken.
    //
    // 1. We look whether the log is there. A folder without one is
    //    reported.
    // 2. We read the log from its first line, look whether each file that
    //    its events name is there, and catch a cursor of the log up. A newer
    //    version ends the start, and any other failure damages this unit
    //    alone.
    // 3. We open the log for writes at the cursor's offset. The open comes
    //    only after the read, so that the truncation of an unfinished end
    //    drops only what the read model did not apply. A failure damages
    //    this unit alone, and a folder whose log starts no unit is
    //    reported.
    // 4. We report the truncation and the missing files of the log.

    // 1. look for the log
    let path = work_unit_log_path(data_folder, &u);
    // A path that the disk refuses to look at counts as a log that is
    // there, and the read of its lines then fails and says why.
    if let Ok(false) = path.try_exists() {
        r.folders_without_work_unit.push(u);
        return Ok((l, r));
    }

    // 2. read the log and find its missing files
    let unread = LogCursor::new(path, WorkUnitLog(u.clone()));
    let (lines, missing) = match read_events_and_find_missing_files(&unread) {
        Ok(found) => found,
        // This program would show the unit of a newer katai wrong.
        Err(
            source @ LogError::UnreadableLine {
                source: LineError::NewerVersion { .. },
                ..
            },
        ) => {
            return Err(ReadModelError::NewerVersion {
                work_unit: u,
                source,
            });
        }
        // An unknown kind, or a log that cannot be read. ADR-5 stops a start
        // only for a newer version of a kind, so that the owner runs the
        // newer katai, which reads the unit. A read that fails reports no
        // missing file, because the read did not finish.
        Err(error) => {
            l.work_units.insert(u, Err(Arc::new(error)));
            return Ok((l, r));
        }
    };
    let (read_model, moved) = apply_lines(None, &unread, &lines);

    // 3. open for writes
    let truncation = match open_log_at_cursor(moved, read_model) {
        // A log whose events start no unit, as one that was truncated to
        // nothing, is closed when this arm drops it, and the start reports
        // its folder.
        Ok((log, truncation)) => {
            if log.read_model.is_some() {
                l.work_units.insert(u, Ok(log));
            } else {
                r.folders_without_work_unit.push(u);
            }
            truncation
        }
        // A log that cannot be truncated or opened damages its unit too, and
        // the missing files that the read found are still reported.
        Err(error) => {
            l.work_units.insert(u, Err(Arc::new(error)));
            None
        }
    };

    // 4. report the truncation and the missing files
    r.truncations.extend(truncation);
    r.missing_files.extend(missing);
    Ok((l, r))
}

/// Loads every log of the data folder, and returns the root log and each
/// unit's log, each caught up and open for writes, with the report of
/// what the start found. A unit whose log cannot be read is damaged, and
/// the others are read. A call writes only the data folder and a first,
/// empty root log where they are missing, and truncates each unfinished
/// end, so a second call on the same files writes nothing.
///
/// Fails with `RootLog` where the root log cannot be read or opened for
/// writes, or the data folder cannot be made, with `NewerVersion` where
/// a unit's log has a line that cannot be read and the first such line
/// names a version of its kind that only a newer katai knows, and with
/// `File` where the units cannot be listed.
pub fn load_logs(data_folder: &Path) -> Result<(LoadedLogs, StartReport), ReadModelError> {
    // We load the root log first and then the log of each unit. Each log is read
    // to its end before it is opened for writes.
    //
    // 1. We catch the root log's cursor up. A line that cannot be read there
    //    ends the call, as ADR-5 rules for that log. A root log that is not
    //    there reads as one without lines, so the read can come before its
    //    folder is made.
    // 2. We open the root log for writes at the cursor's offset. The open
    //    comes only after the read, so that the truncation of an unfinished
    //    end drops only what the read model did not apply. The first start
    //    of an owner finds no data folder, so we make it first, and the log
    //    is the first file in it.
    // 3. We list the folders of the units.
    // 4. We load each unit's log through `load_work_unit`. No log refers to
    //    an event of another, so the order of the units changes nothing.

    // 1. the root log's cursor
    let root_log_error = |source| ReadModelError::RootLog { source };
    let unread = LogCursor::new(root_log_path(data_folder), RootLog);
    let (read_model, caught_up) = catch_up(Vec::new(), &unread);
    let cursor = caught_up.map_err(root_log_error)?;

    // 2. open the root log for writes
    make_folder(data_folder).map_err(|e| root_log_error(LogError::File(e)))?;
    let (root_log, truncation) = open_log_at_cursor(cursor, read_model).map_err(root_log_error)?;
    let report = StartReport {
        truncations: truncation.into_iter().collect(),
        // A line of the root log names no file (`LineError::FilesInRootLog`),
        // so only the logs of the units have files to look for.
        missing_files: Vec::new(),
        folders_without_work_unit: Vec::new(),
    };
    let loaded = LoadedLogs {
        root_log,
        work_units: BTreeMap::new(),
    };

    // 3. list the units
    let work_units = list_work_unit_folders(data_folder).map_err(ReadModelError::File)?;

    // 4. load each unit's log
    work_units
        .into_iter()
        .try_fold((loaded, report), |l, u| load_work_unit(data_folder, l, u))
}
