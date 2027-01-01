//! The calls of a stage, as the server takes them. A call is answered by the
//! step engine first, and only an answer that is a step is written into the
//! logs.
//!
//! The calls of all units are served one at a time, because each checks the
//! read model and then writes what it checked (ADR-17).
//!
//! A start always writes the event of its step and, where it leads to `setup`, the
//! event that starts a run of `setup`. It writes every other event only where the
//! read model lacks it. So a session can repeat a start that a crash cut short,
//! where the start names its unit. A start that names none makes a new unit each
//! time (ADR-26). A call of a step writes the event of the step, except where it
//! only repeats the step that the run is at.
//!
//! A call that prints the last step of finished work also finishes the unit, as
//! far as the read model lacks that.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::adapter::{Capability, SubagentWaitMethod};
use crate::artifacts::{ArtifactError, collect_artifact_versions};
use crate::event::{
    AgentSession, AgentSessionKey, DeferredStart, RecordedCall, RunEnded, RunId, RunStarted,
    StepInvoked, WorkUnitAcquired, WorkUnitArchived, WorkUnitFinished, WorkUnitReleased,
    WorkUnitRestored,
};
use crate::event_store::EventStore;
use crate::event_store::messages::{
    AppendError, FindWorkUnitError, Stopped, TurnError, await_task, run_blocking,
};
use crate::files::{
    MainWorktreePath, ResolvedPath, WorkUnitKey, artifacts_folder, local_note_path,
    repository_folder_name, work_unit_folder,
};
use crate::log::{EventFile, EventOrigin};
use crate::read_model::{LastHolder, Run, RunStep, WorkUnit, WorkUnitLifecycleState};
use crate::repository_state::RepositoryState;
use crate::slug::Slug;
use crate::stage_settings::LayeredSettings;
use crate::steps::format::{
    FrameValues, StepPreamble, WorkUnitFrameTemplate, format_call_error, format_refusal,
    format_step, format_unreadable_run,
};
use crate::steps::{
    CallError, CallTarget, CurrentStep, NextCommand, NoNextStageTemplate, NoUnfinishedRunTemplate,
    RecordedStepError, Refusal, RunState, SetupAloneTemplate, StageDefinition, StateScope,
    StepCallKind, StepContent, StepContext, StepContextWorkUnit, WorkUnitFinishedTemplate,
    WorkUnitUpdate, answer_start, answer_step, build_recorded_call, commands_to_itself,
    lacks_setup_setting, parse_call_options, parse_recorded_step, parse_target, render_text,
    run_state_for_call, step_content,
};
use crate::workflow::{
    current_stage, find_work_items_with_passing_checks, is_archived_when_left, is_setup_alone,
    is_work_done, runs_ended_by_start,
};

use crate::work_unit_change::{WorkUnitChanges, find_work_unit_changes};

#[cfg(test)]
pub(crate) mod tests;

/// What a command sends for one call of a stage.
pub struct StageCall {
    /// The main worktree of the repository that the command runs in.
    pub main_worktree: MainWorktreePath,
    /// The number that `--work-unit` gives, where the call has it.
    pub work_unit_number: Option<u32>,
    /// What the call names in the stage: `start`, or a step by its name, as the
    /// session sent it. The stage may have no such step.
    pub target: String,
    /// The other options, each a name and the text of its value.
    pub options: Vec<(String, String)>,
    /// What was read of the repository for this call: the properties that
    /// `required_repository_properties` returns for it, and `None` where that is
    /// empty. The caller reads it, because the server runs neither `git` nor
    /// `gh` (ADR-4).
    pub repo_state: Option<RepositoryState>,
    /// The settings at every scope, which the caller reads as well.
    pub settings: LayeredSettings,
    /// The session that sends the call. Every call has one, because a start
    /// gives it the unit, and the replies in a unit without a holder reach no
    /// session.
    pub session: AgentSession,
    /// The capabilities of that session.
    pub capabilities: BTreeSet<Capability>,
    /// How that session waits for its subagents.
    pub subagent_wait_method: SubagentWaitMethod,
    /// The folder that the session works in.
    pub working_folder: ResolvedPath,
    /// The worktree that the session works in, which may be a linked one.
    /// The frame, which is the introduction to a run above its first step,
    /// names it, and a run that this call starts keeps it.
    pub worktree: ResolvedPath,
    /// The name of the repository for the frame, from
    /// `RepositoryLocation::repository_display_name`.
    pub repository_display_name: String,
    pub at: Timestamp,
}

/// Why a call of a stage got no step. The text of `Refused` and `UnreadableRun`
/// is finished and may have several lines. That of each other case is the message
/// of the error in it.
#[derive(Debug)]
pub enum StageCallError {
    /// The call is wrong, or the stage or the unit refuses it. `text` is what
    /// the session reads. Nothing was written.
    Refused { text: String },
    /// The last step of the run cannot be read back, as after an update that
    /// renamed a value. Nothing was written. `format_unreadable_run` gives the
    /// text, which names the `start` of the stage. That call drops the recorded
    /// values and so repairs the run. In the unit of `setup` typed alone it is
    /// refused, and the owner types `setup` again (ADR-26).
    UnreadableRun {
        stage: &'static str,
        work_unit_number: u32,
        source: RecordedStepError,
    },
    /// An artifact of the unit cannot be read or named. Nothing was written.
    Artifact(ArtifactError),
    /// The event store refused a write or a read of a unit, or the server
    /// stopped.
    ///
    /// With `Append`, a write failed, or the server stopped before a write was
    /// done. Events of the call may then be in the logs. The same call goes on
    /// from them where it names its unit, and makes another unit where it names
    /// none. Where the last event reached the disk and the read after it failed,
    /// the same call writes that event again.
    ///
    /// With `FindWorkUnit`, a unit could not be read. An unknown or a damaged
    /// unit is the one that the call names, which is read before the first
    /// write, so nothing was written. Where the server stopped, events of the
    /// call may be in the logs, as with `Append`.
    ///
    /// With `Stopped`, the server stopped before the call got its turn, or
    /// before an answer on the units that the session holds. The last such
    /// answer comes after the writes, so events of the call may be in the logs,
    /// as with `Append`.
    Turn(TurnError),
}

