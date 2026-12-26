//! The log of events: one line per event in `events.jsonl`, the read of
//! the whole lines after an offset, the open of a log for writes, which
//! truncates the log at the offset it is given, and the append of an event,
//! which writes the event's files before its line. A load reads a log into
//! its state, at the server's start. At a load, the
//! offset that the open is given ends the last line that was read, so the
//! open truncates an unfinished end, which a crash in the middle of a write
//! leaves after the last line feed. After a failed write, the log's writer
//! task in the server opens it at the offset that was last synced, so the
//! open may truncate a whole line whose sync failed. The
//! read names a line that it cannot read, and a file that an event names
//! and that is gone.
//!
//! Only the server writes a log, one server at a time (ADR-7), and in the
//! server only the writer task of a log appends to it and truncates it, one
//! message at a time, so neither takes a lock (ADR-17).

use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::event::{
    AgentSession, Cause, EventId, FilePath, FileRef, Kind, LineError, Log, Meta, RecordedEvent,
    RootLog, RootLogKind, Sha256Hex, WorkUnitLog, WorkUnitLogKind,
};
#[cfg(unix)]
use crate::folders::sync_folder;
use crate::folders::{FoldersError, ResolvedPath, folder_of, make_folder, read_from, write_atomic};

#[cfg(test)]
mod tests;

/// The version of this katai, which each line that it writes names under
/// `meta` and the server's record names. Cargo sets it from the crate's
/// manifest.
pub(crate) const KATAI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// What failed while katai read or wrote a log.
#[derive(Debug)]
pub enum LogError {
    /// The folders code failed. It could not read the log, or it could
    /// not make a folder or a file of an event.
    Folders(FoldersError),
    /// A line that ends with its line feed cannot be read. `line` counts
    /// from 1. The read leaves the file as it was, so that whoever repairs
    /// it sees what the crash or the edit left.
    UnreadableLine {
        path: PathBuf,
        line: usize,
        source: LineError,
    },
    /// The log's file could not be opened or made, or a log without an
    /// event or its folder could not be synced.
    NotOpened { path: PathBuf, source: io::Error },
    /// The log's file could not be truncated at the offset.
    NotTruncated { path: PathBuf, source: io::Error },
    /// The event could not be written as a line. No kind of `Event`
    /// reaches this, because each is a struct of texts, numbers and
    /// options, all of which JSON writes. A kind that is added with a
    /// value that JSON cannot write, such as a map whose keys are no
    /// text, does.
    NotEncoded {
        path: PathBuf,
        kind: &'static str,
        source: serde_json::Error,
    },
    /// An event brings a file, and its path already holds a file, a folder
    /// or a link.
    FileExists { path: PathBuf },
    /// The line could not be appended or synced. The log may hold a part
    /// of it, or the whole line where only the sync failed. The log's
    /// writer then truncates the log to the offset that was last synced, in
    /// the same blocking call, and the line is gone (ADR-5). Where that
    /// truncation fails, the writer tries it again at its next message, and
    /// once more at the stop of the server, whose warning names the log
    /// where it still fails. A program that ends before then leaves the
    /// line, and the next start reads it as an event, although its caller
    /// was told that the append failed.
    NotAppended {
        path: PathBuf,
        id: EventId,
        source: io::Error,
    },
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folders(e) => write!(f, "{e}"),
            Self::UnreadableLine { path, line, source } => write!(
                f,
                "{}, line {line}: cannot read the line as an event: {source}",
                path.display()
            ),
            Self::NotOpened { path, source } => {
                write!(f, "cannot open the log {}: {source}", path.display())
            }
            Self::NotTruncated { path, source } => write!(
                f,
                "cannot truncate the log {} after its last whole line: {source}",
                path.display()
            ),
            Self::NotEncoded { path, kind, source } => write!(
                f,
                "cannot write an event of the kind `{kind}` as a line of the log {}: {source}",
                path.display()
            ),
            Self::FileExists { path } => write!(
                f,
                "an event brings the file {}, and its path already holds a file, a folder or a link",
                path.display()
            ),
            Self::NotAppended { path, source, .. } => write!(
                f,
                "cannot append an event to the log {}: {source}",
                path.display()
            ),
        }
    }
}

