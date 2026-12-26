//! The calls of a stage, as the server takes them. A call is answered by the
//! step engine first, and only an answer that is a step is written into the
//! logs. The calls of all units are served one at a time, because each checks
//! the state and then writes what it checked (ADR-17). A start always writes the
//! event of its step, and every other event only where the state lacks it. So a
//! call that names its unit and that a crash cut short can be run again. A start
//! that names none makes a new unit each time (ADR-26).

use std::collections::BTreeSet;
use std::sync::Arc;

use jiff::Timestamp;

use super::RunningLogs;
use super::messages::{AppendError, await_task, request_reply, run_blocking};
use crate::adapter::Capabilities;
use crate::artifacts::{ArtifactError, collect_artifact_versions};
use crate::event::{
    AgentSession, AgentSessionKey, RunEnded, RunId, RunStarted, StepCall, StepInvoked,
    WorkUnitAcquired, WorkUnitArchived, WorkUnitReleased, WorkUnitRestored,
};
use crate::folders::{
    MainCheckoutPath, ResolvedPath, WorkUnitKey, repository_folder_name, work_unit_folder,
};
use crate::log::Origin;
use crate::slug::Slug;
use crate::state::{Run, WorkUnit, WorkUnitLifecycleState};
use crate::steps::format::{
    FrameValues, Ownership, format_call_error, format_refusal, format_step,
};
use crate::steps::{
    CallError, Context, NextCommand, Refusal, RunState, SetupWorkUnitTemplate, StageDefinition,
    StateScope, Target, WorkUnitFinishedTemplate, answer_call, build_step_call, call_state,
    commands_to_itself, content, parse_call, render_text,
};
use crate::workflow::{current_stage, ends_when_left, is_setup_alone, runs_ended_by_start};

#[cfg(test)]
mod tests;

/// What a command sends for one call of the stage `S`.
pub struct StageCall<S: StageDefinition> {
    /// The main checkout of the repository that the command runs in.
    pub main_checkout: MainCheckoutPath,
    /// The number that `--work-unit` gives, where the call has it.
    pub work_unit_number: Option<u32>,
    /// The other options, each a name and the text of its value.
    pub options: Vec<(String, String)>,
    /// What the stage reads of the repository. The caller reads it, because
    /// the server runs neither `git` nor `gh` (ADR-4).
    pub repo: S::RepoState,
    /// The work items whose checks passed. `workflow::current_stage` says which
    /// ones belong here.
    pub work_items_with_passing_checks: BTreeSet<Slug>,
    /// The session that sends the call. Every call has one, because a start
    /// gives it the unit, and a unit without a holder gets no replies.
    pub session: AgentSession,
    pub capabilities: Capabilities,
    /// The folder that the session works in.
    pub folder: ResolvedPath,
    /// The checkout that the session works in, which may be a linked worktree.
    /// The frame, which is the introduction to a run above its first step,
    /// names it, and a run that this call begins keeps it.
    pub checkout: ResolvedPath,
    /// The repository as GitHub names it, for the frame.
    pub repository_full_name: String,
    pub ownership: Ownership,
    pub at: Timestamp,
}

/// Why a call of a stage got no step.
// The test that reads the error of an artifact runs on Unix alone, so nothing
// reads that field in the tests on Windows.
#[cfg_attr(
    any(not(test), not(unix)),
    expect(dead_code, reason = "no command prints why a call got no step yet")
)]
#[derive(Debug)]
pub enum StageCallError {
    /// The call is wrong, or the stage or the unit refuses it. `text` is what
    /// the session reads. Nothing was written.
    Refused { text: String },
    /// An artifact of the unit cannot be read or named. Nothing was written.
    Artifact(ArtifactError),
    /// The unit is unknown or damaged, and nothing was written. Or a write
    /// failed or the server stopped: events of the call may then be in the
    /// logs. The same call goes on from them where it names its unit, and makes
    /// another unit where it names none. Where the last event reached the disk
    /// and the read after it failed, the same call writes that event again.
    Append(AppendError),
}

/// Returns the refusal with the text `text`, which offers no command.
fn refuse<S: StageDefinition>(text: String) -> StageCallError {
    let refusal = Refusal::<S> {
        text,
        next: Vec::new(),
    };
    // Only a command would name the unit.
    StageCallError::Refused {
        text: format_refusal(&refusal, None),
    }
}

