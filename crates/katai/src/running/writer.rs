//! The writer task of one log, which owns the log's open file (ADR-17). It
//! does only what writing needs. It waits until the log's projection, the
//! task that folds the lines into the log's state, has read the last line.
//! Then it writes and syncs, and truncates what a failed write left. It
//! never checks an event against the state. The caller does that before it
//! sends the message.

use std::path::{Path, PathBuf};

use tokio::sync::watch;

use super::messages::{
    AppendError, AppendMessage, ProjectionStatus, TruncateFailed, WriteFn, WriterChannels,
    run_blocking,
};
use crate::event::RecordedEvent;
use crate::log::{LogError, OpenLog, open_log};
use crate::state::Folds;

/// The log of a writer: open, or with a truncation pending after one that
/// failed. An open that truncated the log and then failed leaves the
/// truncation pending too, and the next open at the same offset finds
/// nothing to truncate.
enum WriterLog<L: Folds> {
    Open(OpenLog<L>),
    TruncatePending,
}

/// A write that failed with its error, with the writer's log that the next
/// message starts from. It is boxed, because the two together are large
/// enough for clippy's `result_large_err` to refuse them as an error where
/// the system's errors are large, as on Windows.
type Failed<L> = Box<(WriterLog<L>, LogError)>;

/// Ensures that `file`, the writer's state of the log `log` at `path`, is
/// an open log, and returns the open log. An open log is returned as it is.
/// A pending truncation truncates the log at `synced_offset` and opens it.
/// Fails as `open_log` does where the truncation or the open after it failed,
/// and the truncation then stays pending.
async fn ensure_open<L: Folds>(
    path: &Path,
    log: &L,
    file: WriterLog<L>,
    synced_offset: u64,
) -> Result<OpenLog<L>, LogError> {
    match file {
        WriterLog::Open(open) => Ok(open),
        WriterLog::TruncatePending => {
            let (path, log) = (path.to_path_buf(), log.clone());
            // What the truncation removes is what a failed write left, which
            // that write's reply already reported, so the truncation goes
            // unreported.
            run_blocking(move || open_log(&path, log, synced_offset))
                .await
                .map(|(open, _)| open)
        }
    }
}

/// Waits until the projection folded to the synced offset or its read failed.
/// Where a failure stands, publishes the synced offset again, which makes
/// the projection read once more, and waits for its next publish. Fails
/// with `Read` where the read fails again, and with `Stopped` where the
/// projection is gone.
async fn wait_for_projection(
    synced_offset: &watch::Sender<u64>,
    projection_status: &mut watch::Receiver<ProjectionStatus>,
) -> Result<(), AppendError> {
    let target = *synced_offset.borrow();
    let reached = projection_status
        .wait_for(|f| f.reached(target))
        .await
        .map_err(|_| AppendError::Stopped)?
        .clone();
    if reached.error.is_none() {
        return Ok(());
    }
    // The projection reads only when the synced offset is published, so
    // the publish of the same offset is the one way to make it try again.
    // One more read tells a failure that passed from one that stands, and
    // the caller learns of a standing one at once.
    synced_offset.send_replace(target);
    // `wait_for` marked the failure as seen, so `changed` waits for the
    // publish of that read.
    projection_status
        .changed()
        .await
        .map_err(|_| AppendError::Stopped)?;
    // A read with no failure went to the end of the file, which is the
    // synced offset, so it reached `target`.
    match &projection_status.borrow_and_update().error {
        None => Ok(()),
        Some(e) => Err(AppendError::Read(e.clone())),
    }
}