impl fmt::Display for StageCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { text } => write!(f, "{text}"),
            Self::UnreadableRun {
                stage,
                work_unit_number,
                source,
            } => write!(
                f,
                "{}",
                format_unreadable_run(stage, *work_unit_number, source)
            ),
            Self::Artifact(e) => write!(f, "{e}"),
            Self::Turn(e) => write!(f, "{e}"),
        }
    }
}

/// Returns the refusal with the text `text`, which offers no command.
fn refuse<S: StageDefinition>(text: String) -> StageCallError {
    let refusal = Refusal::<S> {
        text,
        next_commands: Vec::new(),
    };
    // Only a command would name the unit.
    StageCallError::Refused {
        text: format_refusal(&refusal, None),
    }
}

/// Returns the refusal of a call in the finished unit whose number is `number`.
fn refuse_finished<S: StageDefinition>(number: u32) -> StageCallError {
    refuse::<S>(render_text(&WorkUnitFinishedTemplate {
        work_unit_number: number,
    }))
}

/// Returns the error of a call that has to name its unit and does not.
fn missing_work_unit<S: StageDefinition>() -> StageCallError {
    let error = CallError::MissingWorkUnit { stage: S::NAME };
    StageCallError::Refused {
        text: format_call_error::<S>(&error, &[], None),
    }
}

/// Refuses a start in the unit `unit`, whose number is `number`, where it is
/// finished or is that of `setup` typed alone. No stage starts in either.
fn check_stage_can_start<S: StageDefinition>(
    unit: &WorkUnit,
    number: u32,
) -> Result<(), StageCallError> {
    if unit.lifecycle_state == WorkUnitLifecycleState::Finished {
        return Err(refuse_finished::<S>(number));
    }
    if is_setup_alone(unit) {
        return Err(refuse::<S>(render_text(&SetupAloneTemplate {
            work_unit_number: number,
        })));
    }
    Ok(())
}

/// Records that the run `r` of the unit `u` ended, as `o` describes the event.
/// Fails as `append_to_work_unit_log` does.
async fn end_run(
    store: &EventStore,
    u: &WorkUnitKey,
    r: &Run,
    o: &EventOrigin,
) -> Result<(), AppendError> {
    let ended = RunEnded {
        run: r.id,
        stage: r.stage.clone(),
    };
    store
        .append_to_work_unit_log(u, ended, o.clone(), Vec::new())
        .await?;
    Ok(())
}

/// Records that each unfinished run of the unit `u`, whose read model is `unit`,
/// ended, as `o` describes the events. Fails as `append_to_work_unit_log` does.
pub(crate) async fn end_unfinished_runs(
    store: &EventStore,
    u: &WorkUnitKey,
    unit: &WorkUnit,
    o: &EventOrigin,
) -> Result<(), AppendError> {
    for r in unit.unfinished_runs() {
        end_run(store, u, r, o).await?;
    }
    Ok(())
}

/// Releases the unit `u` from the session `session`, which holds it. Where
/// `is_archived_when_left` holds for the unit, its unfinished runs end and it
/// is archived first (ADR-26). `o` describes each event. Fails with `Turn`:
/// with `FindWorkUnit` as `find_work_unit` does, and with `Append` as
/// `append_to_work_unit_log` does.
async fn release_work_unit(
    store: &EventStore,
    u: &WorkUnitKey,
    session: &AgentSessionKey,
    o: &EventOrigin,
) -> Result<(), StageCallError> {
    let unit = store
        .find_work_unit(u)
        .await
        .map_err(|e| StageCallError::Turn(TurnError::FindWorkUnit(e)))?;
    if is_archived_when_left(&unit) {
        end_unfinished_runs(store, u, &unit, o)
            .await
            .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
        store
            .append_to_work_unit_log(u, WorkUnitArchived {}, o.clone(), Vec::new())
            .await
            .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    }
    // The release comes last. Until then the session holds the unit, so a start
    // that is run again after a crash finds the unit and writes the rest.
    let released = WorkUnitReleased {
        holder: session.clone(),
    };
    store
        .append_to_work_unit_log(u, released, o.clone(), Vec::new())
        .await
        .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    Ok(())
}

/// Brings the unit `u`, whose read model is `unit`, into the state in which a
/// run of the stage `S` goes on: in flight, held by `session`, and with no
/// unfinished run that a start of `S` ends. It writes an event only for what is
/// not so yet. A session that held the unit before loses it without an event of
/// its own. `o` describes each event. Fails as `append_to_work_unit_log` does.
async fn prepare_work_unit<S: StageDefinition>(
    store: &EventStore,
    u: &WorkUnitKey,
    unit: &WorkUnit,
    session: &AgentSessionKey,
    o: &EventOrigin,
) -> Result<(), AppendError> {
    if unit.lifecycle_state == WorkUnitLifecycleState::Archived {
        store
            .append_to_work_unit_log(u, WorkUnitRestored {}, o.clone(), Vec::new())
            .await?;
    }
    for r in runs_ended_by_start(unit, S::NAME) {
        end_run(store, u, r, o).await?;
    }
    if unit.holder() != Some(session) {
        let acquired = WorkUnitAcquired {
            holder: session.clone(),
        };
        store
            .append_to_work_unit_log(u, acquired, o.clone(), Vec::new())
            .await?;
    }
    Ok(())
}

/// Marks the unit `u`, whose read model is `unit` and whose work is done, as
/// finished, and ends its unfinished runs. It writes an event only for what is
/// not so yet. `o` describes each event. Fails as `append_to_work_unit_log`
/// does.
async fn finish_work_unit(
    store: &EventStore,
    u: &WorkUnitKey,
    unit: &WorkUnit,
    o: &EventOrigin,
) -> Result<(), AppendError> {
    // The finish comes first. After a crash between the two the run is still
    // unfinished, and the last call of a step run again finds it and ends it. A
    // `start` run again is refused in a finished unit, so the run then stays
    // unfinished until a correction of a status in the unit ends it.
    if unit.lifecycle_state != WorkUnitLifecycleState::Finished {
        store
            .append_to_work_unit_log(u, WorkUnitFinished {}, o.clone(), Vec::new())
            .await?;
    }
    end_unfinished_runs(store, u, unit, o).await
}

