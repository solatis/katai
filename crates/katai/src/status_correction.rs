//! The correction of a wrong status by a command. It does not check that the
//! calling session holds the unit, because the owner runs the command in a
//! terminal too, where there is no session (ADR-26).

use std::fmt;
use std::sync::Arc;

use jiff::Timestamp;

use crate::event::{LifecycleChange, StatusCorrected, StatusCorrection};
use crate::event_store::EventStore;
use crate::event_store::messages::{Stopped, TurnError, await_task};
use crate::files::{MainWorktreePath, WorkUnitKey};
use crate::log::EventOrigin;
use crate::read_model::{WorkUnit, WorkUnitLifecycleState, apply_correction};
use crate::stage_calls::{
    UnknownWorkItem, check_work_item_exists, end_unfinished_runs, find_work_unit_by_number,
};
use crate::work_unit_change::{WorkUnitChanges, find_work_unit_changes};
use crate::workflow::is_work_done;

#[cfg(test)]
mod tests;

/// Why a status was not corrected. The text of each case is one line. Nothing
/// was written, except where the `Append` or the `FindWorkUnit` of `Turn` came
/// after a write.
#[derive(Debug)]
pub enum StatusCorrectionError {
    UnknownWorkItem(UnknownWorkItem),
    /// The brief of the unit has no status, so no stage gave the unit a status
    /// that could be wrong.
    NoBrief {
        work_unit: WorkUnitKey,
    },
    /// The unit is finished, and the command would change a status and does not
    /// reopen the unit. The text names `--reopen`.
    WorkUnitFinished {
        work_unit: WorkUnitKey,
    },
    /// The event store refused a read of the unit or a write, or the server
    /// stopped. After `Append`, a write failed. An event of the correction may be
    /// in the log, and the same command goes on from there. With `Stopped`, the
    /// server stopped before the correction began.
    Turn(TurnError),
}

impl fmt::Display for StatusCorrectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownWorkItem(e) => write!(f, "{e}"),
            Self::NoBrief { work_unit } => write!(
                f,
                "the brief of {work_unit} has no status, so no status of the unit can be corrected"
            ),
            Self::WorkUnitFinished { work_unit } => write!(
                f,
                "{work_unit} is finished, so its statuses stay as they are; the same command with --reopen reopens the unit and corrects the status"
            ),
            Self::Turn(e) => write!(f, "{e}"),
        }
    }
}

/// Decides whether a correction finishes or reopens the unit. `before` is the unit
/// without the correction, and `corrected` is the unit with it.
fn derive_lifecycle_change(before: &WorkUnit, corrected: &WorkUnit) -> Option<LifecycleChange> {
    match before.lifecycle_state {
        WorkUnitLifecycleState::InFlight => {
            is_work_done(corrected).then_some(LifecycleChange::Finished)
        }
        // Finished work allows one value for each status, so a status that changed
        // leaves open work (ADR-26).
        WorkUnitLifecycleState::Finished => Some(LifecycleChange::Reopened),
        // The owner gave the unit up, so it stays archived, also where its work is
        // then done.
        WorkUnitLifecycleState::Archived => None,
    }
}

/// Checks whether the status `s` may be set in the unit `u`, whose read model is
/// `before`, and returns the event to write. `at` is the time of that event.
/// Returns `None` where the status holds already. Fails with
/// `UnknownWorkItem`, `NoBrief` and, without `reopens`, `WorkUnitFinished`.
fn derive_status_corrected(
    before: &WorkUnit,
    u: &WorkUnitKey,
    s: StatusCorrection,
    reopens: bool,
    at: Timestamp,
) -> Result<Option<StatusCorrected>, StatusCorrectionError> {
    if let StatusCorrection::WorkItem { work_item, .. } = &s {
        check_work_item_exists(before, u.number, work_item)
            .map_err(StatusCorrectionError::UnknownWorkItem)?;
    }
    if before.brief_statuses.is_empty() {
        return Err(StatusCorrectionError::NoBrief {
            work_unit: u.clone(),
        });
    }
    // The correction is applied to a copy of the unit by the function that the
    // read model uses, so that what is decided here holds for the unit once the
    // event is written.
    let mut corrected = before.clone();
    apply_correction(&mut corrected, &s, at);
    // A status that holds already leaves the copy as it was, with the time of the
    // earlier event. It is no error, also in a finished unit, because the call can
    // be a repeat. It changes nothing, also where the unit is in flight and
    // its work is done. Such a unit stands between the last two steps of the merge,
    // and a finish here would end the run of the merge before its last step
    // (ADR-26).
    if corrected == *before {
        return Ok(None);
    }
    if before.lifecycle_state == WorkUnitLifecycleState::Finished && !reopens {
        return Err(StatusCorrectionError::WorkUnitFinished {
            work_unit: u.clone(),
        });
    }
    Ok(Some(StatusCorrected {
        lifecycle_change: derive_lifecycle_change(before, &corrected),
        correction: s,
    }))
}

