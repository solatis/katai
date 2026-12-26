//! The state says where everything stands, and the program builds it from
//! the logs alone. Each log has a state of its own and a `LogCursor`, which
//! holds the offset up to which the state has read the log. The
//! root log folds into the repositories, each known by the path of its
//! main checkout, and a unit's log into its unit, and no log reads the
//! state of another (ADR-5). `catch_up` reads the lines after the cursor's
//! offset and applies each event through its log's `Folds::apply`, and
//! `Folds::answer` answers a query on the state with a copy of only what it
//! asks. The server's start is one call of `load_logs`, which catches each
//! log up from its first line and opens it for writes. `load_work_unit`
//! does this for one unit, at the server's start.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;

use crate::event::{
    AgentSessionKey, ArtifactManifest, BriefStatus, Event, EventId, LessonsStatus, LineError, Log,
    RecordedEvent, RootLog, RunId, StepInvoked, WorkItem, WorkItemStatus, WorkItems, WorkUnitLog,
    artifact_manifest_of,
};
use crate::folders::{
    FoldersError, MainCheckoutPath, ResolvedPath, WorkUnitKey, claim_work_unit_folder,
    list_work_units, make_folder, paths_eq_ignore_case, root_log_path, work_unit_log_path,
    work_units_folder,
};
use crate::log::{LogError, MissingFile, OpenLog, Truncation, open_log, read_after};
use crate::slug::Slug;

#[cfg(test)]
pub(crate) mod tests;

/// A repository, as the first event of its main checkout names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    /// The name of its folder in the data folder, as `feed-518cce`.
    pub folder_name: String,
    /// Its main checkout, spelled as it was when it was recorded.
    pub checkout: MainCheckoutPath,
}

/// A run of a stage in a unit, as the events of the run built it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// The run's id, which is the id of the event that started the run
    /// (ADR-5).
    pub id: RunId,
    /// The stage's name.
    pub stage: String,
    /// The checkout that the run was begun in. A session that picks the run up
    /// may work in another one, and no event names that checkout.
    pub checkout: ResolvedPath,
    /// The latest event of a step of the run, which says the step that the
    /// run is at and the values of that step, or `None` before the run's
    /// first step. The values are recorded texts, because the fold knows
    /// no stage, and `steps::parse_run_state` reads them for a stage. The
    /// event may also hold work items and statuses, which a later step of
    /// another run may have changed, so those are read from the `WorkUnit`.
    pub current_step: Option<StepInvoked>,
    /// Whether an event ended the run.
    pub ended: bool,
}

/// A status with the time from which it held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedStatus<S> {
    pub status: S,
    /// The time of the event that changed the status to this one. Where a
    /// later event repeats the status, the time stays. Where one returns to
    /// it after another status, the state gets a second `TimedStatus`.
    pub since: Timestamp,
}

/// Returns the latest of `statuses`, or `None` where there is none.
pub fn latest_status<S: Copy>(statuses: &[TimedStatus<S>]) -> Option<S> {
    statuses.last().map(|t| t.status)
}

/// A work item as the state of its unit holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItemState {
    pub slug: Slug,
    pub ticket: Option<String>,
    /// The statuses that it went through, the latest last. An event that
    /// lists the work item without a status clears them. An event that
    /// leaves the work item out of its list drops it from the state, and it
    /// has no earlier status where a later event lists it again.
    pub statuses: Vec<TimedStatus<WorkItemStatus>>,
}

/// Where a unit stands as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkUnitLifecycleState {
    /// Work on it goes on or waits. A unit begins here.
    InFlight,
    /// It was given up, and can be taken back.
    Archived,
    /// Its work is done: the event `WorkUnitFinished` said that every work item
    /// is merged and the lessons are recorded.
    Finished,
}

