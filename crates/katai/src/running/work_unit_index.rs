//! The index task, which keeps the summary of every unit for the lists
//! (ADR-17). It reads no log.

use std::collections::BTreeMap;
use std::sync::Arc;

use tokio::sync::mpsc;

use super::messages::{PanicGuard, TruncateFailed, WorkUnitIndexMessage};
use crate::folders::WorkUnitKey;
use crate::log::LogError;
use crate::state::WorkUnitSummary;

/// Runs the index, which begins with `units` as the start loaded them. It
/// keeps each new summary and answers each list with a copy of the units of
/// one repository. It ends once its mailbox is closed and empty, which is
/// after the last projection of a unit ended. It leaves no warning.
pub async fn run_work_unit_index(
    mut units: BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>,
    mut messages: mpsc::UnboundedReceiver<WorkUnitIndexMessage>,
    _guard: PanicGuard,
) -> Option<TruncateFailed> {
    while let Some(m) = messages.recv().await {
        match m {
            WorkUnitIndexMessage::Update { work_unit, summary } => {
                units.insert(work_unit, Ok(summary));
            }
            WorkUnitIndexMessage::List { repository, reply } => {
                let listed = units
                    .iter()
                    .filter(|(u, _)| u.repository == repository)
                    .map(|(u, summary)| (u.clone(), summary.clone()))
                    .collect();
                // A closed oneshot means that the asker left, and nothing is
                // left to do.
                reply.send(listed).ok();
            }
        }
    }
    None
}