/// Finishes the unit `u` after a call that prints `content`, where that step has
/// no command and the work of the unit is done. `o` describes each event. Fails
/// with `Turn`: with `FindWorkUnit` as `find_work_unit` does, and with `Append`
/// as `append_to_work_unit_log` does.
async fn finish_work_unit_if_work_done<S: StageDefinition>(
    store: &EventStore,
    u: &WorkUnitKey,
    content: &StepContent<S>,
    o: &EventOrigin,
) -> Result<(), StageCallError> {
    if content.has_command() {
        return Ok(());
    }
    // The unit is read here, because the event of the step can have changed its
    // statuses.
    let unit = store
        .find_work_unit(u)
        .await
        .map_err(|e| StageCallError::Turn(TurnError::FindWorkUnit(e)))?;
    if is_work_done(&unit) {
        finish_work_unit(store, u, &unit, o)
            .await
            .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    }
    Ok(())
}

/// Returns the event that says that `call` brought the run `run` of the stage
/// `S` to `step` with the values of `state`, and changed `update` about the
/// unit. `next_commands` holds the commands that the step prints. `repo_state` is
/// what was read for this call, and never the state that the run recorded
/// before. The event has no frame, and the caller sets the field where the text
/// has one.
fn build_step_invoked<S: StageDefinition>(
    run: RunId,
    step: S::Step,
    call: RecordedCall,
    next_commands: &[NextCommand<S>],
    state: &RunState,
    repo_state: Option<RepositoryState>,
    update: WorkUnitUpdate,
) -> StepInvoked {
    StepInvoked {
        run,
        stage: S::NAME.to_owned(),
        step: S::step_definition(step).name.to_owned(),
        call,
        commands_to_itself: commands_to_itself(step, next_commands),
        run_values: state.to_texts(StateScope::Run),
        step_values: state.to_texts(StateScope::Step),
        repo_state,
        with_frame: false,
        work_items: update.work_items,
        brief_status: update.brief_status,
        lessons_status: update.lessons_status,
        review_change: None,
    }
}

/// Returns how the events of the call `c` came about.
fn origin_of(c: &StageCall) -> EventOrigin {
    EventOrigin {
        at: c.at,
        agent: Some(c.session.clone()),
        working_folder: Some(c.working_folder.clone()),
        cause: None,
    }
}

/// Returns the values of the frame for the session of the call `c`, whose run is
/// in the unit `u`.
fn frame_values<'a>(data_folder: &Path, c: &'a StageCall, u: &WorkUnitKey) -> FrameValues<'a> {
    FrameValues {
        worktree: c.worktree.as_str(),
        repository_display_name: &c.repository_display_name,
        local_note_path: local_note_path(data_folder, &u.repository_folder_name)
            .display()
            .to_string(),
        work_unit: Some(WorkUnitFrameTemplate {
            work_unit_number: u.number,
            artifacts_folder: artifacts_folder(&work_unit_folder(data_folder, u))
                .display()
                .to_string(),
        }),
    }
}

/// Reads the artifacts of the unit `u`, whose read model is `unit`, and returns
/// the version of each for the event of a step at `at`. Fails with `Artifact`.
async fn read_artifacts(
    store: &EventStore,
    u: &WorkUnitKey,
    unit: &WorkUnit,
    at: Timestamp,
) -> Result<Vec<EventFile>, StageCallError> {
    let folder = work_unit_folder(store.data_folder(), u);
    // An artifact that did not change since the versions in `latest` gets no new
    // copy.
    let latest = unit.artifact_manifest.clone();
    run_blocking(move || collect_artifact_versions(&folder, &latest, at))
        .await
        .map_err(StageCallError::Artifact)
}

/// Finds the unit `number` of the repository whose main worktree is `main_worktree`,
/// and returns its key and its read model. Fails with `Stopped` where the server
/// stopped before the answer on the repository, and else as `find_work_unit`
/// does.
pub(crate) async fn find_work_unit_by_number(
    store: &EventStore,
    main_worktree: &MainWorktreePath,
    number: u32,
) -> Result<(WorkUnitKey, WorkUnit), FindWorkUnitError> {
    let recorded = store
        .find_repository(main_worktree)
        .await
        .map_err(|Stopped| FindWorkUnitError::Stopped)?;
    let u = WorkUnitKey {
        // A repository that katai has not seen has no unit, so the search for
        // the unit fails and names this key.
        repository_folder_name: recorded
            .map_or_else(|| repository_folder_name(main_worktree), |r| r.folder_name),
        number,
    };
    let unit = store.find_work_unit(&u).await?;
    Ok((u, unit))
}

/// The unit `work_unit_number` has no work item `work_item`. The text is one line.
#[derive(Debug)]
pub struct UnknownWorkItem {
    pub work_unit_number: u32,
    pub work_item: Slug,
}

impl fmt::Display for UnknownWorkItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unit {} has no work item `{}`",
            self.work_unit_number, self.work_item
        )
    }
}

impl Error for UnknownWorkItem {}

/// Fails where `unit`, which is the unit `number`, has no work item `work_item`.
pub(crate) fn check_work_item_exists(
    unit: &WorkUnit,
    number: u32,
    work_item: &Slug,
) -> Result<(), UnknownWorkItem> {
    // A list of units prints only the work items that the unit has, so nobody
    // would see an event with a mistyped name.
    if unit.work_items.iter().any(|w| w.slug == *work_item) {
        Ok(())
    } else {
        Err(UnknownWorkItem {
            work_unit_number: number,
            work_item: work_item.clone(),
        })
    }
}

/// Finds the unit that the call `c` names, and returns its key and its read
/// model, or `None` where the call names none. Fails with the `FindWorkUnit` of
/// `Turn` as `find_work_unit_by_number` does.
async fn find_work_unit_of_call(
    store: &EventStore,
    c: &StageCall,
) -> Result<Option<(WorkUnitKey, WorkUnit)>, StageCallError> {
    let Some(number) = c.work_unit_number else {
        return Ok(None);
    };
    find_work_unit_by_number(store, &c.main_worktree, number)
        .await
        .map(Some)
        .map_err(|e| StageCallError::Turn(TurnError::FindWorkUnit(e)))
}

/// Starts a unit in the repository whose main worktree is `main_worktree`, which it
/// records where katai has not seen it, and returns the unit's key and its read
/// model. `o` describes each event. Fails with `Turn`: with `Append` as
/// `find_or_record_repository` and `start_work_unit` do, and with `FindWorkUnit`
/// as `find_work_unit` does.
pub(crate) async fn start_work_unit_in_repository(
    store: &EventStore,
    main_worktree: &MainWorktreePath,
    o: &EventOrigin,
) -> Result<(WorkUnitKey, WorkUnit), StageCallError> {
    let repository = store
        .find_or_record_repository(main_worktree, o.clone())
        .await
        .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    let (u, _first_event) = store
        .start_work_unit(&repository.folder_name, o.clone())
        .await
        .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    let unit = store
        .find_work_unit(&u)
        .await
        .map_err(|e| StageCallError::Turn(TurnError::FindWorkUnit(e)))?;
    Ok((u, unit))
}