/// A unit whose log holds the event that started it.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkUnit {
    /// The id of the event that started it.
    pub start_event_id: EventId,
    /// The session that holds the unit, which gets the owner's replies in it, or
    /// `None` where no session does.
    pub holder: Option<AgentSessionKey>,
    /// Whether the unit is in flight, archived or finished.
    pub lifecycle_state: WorkUnitLifecycleState,
    /// The unit's runs, in the order in which the log started them.
    pub runs: Vec<Run>,
    /// The work items of the latest event that lists them, in landing
    /// order.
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnfinishedRun {
    pub stage: String,
    /// The name of the step that the run is at, or `None` before its first
    /// step.
    pub current_step: Option<String>,
}

/// What a list shows of a unit. It is not the whole unit, because a list
/// would then copy every run and every artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkUnitSummary {
    /// The session that holds the unit, which gets the owner's replies in it, or
    /// `None` where no session does.
    pub holder: Option<AgentSessionKey>,
    /// Whether the unit is in flight, archived or finished.
    pub lifecycle_state: WorkUnitLifecycleState,
    /// The work items in landing order, each with its latest status.
    pub work_items: Vec<WorkItem>,
    /// The latest status of the brief, or `None` where no event gave one. The
    /// statuses in this summary are part of what decides which stage the unit
    /// waits for.
    pub brief_status: Option<BriefStatus>,
    pub lessons_status: Option<LessonsStatus>,
    /// The unfinished run that started last, or `None` where the unit has no
    /// run yet or every run ended.
    pub unfinished_run: Option<UnfinishedRun>,
}

impl WorkUnit {
    /// Returns the runs that have not ended, the one that started last first.
    pub fn unfinished_runs(&self) -> impl Iterator<Item = &Run> {
        self.runs.iter().rev().filter(|r| !r.ended)
    }

    /// Returns the run of `stage` that has not ended, or `None` where the
    /// unit has none.
    pub fn unfinished_run(&self, stage: &str) -> Option<&Run> {
        // The `start` of a stage picks an unfinished run of the stage up and
        // starts no second one, and it ends the runs of the other stages, except
        // where `setup` starts (ADR-26). So a stage has one at most, with two
        // exceptions. The event that starts a run can reach the disk and then
        // fail to be read back, and the same `start` run again begins another.
        // The fold checks nothing, so a log that a person edited can hold
        // several too. The one that started last is then the run.
        self.unfinished_runs().find(|r| r.stage == stage)
    }

    /// Returns what a list shows of the unit.
    pub fn summary(&self) -> WorkUnitSummary {
        WorkUnitSummary {
            holder: self.holder.clone(),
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
            brief_status: latest_status(&self.brief_statuses),
            lessons_status: latest_status(&self.lessons_statuses),
            // A unit has a second unfinished run while `setup` runs for the
            // stage that led to it (ADR-26). `setup` started last, and the work
            // is there until it ends.
            unfinished_run: self.unfinished_runs().next().map(|r| UnfinishedRun {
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
            // A work item that `latest` lists without a status has none,
            // also where `earlier` gave it one, because the latest list
            // counts.
            let statuses = i.status.map_or_else(Vec::new, |s| {
                // The search goes by the slug, so a work item keeps its
                // statuses where it only moved in the order or got its
                // ticket.
                let mut statuses = earlier
                    .iter()
                    .find(|w| w.slug == i.slug)
                    .map_or_else(Vec::new, |w| w.statuses.clone());
                add_status(&mut statuses, s, at);
                statuses
            });
            WorkItemState {
                slug: i.slug.clone(),
                ticket: i.ticket.clone(),
                statuses,
            }
        })
        .collect()
}

/// Applies to `u` what the step `i` changed about the unit: its work items
/// and the statuses of its brief and its lessons. `at` is the time of the
/// step's event.
fn apply_statuses(u: &mut WorkUnit, i: &StepInvoked, at: Timestamp) {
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
}

/// Puts the unit of `s` into the state `l`. It changes nothing where the log
/// holds no event that started the unit.
fn set_lifecycle_state(s: &mut Option<WorkUnit>, l: WorkUnitLifecycleState) {
    if let Some(u) = s {
        u.lifecycle_state = l;
    }
}

/// The repositories that the root log names, in the order of their first
/// lines. No answer depends on that order.
pub type Repositories = Vec<Repository>;

/// Returns the repository whose main checkout is `c`, or `None` where the
/// root log names none.
fn repository_at<'a>(s: &'a Repositories, c: &MainCheckoutPath) -> Option<&'a Repository> {
    s.iter()
        .find(|r| paths_eq_ignore_case(r.checkout.as_path(), c.as_path()))
}

