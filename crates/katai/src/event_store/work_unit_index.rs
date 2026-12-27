//! The index task, which keeps the summary of every unit for the lists
//! (ADR-17). It reads no log.

use std::collections::BTreeMap;
use std::sync::Arc;

use tokio::sync::mpsc;

use super::messages::{FailedTruncation, WorkUnitIndexMessage};
use crate::files::WorkUnitKey;
use crate::log::LogError;
use crate::read_model::WorkUnitSummary;

/// Runs the index, which begins with `units` as the start loaded them. A
/// damaged unit is in it with its error, which stays until the server stops,
/// because no projection runs for that unit. The index keeps each new summary
/// and answers each list with a copy of the units of one repository, or with
/// the keys of the units that one session holds. It ends once its mailbox is
/// closed and empty, which is after the last projection of a unit ended. Every
/// task of the event store ends with the warning it leaves, and the index
/// leaves none, so it returns `None`.
pub async fn run_work_unit_index(
    mut units: BTreeMap<WorkUnitKey, Result<WorkUnitSummary, Arc<LogError>>>,
    mut messages: mpsc::UnboundedReceiver<WorkUnitIndexMessage>,
) -> Option<FailedTruncation> {
    while let Some(m) = messages.recv().await {
        match m {
            WorkUnitIndexMessage::Update { work_unit, summary } => {
                units.insert(work_unit, Ok(summary));
            }
            WorkUnitIndexMessage::List {
                repository_folder_name,
                reply,
            } => {
                let listed = units
                    .iter()
                    .filter(|(u, _)| u.repository_folder_name == repository_folder_name)
                    .map(|(u, summary)| (u.clone(), summary.clone()))
                    .collect();
                // A closed oneshot means that the asker left, and nothing is
                // left to do.
                reply.send(listed).ok();
            }
            WorkUnitIndexMessage::ListByHolder { session, reply } => {
                let held = units
                    .iter()
                    .filter(|(_, summary)| {
                        summary
                            .as_ref()
                            .is_ok_and(|s| s.holder.as_ref() == Some(&session))
                    })
                    .map(|(u, _)| u.clone())
                    .collect();
                // As above, the asker may have left.
                reply.send(held).ok();
            }
        }
    }
    None
}