/// Returns the deferred start of a run: the `start` of another stage that led to
/// it. The run is the one of the stage named `stage` in the unit `unit` that the
/// call goes on with. Returns `None` where no other stage led to the run, and
/// where the run ended. `from_call` is given where this call is a `start` that
/// leads to `setup`, and holds that `start`. For every other call, the deferred
/// start comes from the event of the unit's unfinished run, also for a `start`
/// of `setup` that picks that run up.
fn deferred_start_of<'a>(
    from_call: Option<&'a DeferredStart>,
    stage: &str,
    unit: Option<&'a WorkUnit>,
) -> Option<&'a DeferredStart> {
    // `from_call` wins, because `unit` can still show an older run of `setup` as
    // unfinished, which the call ends only later. The event of that run holds
    // the options of an older `start`. An ended run is not looked at, although a
    // call can repeat the last step of one in a finished unit. No stage starts
    // in such a unit, so a command back would be refused.
    from_call.or_else(|| unit?.unfinished_run(stage)?.deferred_start.as_ref())
}

/// Returns what the step engine reads for a run of `T` that the call `c` goes on
/// with. `T` is the stage of the call, or `setup` where the call leads there.
/// `repo_state` is the state that the text is made from. `state` is the run
/// state, and `unit` the unit, or `None` where the call has none yet.
/// `deferred_start` is given where the call is a `start` that leads to `setup`,
/// and holds that `start`. It is `None` for every other call.
fn step_context<'a, T: StageDefinition>(
    c: &'a StageCall,
    repo_state: Option<&'a RepositoryState>,
    state: &'a RunState,
    unit: Option<&'a WorkUnit>,
    deferred_start: Option<&'a DeferredStart>,
) -> StepContext<'a> {
    // Which checks pass comes from `repo_state` and not from the call. A session can
    // make the same call again, and its text then names the same stage as before.
    // Without a state katai does not know that any check passes. A unit whose work items
    // are all reviewed then counts as one with failed checks, which the build repairs.
    // Once its lessons are recorded, the checks no longer matter for this, as
    // `current_stage` says.
    let with_passing_checks =
        repo_state.map_or_else(BTreeSet::new, find_work_items_with_passing_checks);
    StepContext {
        repo_state,
        settings: &c.settings,
        state,
        capabilities: &c.capabilities,
        subagent_wait_method: &c.subagent_wait_method,
        // The number is the one that the call names. A `start` that makes its
        // unit names none, and its context has no unit, because its text is
        // made before the unit exists.
        work_unit: c
            .work_unit_number
            .zip(unit)
            .map(|(number, u)| StepContextWorkUnit {
                number,
                current_stage: current_stage(u, &with_passing_checks),
            }),
        deferred_start: deferred_start_of(deferred_start, T::NAME, unit),
    }
}

/// The step that a run is at, read back from `recorded`, what the run keeps of
/// it.
struct RecordedStep<'a, S: StageDefinition> {
    recorded: &'a RunStep,
    step: S::Step,
    /// The run state that the step was printed with.
    state: RunState,
    content: StepContent<S>,
}

/// Reads back `recorded`, the step that a run in the unit `unit` is at, and
/// makes the content of that step for the call `c`. `repo_state` is the
/// latest state that the run recorded, which the step was printed from. The text
/// is made from it also where `c` brings a newer one. With the newer one, the
/// commands of the run could change under a session that only lost an answer
/// (ADR-10). Fails as `parse_recorded_step` does, and panics as it and
/// `step_content` do.
fn read_current_step<'a, S: StageDefinition>(
    recorded: &'a RunStep,
    repo_state: Option<&RepositoryState>,
    c: &StageCall,
    unit: &WorkUnit,
) -> Result<RecordedStep<'a, S>, RecordedStepError> {
    let (step, state) = parse_recorded_step::<S>(recorded)?;
    let cx = step_context::<S>(c, repo_state, &state, Some(unit), None);
    let content = step_content(step, &cx);
    Ok(RecordedStep {
        recorded,
        step,
        state,
        content,
    })
}

/// Returns the commands that the unfinished run of the stage `S` in the unit
/// `unit` offers, or none where there is no such run or it is at no step yet.
fn unfinished_run_commands<S: StageDefinition>(
    unit: Option<&WorkUnit>,
    c: &StageCall,
) -> Vec<NextCommand<S>> {
    // A step that cannot be read back gives no command and no error here. Only
    // a `start` asks for these, and it repairs such a run, because it drops the
    // recorded values.
    unit.and_then(|unit| {
        let r = unit.unfinished_run(S::NAME)?;
        read_current_step(r.current_step.as_ref()?, r.repo_state.as_ref(), c, unit).ok()
    })
    .map_or_else(Vec::new, |current| current.content.next_commands)
}

/// The first step of a run of `T`, as a `start` answers it before it writes.
struct FirstStep<T: StageDefinition> {
    step: T::Step,
    /// The run state that the step is printed with.
    state: RunState,
    call: RecordedCall,
}

/// The step that a `start` of `S` prints, with its content.
enum StartAnswer<S: StageDefinition> {
    /// The first step of the stage itself.
    OfStage(FirstStep<S>, StepContent<S>),
    /// The first step of `setup`, and the `start` that `setup` leads back to.
    OfSetup(
        FirstStep<S::SetupStage>,
        StepContent<S::SetupStage>,
        DeferredStart,
    ),
}

/// Asks the step engine for the first step of a run of `T`, for the start `c`
/// in the unit `unit`. `options` are those of the `start` of `T`. `repo_state`
/// and `deferred_start` are as `step_context` takes them. Fails with `Refused`
/// where the stage refuses the unit and where its first step is not built.
fn ask_first_step<T: StageDefinition>(
    c: &StageCall,
    repo_state: Option<&RepositoryState>,
    options: &RunState,
    unit: Option<&WorkUnit>,
    deferred_start: Option<&DeferredStart>,
) -> Result<FirstStep<T>, StageCallError> {
    // The recorded values of an unfinished run are left out, so the first step
    // comes from what holds now (ADR-10).
    let state = run_state_for_call::<T>(
        CallTarget::Start,
        repo_state,
        RunState::default(),
        options.clone(),
    );
    let cx = step_context::<T>(c, repo_state, &state, unit, deferred_start);
    let step = answer_start::<T>(&cx).map_err(|r| StageCallError::Refused {
        text: format_refusal(&r, c.work_unit_number),
    })?;
    Ok(FirstStep {
        step,
        call: build_recorded_call::<T>(CallTarget::Start, options),
        state,
    })
}