/// A log whose events fold into a state of its own, which only its
/// projection holds and which a query reads.
pub trait Folds: Log + Clone + Send + Sync + 'static {
    /// The state of the log's events.
    type State: fmt::Debug + Send + 'static;
    /// A question that the projection answers on the state.
    type Query: Send + 'static;
    /// The answer to a query: a copy of only what it asks.
    type Answer: Send + 'static;

    /// Applies one recorded event of the log to `s` and returns it. It
    /// writes no file and sends nothing. In the program only `catch_up`
    /// calls it, so that every event reaches the state from its log on the
    /// disk (ADR-5).
    fn apply(s: Self::State, e: &RecordedEvent) -> Self::State;

    /// Answers `q` on `s` with a copy of only what it asks.
    fn answer(s: &Self::State, q: &Self::Query) -> Self::Answer;
}

/// What a request asks of the root log.
#[derive(Debug)]
pub enum RootQuery {
    /// The repository whose main checkout is at this path, in any case of
    /// its letters.
    RepositoryAt(MainCheckoutPath),
}

/// What a request asks of a unit's log.
#[derive(Debug)]
pub enum WorkUnitQuery {
    /// The unit, where an event started it.
    Started,
}

impl Folds for RootLog {
    type State = Repositories;
    type Query = RootQuery;
    type Answer = Option<Repository>;

    fn apply(mut s: Repositories, e: &RecordedEvent) -> Repositories {
        match &e.event {
            // Two requests at one moment can both record a checkout. The
            // first line counts, so that both get one repository.
            Event::RepositorySeen(r) => {
                if repository_at(&s, &r.checkout).is_none() {
                    s.push(Repository {
                        folder_name: r.repository.clone(),
                        checkout: r.checkout.clone(),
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
            | Event::RunEnded(_) => {}
        }
        s
    }

    fn answer(s: &Repositories, q: &RootQuery) -> Option<Repository> {
        match q {
            RootQuery::RepositoryAt(c) => repository_at(s, c).cloned(),
        }
    }
}

impl Folds for WorkUnitLog {
    type State = Option<WorkUnit>;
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
                    holder: None,
                    lifecycle_state: WorkUnitLifecycleState::InFlight,
                    runs: Vec::new(),
                    work_items: Vec::new(),
                    brief_statuses: Vec::new(),
                    lessons_statuses: Vec::new(),
                    artifact_manifest: ArtifactManifest::new(),
                }));
            }
            Event::WorkUnitAcquired(a) => {
                if let Some(u) = &mut s {
                    // The unit has one holder at a time, so the session
                    // replaces whichever one held it (ADR-22).
                    u.holder = Some(a.holder.clone());
                }
            }
            Event::WorkUnitReleased(r) => {
                // Only the session that the event names is dropped, so a
                // release that comes after another session took the unit
                // changes nothing.
                if let Some(u) = &mut s
                    && u.holder.as_ref() == Some(&r.holder)
                {
                    u.holder = None;
                }
            }
            // The latest of the three lifecycle events counts, whatever the
            // unit was before it. The command that writes one checks whether
            // the unit may change so, and the fold does not.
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
                // log gets. In a log without it, the state has no unit
                // that could hold the run, and the run is dropped.
                if let (Some(u), Some(id)) = (&mut s, RunId::started_by(e)) {
                    // The id of this event names the run. The run joins
                    // the end also where a run of its stage has not ended.
                    u.runs.push(Run {
                        id,
                        stage: r.stage.clone(),
                        checkout: r.checkout.clone(),
                        current_step: None,
                        ended: false,
                    });
                }
            }
            Event::StepInvoked(i) => {
                // An event whose run the unit does not have changes
                // nothing, also none of the unit's work items, because the
                // check that refuses an event belongs to the command that
                // writes it (ADR-5).
                if let Some(u) = &mut s
                    && let Some(r) = run_mut(u, i.run)
                {
                    // The run is at this step from now on. The fold does
                    // not check whether the run has ended, because that
                    // check belongs to the command too.
                    r.current_step = Some(i.clone());
                    apply_statuses(u, i, e.at);
                    // The artifacts belong to the unit and not to the run,
                    // because every stage works in one folder.
                    u.artifact_manifest = artifact_manifest_of(&e.files);
                }
            }
            // An event whose run the unit does not have changes nothing, as
            // at `StepInvoked`.
            Event::RunEnded(n) => {
                if let Some(r) = s.as_mut().and_then(|u| run_mut(u, n.run)) {
                    r.ended = true;
                }
            }
            // An event of the root log's kind cannot come here, because the
            // read of a unit's log refuses such a line and the compiler
            // refuses such a write. The case leaves the state as it is, so
            // that a new kind does not compile until it has a case.
            Event::RepositorySeen(_) => {}
        }
        s
    }

    fn answer(s: &Option<WorkUnit>, q: &WorkUnitQuery) -> Option<WorkUnit> {
        match q {
            WorkUnitQuery::Started => s.clone(),
        }
    }
}

