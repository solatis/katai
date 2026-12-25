//! The projection task of one log, which owns the log's state (ADR-17).

use std::sync::Arc;

use super::messages::{ProjectionChannels, ProjectionStatus, TruncateFailed, run_blocking};
use crate::log::LogError;
use crate::state::{Folds, LogCursor, catch_up};

/// Reads the log of `c` after its offset and folds the new lines into
/// `s`, and returns the cursor and the state, moved past the lines, or as
/// they were beside the error of the read.
fn fold<L: Folds>(c: LogCursor<L>, s: L::State) -> (LogCursor<L>, L::State, Option<LogError>) {
    let (s, caught_up) = catch_up(s, &c);
    match caught_up {
        // The files that the lines name and that are gone are dropped. The
        // server wrote each file before its line, so only a hand that
        // deleted one makes it go, and the next start reports it.
        Ok((moved, _)) => (moved, s, None),
        Err(e) => (c, s, Some(e)),
    }
}

/// Runs the projection task of one log, which begins with `cursor` and
/// `state` as a load left them. Each time the synced offset is published, also
/// where it did not move, it reads the log to its end, folds the new lines
/// into the state, hands the state to `on_fold` and publishes the offset.
/// After a read that fails it publishes the error and does not call `on_fold`.
/// It answers each query of its mailbox with `Folds::answer`. It ends once
/// every sender of the synced offset is gone, it read after the last publish,
/// and its mailbox is closed and empty. That last read is not tried again.
/// Where it fails, the state ends short of the last synced offset, and the
/// next start of the server reads the rest. It returns `None`, because the
/// tasks share one return type, the warning of a writer, and a projection has
/// no warning.
pub async fn run_projection<L: Folds>(
    mut cursor: LogCursor<L>,
    mut state: L::State,
    channels: ProjectionChannels<L>,
) -> Option<TruncateFailed> {
    let ProjectionChannels {
        mut synced_offset,
        mut queries,
        projection_status,
        on_fold,
        guard: _guard,
    } = channels;
    let (mut following, mut answering) = (true, true);
    // A fold and a query never run at once, because the task owns the state
    // alone.
    while following || answering {
        tokio::select! {
            changed = synced_offset.changed(), if following => {
                // `changed` fails only once the writer is gone and the last
                // offset was seen, so the projection folds the last offset
                // before it stops following.
                if changed.is_err() {
                    following = false;
                    continue;
                }
                // The read goes to the end of the file, which ends at the
                // synced offset while this fold runs, because the writer
                // writes and truncates only once the fold is done.
                // The cursor and the state move into the blocking call and
                // back, so the fold holds no worker and copies no state.
                let (c, s, error) = run_blocking(move || fold(cursor, state)).await;
                (cursor, state) = (c, s);
                // `on_fold` runs before the offset is published. An append
                // returns once its offset is published, and a list that is
                // asked for next has to show it (ADR-17).
                if error.is_none() {
                    on_fold(&state);
                }
                // A failed read leaves the cursor and the state as they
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
                    m.reply.send(L::answer(&state, &m.query)).ok();
                }
                None => answering = false,
            },
        }
    }
    None
}