/// Returns the content of `first`. The other parameters are those that
/// `ask_first_step` took for it. Panics as `step_content` does.
fn first_step_content<T: StageDefinition>(
    c: &StageCall,
    repo_state: Option<&RepositoryState>,
    first: &FirstStep<T>,
    unit: Option<&WorkUnit>,
    deferred_start: Option<&DeferredStart>,
) -> StepContent<T> {
    let cx = step_context::<T>(c, repo_state, &first.state, unit, deferred_start);
    step_content(first.step, &cx)
}

/// Starts a run of the stage named `stage` in the unit `u`, for the start `c`,
/// and returns its id. `deferred_start` goes into the event. `o` describes the
/// event. Fails with the `Append` of `Turn`.
async fn start_run(
    store: &EventStore,
    c: &StageCall,
    u: &WorkUnitKey,
    stage: &str,
    deferred_start: Option<DeferredStart>,
    o: &EventOrigin,
) -> Result<RunId, StageCallError> {
    let started = RunStarted {
        stage: stage.to_owned(),
        worktree: c.worktree.clone(),
        deferred_start,
    };
    let recorded = store
        .append_to_work_unit_log(u, started, o.clone(), Vec::new())
        .await
        .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    Ok(RunId::started_by(&recorded).expect("the event starts a run"))
}

/// Returns the event of `first`, the first step of the run `run` of the stage
/// `T`. `next_commands` are the commands of that step. The event says that the
/// text has the frame, and holds what the step changes about the unit `unit`.
/// The other parameters are as `step_context` takes them.
fn build_first_step<T: StageDefinition>(
    c: &StageCall,
    repo_state: Option<&RepositoryState>,
    first: &FirstStep<T>,
    next_commands: &[NextCommand<T>],
    run: RunId,
    unit: &WorkUnit,
    deferred_start: Option<&DeferredStart>,
) -> StepInvoked {
    // A start that made its unit names no number, and `step_context` then leaves
    // the unit out of the context, although it is given here. What the step
    // changes is derived from `unit` itself.
    let cx = step_context::<T>(c, repo_state, &first.state, Some(unit), deferred_start);
    StepInvoked {
        with_frame: true,
        ..build_step_invoked::<T>(
            run,
            first.step,
            first.call.clone(),
            next_commands,
            &first.state,
            repo_state.cloned(),
            T::derive_work_unit_update(first.step, unit, &cx),
        )
    }
}

/// Returns the session that held `unit` last, where it is another one than
/// `session`. `unit` is the unit as it was before the `start` of `session` took
/// it.
fn find_earlier_holder<'a>(
    unit: &'a WorkUnit,
    session: &AgentSessionKey,
) -> Option<&'a LastHolder> {
    unit.last_holder.as_ref().filter(|h| h.session != *session)
}

/// Records `step`, the event of the first step with the content `content`, in
/// the unit `u`, and returns the text of the step for the start `c`. Finishes
/// the unit where the first step is also the last one and the work is done.
/// `unit` is the unit as it was before the start took it, from which the text
/// names the session that held it. `files` are the versions of the artifacts.
/// Fails with `Turn`: with `Append`, and with `FindWorkUnit` as `find_work_unit`
/// does.
async fn record_first_step<T: StageDefinition>(
    store: &EventStore,
    c: &StageCall,
    u: &WorkUnitKey,
    unit: &WorkUnit,
    step: StepInvoked,
    content: &StepContent<T>,
    files: Vec<EventFile>,
) -> Result<String, StageCallError> {
    let o = origin_of(c);
    store
        .append_to_work_unit_log(u, step, o.clone(), files)
        .await
        .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
    finish_work_unit_if_work_done(store, u, content, &o).await?;
    let preamble = StepPreamble {
        frame: frame_values(store.data_folder(), c, u),
        earlier_holder: find_earlier_holder(unit, &c.session.key()),
    };
    Ok(format_step(content, Some(u.number), Some(&preamble)))
}