/// Returns the number that the next unit of `repository` asks for: one
/// more than the highest of the `known` units, the usable ones and the
/// damaged ones, and 1 for a repository without a unit.
///
/// # Panics
///
/// Panics where a known unit of `repository` has the number `u32::MAX`. The
/// numbers start at 1, and no repository holds four billion units.
pub fn next_work_unit_number<'a>(
    known: impl IntoIterator<Item = &'a WorkUnitKey>,
    repository: &str,
) -> u32 {
    known
        .into_iter()
        .filter(|u| u.repository == repository)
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

/// What failed at a start, or at the claim of a unit's number.
#[derive(Debug)]
pub enum StateError {
    /// The root log could not be read or opened for writes, or holds a
    /// line that cannot be read.
    RootLog { source: LogError },
    /// A unit's log holds an event in a version that a newer katai
    /// wrote. The source names the file and the line.
    NewerVersion {
        work_unit: WorkUnitKey,
        source: LogError,
    },
    /// The folders code failed. It could not list the units, or it
    /// could not claim a unit's folder.
    Folders(FoldersError),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RootLog { source } => {
                write!(f, "cannot read the root log: {source}")
            }
            Self::NewerVersion { work_unit, source } => write!(
                f,
                "a newer katai wrote the log of unit {} of {}: {source}",
                work_unit.number, work_unit.repository
            ),
            Self::Folders(e) => write!(f, "{e}"),
        }
    }
}

impl Error for StateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::RootLog { source } | Self::NewerVersion { source, .. } => Some(source),
            Self::Folders(e) => Some(e),
        }
    }
}

/// Takes the number of a new unit of `repository` by making its folder,
/// and returns the unit's key, whose folder `work_unit_folder` names. The
/// number starts after the highest of the `known` units, and the claim
/// skips a number whose folder is already there. That holds also for a
/// folder that no known unit names, which a claim leaves when the program
/// ends before the unit's first event. Fails with `Folders`, as
/// `claim_work_unit_folder` does.
///
/// # Panics
///
/// Panics as `next_work_unit_number` and `claim_work_unit_folder` do.
pub fn claim_work_unit<'a>(
    data_folder: &Path,
    known: impl IntoIterator<Item = &'a WorkUnitKey>,
    repository: &str,
) -> Result<WorkUnitKey, StateError> {
    // The claim also returns the folder that it made, which `work_unit_folder`
    // gives again from the key.
    let (number, _) = claim_work_unit_folder(
        &work_units_folder(data_folder, repository),
        next_work_unit_number(known, repository),
    )
    .map_err(StateError::Folders)?;
    Ok(WorkUnitKey {
        repository: repository.to_owned(),
        number,
    })
}