impl Error for LogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Folders(e) => Some(e),
            Self::UnreadableLine { source, .. } => Some(source),
            Self::NotOpened { source, .. }
            | Self::NotTruncated { source, .. }
            | Self::NotAppended { source, .. } => Some(source),
            Self::NotEncoded { source, .. } => Some(source),
            Self::FileExists { .. } => None,
        }
    }
}

/// A log that takes events. `L` is `RootLog` or `WorkUnitLog` and decides
/// which kinds `append` takes. Only `open_log` makes one, and `append`
/// gives it back only after a line that is on the disk, so a log whose
/// write failed takes no event until it was opened again at the end of its
/// last synced line, which truncates the log there (ADR-5).
#[derive(Debug)]
pub struct OpenLog<L> {
    path: PathBuf,
    file: File,
    /// Which log this is, with the unit that each of its lines names.
    log: L,
    /// The offset after the last line, which is on the disk.
    end: u64,
}

/// What an open truncated off the end of a log: the offset that the log
/// now ends at, in bytes from the start, and how many bytes followed it.
/// At a load it is an end without a line feed. After a failed write it may
/// hold a whole line.
#[derive(Debug, PartialEq, Eq)]
pub struct Truncation {
    pub offset: u64,
    pub length: u64,
}

/// A file that an event names and that is not in the folder of the log.
#[derive(Debug, PartialEq, Eq)]
pub struct MissingFile {
    pub event_id: EventId,
    pub path: FilePath,
}

/// What a read of a log found after an offset: the events of its whole
/// lines in the order of the lines, the offset after the last of them,
/// how many lines lie before that offset, and each file that an event
/// names and that is gone.
#[derive(Debug)]
pub struct ReadLines {
    pub events: Vec<RecordedEvent>,
    /// The offset in bytes from the start of the file, after the line feed
    /// of the last whole line that was read, or the offset that the read
    /// started at where it read none.
    pub offset: u64,
    /// The number of whole lines before `offset`, the lines before the read
    /// included.
    pub line_count: usize,
    pub missing: Vec<MissingFile>,
}

/// A file that an event names, as the caller gives it to the append.
#[derive(Debug)]
pub enum EventFile {
    /// A file that the event brings: where it goes below the folder of the
    /// log, and its bytes, which the log writes.
    New { path: FilePath, bytes: Vec<u8> },
    /// A file that an earlier event brought. The append neither writes it
    /// nor looks whether it is still there, because only a deletion by hand
    /// removes it, and the next read of the whole log reports it as missing.
    Existing(FileRef),
}

/// What the caller knows of an event beside its kind: when it happened,
/// which session caused it, where one did, the folder that the session
/// worked in, where one is known, and the event's cause, where it follows
/// another event. The log adds the unit and katai's version.
#[derive(Clone, Debug)]
pub struct Origin {
    pub at: Timestamp,
    pub agent: Option<AgentSession>,
    pub folder: Option<ResolvedPath>,
    pub cause: Option<Cause>,
}

/// Splits the bytes of a log into the lines that end with a line feed and
/// the end that does not, which is empty for a log that was written whole.
fn split_at_last_line_feed(bytes: &[u8]) -> (&[u8], &[u8]) {
    // The last line feed ends the last whole line. A line of whole JSON
    // without its line feed counts as unfinished, because the server
    // answers only after the line feed is on the disk (ADR-5).
    let whole = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |last| last + 1);
    bytes.split_at(whole)
}

/// Reads each whole line of the log `log` as an event, and checks each
/// line's unit and kind against `log`. Fails with the number of the first
/// line that cannot be read, counted from 1, and why.
fn read_lines<L: Log>(whole: &[u8], log: &L) -> Result<Vec<RecordedEvent>, (usize, LineError)> {
    // An empty line between two events is a line that cannot be read, as
    // any other text that is no event.
    whole
        .split_inclusive(|b| *b == b'\n')
        .enumerate()
        .map(|(i, line)| RecordedEvent::from_line(line, log).map_err(|e| (i + 1, e)))
        .collect()
}