/// Refuses a start in the unit `unit`, whose number is `number`, where it is
/// finished or is that of `setup` typed alone. No stage starts in either.
fn check_takes_starts<S: StageDefinition>(
    unit: &WorkUnit,
    number: u32,
) -> Result<(), StageCallError> {
    let text = if unit.lifecycle_state == WorkUnitLifecycleState::Finished {
        render_text(&WorkUnitFinishedTemplate {
            work_unit_number: number,
        })
    } else if is_setup_alone(unit) {
        render_text(&SetupWorkUnitTemplate {
            work_unit_number: number,
        })
    } else {
        return Ok(());
    };
    Err(refuse::<S>(text))
}

/// Records that the run `r` of the unit `u` ended, as `o` describes the event.
/// Fails as `append_work_unit` does.
async fn end_run(
    logs: &RunningLogs,
    u: &WorkUnitKey,
    r: &Run,
    o: &Origin,
) -> Result<(), AppendError> {
    let ended = RunEnded {
        run: r.id,
        stage: r.stage.clone(),
    };
    logs.append_work_unit(u, ended, o.clone(), Vec::new())
        .await?;
    Ok(())
}

/// Makes the session `session` let go of the unit `u`, which it holds. Where
/// `ends_when_left` holds for the unit, its open runs end and it is archived
/// first (ADR-26). `o` describes each event. Fails as `find_work_unit` and
/// `append_work_unit` do.
async fn leave_work_unit(
    logs: &RunningLogs,
    u: &WorkUnitKey,
    session: &AgentSessionKey,
    o: &Origin,
) -> Result<(), AppendError> {
    let unit = logs.find_work_unit(u).await?;
    if ends_when_left(&unit) {
        for r in unit.unfinished_runs() {
            end_run(logs, u, r, o).await?;
        }
        logs.append_work_unit(u, WorkUnitArchived {}, o.clone(), Vec::new())
            .await?;
    }
    // The release comes last. Until then the session holds the unit, so a start
    // that is run again after a crash finds the unit and writes the rest.
    let released = WorkUnitReleased {
        holder: session.clone(),
    };
    logs.append_work_unit(u, released, o.clone(), Vec::new())
        .await?;
    Ok(())
}

/// Brings the unit `u`, whose state is `unit`, into the state in which a run of
/// the stage `S` goes on: in flight, held by `session`, and with no open run
/// that a start of `S` ends. It writes an event only for what is not so yet. A
/// session that held the unit before loses it without an event of its own. `o`
/// describes each event. Fails as `append_work_unit` does.
async fn prepare_work_unit<S: StageDefinition>(
    logs: &RunningLogs,
    u: &WorkUnitKey,
    unit: &WorkUnit,
    session: &AgentSessionKey,
    o: &Origin,
) -> Result<(), AppendError> {
    if unit.lifecycle_state == WorkUnitLifecycleState::Archived {
        logs.append_work_unit(u, WorkUnitRestored {}, o.clone(), Vec::new())
            .await?;
    }
    for r in runs_ended_by_start(unit, S::NAME) {
        end_run(logs, u, r, o).await?;
    }
    if unit.holder.as_ref() != Some(session) {
        let acquired = WorkUnitAcquired {
            holder: session.clone(),
        };
        logs.append_work_unit(u, acquired, o.clone(), Vec::new())
            .await?;
    }
    Ok(())
}

/// Returns the event that says that `call` brought the run `run` of the stage
/// `S` to `step` with the values of `state`. `next` holds the commands that the
/// step prints. The event has no frame and changes nothing about the unit, and
/// the caller sets each field that has to differ.
fn build_step_invoked<S: StageDefinition>(
    run: RunId,
    step: S::Step,
    call: StepCall,
    next: &[NextCommand<S>],
    state: &RunState,
) -> StepInvoked {
    StepInvoked {
        run,
        stage: S::NAME.to_owned(),
        step: S::definition(step).name.to_owned(),
        call,
        commands_to_itself: commands_to_itself(step, next),
        run_values: state.to_texts(StateScope::Run),
        step_values: state.to_texts(StateScope::Step),
        with_frame: false,
        work_items: None,
        brief_status: None,
        lessons_status: None,
    }
}

