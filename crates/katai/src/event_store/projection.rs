//! The projection task of one log, which builds the read model of its log
//! from the log's lines and owns it (ADR-17).

use std::sync::Arc;

use super::messages::{FailedTruncation, ProjectionChannels, ProjectionStatus, run_blocking};
use crate::log::LogError;
use crate::read_model::{Folds, LogCursor, catch_up};

/// Reads the log of `c` after its offset and folds the new lines into
/// `m`, and returns the cursor and the read model, moved past the lines, or
/// as they were beside the error of the read.
fn fold<L: Folds>(
    c: LogCursor<L>,
    m: L::ReadModel,
) -> (LogCursor<L>, L::ReadModel, Option<LogError>) {
    let (m, caught_up) = catch_up(m, &c);
    match caught_up {
        Ok(moved) => (moved, m, None),
        Err(e) => (c, m, Some(e)),
    }
}

/// Runs the projection task of one log, which begins with `cursor` and
/// `read_model` as a load left them. Each time the synced offset is published,
/// also where it did not move, it reads the log to its end, folds the new
/// lines into the read model, hands the read model to `on_fold` and publishes
/// the offset.
/// After a read that fails it publishes the error and does not call `on_fold`.
/// It answers each query of its mailbox with `Folds::answer`. It ends once
/// every sender of the synced offset is gone, it read after the last publish,
/// and its mailbox is closed and empty. It returns `None`, because the tasks
/// share one return type, the warning of a writer, and a projection has no
/// warning.
pub async fn run_projection<L: Folds>(
    mut cursor: LogCursor<L>,
    mut read_model: L::ReadModel,
    channels: ProjectionChannels<L>,
) -> Option<FailedTruncation> {
    let ProjectionChannels {
        mut synced_offset,
        mut queries,
        projection_status,
        on_fold,
    } = channels;
    let (mut following, mut answering) = (true, true);
    // A fold and a query never run at once, because the task owns the read
    // model alone.
    while following || answering {
        tokio::select! {
            changed = synced_offset.changed(), if following => {
                // `changed` fails only once the writer is gone and the last
                // offset was seen, so the projection folds the last offset
                // before it stops following.
                if changed.is_err() {
                    // The last read is not tried again. Where it failed, the
                    // read model ends short of the last synced offset, and the
                    // next start of the server reads the rest.
                    following = false;
                    continue;
                }
                // The read goes to the end of the file, which ends at the
                // synced offset while this fold runs, because the writer
                // writes and truncates only once the fold is done.
                // The cursor and the read model move into the blocking call
                // and back, so the fold holds no worker and copies no read
                // model.
                let (c, s, error) = run_blocking(move || fold(cursor, read_model)).await;
                (cursor, read_model) = (c, s);
                // `on_fold` runs before the offset is published. An append
                // returns once its offset is published, and a list that is
                // asked for next has to show it (ADR-17).
                if error.is_none() {
                    on_fold(&read_model);
                }
                // A failed read leaves the cursor and the read model as they
                // were, and the failure is published.
                projection_status.send_replace(ProjectionStatus {
                    offset: cursor.offset(),
                    error: error.map(Arc::new),
                });
            }
            received = queries.recv(), if answering => match received {
                // The answer copies out only what the query asks. A reply
                // whose asker left is dropped.
                Some(m) => {
                    m.reply.send(L::answer(&read_model, &m.query)).ok();
                }
                None => answering = false,
            },
        }
    }
    None
}