/// Lists each file that an event names and that is not below `folder`.
fn missing_files(folder: &Path, events: &[RecordedEvent]) -> Vec<MissingFile> {
    events
        .iter()
        .flat_map(|r| r.files.iter().map(move |f| (r.id, &f.path)))
        // A file that the disk refuses to look at counts as not there,
        // because whoever needs it cannot read it either, and the event
        // still stands.
        .filter(|(_, path)| !path.below(folder).is_file())
        .map(|(event_id, path)| MissingFile {
            event_id,
            path: path.clone(),
        })
        .collect()
}

/// Reads the whole lines of the log `log` at `path` after the byte
/// `offset`, which ends a whole line or is 0, where `lines_before` lines
/// lie before it. A log that is not there has no lines. It writes nothing.
/// Fails with `Folders` where the file cannot be read, and with
/// `UnreadableLine`, whose line counts from the start of the file, where a
/// whole line cannot be read.
pub fn read_after<L: Log>(
    path: &Path,
    log: &L,
    offset: u64,
    lines_before: usize,
) -> Result<ReadLines, LogError> {
    // We read the bytes after the offset and take only the lines that a
    // line feed ends.
    //
    // 1. We read the file from the offset to its end. The read takes no lock
    //    and never meets a truncation. In the server the log's writer task
    //    truncates only bytes that the projection task has not read, and
    //    only once that task has applied every synced line and runs no read
    //    (ADR-17).
    // 2. We split off the end without a line feed and read each whole
    //    line. An end without a line feed is a write in progress or what a
    //    crash left, so the read stops before it, and the next read takes
    //    it once its line feed is there.
    // 3. We name each file that an event of these lines names and that is
    //    gone. The events stand without it.

    // 1. read from the offset
    let found = read_from(path, offset).map_err(LogError::Folders)?;
    let bytes = found.as_deref().unwrap_or_default();

    // 2. split and read the whole lines
    let (whole, _) = split_at_last_line_feed(bytes);
    // `read_lines` counts the lines from 1 within `whole`, and the lines
    // before the offset come before them.
    let events = read_lines(whole, log).map_err(|(line, source)| LogError::UnreadableLine {
        path: path.to_path_buf(),
        line: lines_before + line,
        source,
    })?;

    // 3. name the missing files
    let missing = missing_files(folder_of(path), &events);
    Ok(ReadLines {
        offset: offset + whole.len() as u64,
        line_count: lines_before + events.len(),
        events,
        missing,
    })
}

/// Truncates the log at `path` to `length` bytes and has the system write
/// that to the disk. Fails with `NotTruncated`.
fn truncate_file(path: &Path, length: u64) -> Result<(), LogError> {
    let not_truncated = |source| LogError::NotTruncated {
        path: path.to_path_buf(),
        source,
    };
    // The truncation has a handle of its own, opened to write, because
    // `set_len` needs a file that is opened for writing. The handle that
    // the log keeps is opened only to append.
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(not_truncated)?;
    file.set_len(length).map_err(not_truncated)?;
    file.sync_all().map_err(not_truncated)
}

/// Opens the log at `path` to append, and makes it where it is not
/// there. A log that `holds_no_event` is synced with its folder, so that
/// the log survives a crash before its first event. Fails with
/// `NotOpened`.
fn open_to_append(path: &Path, holds_no_event: bool) -> Result<File, LogError> {
    let not_opened = |source| LogError::NotOpened {
        path: path.to_path_buf(),
        source,
    };
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(not_opened)?;
    // A log without an event is synced with its folder at every open,
    // because a server killed right after it made the file never synced the
    // folder. The open before a log's first event synced its folder.
    if holds_no_event {
        file.sync_all().map_err(not_opened)?;
        // On Linux and macOS a new file survives a crash once its folder
        // is synced, and on Windows the file system keeps a new file
        // without such a sync.
        #[cfg(unix)]
        sync_folder(folder_of(path)).map_err(not_opened)?;
    }
    Ok(file)
}

