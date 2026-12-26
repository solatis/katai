//! The queue in which the calls of stages wait for each other. It runs no call
//! itself (ADR-17).

use tokio::sync::{mpsc, oneshot};

use super::messages::{PanicGuard, StageCallPermit, TruncateFailed};

/// Keeps the waiting line of the calls of stages. The next call begins only
/// when the one before it is done. So no two calls both see that a unit has no
/// run and both begin one. Each request is the sender on which its call gets
/// the permit. The task ends once its mailbox is closed and empty. It waits
/// for a call that has its turn, so the stop of the server waits for that call
/// too. It leaves no warning.
pub async fn run_stage_call_queue(
    mut requests: mpsc::UnboundedReceiver<oneshot::Sender<StageCallPermit>>,
    _guard: PanicGuard,
) -> Option<TruncateFailed> {
    while let Some(request) = requests.recv().await {
        let (permit, ended) = oneshot::channel();
        // The send fails where the task of the call is gone, as where the
        // runtime ends. The permit then drops at once, and the next call gets
        // its turn.
        request.send(StageCallPermit(permit)).ok();
        // Nothing is ever sent on the permit. Its drop is the end of the call,
        // and the wait then returns an error.
        ended.await.ok();
    }
    None
}