/// Serves the start `c` and returns the text of its step, or fails as `call_stage`
/// does. `units_before` names each unit that the session holds, and can also name
/// the one that `c` names. The caller holds the turn, so no other call of a stage
/// writes meanwhile.
async fn serve_stage_start<S: StageDefinition>(
    store: &EventStore,
    c: StageCall,
    units_before: &[WorkUnitKey],
) -> Result<String, StageCallError> {
    // Everything that can refuse the start or fail on what is there comes
    // before the first write.
    //
    // 1. We find the unit that the call names. The unit as it is now also says
    //    which session held it last, which the text names where it is another
    //    one.
    // 2. We read the options and ask the step engine for the first step of the
    //    stage. A refusal of the stage ends the call here, also where a setting
    //    is missing, so that a start which the stage refuses writes nothing. The
    //    command read the properties of the stage and those of `setup`, because
    //    the start can lead there. Each of the two sees only the properties that
    //    it names, and its event keeps only those.
    // 3. We look for a missing setting that is settled at `setup`. Where there is
    //    one, the call leads to `setup`. We then ask for the first step of
    //    `setup`, which takes the place of the stage's own. If `setup` has no built
    //    first step, the start is refused here, so nothing is recorded (ADR-10).
    //    Only the step that the call prints gets its content, because the text
    //    of the stage's own step can read the setting that is missing.
    // 4. We read the versions of the artifacts, because an artifact that
    //    cannot be read has to stop the start before it takes a unit. A unit
    //    that is not made yet has none.
    // 5. We leave each other unit that the session holds. This comes before
    //    the start takes its unit, so that a session never holds two
    //    (ADR-22).
    // 6. We make the unit, or take the named one, and bring it into the state
    //    for the run: in flight and held by the session. The unfinished runs of
    //    other stages end, also one of `setup`, except where this is a start of
    //    `setup` (ADR-26).
    // 7. We take the unfinished run of the stage, or start one (ADR-10). Step 6
    //    ended no run of this stage, so the read model from before it still
    //    shows the unfinished one. Where the call leads to `setup`, the stage's
    //    run gets no step yet, and the command back from `setup` picks it up. A
    //    unit that this start made needs that run now. With only a run of
    //    `setup` it would count as the unit of `setup` typed alone, which refuses
    //    the command back (ADR-26).
    // 8. Where the call leads to `setup`, we start a run of `setup` that names
    //    this start. It is always a new one, because step 6 ended an older one,
    //    although the read model from before it still shows that one as
    //    unfinished.
    //    We record the first step in that run, or else in the run of step 7. We
    //    then finish the unit where that step has no command and the work is
    //    done. What the step changes about the unit is derived from the unit as
    //    it was before step 6, which changes no work item and no status.
    let session = c.session.key();

    // 1. find the named unit
    let named = find_work_unit_of_call(store, &c).await?;
    if named.is_none() && !S::STARTS_WORK_UNIT {
        return Err(missing_work_unit::<S>());
    }

    // 2. read the options and ask the stage
    if let Some((u, unit)) = &named {
        check_stage_can_start::<S>(unit, u.number)?;
    }
    let named_unit = named.as_ref().map(|(_, unit)| unit);
    let call = parse_call_options::<S>(CallTarget::Start, &c.options).map_err(|e| {
        StageCallError::Refused {
            text: format_call_error(
                &e,
                &unfinished_run_commands::<S>(named_unit, &c),
                c.work_unit_number,
            ),
        }
    })?;
    let restricted = |properties| c.repo_state.as_ref()?.restrict_to(properties);
    let stage_repo = restricted(S::REPOSITORY_PROPERTIES);
    let setup_repo = restricted(<S::SetupStage as StageDefinition>::REPOSITORY_PROPERTIES);
    let (stage_repo, setup_repo) = (stage_repo.as_ref(), setup_repo.as_ref());
    let of_stage = ask_first_step::<S>(&c, stage_repo, &call, named_unit, None)?;

    // 3. ask `setup` where a setting is missing
    let answer = if lacks_setup_setting::<S>(&c.settings) {
        let deferred_start = DeferredStart {
            stage: S::NAME.to_owned(),
            options: of_stage.call.options,
        };
        // The options of this start are those of the stage, and `setup` is
        // started without any.
        let options = RunState::default();
        let d = Some(&deferred_start);
        let first = ask_first_step(&c, setup_repo, &options, named_unit, d)?;
        let content = first_step_content(&c, setup_repo, &first, named_unit, d);
        StartAnswer::OfSetup(first, content, deferred_start)
    } else {
        let content = first_step_content(&c, stage_repo, &of_stage, named_unit, None);
        StartAnswer::OfStage(of_stage, content)
    };

    // 4. read the artifacts
    let files = match &named {
        Some((u, unit)) => read_artifacts(store, u, unit, c.at).await?,
        None => Vec::new(),
    };

    // 5. leave the held units
    let o = origin_of(&c);
    let called = named.as_ref().map(|(u, _)| u);
    for u in units_before.iter().filter(|u| Some(*u) != called) {
        release_work_unit(store, u, &session, &o).await?;
    }

    // 6. prepare the unit for the run
    let (u, unit) = match named {
        Some(found) => found,
        None => start_work_unit_in_repository(store, &c.main_worktree, &o).await?,
    };
    prepare_work_unit::<S>(store, &u, &unit, &session, &o)
        .await
        .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;

    // 7. take or start the stage's run
    let own_run = match unit.unfinished_run(S::NAME) {
        Some(r) => r.id,
        None => start_run(store, &c, &u, S::NAME, None, &o).await?,
    };

    // 8. record the step, for `setup` in a new run
    match answer {
        StartAnswer::OfStage(first, content) => {
            let commands = &content.next_commands;
            let step = build_first_step(&c, stage_repo, &first, commands, own_run, &unit, None);
            record_first_step(store, &c, &u, &unit, step, &content, files).await
        }
        StartAnswer::OfSetup(first, content, deferred_start) => {
            let setup = <S::SetupStage as StageDefinition>::NAME;
            let run = start_run(store, &c, &u, setup, Some(deferred_start.clone()), &o).await?;
            let commands = &content.next_commands;
            let d = Some(&deferred_start);
            let step = build_first_step(&c, setup_repo, &first, commands, run, &unit, d);
            record_first_step(store, &c, &u, &unit, step, &content, files).await
        }
    }
}

/// An accepted call of a step: where it leads and which way it took, the call
/// as the event of the step keeps it, and the run state that it sees.
struct AcceptedStepCall<S: StageDefinition> {
    step: S::Step,
    call_kind: StepCallKind,
    call: RecordedCall,
    state: RunState,
}

/// Finds the run of the stage `S` for a call of a step in the unit `unit`, and
/// returns it with the step that it is at. In a finished unit
/// this is the last run of the stage, and in any other its unfinished run. Fails
/// with `Refused` where there is none, where a crash left it before its first
/// step, and where it is at `handover` in a unit that is finished or whose work is
/// done by now. `number` is the number of the unit.
fn find_run<S: StageDefinition>(
    unit: &WorkUnit,
    number: u32,
) -> Result<(&Run, &RunStep), StageCallError> {
    let is_finished = unit.lifecycle_state == WorkUnitLifecycleState::Finished;
    let run = if is_finished {
        unit.runs.iter().rev().find(|r| r.stage == S::NAME)
    } else {
        unit.unfinished_run(S::NAME)
    };
    let (run, recorded) = run
        .and_then(|r| Some((r, r.current_step.as_ref()?)))
        .ok_or_else(|| {
            if is_finished {
                refuse_finished::<S>(number)
            } else {
                refuse::<S>(render_text(&NoUnfinishedRunTemplate {
                    stage: S::NAME,
                    work_unit_number: number,
                }))
            }
        })?;
    // A unit whose work is done waits for no stage, so the text of `handover` has no
    // next stage to name and cannot be printed again. Such a unit is not finished
    // where it was archived at that step and a correction then completed its work
    // (ADR-26).
    let handover = S::HANDOVER_STEP.map(|s| S::step_definition(s).name);
    if handover == Some(recorded.step.as_str()) {
        if is_finished {
            return Err(refuse_finished::<S>(number));
        }
        if is_work_done(unit) {
            return Err(refuse::<S>(render_text(&NoNextStageTemplate {
                work_unit_number: number,
            })));
        }
    }
    Ok((run, recorded))
}