/// Runs `write` on the open log `open` of `log` at `path`. Where the write
/// fails, truncates the log to `synced_offset`, the last synced one, and
/// returns the writer's log for the next message with the write's error. That
/// log is open again, or it is `TruncatePending` where the truncation or the
/// open after it failed too.
fn write_or_truncate<L: Folds>(
    write: WriteFn<L>,
    open: OpenLog<L>,
    path: &Path,
    log: L,
    synced_offset: u64,
) -> Result<(OpenLog<L>, RecordedEvent), Failed<L>> {
    write(open).map_err(|e| match open_log(path, log, synced_offset) {
        Ok((open, _)) => Box::new((WriterLog::Open(open), e)),
        // The writer replies with the write's error, and its next message
        // tries the truncation again and reports where it fails.
        Err(_) => Box::new((WriterLog::TruncatePending, e)),
    })
}

/// Serves one append message `m` on the log `log` at `path`, whose
/// writer's log is `file`, and returns the writer's log for the next
/// message.
async fn serve_append<L: Folds>(
    path: &Path,
    log: &L,
    file: WriterLog<L>,
    m: AppendMessage<L>,
    channels: &mut WriterChannels<L>,
) -> WriterLog<L> {
    // We open a log that is not open, let the projection catch up, write
    // and publish, so the projection reads only what is on the disk (ADR-5).
    // Each reply's send drops its result: a closed oneshot means the caller
    // left, and the message has done its work all the same.
    //
    // 1. Where the log is not open, we ensure that it is.
    // 2. We wait for the projection to fold what is synced. It reads to the
    //    end of the file, so no write may run while it reads.
    // 3. We write and sync in one blocking call, and where that fails,
    //    truncate the log to the synced offset in the same call, before any
    //    reply. After a failed sync only that offset is known to be on the
    //    disk. The truncation goes unreported, because it removes only what
    //    the failed write left, and the caller gets that write's error.
    // 4. We publish the new end, so that the projection reads the line,
    //    and reply the event and that end.

    // 1. ensure the log is open
    // The offset is copied in a statement of its own, because the borrow of
    // a watch channel must not live across an await.
    let synced_offset = *channels.synced_offset.borrow();
    let open = match ensure_open(path, log, file, synced_offset).await {
        Ok(open) => open,
        Err(e) => {
            m.reply.send(Err(AppendError::Append(e))).ok();
            return WriterLog::TruncatePending;
        }
    };

    // 2. wait for the projection
    if let Err(e) =
        wait_for_projection(&channels.synced_offset, &mut channels.projection_status).await
    {
        m.reply.send(Err(e)).ok();
        return WriterLog::Open(open);
    }

    // 3. write and sync, or truncate
    let (path, log) = (path.to_path_buf(), log.clone());
    let written =
        run_blocking(move || write_or_truncate(m.write, open, &path, log, synced_offset)).await;
    let (open, recorded) = match written {
        Ok(done) => done,
        Err(failed) => {
            let (file, e) = *failed;
            m.reply.send(Err(AppendError::Append(e))).ok();
            return file;
        }
    };

    // 4. publish and reply
    let end = open.end();
    channels.synced_offset.send_replace(end);
    m.reply.send(Ok((recorded, end))).ok();
    WriterLog::Open(open)
}

/// Runs the writer task of the log `log` at `path`, which begins with the
/// open log `open`. It handles the messages of its mailbox one at a time
/// until the mailbox is closed and empty. Where a truncation is still
/// pending then, it tries it once more. It then drops its log and its
/// channels, and ends with the warning of a truncation that failed again,
/// or with none.
pub async fn run_writer<L: Folds>(
    path: PathBuf,
    log: L,
    open: OpenLog<L>,
    mut channels: WriterChannels<L>,
) -> Option<TruncateFailed> {
    let mut file = WriterLog::Open(open);
    while let Some(m) = channels.appends.recv().await {
        file = serve_append(&path, &log, file, m, &mut channels).await;
    }
    // A stop must not leave a line after the synced offset without a word,
    // so a truncation that is still pending is tried once more, and a
    // failure is the writer's warning. An open log has none pending and
    // gives no warning.
    let synced_offset = *channels.synced_offset.borrow();
    ensure_open(&path, &log, file, synced_offset)
        .await
        .err()
        .map(|error| TruncateFailed {
            path,
            synced_offset,
            error,
        })
}
