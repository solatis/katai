//! The writer task of one log, which owns the log's open file, and the
//! load of a new thread's log that it runs (ADR-17).

use std::path::{Path, PathBuf};

use tokio::sync::{oneshot, watch};

use super::messages::{
    AppendError, AppendMessage, LogWarning, ProjectionStatus, TaskWarnings, Write, WriteFn,
    WriterChannels, query, run_blocking,
};
use crate::event::Recorded;
use crate::folders::ThreadKey;
use crate::log::{LogError, OpenLog, open_log};
use crate::state::{Folds, LoadedLog, LogTruncation, MissingFileOf, Projection};

/// What a load of a new thread gave: the log, and what to report.
pub struct Loaded<L: Folds> {
    pub log: LoadedLog<L>,
    pub truncation: Option<LogTruncation>,
    pub missing: Vec<MissingFileOf>,
}

/// A load that could not read, truncate or open the log: the error, and
/// the missing files of a read that succeeded.
pub struct LoadError {
    pub error: LogError,
    pub missing: Vec<MissingFileOf>,
}

/// The loader of a new thread's log, which the writer runs at its first
/// message: it gives the log loaded and open, with what it truncated and
/// found missing, or the error that damaged it, with what it found missing.
/// The loader comes boxed from the running logs, so the writer stays generic
/// over its log and needs no data folder and no key.
pub type Loader<L> = Box<dyn FnOnce() -> Result<Loaded<L>, LoadError> + Send>;

/// The log of a writer: open, unloaded with its loader and the handover to
/// its projection task, with a truncation pending after one that failed, or
/// damaged by a load that could not read the log.
pub enum WriterLog<L: Folds> {
    Open(OpenLog<L>),
    Unloaded {
        load: Loader<L>,
        handover: oneshot::Sender<(Projection<L>, L::State)>,
    },
    TruncatePending,
    Damaged,
}

/// Returns the thread of the log `log`, which a load or its error names.
fn thread_of<L: Folds>(log: &L) -> ThreadKey {
    // Only a thread's log starts its tasks with a load, and only a load
    // damages a log, so the root log never reaches this.
    log.thread()
        .cloned()
        .expect("only a thread's log is loaded or damaged")
}

/// A step of the writer that failed with the error `E`, with the writer's
/// log that the next message starts from. It is boxed, because the two
/// together are large enough for clippy's `result_large_err` to refuse them
/// as an error where the system's errors are large, as on Windows.
type Failed<L, E> = Box<(WriterLog<L>, E)>;