/// Truncates the log at `path` at `offset` and returns the truncation, or
/// `None` where nothing follows the offset or no file is there. Fails with
/// `NotTruncated`.
fn truncate_after(path: &Path, offset: u64) -> Result<Option<Truncation>, LogError> {
    let length = match fs::metadata(path) {
        Ok(m) => m.len(),
        // A file that is not there has nothing to truncate, and the open for
        // writes makes it.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(LogError::NotTruncated {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    // Where nothing follows the offset, the file is not written, so a
    // second start of the server changes no file.
    // Only a file that someone shortened after the read is shorter than
    // the offset, and it has nothing to truncate either.
    if length <= offset {
        return Ok(None);
    }
    truncate_file(path, offset)?;
    Ok(Some(Truncation {
        offset,
        length: length - offset,
    }))
}

/// Opens the log `log` at `path`, whose folder exists, for writes. It
/// truncates the file at `offset`, which is the end of the last whole line
/// that a load read, or the offset that the log's writer last synced. It
/// returns the open log and what it truncated, where it truncated
/// anything. A log that is not there is made. Fails with `NotTruncated` or
/// `NotOpened`.
pub fn open_log<L: Log>(
    path: &Path,
    log: L,
    offset: u64,
) -> Result<(OpenLog<L>, Option<Truncation>), LogError> {
    // We truncate the log at the offset, and then open it to append.
    //
    // 1. We truncate the file at `offset`, which drops the end without a
    //    line feed that a load stopped before, or what a failed write left
    //    after the synced offset. No caller got a success for that event,
    //    so nothing relied on it (ADR-5).
    // 2. We open the file to append, and make it where it was not there.
    //    `claim_work_unit_folder` makes a unit's folder when the unit gets
    //    its number. The open makes no folder, so for a log whose folder
    //    is missing it fails with `NotOpened`.

    // 1. truncate at the offset
    let truncation = truncate_after(path, offset)?;

    // 2. open to append
    // An offset of 0 means that the log keeps no whole line, so it holds no
    // event.
    let file = open_to_append(path, offset == 0)?;
    let open = OpenLog {
        path: path.to_path_buf(),
        file,
        log,
        // Only a file that someone shortened by hand after the read is
        // shorter than the offset, and its end then lies past its length.
        end: offset,
    };
    Ok((open, truncation))
}

/// Writes `bytes` to `file_path` below `folder` and returns how the file's
/// event names it: its path, its size and its digest. The file is synced to
/// the disk, in a folder that `make_folder` makes where it is missing.
/// Fails with `Folders`, and with `FileExists` where the path already holds
/// a file, a folder or a link.
fn write_file(folder: &Path, file_path: FilePath, bytes: &[u8]) -> Result<FileRef, LogError> {
    let path = file_path.below(folder);
    // `write_atomic` makes its temporary file in the folder of the file's
    // path, so `make_folder` makes that folder first.
    make_folder(folder_of(&path)).map_err(LogError::Folders)?;
    // A file is refused where its path holds anything, so that it replaces
    // neither the log nor the file of an earlier event, which never changes.
    // Only the server writes the folders of the files that an event brings,
    // so nothing appears at the path between the look and the write.
    // The look does not follow a link, because the write would replace a
    // link at the path by a file.
    // A look that fails counts as a free path, and the write then says
    // what is wrong there.
    if path.symlink_metadata().is_ok() {
        return Err(LogError::FileExists { path });
    }
    write_atomic(&path, bytes).map_err(LogError::Folders)?;
    // The size and the SHA-256 are taken from the bytes that were written,
    // so the event names the file as the caller gave it.
    Ok(FileRef {
        path: file_path,
        size: bytes.len() as u64,
        sha256: Sha256Hex::of(bytes),
    })
}

/// Appends `line` to the log's file and has the system write the log to
/// the disk. Fails with the system's error of the write or of the sync.
fn append_line(file: &mut File, line: &[u8]) -> io::Result<()> {
    file.write_all(line)?;
    file.sync_all()
}

/// Puts together what a line holds under `meta`: the log's unit, what
/// the caller knows of the session and of the cause, and this katai's
/// version.
fn meta_of<L: Log>(log: &L, o: Origin) -> Meta {
    Meta {
        work_unit: log.work_unit().cloned(),
        agent: o.agent,
        folder: o.folder,
        cause: o.cause,
        katai_version: KATAI_VERSION.to_owned(),
    }
}

impl<L: Log> OpenLog<L> {
    /// Returns the folder that holds the log, which the paths of an
    /// event's files are relative to.
    pub fn folder(&self) -> &Path {
        folder_of(&self.path)
    }

    /// Returns the path of the log's file, by which a caller names the
    /// log in a report.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the offset after the log's last line, which is on the disk.
    pub fn end(&self) -> u64 {
        self.end
    }

    /// Records an event of the kind `k`, which names `files`: writes the new
    /// ones among them, then appends its line, and returns the log and the
    /// event as it was recorded. Fails with `Folders`, `FileExists`, `NotEncoded` or
    /// `NotAppended`, and the log is then gone, so the caller opens it
    /// again.
    fn append_event<K: Kind<Log = L>>(
        mut self,
        k: K,
        o: Origin,
        files: Vec<EventFile>,
    ) -> Result<(Self, RecordedEvent), LogError> {
        // An event is on the disk before the caller learns of it, and its
        // files are there before the event (ADR-5).
        //
        // 1. We write each file that the event brings below the log's
        //    folder. A file that an earlier event brought is there already,
        //    so the event only names it. A crash or a failure after a file
        //    is written leaves a file that no event names. The file stays at
        //    its path, and `FileExists` refuses that path, so a caller that
        //    tries the event again has to choose another path for its file.
        // 2. We make the event's id from the time that the caller passed,
        //    and fill in what the line holds under `meta`.
        // 3. We append the whole line and have the system write the log to
        //    the disk, and only then move the log's end past the line. A
        //    crash in this step leaves a part of the line, which the next
        //    open truncates.
        // 4. We give the log back. An earlier step that fails drops the
        //    log, so no event follows a line that may be half written.

        // 1. write the files
        let folder = self.folder();
        let files = files
            .into_iter()
            .map(|f| match f {
                EventFile::New { path, bytes } => write_file(folder, path, &bytes),
                EventFile::Existing(r) => Ok(r),
            })
            .collect::<Result<Vec<_>, _>>()?;

        // 2. make the id and fill in `meta`
        let at = o.at;
        let r = RecordedEvent {
            id: EventId::at(at),
            at,
            meta: meta_of(&self.log, o),
            files,
            event: k.into(),
        };

        // 3. append and sync
        let line = r.to_line().map_err(|source| LogError::NotEncoded {
            path: self.path.clone(),
            kind: K::NAME,
            source,
        })?;
        append_line(&mut self.file, &line).map_err(|source| LogError::NotAppended {
            path: self.path.clone(),
            id: r.id,
            source,
        })?;
        self.end += line.len() as u64;

        // 4. give the log back
        Ok((self, r))
    }
}

impl OpenLog<RootLog> {
    /// Records an event of the root log, as `append_event`
    /// does. Such an event names no file, because files lie in a unit's
    /// folder. The compiler refuses a kind of a unit's log here.
    pub fn append(self, k: impl RootLogKind, o: Origin) -> Result<(Self, RecordedEvent), LogError> {
        self.append_event(k, o, Vec::new())
    }
}

impl OpenLog<WorkUnitLog> {
    /// Records an event of a unit's log, as `append_event` does. The
    /// compiler refuses a kind of the root log here.
    pub fn append(
        self,
        k: impl WorkUnitLogKind,
        o: Origin,
        files: Vec<EventFile>,
    ) -> Result<(Self, RecordedEvent), LogError> {
        self.append_event(k, o, files)
    }
}