/// Returns the repository state for the step that the call `c` leads to in the run
/// `r`: what the call read, or else the latest that the run recorded. What the
/// call read takes the place of the recorded state as a whole. No property is
/// lost by that, because each read is of all the properties that the stage names.
fn select_repo_state<'a>(c: &'a StageCall, r: &'a Run) -> Option<&'a RepositoryState> {
    c.repo_state.as_ref().or(r.repo_state.as_ref())
}

/// Holds the call `c` of a step against `current`, the step that its run is at.
/// `s` is the step that the call names, or why it names none. `repo_state` is
/// what `select_repo_state` returns. Fails with `Refused` where the call is
/// wrong or the run does not offer it, with the commands of the run in the text.
/// Fails with `Refused` too where the step that it names is not built. The text
/// then has the commands of the run only where the run is at that step, because
/// from any other step they would lead to it again.
fn answer_step_call<S: StageDefinition>(
    current: &RecordedStep<'_, S>,
    c: &StageCall,
    s: Result<S::Step, CallError>,
    repo_state: Option<&RepositoryState>,
) -> Result<AcceptedStepCall<S>, StageCallError> {
    let next_commands = &current.content.next_commands;
    let refuse_wrong = |e: CallError| StageCallError::Refused {
        text: format_call_error(&e, next_commands, c.work_unit_number),
    };
    let step = s.map_err(refuse_wrong)?;
    let t = CallTarget::Step(step);
    let call = parse_call_options::<S>(t, &c.options).map_err(refuse_wrong)?;
    // The values that held for the last call alone, such as an approval, say
    // nothing about this call.
    let kept = current.state.clone().after_step();
    let state = run_state_for_call::<S>(t, repo_state, kept, call.clone());
    let current_step = CurrentStep {
        step: current.step,
        next_commands,
        last_call: &current.recorded.call,
        commands_to_itself: &current.recorded.commands_to_itself,
    };
    let call_kind =
        answer_step(current_step, step, &call).map_err(|r| StageCallError::Refused {
            text: format_refusal(&r, c.work_unit_number),
        })?;
    Ok(AcceptedStepCall {
        step,
        call_kind,
        call: build_recorded_call(t, &call),
        state,
    })
}

/// Returns the content of the step to which `a` brings the run `run` of the unit
/// `unit`, and the event that records it. `c` is the call that was accepted as
/// `a`, and `repo_state` is as `answer_step_call` takes it.
fn build_transition<S: StageDefinition>(
    run: RunId,
    c: &StageCall,
    a: AcceptedStepCall<S>,
    repo_state: Option<&RepositoryState>,
    unit: &WorkUnit,
) -> (StepContent<S>, StepInvoked) {
    let cx = step_context::<S>(c, repo_state, &a.state, Some(unit), None);
    let content = step_content(a.step, &cx);
    let update = S::derive_work_unit_update(a.step, unit, &cx);
    // The event keeps only what this call read. Where `repo_state` is the state
    // of an earlier step, the event of that step holds it already.
    let event = build_step_invoked::<S>(
        run,
        a.step,
        a.call,
        &content.next_commands,
        &a.state,
        c.repo_state.clone(),
        update,
    );
    (content, event)
}

/// Serves the call `c` of a step and returns the text of the step, or fails as
/// `call_stage` does. `s` is the step that the call names, or why it names none.
/// The caller holds the turn, so no other call of a stage writes meanwhile.
async fn serve_step_call<S: StageDefinition>(
    store: &EventStore,
    c: StageCall,
    s: Result<S::Step, CallError>,
) -> Result<String, StageCallError> {
    // We hold the call against the step that its run is at. Then we print that
    // step again, or record the step that the call leads to and print it.
    // A call of a step changes no holder, so we do not check who holds the unit
    // (ADR-22). It does not take back a unit that the owner archived meanwhile
    // either, because only a post or a `start` does (ADR-11).
    //
    // 1. We find the run of the stage that has not ended. In a finished unit we
    //    take the last run of the stage, because the answer of its last step
    //    can have been lost. We refuse the call where the run is at `handover`
    //    and the work of the unit is done.
    // 2. We read the step that the run is at back and make its content, because
    //    the call is held against its commands. Then we ask the step engine for
    //    the answer. The content comes from the recorded repository state, and
    //    the new step from the state of this call, or from the recorded one where
    //    this call read none. In a finished unit we answer only a repeat,
    //    whichever stage it calls. Every other call is refused, also where the
    //    step cannot be read back, because no command and no `start` goes on
    //    there.
    // 3. For a repeat we print the content of step 2 and record no step. The
    //    frame stands above it where it did before. For a transition, and for the
    //    call back to a step that asked for a setting, we make the content and
    //    the event of the step before the write, so that a defect of the stage
    //    writes nothing. We also read the artifacts, because the event names the
    //    version of each.
    // 4. We finish the unit where the printed step is the last one and the work
    //    is done. A repeat does this too, because a crash can have come between
    //    the step and the finish.

    // 1. find the run
    let Some((u, unit)) = find_work_unit_of_call(store, &c).await? else {
        return Err(missing_work_unit::<S>());
    };
    let (run, recorded) = find_run::<S>(&unit, u.number)?;

    // 2. read the step back and ask for the answer
    let repo = select_repo_state(&c, run);
    let answered = read_current_step::<S>(recorded, run.repo_state.as_ref(), &c, &unit)
        .map_err(|source| StageCallError::UnreadableRun {
            stage: S::NAME,
            work_unit_number: u.number,
            source,
        })
        .and_then(|current| {
            let a = answer_step_call(&current, &c, s, repo)?;
            Ok((current, a))
        });
    let is_repeat = matches!(&answered, Ok((_, a)) if a.call_kind == StepCallKind::Repeat);
    if unit.lifecycle_state == WorkUnitLifecycleState::Finished && !is_repeat {
        return Err(refuse_finished::<S>(u.number));
    }
    let (current, a) = answered?;

    // 3. repeat the step or record the new one
    let (content, with_frame) = match a.call_kind {
        StepCallKind::Repeat => (current.content, recorded.with_frame),
        StepCallKind::Transition { .. } | StepCallKind::Resumption => {
            let (content, event) = build_transition(run.id, &c, a, repo, &unit);
            let files = read_artifacts(store, &u, &unit, c.at).await?;
            store
                .append_to_work_unit_log(&u, event, origin_of(&c), files)
                .await
                .map_err(|e| StageCallError::Turn(TurnError::Append(e)))?;
            (content, false)
        }
    };

    // 4. finish the unit where its work is done
    finish_work_unit_if_work_done(store, &u, &content, &origin_of(&c)).await?;
    let preamble = with_frame.then(|| StepPreamble {
        frame: frame_values(store.data_folder(), &c, &u),
        // Only a `start` takes a unit from another session.
        earlier_holder: None,
    });
    Ok(format_step(&content, Some(u.number), preamble.as_ref()))
}