/// Finds the unit that the call `c` names, and returns its key and its state,
/// or `None` where the call names none and the start of `S` makes one. Fails
/// with `Refused` where the call has to name its unit and does not, and with
/// `Append` where the unit is unknown or damaged or the server stopped.
async fn find_named_unit<S: StageDefinition>(
    logs: &RunningLogs,
    c: &StageCall<S>,
) -> Result<Option<(WorkUnitKey, WorkUnit)>, StageCallError> {
    let Some(number) = c.work_unit_number else {
        if S::STARTS_WORK_UNIT {
            return Ok(None);
        }
        let error = CallError::MissingWorkUnit { stage: S::NAME };
        return Err(StageCallError::Refused {
            text: format_call_error::<S>(&error, &[], None),
        });
    };
    let recorded = logs
        .find_repository(&c.main_checkout)
        .await
        .map_err(StageCallError::Append)?;
    let u = WorkUnitKey {
        // A repository that katai has not seen has no unit, so the search for
        // the unit fails and names this key.
        repository: recorded.map_or_else(
            || repository_folder_name(&c.main_checkout),
            |r| r.folder_name,
        ),
        number,
    };
    let unit = logs
        .find_work_unit(&u)
        .await
        .map_err(StageCallError::Append)?;
    Ok(Some((u, unit)))
}

/// Makes a unit in the repository whose main checkout is `c`, which it records
/// where katai has not seen it, and returns the unit's key and its state. `o`
/// describes each event. Fails as `find_or_record_repository` and
/// `start_work_unit` do.
async fn make_work_unit(
    logs: &RunningLogs,
    c: &MainCheckoutPath,
    o: &Origin,
) -> Result<(WorkUnitKey, WorkUnit), AppendError> {
    let repository = logs.find_or_record_repository(c, o.clone()).await?;
    let started = logs
        .start_work_unit(&repository.folder_name, o.clone())
        .await?;
    let u = started
        .meta
        .work_unit
        .expect("the log adds the unit to each event of a unit");
    let unit = logs.find_work_unit(&u).await?;
    Ok((u, unit))
}