/// Ensures that the writer's log `file`, of the log `log` at `place`, is
/// open, and returns the open log.
///
/// - `Open`: returns the open log as it is.
/// - `Unloaded`: runs the loader, publishes the offset that it reached on
///   `synced`, hands the projection and its state over, waits on `folded`
///   until the projection holds them, and keeps the truncation and the
///   missing files in `warnings`.
/// - `TruncatePending`: truncates the log at the synced offset and opens
///   it.
/// - `Damaged`: fails with `ThreadDamaged`.
///
/// Fails with `ThreadDamaged` where the load failed too, and keeps that
/// load's error and missing files in `warnings`, and with `Append` where the
/// truncation failed. A failure comes with the writer's log that the next
/// message starts from.
async fn ensure_open<L: Folds>(
    place: &Path,
    log: &L,
    file: WriterLog<L>,
    synced: &watch::Sender<u64>,
    folded: &mut watch::Receiver<ProjectionStatus>,
    warnings: &mut Vec<LogWarning>,
) -> Result<OpenLog<L>, Failed<L, AppendError>> {
    match file {
        WriterLog::Open(open) => Ok(open),
        WriterLog::Damaged => Err(Box::new((
            WriterLog::Damaged,
            AppendError::ThreadDamaged {
                thread: thread_of(log),
            },
        ))),
        WriterLog::TruncatePending => {
            let (place, log, at) = (place.to_path_buf(), log.clone(), *synced.borrow());
            // What the truncation removes is what a failed write left, which
            // that write's reply already reported, so the truncation goes
            // unreported.
            match run_blocking(move || open_log(&place, log, at)).await {
                Ok((open, _)) => Ok(open),
                Err(e) => Err(Box::new((
                    WriterLog::TruncatePending,
                    AppendError::Append(e),
                ))),
            }
        }
        WriterLog::Unloaded { load, handover } => match run_blocking(load).await {
            Ok(Loaded {
                log: l,
                truncation,
                missing,
            }) => {
                warnings.extend(truncation.map(LogWarning::TruncatedAtLoad));
                warnings.extend(missing.into_iter().map(LogWarning::MissingAtLoad));
                let open = l.open;
                // The offset that the load reached is published before the
                // handover, and the projection takes it as seen with the
                // handover, so the projection reads nothing more until the
                // next write is synced.
                synced.send_replace(open.end());
                // Only a panic ends the projection before the writer, and a
                // panic stops the server. The write may then still go ahead,
                // and its caller's wait for the projection fails with
                // `Stopped`, so the dropped send and the failed wait need no
                // word here.
                handover.send((l.projection, l.state)).ok();
                // The projection publishes once it holds what was handed
                // over, and it publishes nothing before, so this change is
                // that publish. Only then may the writer write. A fold that
                // ran while a line is written could read the whole line
                // before its sync failed and the writer truncated it, and
                // the state would then hold an event that the disk lost.
                folded.changed().await.ok();
                Ok(open)
            }
            // A load that cannot read, truncate or open the log damages the
            // thread, as the start does (ADR-5). The dropped handover ends
            // the projection.
            Err(LoadError { error, missing }) => {
                let thread = thread_of(log);
                warnings.extend(missing.into_iter().map(LogWarning::MissingAtLoad));
                warnings.push(LogWarning::DamagedAtLoad {
                    thread: thread.clone(),
                    error,
                });
                Err(Box::new((
                    WriterLog::Damaged,
                    AppendError::ThreadDamaged { thread },
                )))
            }
        },
    }
}

/// Waits until the projection's status reached the synced offset.
/// Where a failure stands, publishes the synced offset again, which makes
/// the projection read once more, and waits for its next publish. Fails
/// with `Read` where the read fails again, and with `Stopped` where the
/// projection is gone.
async fn wait_for_projection(
    synced: &watch::Sender<u64>,
    folded: &mut watch::Receiver<ProjectionStatus>,
) -> Result<(), AppendError> {
    let target = *synced.borrow();
    let reached = folded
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
    synced.send_replace(target);
    // `wait_for` marked the failure as seen, so `changed` waits for the
    // publish of that read.
    folded.changed().await.map_err(|_| AppendError::Stopped)?;
    // A read with no failure went to the end of the file, which is the
    // synced offset, so it reached `target`.
    match &folded.borrow_and_update().error {
        None => Ok(()),
        Some(e) => Err(AppendError::Read(e.clone())),
    }
}

/// Runs `write` on the open log `open` of `log` at `place`. Where the write
/// fails, truncates the log to `synced`, the offset that was last synced,
/// and returns the writer's log for the next message with the write's
/// error: the log open again, or `TruncatePending` where the truncation
/// failed too.
fn write_or_truncate<L: Folds>(
    write: WriteFn<L>,
    open: OpenLog<L>,
    place: &Path,
    log: L,
    synced: u64,
) -> Result<(OpenLog<L>, Recorded), Failed<L, LogError>> {
    write(open).map_err(|e| match open_log(place, log, synced) {
        Ok((open, _)) => Box::new((WriterLog::Open(open), e)),
        // The writer replies with the write's error, and its next message
        // tries the truncation again and reports where it fails.
        Err(_) => Box::new((WriterLog::TruncatePending, e)),
    })
}

