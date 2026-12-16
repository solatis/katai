//! The projection task of one log, which owns the log's state (ADR-17).

use std::sync::Arc;

use tokio::sync::oneshot;

use super::messages::{ProjectionChannels, ProjectionStatus, TaskWarnings, run_blocking};
use crate::log::LogError;
use crate::state::{Folds, Projection, catch_up};

/// How a projection task begins: with the projection and the state that the
/// start loaded, or waiting for the writer of a new thread to hand them
/// over after its load.
pub enum ProjectionStart<L: Folds> {
    Loaded {
        projection: Projection<L>,
        state: L::State,
    },
    AwaitLoad(oneshot::Receiver<(Projection<L>, L::State)>),
}

/// Reads the log of `p` after its offset and folds the new lines into
/// `s`, and returns the projection and the state, moved past the lines, or
/// as they were beside the error of the read.
fn fold<L: Folds>(p: Projection<L>, s: L::State) -> (Projection<L>, L::State, Option<LogError>) {
    let (s, caught_up) = catch_up(s, &p);
    match caught_up {
        // The files that the lines name and that are gone are dropped. The
        // server wrote each file before its line, so only a hand that
        // deleted one makes it go, and the next start reports it.
        Ok((moved, _)) => (moved, s, None),
        Err(e) => (p, s, Some(e)),
    }
}

/// Runs the projection task of one log. It begins as `start` says. Each time
/// the synced offset moves, it reads the log to its end, folds the new
/// lines into the state and publishes the offset. It answers each query of
/// its mailbox with `Folds::answer`. It ends once every sender of the synced
/// offset is gone, it read after the last publish, and its mailbox is
/// closed and empty. It also ends where the writer dropped the handover,
/// because its load failed. A read after the last publish that failed
/// stays the last, so the state may then end short of the last synced
/// offset, which the next start reads.
pub async fn run_projection<L: Folds>(
    start: ProjectionStart<L>,
    channels: ProjectionChannels<L>,
) -> TaskWarnings {
    let ProjectionChannels {
        mut synced,
        mut queries,
        folded,
        guard: _guard,
    } = channels;
    // A new thread's writer loads the log and hands the projection and its
    // state over, so one function loads a thread's log at the start and at
    // run time. Until then the projection publishes offset 0, and its
    // mailbox keeps any query.
    let (mut projection, mut state) = match start {
        ProjectionStart::Loaded { projection, state } => (projection, state),
        ProjectionStart::AwaitLoad(handover) => match handover.await {
            Ok(loaded) => {
                // The writer published the offset of the load before the
                // handover, and the handed-over projection stands at it, so
                // that publish asks for no read.
                synced.borrow_and_update();
                loaded
            }
            Err(_) => return TaskWarnings::default(),
        },
    };
    // For a handed-over projection this publish tells the writer that the
    // projection holds the load, and the writer writes only after it. For a
    // loaded start it repeats the value that the channel began with.
    folded.send_replace(ProjectionStatus {
        offset: projection.offset(),
        error: None,
    });
    let (mut following, mut answering) = (true, true);
    // A fold and a query never run at once, because the task owns the state
    // alone.
    while following || answering {
        tokio::select! {
            changed = synced.changed(), if following => {
                // `changed` fails only once the writer is gone and the last
                // offset was seen, so the projection folds the last offset
                // before it stops following.
                if changed.is_err() {
                    following = false;
                    continue;
                }
                // The read goes to the end of the file, because the file
                // ends at the synced offset while this fold runs. The writer
                // writes again only once this fold is done, and it truncates
                // what a failed write left before it publishes.
                // The projection and the state move into the blocking call
                // and come back, so the read and the fold hold no worker and
                // the state is never copied.
                let (p, s, error) = run_blocking(move || fold(projection, state)).await;
                (projection, state) = (p, s);
                // A failed read leaves the projection and the state as they
                // were, and the failure is published.
                folded.send_replace(ProjectionStatus {
                    offset: projection.offset(),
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
    TaskWarnings::default()
}