/// A reader's position in one log: where the log lies, which log it is,
/// and how far a state has applied the log.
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

/// What `catch_up` gives beside the state: the cursor moved past the lines
/// that it read and each file that an event of the lines names and that is
/// gone, or the error of the read.
pub type CatchUpResult<L> = Result<(LogCursor<L>, Vec<MissingFile>), LogError>;

/// Reads the lines of the log of `c` after its offset and applies each
/// event to `s`, and returns the state with the cursor moved past the lines
/// and each file that an event of the lines names and that is gone. It is
/// the one way an event reaches a state. Where the read fails, it returns
/// `s` unchanged beside the error.
pub fn catch_up<L: Folds>(s: L::State, c: &LogCursor<L>) -> (L::State, CatchUpResult<L>) {
    // The events are applied only once the whole read succeeded, so a log
    // with a line that cannot be read changes nothing in the state, and its
    // cursor stays where it was.
    match read_after(&c.path, &c.log, c.offset, c.line_count) {
        Ok(read) => {
            let s = read.events.iter().fold(s, L::apply);
            let moved = LogCursor {
                path: c.path.clone(),
                log: c.log.clone(),
                offset: read.offset,
                line_count: read.line_count,
            };
            (s, Ok((moved, read.missing)))
        }
        Err(e) => (s, Err(e)),
    }
}

/// A log as a load leaves it: its cursor, the state that the cursor's
/// reads built, and the log open for writes at the cursor's offset.
#[derive(Debug)]
pub struct LoadedLog<L: Folds> {
    pub cursor: LogCursor<L>,
    pub state: L::State,
    pub open: OpenLog<L>,
}

/// Opens the log of the cursor `c` for writes at the offset that `c`
/// reached, and returns it with `c` and its state `s`, and with what the
/// open truncated after that offset, or `None` where nothing followed it.
/// Fails as `open_log` does.
pub(crate) fn open_caught_up<L: Folds>(
    c: LogCursor<L>,
    s: L::State,
) -> Result<(LoadedLog<L>, Option<Truncation>), LogError> {
    let (open, truncation) = open_log(&c.path, c.log.clone(), c.offset)?;
    Ok((
        LoadedLog {
            cursor: c,
            state: s,
            open,
        },
        truncation,
    ))
}

/// An end without a line feed that the open of a log truncated at a start,
/// with the log it was truncated off.
#[derive(Debug)]
pub struct LogTruncation {
    pub path: PathBuf,
    pub truncation: Truncation,
}

/// A file that an event of a log names and that a start found gone.
#[derive(Debug)]
pub struct MissingFileInLog {
    pub log_path: PathBuf,
    pub file: MissingFile,
}

/// Pairs the truncation `t` that the open of the log at `path` made with
/// that path, where there is one.
fn attach_log_path(path: &Path, t: Option<Truncation>) -> Option<LogTruncation> {
    t.map(|truncation| LogTruncation {
        path: path.to_path_buf(),
        truncation,
    })
}

/// Returns each file of `missing` as a file of the log at `path`.
fn missing_at(path: &Path, missing: Vec<MissingFile>) -> Vec<MissingFileInLog> {
    missing
        .into_iter()
        .map(|file| MissingFileInLog {
            log_path: path.to_path_buf(),
            file,
        })
        .collect()
}

/// Every log as the start leaves it. `run` hands each to its tasks.
#[derive(Debug)]
pub struct LoadedLogs {
    pub root_log: LoadedLog<RootLog>,
    /// Each unit that was started, with its log, and each damaged unit, with
    /// the error that damaged it. The error names the file, and for a line
    /// that cannot be read, the line and why. A damaged unit takes no command
    /// (ADR-5). The error is in an `Arc`, because the server's handles and
    /// the index of the units both hold it. A unit's folder whose log holds
    /// no `work_unit_started` is no unit here.
    pub work_units: BTreeMap<WorkUnitKey, Result<LoadedLog<WorkUnitLog>, Arc<LogError>>>,
}

