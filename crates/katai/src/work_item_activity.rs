//! The request by which a session says what happened to a work item between two
//! steps, and the question whether a session holds a unit. Both refuse a session
//! that does not hold the unit, so that an agent which an earlier session left
//! behind stops where it makes one of them. A call of a step checks no holder
//! (ADR-22).

use std::fmt;
use std::sync::Arc;

use crate::event::{AgentSessionKey, WorkItemActivityRecorded};
use crate::event_store::EventStore;
use crate::event_store::messages::{AppendError, FindWorkUnitError, Stopped, await_task};
use crate::files::MainCheckoutPath;
use crate::log::EventOrigin;
use crate::read_model::WorkUnit;
use crate::slug::Slug;
use crate::stage_calls::find_work_unit_by_number;

/// Why a report on a work item was not recorded, or why the question whether a
/// session holds a unit got no yes. The text of each case is one line. Nothing
/// was written, except where `Append` says otherwise.
#[derive(Debug)]
pub enum WorkItemActivityError {
    /// `session` does not hold the unit. `holder` is the session that does, or
    /// `None` where none does.
    NotTheHolder {
        work_unit_number: u32,
        session: AgentSessionKey,
        holder: Option<AgentSessionKey>,
    },
    /// The unit has no work item `work_item`.
    UnknownWorkItem {
        work_unit_number: u32,
        work_item: Slug,
    },
    FindWorkUnit(FindWorkUnitError),
    /// The append of the event failed. The event may be in the log all the same,
    /// as where the server could not read the log after the write.
    Append(AppendError),
    /// The server stopped before the report got its turn, the time in which no
    /// other call checks and writes.
    Stopped,
}

impl fmt::Display for WorkItemActivityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTheHolder {
                work_unit_number,
                session,
                holder,
            } => {
                let holder = holder.as_ref().map_or_else(
                    || "no session".to_owned(),
                    |h| format!("session {} of {}", h.session, h.name),
                );
                write!(
                    f,
                    "session {} of {} does not hold unit {work_unit_number}, which {holder} holds, so it has to stop its work there",
                    session.session, session.name
                )
            }
            Self::UnknownWorkItem {
                work_unit_number,
                work_item,
            } => write!(f, "unit {work_unit_number} has no work item `{work_item}`"),
            Self::FindWorkUnit(e) => write!(f, "{e}"),
            Self::Append(e) => write!(f, "{e}"),
            Self::Stopped => write!(f, "{Stopped}"),
        }
    }
}

/// Fails with `NotTheHolder` where `session` does not hold `unit`, which is the
/// unit `number`.
fn check_holder(
    unit: &WorkUnit,
    number: u32,
    session: &AgentSessionKey,
) -> Result<(), WorkItemActivityError> {
    if unit.holder() == Some(session) {
        Ok(())
    } else {
        Err(WorkItemActivityError::NotTheHolder {
            work_unit_number: number,
            session: session.clone(),
            holder: unit.holder().cloned(),
        })
    }
}

/// Fails with `UnknownWorkItem` where `unit`, which is the unit `number`, has no
/// work item `work_item`.
fn check_work_item_exists(
    unit: &WorkUnit,
    number: u32,
    work_item: &Slug,
) -> Result<(), WorkItemActivityError> {
    // `katai status` prints only the work items that the unit has, so nobody
    // would see an event with a mistyped name.
    if unit.work_items.iter().any(|w| w.slug == *work_item) {
        Ok(())
    } else {
        Err(WorkItemActivityError::UnknownWorkItem {
            work_unit_number: number,
            work_item: work_item.clone(),
        })
    }
}

/// Checks that `session` holds the unit `number` of the repository whose main
/// checkout is `c`. Fails with `NotTheHolder` where it does not, and with
/// `FindWorkUnit` where the unit is unknown or damaged or the server stopped. The
/// answer can be old as soon as it is there, because another
/// session can take the unit at any moment.
pub async fn check_session_holds_work_unit(
    store: &EventStore,
    c: &MainCheckoutPath,
    number: u32,
    session: &AgentSessionKey,
) -> Result<(), WorkItemActivityError> {
    let (_, unit) = find_work_unit_by_number(store, c, number)
        .await
        .map_err(WorkItemActivityError::FindWorkUnit)?;
    check_holder(&unit, number, session)
}

/// Records `e` in the log of the unit `number` of the repository whose main
/// checkout is `c`, for the session `session`, which is that of the origin `o`.
/// The session is passed apart, because an origin need not have one. The report
/// moves no holder, no run and no status. It runs to its end also where this
/// caller leaves, unless the server stops.
///
/// Fails with each case of `WorkItemActivityError`. The event may be in the log
/// only after `Append`.
pub async fn record_work_item_activity(
    store: &Arc<EventStore>,
    c: MainCheckoutPath,
    number: u32,
    session: AgentSessionKey,
    e: WorkItemActivityRecorded,
    o: EventOrigin,
) -> Result<(), WorkItemActivityError> {
    // The unit is read inside the turn, so that no `start` of another session
    // comes between the check of the holder and the write.
    let recorded = store
        .spawn_in_turn(move |store| async move {
            let (u, unit) = find_work_unit_by_number(&store, &c, number)
                .await
                .map_err(WorkItemActivityError::FindWorkUnit)?;
            check_holder(&unit, number, &session)?;
            check_work_item_exists(&unit, number, &e.work_item)?;
            // The event names no files. The versions of the artifacts are in the
            // events of the steps.
            store
                .append_to_work_unit_log(&u, e, o, Vec::new())
                .await
                .map_err(WorkItemActivityError::Append)?;
            Ok(())
        })
        .map_err(|Stopped| WorkItemActivityError::Stopped)?;
    // The first `Stopped` says that the server had closed before the turn was
    // asked for. This one says that it stopped while the report waited.
    await_task(recorded)
        .await
        .map_err(|Stopped| WorkItemActivityError::Stopped)?
}
