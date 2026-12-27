//! The task that gives out turns, one at a time, to callers that check a read
//! model and then write what they checked (ADR-17).

use tokio::sync::{mpsc, oneshot};

use super::messages::FailedTruncation;

/// The turn of one caller. The next caller gets its turn once this one is
/// dropped, also where its holder panicked.
#[must_use = "the turn ends where this drops"]
pub struct Turn(
    #[expect(dead_code, reason = "the sender acts only when it drops")] oneshot::Sender<()>,
);

/// Gives each request its turn, in the order in which the requests came. The
/// next turn begins only when the one before it is dropped. So of two callers
/// that each check and then write, such as two starts of a stage, the second
/// checks what the first wrote. Each request is the sender on which its caller
/// gets the turn. The task ends once its
/// mailbox is closed and empty. It waits for a turn that a caller holds, so the
/// stop of the server waits for that caller too. It leaves no warning.
pub async fn run_turn_queue(
    mut requests: mpsc::UnboundedReceiver<oneshot::Sender<Turn>>,
) -> Option<FailedTruncation> {
    while let Some(request) = requests.recv().await {
        let (turn, ended) = oneshot::channel();
        // The send fails where the caller is gone, as where the runtime ends.
        // The turn then drops at once, and the next caller gets its own.
        request.send(Turn(turn)).ok();
        // Nothing is ever sent on the turn. Its drop is its end, and the wait
        // then returns an error.
        ended.await.ok();
    }
    None
}