/// What a start found that the user should know: each end that it
/// truncated, each file that an event names and that is gone, and each
/// unit's folder that holds no started unit. Only the server's start
/// reads it, once, to print its warnings. The first append makes it stale,
/// so it stays apart from the logs that the server runs on.
#[derive(Debug, Default)]
pub struct StartReport {
    pub truncations: Vec<LogTruncation>,
    pub missing: Vec<MissingFileInLog>,
    /// Each unit's folder that has no log, or a log whose events start no
    /// unit, as after a crash at its first event.
    pub folders_without_work_unit: Vec<WorkUnitKey>,
}

/// A log that a load caught up and opened, with what the load reports: the
/// truncation of an end without a line feed, and the files that its events
/// name and that are gone. `load_work_unit` gives it to the start.
#[derive(Debug)]
pub struct LogLoad<L: Folds> {
    pub log: LoadedLog<L>,
    pub truncation: Option<LogTruncation>,
    pub missing: Vec<MissingFileInLog>,
}

/// A load that could not read, truncate or open its log: the error, and
/// the missing files of a read that succeeded before it failed.
#[derive(Debug)]
pub struct LogLoadError {
    pub error: LogError,
    pub missing: Vec<MissingFileInLog>,
}

/// What `load_work_unit` found in a unit's folder.
#[derive(Debug)]
pub enum WorkUnitLoad {
    /// The folder holds no log, as after a claim.
    NoLog,
    /// The log, caught up and open. Its state is `None` where its lines
    /// start no unit. It is boxed, because it is several times as large as
    /// the other cases, and every value of the enum would take its size.
    Loaded(Box<LogLoad<WorkUnitLog>>),
    /// The read, the truncation or the open failed.
    Failed(LogLoadError),
}

/// Looks for the log of the unit `u` in `data_folder`, catches it up from
/// its first line and opens it at its end. The server's start calls it for
/// each unit's folder. It makes no log, so a folder that a claim left
/// without one stays as it is.
pub fn load_work_unit(data_folder: &Path, u: &WorkUnitKey) -> WorkUnitLoad {
    // We read the unit's log into its state and only then open it for
    // writes, so that the truncation of an unfinished end drops only what
    // the state did not apply.
    //
    // 1. We look whether the log is there.
    // 2. We catch a cursor of the log up from its first line.
    // 3. We open the log for writes at the cursor's offset.

    // 1. look for the log
    let path = work_unit_log_path(data_folder, u);
    // A path that the disk refuses to look at counts as a log that is
    // there, and the read of its lines then fails and says why.
    if let Ok(false) = path.try_exists() {
        return WorkUnitLoad::NoLog;
    }

    // 2. catch the cursor up
    let unread = LogCursor::new(path.clone(), WorkUnitLog(u.clone()));
    let (state, caught_up) = catch_up(None, &unread);
    let (moved, missing) = match caught_up {
        Ok(read) => read,
        // A read that fails reports no missing file, because the read did
        // not finish.
        Err(error) => {
            return WorkUnitLoad::Failed(LogLoadError {
                error,
                missing: Vec::new(),
            });
        }
    };
    let missing = missing_at(&path, missing);

    // 3. open for writes
    // A failed open still reports the missing files that the read found.
    match open_caught_up(moved, state) {
        Ok((log, truncation)) => WorkUnitLoad::Loaded(Box::new(LogLoad {
            log,
            truncation: attach_log_path(&path, truncation),
            missing,
        })),
        Err(error) => WorkUnitLoad::Failed(LogLoadError { error, missing }),
    }
}