/// Serves the start `c` and returns what `start_stage` returns. The caller holds
/// the turn, so no other call of a stage writes meanwhile.
async fn serve_stage_start<S: StageDefinition>(
    logs: &RunningLogs,
    c: StageCall<S>,
) -> Result<String, StageCallError> {
    // Everything that can refuse the start or fail on what is there comes
    // before the first write.
    //
    // 1. We find the unit that the call names. Without a name the start makes
    //    a unit later, where the stage may do so, and is else an error of the
    //    call (ADR-26).
    // 2. We ask the step engine for the answer. The recorded values of an open
    //    run are left out, so the first step comes from what holds now
    //    (ADR-10). A finished unit and that of `setup` typed alone are refused
    //    before that.
    // 3. We read the versions of the artifacts, because an artifact that
    //    cannot be read has to stop the start before it takes a unit. A unit
    //    that is not made yet has none.
    // 4. We leave each other unit that the session holds. This comes before
    //    the start takes its unit, so that a session never holds two
    //    (ADR-22).
    // 5. We make the unit, or take the named one, and bring it into the state
    //    for the run: in flight and held by the session. The open runs of other
    //    stages end, except where this is a start of `setup` (ADR-26).
    // 6. We begin a run, or take the open one of the stage, and record the
    //    step (ADR-10). Step 5 ended no run of this stage, so the state from
    //    before it still shows the open one.
    let session = c.session.key();

    // 1. find the named unit
    let named = find_named_unit(logs, &c).await?;

    // 2. ask for the answer
    if let Some((u, unit)) = &named {
        check_takes_starts::<S>(unit, u.number)?;
    }
    // Temporary: the error lists no commands where the unit has an open run,
    // although record ADR-10 asks for them. The state holds the run's step as
    // recorded texts, and the commands come once code turns them back into a
    // step of `S`.
    let call = parse_call::<S>(Target::Start, &c.options).map_err(|e| StageCallError::Refused {
        text: format_call_error::<S>(&e, &[], c.work_unit_number),
    })?;
    let state = call_state::<S>(Target::Start, &c.repo, RunState::default(), call.clone());
    let cx = Context::<S> {
        repo: &c.repo,
        state: &state,
        capabilities: &c.capabilities,
        current_stage: named
            .as_ref()
            .and_then(|(_, unit)| current_stage(unit, &c.work_items_with_passing_checks)),
    };
    // A start is answered as where no run exists, so no step of a run is given.
    let answer =
        answer_call(None, Target::Start, &call, &cx).map_err(|r| StageCallError::Refused {
            text: format_refusal(&r, c.work_unit_number),
        })?;
    let content = content(answer.step, &cx);

    // 3. read the artifacts
    let files = match &named {
        Some((u, unit)) => {
            let folder = work_unit_folder(logs.data_folder(), u);
            let latest = unit.artifact_manifest.clone();
            run_blocking(move || collect_artifact_versions(&folder, &latest, c.at))
                .await
                .map_err(StageCallError::Artifact)?
        }
        None => Vec::new(),
    };

    // 4. leave the held units
    let o = Origin {
        at: c.at,
        agent: Some(c.session),
        folder: Some(c.folder),
        cause: None,
    };
    let held = logs
        .find_held_work_units(&session)
        .await
        .map_err(StageCallError::Append)?;
    let called = named.as_ref().map(|(u, _)| u);
    for u in held.iter().filter(|u| Some(*u) != called) {
        leave_work_unit(logs, u, &session, &o)
            .await
            .map_err(StageCallError::Append)?;
    }

    // 5. prepare the unit for the run
    let (u, unit) = match named {
        Some(found) => found,
        None => make_work_unit(logs, &c.main_checkout, &o)
            .await
            .map_err(StageCallError::Append)?,
    };
    prepare_work_unit::<S>(logs, &u, &unit, &session, &o)
        .await
        .map_err(StageCallError::Append)?;

    // 6. begin the run and record the step
    let run = if let Some(r) = unit.unfinished_run(S::NAME) {
        r.id
    } else {
        let started = RunStarted {
            stage: S::NAME.to_owned(),
            checkout: c.checkout.clone(),
        };
        let recorded = logs
            .append_work_unit(&u, started, o.clone(), Vec::new())
            .await
            .map_err(StageCallError::Append)?;
        RunId::started_by(&recorded).expect("the event starts a run")
    };
    let step = StepInvoked {
        with_frame: true,
        ..build_step_invoked::<S>(
            run,
            answer.step,
            build_step_call::<S>(Target::Start, &call),
            &content.next,
            &state,
        )
    };
    logs.append_work_unit(&u, step, o, files)
        .await
        .map_err(StageCallError::Append)?;
    let frame = FrameValues {
        checkout: c.checkout.as_str(),
        repository_full_name: &c.repository_full_name,
        ownership: c.ownership,
    };
    Ok(format_step(&content, Some(u.number), Some(&frame)))
}

impl RunningLogs {
    /// Does what `katai step <stage> start` asks for. It begins a run or picks up
    /// the open one, and returns the text of the first step below the frame.
    /// Fails with a `StageCallError` where the call gets no step or a write
    /// fails.
    /// The session then holds the unit, and lets go of the one that it held
    /// before. The starts are served in the order in which they are polled
    /// first. Each runs to its end also where this caller leaves, unless the
    /// server stops.
    ///
    /// # Panics
    ///
    /// Panics where the definition of `S` has a defect, and the next call gets
    /// its turn. Only a defect of the frame, or a NUL byte in a value that the
    /// stage puts into a command, shows after the first write.
    #[cfg_attr(not(test), expect(dead_code, reason = "no command starts a stage yet"))]
    pub async fn start_stage<S: StageDefinition>(
        self: &Arc<Self>,
        c: StageCall<S>,
    ) -> Result<String, StageCallError> {
        // The turn is asked for before the spawn, because two spawned tasks can
        // reach the mailbox in either order. The message is the sender of the
        // permit alone.
        let turn = request_reply(
            &self
                .locked()
                .as_ref()
                .ok_or(StageCallError::Append(AppendError::Stopped))?
                .stage_calls,
            |reply| reply,
        )
        .map_err(StageCallError::Append)?;
        let logs = Arc::clone(self);
        // The call has a task of its own, so it runs to its end also where this
        // caller leaves. If the call ended with its caller, an event could still
        // be on its way to the disk, and the next call would not see it. The
        // permit is the turn, and its drop at the end of the task ends the turn.
        let served = tokio::spawn(async move {
            let _permit = turn
                .await
                .map_err(|_| StageCallError::Append(AppendError::Stopped))?;
            serve_stage_start(&logs, c).await
        });
        await_task(served).await
    }
}