/// Serves one append message `m` on the log `log` at `place`, whose
/// writer's log is `file`, and returns the writer's log for the next
/// message.
async fn serve_append<L: Folds>(
    place: &Path,
    log: &L,
    file: WriterLog<L>,
    m: AppendMessage<L>,
    channels: &mut WriterChannels<L>,
    warnings: &mut Vec<LogWarning>,
) -> WriterLog<L> {
    // We open a log that is not open, let the projection catch up, check,
    // write and publish, so the projection reads only what is on the disk
    // (ADR-5). Each reply's send drops its result: a closed oneshot means
    // the caller left, and the message has done its work all the same.
    //
    // 1. Where the log is not open, we ensure that it is. A failure replies
    //    its error and keeps the writer's log that `ensure_open` gives
    //    back.
    // 2. We wait for the projection to fold what is synced, so a check
    //    reads a state that holds every event of the log. A failure replies
    //    and keeps the open log, and the message writes nothing.
    // 3. We make the write of the open log: an unchecked write as it is, a
    //    checked one from the answer to its query. A projection that is
    //    gone replies `Stopped`, and the message writes nothing.
    // 4. We write and sync in one blocking call, and where that fails,
    //    truncate the log to the synced offset in the same call, before any
    //    reply. After a failed sync only that offset is known to be on the
    //    disk. A failure replies `Append`, which already tells the caller,
    //    so what the truncation removed goes unreported, and a write that
    //    succeeds replies its event alone.
    // 5. We publish the new end, so that the projection reads the line,
    //    and reply.

    // 1. ensure the log is open
    let open = match ensure_open(
        place,
        log,
        file,
        &channels.synced,
        &mut channels.folded,
        warnings,
    )
    .await
    {
        Ok(open) => open,
        Err(failed) => {
            let (file, e) = *failed;
            m.reply.send(Err(e)).ok();
            return file;
        }
    };

    // 2. wait for the projection
    if let Err(e) = wait_for_projection(&channels.synced, &mut channels.folded).await {
        m.reply.send(Err(e)).ok();
        return WriterLog::Open(open);
    }

    // 3. make the write of the open log
    let write: WriteFn<L> = match m.write {
        Write::Unchecked(w) => w,
        Write::Checked { query: q, write } => match query(&channels.queries, q).await {
            Ok(a) => Box::new(move |o| write(a, o)),
            Err(e) => {
                m.reply.send(Err(e)).ok();
                return WriterLog::Open(open);
            }
        },
    };

    // 4. write and sync, or truncate
    // The open log's end is the synced offset, because the writer
    // publishes each end that it reaches.
    let (place, log, synced) = (place.to_path_buf(), log.clone(), open.end());
    let written = run_blocking(move || write_or_truncate(write, open, &place, log, synced)).await;
    let (open, recorded) = match written {
        Ok(done) => done,
        Err(failed) => {
            let (file, e) = *failed;
            m.reply.send(Err(AppendError::Append(e))).ok();
            return file;
        }
    };

    // 5. publish and reply
    let end = open.end();
    channels.synced.send_replace(end);
    m.reply.send(Ok((recorded, end))).ok();
    WriterLog::Open(open)
}

/// Runs the writer task of one log at `place`. It handles the messages of
/// its mailbox one at a time until the mailbox is closed and empty. Where a
/// truncation is still pending then, it tries it once more. It then drops
/// its log and its channels, and ends with the warnings it keeps.
pub async fn run_writer<L: Folds>(
    place: PathBuf,
    log: L,
    file: WriterLog<L>,
    mut channels: WriterChannels<L>,
) -> TaskWarnings {
    let mut warnings = Vec::new();
    let mut file = file;
    while let Some(m) = channels.appends.recv().await {
        file = serve_append(&place, &log, file, m, &mut channels, &mut warnings).await;
    }
    // A stop must not leave a line after the synced offset without a word,
    // so a truncation that is still pending is tried once more, and a
    // failure is kept for the warnings of the stop.
    if let WriterLog::TruncatePending = file {
        let synced = *channels.synced.borrow();
        let (at, l) = (place.clone(), log.clone());
        if let Err(error) = run_blocking(move || open_log(&at, l, synced)).await {
            warnings.push(LogWarning::TruncateFailed {
                place,
                synced,
                error,
            });
        }
    }
    TaskWarnings(warnings)
}