/// Puts the status that `s` names right in the unit `number` of the repository
/// whose main worktree is `main_worktree`, and returns what changed. With
/// `reopens` it also reopens a finished unit. It finishes a unit in flight whose
/// work is then done, and ends its runs. `o` describes each event.
///
/// Where the status holds already, it changes no status and no lifecycle state.
/// The same call again ends in the same state, also after a crash. It runs to its
/// end also where this caller leaves, unless the server stops. Fails with each
/// case of `StatusCorrectionError`.
pub async fn correct_status(
    store: &Arc<EventStore>,
    main_worktree: MainWorktreePath,
    number: u32,
    s: StatusCorrection,
    reopens: bool,
    o: EventOrigin,
) -> Result<WorkUnitChanges, StatusCorrectionError> {
    // The whole correction runs in one turn, so that no other command writes
    // between the check, the writes and the comparison.
    //
    // 1. We find the unit and work out the event, before anything is written. A
    //    refusal ends the call here.
    // 2. We end the unfinished runs of a finished unit, which only a crash leaves.
    //    This comes before the correction, because a repeat finds a reopened unit
    //    in flight and could not tell such a run from a new one.
    // 3. We write the correction, where there is one, with what it does to the
    //    unit in the same event.
    // 4. We end the unfinished runs where the correction finished the unit. After a
    //    crash before this, a repeat ends them in step 2.
    // 5. The answer is what differs between the unit of step 1 and the unit now, so
    //    it also names a run that step 2 ended.
    let corrected = store
        .spawn_in_turn(move |store| async move {
            // 1. Find the unit and work out the event.
            let (u, before) = find_work_unit_by_number(&store, &main_worktree, number)
                .await
                .map_err(|e| StatusCorrectionError::Turn(TurnError::FindWorkUnit(e)))?;
            let event = derive_status_corrected(&before, &u, s, reopens, o.at)?;

            // 2. End what a crash left.
            if before.lifecycle_state == WorkUnitLifecycleState::Finished {
                end_unfinished_runs(&store, &u, &before, &o)
                    .await
                    .map_err(|e| StatusCorrectionError::Turn(TurnError::Append(e)))?;
            }

            if let Some(e) = event {
                // 3. Write the correction.
                let is_finishing = e.lifecycle_change == Some(LifecycleChange::Finished);
                store
                    .append_to_work_unit_log(&u, e, o.clone(), Vec::new())
                    .await
                    .map_err(|e| StatusCorrectionError::Turn(TurnError::Append(e)))?;

                // 4. End the runs of the unit that is now finished.
                if is_finishing {
                    end_unfinished_runs(&store, &u, &before, &o)
                        .await
                        .map_err(|e| StatusCorrectionError::Turn(TurnError::Append(e)))?;
                }
            }

            // 5. Find what differs.
            let after = store
                .find_work_unit(&u)
                .await
                .map_err(|e| StatusCorrectionError::Turn(TurnError::FindWorkUnit(e)))?;
            Ok(WorkUnitChanges {
                changes: find_work_unit_changes(Some(&before), &after),
                work_unit: u,
            })
        })
        .map_err(|Stopped| StatusCorrectionError::Turn(TurnError::Stopped))?;
    // The first `Stopped` says that the server had closed before the turn was
    // asked for. This one says that it stopped while the correction waited.
    await_task(corrected)
        .await
        .map_err(|Stopped| StatusCorrectionError::Turn(TurnError::Stopped))?
}