/// Takes what the load of the unit `u` found into what the start of
/// `data_folder` has built so far, the logs `l` and the report `r`. Fails
/// with `NewerVersion`.
fn with_work_unit(
    data_folder: &Path,
    (mut l, mut r): (LoadedLogs, StartReport),
    u: WorkUnitKey,
) -> Result<(LoadedLogs, StartReport), StateError> {
    // We load the unit's log and sort what the load found by the start's
    // rule: which unit is started, which is damaged, which stops the
    // start, and what the start reports.
    //
    // 1. We load the log through `load_work_unit`, which catches it up and
    //    opens it.
    // 2. We sort the outcome. A newer version ends the start, any other
    //    failure damages this unit alone, and a folder whose log starts
    //    no unit is reported.
    // 3. We report the truncation and the missing files of the log.

    // 1. load the log
    let found = load_work_unit(data_folder, &u);

    // 2. sort the outcome
    let (truncation, missing) = match found {
        WorkUnitLoad::NoLog => {
            r.folders_without_work_unit.push(u);
            return Ok((l, r));
        }
        // This program would show the unit of a newer katai wrong.
        WorkUnitLoad::Failed(LogLoadError {
            error:
                source @ LogError::UnreadableLine {
                    source: LineError::NewerVersion { .. },
                    ..
                },
            ..
        }) => {
            return Err(StateError::NewerVersion {
                work_unit: u,
                source,
            });
        }
        // An unknown kind, or a log that cannot be read, truncated or opened.
        // ADR-5 stops a start only for a newer version of a kind, so that
        // the user runs the newer katai, which reads the unit.
        WorkUnitLoad::Failed(LogLoadError { error, missing }) => {
            l.work_units.insert(u, Err(Arc::new(error)));
            // The files that a read found missing are still reported.
            (None, missing)
        }
        // A log whose events start no unit, as one that was truncated to
        // nothing, is closed when this arm drops it, and the start reports
        // its folder.
        WorkUnitLoad::Loaded(load) => {
            let LogLoad {
                log,
                truncation,
                missing,
            } = *load;
            if log.state.is_some() {
                l.work_units.insert(u, Ok(log));
            } else {
                r.folders_without_work_unit.push(u);
            }
            (truncation, missing)
        }
    };

    // 3. report the truncation and the missing files
    r.truncations.extend(truncation);
    r.missing.extend(missing);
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
/// writes, or the data folder that holds it cannot be made. Fails with
/// `NewerVersion` where a unit's log has a line that
/// cannot be read, and the first such line names a version of its kind
/// that only a newer katai knows. Fails with `Folders` where the units
/// cannot be listed.
pub fn load_logs(data_folder: &Path) -> Result<(LoadedLogs, StartReport), StateError> {
    // We catch a cursor of each log up from its first line, and only then
    // open the log for writes, so that the truncation of an unfinished end
    // drops only what no state applied.
    //
    // 1. We catch the root log's cursor up. A line that cannot be read there
    //    ends the call, as ADR-5 rules for that log. A root log that is not
    //    there reads as one without lines, so the read can come before its
    //    folder is made.
    // 2. We open the root log for writes at the cursor's offset, which
    //    truncates an unfinished end. The first start of a user finds no
    //    data folder, so we make it first, and the log is the first file in
    //    it.
    // 3. We list the folders of the units.
    // 4. We load each unit's log through `with_work_unit`. No log refers to
    //    an event of another, so the order of the units changes nothing.

    // 1. the root log's cursor
    let root_log_error = |source| StateError::RootLog { source };
    let path = root_log_path(data_folder);
    let (state, caught_up) = catch_up(Repositories::new(), &LogCursor::new(path.clone(), RootLog));
    let (cursor, missing) = caught_up.map_err(root_log_error)?;

    // 2. open the root log for writes
    make_folder(data_folder).map_err(|e| root_log_error(LogError::Folders(e)))?;
    let (root_log, truncation) = open_caught_up(cursor, state).map_err(root_log_error)?;
    let report = StartReport {
        truncations: attach_log_path(&path, truncation).into_iter().collect(),
        missing: missing_at(&path, missing),
        folders_without_work_unit: Vec::new(),
    };
    let loaded = LoadedLogs {
        root_log,
        work_units: BTreeMap::new(),
    };

    // 3. list the units
    let work_units = list_work_units(data_folder).map_err(StateError::Folders)?;

    // 4. load each unit's log
    work_units
        .into_iter()
        .try_fold((loaded, report), |l, u| with_work_unit(data_folder, l, u))
}