/// The answer to a call of a stage: the text of its step, and what the call changed
/// about each unit. The step that the run is at counts as no change, because the
/// text names it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct StepResponse {
    pub text: String,
    /// Only a unit that the call changed has an entry. The answer of an older
    /// server lacks the list, and a command then reads an empty one.
    #[serde(default)]
    pub work_unit_changes: Vec<WorkUnitChanges>,
}

/// Returns each unit that the session `s` holds, with its read model. Fails with
/// `Turn`: with `Stopped`, and with `FindWorkUnit` as `find_work_unit` does.
async fn read_held_work_units(
    store: &EventStore,
    s: &AgentSessionKey,
) -> Result<BTreeMap<WorkUnitKey, WorkUnit>, StageCallError> {
    let held = store
        .find_held_work_units(s)
        .await
        .map_err(|Stopped| StageCallError::Turn(TurnError::Stopped))?;
    read_work_units(store, held).await
}

/// Returns the read model of each unit of `keys`. Fails with the `FindWorkUnit`
/// of `Turn` as `find_work_unit` does.
async fn read_work_units(
    store: &EventStore,
    keys: impl IntoIterator<Item = WorkUnitKey>,
) -> Result<BTreeMap<WorkUnitKey, WorkUnit>, StageCallError> {
    let mut units = BTreeMap::new();
    for u in keys {
        let unit = store
            .find_work_unit(&u)
            .await
            .map_err(|e| StageCallError::Turn(TurnError::FindWorkUnit(e)))?;
        units.insert(u, unit);
    }
    Ok(units)
}

/// Returns what changed about each unit of `after`, in the order of the keys. A
/// unit without a change has no entry. `after` has every unit of `before`, and a
/// unit that only `after` has was made in between.
fn collect_work_unit_changes(
    before: &BTreeMap<WorkUnitKey, WorkUnit>,
    after: &BTreeMap<WorkUnitKey, WorkUnit>,
) -> Vec<WorkUnitChanges> {
    after
        .iter()
        .map(|(u, unit)| WorkUnitChanges {
            work_unit: u.clone(),
            changes: find_work_unit_changes(before.get(u), unit),
        })
        .filter(|c| !c.changes.is_empty())
        .collect()
}

/// Does what `katai step <stage> <target>` asks for, and returns the text of
/// the step that the call gets, with what the call changed about each unit. `S` is
/// that stage. Fails with a `StageCallError` where the call gets no step or a write
/// fails, and then does not say what it had changed by then.
///
/// A `start` starts a run or picks up the unfinished one, and its text has
/// the frame above the first step. The session then holds the unit, and lets
/// go of the one that it held before. Where a setting that is settled at `setup`
/// is missing, the `start` also starts a run of `setup` and gets the first step
/// of that run. A call of a step brings the run to that step, or prints the run's
/// step again where its answer was lost, and moves no unit. A call that prints a
/// step without a command finishes the unit and ends its runs where the work of
/// the unit is done.
///
/// The calls are served in the order in which they are polled first. Each
/// runs to its end also where this caller leaves, unless the server stops.
///
/// # Panics
///
/// Panics where the definition of `S` has a defect, and the next call gets
/// its turn. Most defects panic before anything is written. A NUL byte in a
/// value that the stage puts into a command panics after the first write, and
/// so does a defect at a `start` in the frame or in what the step changes
/// about the unit.
pub async fn call_stage<S: StageDefinition>(
    store: &Arc<EventStore>,
    c: StageCall,
) -> Result<StepResponse, StageCallError> {
    // We read the units that the call can change before it and after it, and
    // compare them. All of it runs in one turn, so that a change of another
    // command is never reported here.
    //
    // 1. We read the unit that the call names and, for a `start`, each unit that
    //    the session holds, because a `start` makes the session let go of each one
    //    that it does not name.
    // 2. We serve the call. Where it fails, the answer is the error alone, also
    //    where the call had written some of its events. The same call sent again
    //    then reports only what it changes itself (ADR-4).
    // 3. We read the same units again. For a `start` we also read what the session
    //    holds now, because that includes a unit that the call made. A call of a
    //    step changes only the unit that it names.
    let served = store
        .spawn_in_turn(|store| async move {
            let target = parse_target::<S>(&c.target);
            let session = c.session.key();
            let is_start = matches!(target, Ok(CallTarget::Start));

            // 1. read the units before the call
            let named = find_work_unit_of_call(&store, &c).await?;
            let mut before: BTreeMap<_, _> = named.into_iter().collect();
            if is_start {
                before.extend(read_held_work_units(&store, &session).await?);
            }
            let keys: Vec<_> = before.keys().cloned().collect();

            // 2. serve the call
            let text = match target {
                Ok(CallTarget::Start) => serve_stage_start::<S>(&store, c, &keys).await?,
                Ok(CallTarget::Step(s)) => serve_step_call::<S>(&store, c, Ok(s)).await?,
                // The commands of the run belong below an error of the target,
                // so the error goes to where the run is found.
                Err(e) => serve_step_call::<S>(&store, c, Err(e)).await?,
            };

            // 3. read the units again and compare
            let mut after = read_work_units(&store, keys).await?;
            if is_start {
                after.extend(read_held_work_units(&store, &session).await?);
            }
            Ok(StepResponse {
                text,
                work_unit_changes: collect_work_unit_changes(&before, &after),
            })
        })
        .map_err(|Stopped| StageCallError::Turn(TurnError::Stopped))?;
    // The error above says that the server took no call any more. This one says that
    // it stopped before the turn of the call came. A stop during the call is an
    // error in the result that the task returns.
    await_task(served)
        .await
        .map_err(|Stopped| StageCallError::Turn(TurnError::Stopped))?
}
