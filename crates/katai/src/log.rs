//! The log of events: one line per event in `events.jsonl`, the append of
//! an event after its files, and the read of a log. The read cuts an
//! unfinished end, which is what a crash in the middle of a write leaves
//! after the last line feed. It names a line that it cannot read, and a
//! file that an event names and that is gone.
//!
//! Only the server writes a log, one server at a time (ADR-7), so neither
//! the cut of an unfinished end nor an append takes a lock.

use std::error::Error;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::event::{
    Agent, Cause, EventId, FilePath, FileRef, Kind, LineError, Log, Meta, Recorded, RootKind,
    RootLog, Sha256Hex, ThreadKind, ThreadLog,
};
#[cfg(unix)]
use crate::folders::flush_folder;
use crate::folders::{
    FoldersError, ResolvedPath, ThreadKey, folder_of, make_folder, read_whole, root_log_place,
    thread_log_place, write_whole,
};

#[cfg(test)]
mod tests;

/// The version of this katai, which each line that it writes names under
/// `meta`. Cargo sets it from the crate's manifest.
const KATAI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// What failed while katai read or wrote a log.
#[derive(Debug)]
pub enum LogError {
    /// The folders code failed. It could not read the log or a file that
    /// an event names, or it could not make a folder or a file of an
    /// event.
    Folders(FoldersError),
    /// A line that ends with its line feed cannot be read. `line` counts
    /// from 1. The file is as it was found.
    UnreadableLine {
        place: PathBuf,
        line: usize,
        source: LineError,
    },
    /// The log's file could not be opened or made, or a log without an
    /// event could not be synced or its folder flushed.
    NotOpened { place: PathBuf, source: io::Error },
    /// The end without a line feed could not be cut out of the file.
    NotCut { place: PathBuf, source: io::Error },
    /// The event could not be written as a line. No kind of `Event`
    /// reaches this, because each is a struct of texts, numbers and
    /// options, all of which JSON writes. A kind that is added with a
    /// value that JSON cannot write, such as a map whose keys are no
    /// text, does.
    NotEncoded {
        place: PathBuf,
        kind: &'static str,
        source: serde_json::Error,
    },
    /// An event that is about to be appended names a file that should
    /// already lie below the log's folder, and none is there. A file that
    /// goes away after its event is no error. The open of the log lists
    /// it as a `MissingFile`, and its event stands.
    NamedFileNotThere { place: PathBuf },
    /// An event brings a file, and a file already lies at its place.
    PlaceTaken { place: PathBuf },
    /// The line could not be appended or synced. The log may hold a part
    /// of it, which the next open cuts, or the whole line where only the
    /// sync failed, which the next open reads as an event. So the caller
    /// learns what became of the event from the next open, where it finds
    /// the event by `id` or not at all.
    NotAppended {
        place: PathBuf,
        id: EventId,
        source: io::Error,
    },
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folders(e) => write!(f, "{e}"),
            Self::UnreadableLine {
                place,
                line,
                source,
            } => write!(
                f,
                "{}, line {line}: cannot read the line as an event: {source}",
                place.display()
            ),
            Self::NotOpened { place, source } => {
                write!(f, "cannot open the log {}: {source}", place.display())
            }
            Self::NotCut { place, source } => write!(
                f,
                "cannot cut the unfinished end out of the log {}: {source}",
                place.display()
            ),
            Self::NotEncoded {
                place,
                kind,
                source,
            } => write!(
                f,
                "cannot write an event of the kind `{kind}` as a line of the log {}: {source}",
                place.display()
            ),
            Self::NamedFileNotThere { place } => write!(
                f,
                "an event names the file {}, and no file is there",
                place.display()
            ),
            Self::PlaceTaken { place } => write!(
                f,
                "an event brings the file {}, and a file is already there",
                place.display()
            ),
            Self::NotAppended { place, source, .. } => write!(
                f,
                "cannot append an event to the log {}: {source}",
                place.display()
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
            | Self::NotCut { source, .. }
            | Self::NotAppended { source, .. } => Some(source),
            Self::NotEncoded { source, .. } => Some(source),
            Self::NamedFileNotThere { .. } | Self::PlaceTaken { .. } => None,
        }
    }
}

/// A log that takes events. `L` is `RootLog` or `ThreadLog` and decides
/// which kinds `append` takes. Only `open_root_log` and `open_thread_log`
/// make one, and `append` gives it back only after a line that is on the
/// disk, so a log whose write failed takes no event until it is read
/// again (ADR-5).
#[derive(Debug)]
pub struct OpenLog<L> {
    place: PathBuf,
    file: File,
    /// Which log this is, with the thread that each of its lines names.
    log: L,
}

/// The end of a log that had no line feed and was cut out of the file:
/// where it began, in bytes from the start, and how many bytes it had.
#[derive(Debug, PartialEq, Eq)]
pub struct Cut {
    pub offset: u64,
    pub length: u64,
}

/// A file that an event names and that is not in the folder of the log.
#[derive(Debug, PartialEq, Eq)]
pub struct MissingFile {
    pub event_id: EventId,
    pub path: FilePath,
}

/// What the open of a log found: the recorded events in the order of
/// their lines, the end that it cut, the files that are gone, and the log
/// for the next event.
#[derive(Debug)]
pub struct Opened<L> {
    pub recorded: Vec<Recorded>,
    pub cut: Option<Cut>,
    pub missing: Vec<MissingFile>,
    pub log: OpenLog<L>,
}

/// A file that an event names, as the caller gives it.
#[derive(Debug)]
pub enum EventFile {
    /// A file that the event brings: where it goes below the folder of
    /// the log, and its bytes, which the log writes.
    New { path: FilePath, bytes: Vec<u8> },
    /// A file that already lies below the folder of the log, such as a
    /// copy of a document that an earlier command kept there.
    Existing { path: FilePath },
}

/// What the caller knows of an event beside its kind: when it happened,
/// which session caused it, where one did, the folder that the session
/// worked in, where one is known, and the event's cause, where it follows
/// another event. The log adds the thread and katai's version.
#[derive(Debug)]
pub struct Origin {
    pub at: Timestamp,
    pub agent: Option<Agent>,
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

/// Reads each whole line of the log `log` as an event. Fails with the
/// number of the first line that cannot be read, counted from 1, and why.
fn read_lines<L: Log>(whole: &[u8], log: &L) -> Result<Vec<Recorded>, (usize, LineError)> {
    // An empty line between two events is a line that cannot be read, as
    // any other text that is no event.
    whole
        .split_inclusive(|b| *b == b'\n')
        .enumerate()
        .map(|(i, line)| Recorded::from_line(line, log).map_err(|e| (i + 1, e)))
        .collect()
}

/// Lists each file that an event names and that is not below `folder`.
fn missing_files(folder: &Path, events: &[Recorded]) -> Vec<MissingFile> {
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

/// Shortens the log at `place` to `length` bytes and has the system write
/// that to the disk. Fails with `NotCut`.
fn cut_end(place: &Path, length: u64) -> Result<(), LogError> {
    let not_cut = |source| LogError::NotCut {
        place: place.to_path_buf(),
        source,
    };
    // The cut has a handle of its own, opened to write, because `set_len`
    // needs a file that is opened for writing. The handle that the log
    // keeps is opened only to append.
    let file = OpenOptions::new()
        .write(true)
        .open(place)
        .map_err(not_cut)?;
    file.set_len(length).map_err(not_cut)?;
    file.sync_all().map_err(not_cut)
}

/// Opens the log at `place` to append, and makes it where it is not
/// there. A log that `holds_no_event` is synced and its folder flushed,
/// so that the log survives a crash before its first event. Fails with
/// `NotOpened`.
fn open_to_append(place: &Path, holds_no_event: bool) -> Result<File, LogError> {
    let not_opened = |source| LogError::NotOpened {
        place: place.to_path_buf(),
        source,
    };
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(place)
        .map_err(not_opened)?;
    // A log without an event is flushed with its folder at every open, and
    // not only where this call made it, because a server that was killed
    // right after it made the file never flushed the folder. A log with an
    // event had its folder flushed by the open before that event.
    if holds_no_event {
        file.sync_all().map_err(not_opened)?;
        // On Linux and macOS a new file survives a crash once its folder
        // is flushed, and on Windows the file system keeps a new file
        // without such a flush.
        #[cfg(unix)]
        flush_folder(folder_of(place)).map_err(not_opened)?;
    }
    Ok(file)
}

/// Opens the log `log` at `place`, whose folder exists: reads its events,
/// cuts an end that has no line feed out of the file, and returns the log
/// for the next event. A log that is not there is made and has no events.
///
/// Fails with `UnreadableLine` where a whole line cannot be read, and then
/// leaves the file as it found it. Fails with `Folders`, `NotCut` or
/// `NotOpened` where the disk fails.
fn open_log<L: Log>(place: &Path, log: L) -> Result<Opened<L>, LogError> {
    // We read the log whole, and change the file only once every whole
    // line is read.
    //
    // 1. We read the file. A log that is not there has no bytes.
    // 2. We split off the end without a line feed and read each whole line.
    //    A line that cannot be read ends the call here, before any write,
    //    so that whoever repairs the log finds what the crash left.
    // 3. We cut the unfinished end out of the file. The server never
    //    answered for that event, so nothing relied on it (ADR-5).
    // 4. We open the file to append, and make it where it was not there.
    // 5. We name each file that an event names and that is gone. The
    //    events stand without it.

    // 1. read the file
    let found = read_whole(place).map_err(LogError::Folders)?;
    let bytes = found.as_deref().unwrap_or_default();

    // 2. split and read the lines
    let (whole, rest) = split_at_last_line_feed(bytes);
    let recorded = read_lines(whole, &log).map_err(|(line, source)| LogError::UnreadableLine {
        place: place.to_path_buf(),
        line,
        source,
    })?;

    // 3. cut the unfinished end
    let cut = Cut {
        offset: whole.len() as u64,
        length: rest.len() as u64,
    };
    // A log that ends with a line feed is not written at all, so the open
    // of a log that was written whole changes no file, as at a second
    // start of the server.
    let cut = if cut.length == 0 {
        None
    } else {
        // The cut begins where the whole lines end, so its offset is the
        // length that the file keeps.
        cut_end(place, cut.offset)?;
        Some(cut)
    };

    // 4. open to append
    let file = open_to_append(place, whole.is_empty())?;

    // 5. name the missing files
    let missing = missing_files(folder_of(place), &recorded);
    Ok(Opened {
        recorded,
        cut,
        missing,
        log: OpenLog {
            place: place.to_path_buf(),
            file,
            log,
        },
    })
}

/// Opens the log that has no thread, `events.jsonl` in the data folder, as
/// `open_log` does, and makes the data folder first where it is missing.
/// The log is then a `RootLog` by its type.
pub fn open_root_log(data_folder: &Path) -> Result<Opened<RootLog>, LogError> {
    // The first start of a user finds no data folder, and the log is the
    // first file in it.
    make_folder(data_folder).map_err(LogError::Folders)?;
    open_log(&root_log_place(data_folder), RootLog)
}

/// Opens the log of the thread `t`, in the thread's folder below the data
/// folder, as `open_log` does. The folder exists, because
/// `claim_thread_folder` made it when the thread got its number, so this
/// makes none. Each line of the log names `t`.
pub fn open_thread_log(data_folder: &Path, t: &ThreadKey) -> Result<Opened<ThreadLog>, LogError> {
    open_log(&thread_log_place(data_folder, t), ThreadLog(t.clone()))
}

/// Names the file at `path` by its bytes: their length and their digest.
fn file_ref_of(path: FilePath, bytes: &[u8]) -> FileRef {
    FileRef {
        path,
        size: bytes.len() as u64,
        sha256: Sha256Hex::of(bytes),
    }
}

/// Returns how an event names the file `f` below `folder`: its path, its
/// size and its digest. A new file is written first and synced to the
/// disk, in a folder that `make_folder` makes where it is missing. A file
/// that is already there is read. Fails with `Folders`, with `PlaceTaken`
/// where a file already lies at a new file's place, and with
/// `NamedFileNotThere` where a file that should be there is not.
fn write_or_read_file(folder: &Path, f: EventFile) -> Result<FileRef, LogError> {
    match f {
        EventFile::Existing { path } => {
            let place = path.below(folder);
            // A folder at the place is no file, as for the open of a log,
            // which names such a file as missing. A link to a file counts
            // as the file, because the read follows it.
            if !place.is_file() {
                return Err(LogError::NamedFileNotThere { place });
            }
            // Its size and digest are taken from its bytes as they lie on
            // the disk at this moment. A file that the read no longer
            // finds is not there either.
            let bytes = read_whole(&place)
                .map_err(LogError::Folders)?
                .ok_or(LogError::NamedFileNotThere { place })?;
            Ok(file_ref_of(path, &bytes))
        }
        EventFile::New { path, bytes } => {
            let place = path.below(folder);
            // `write_whole` makes its temporary file in the place's folder,
            // so `make_folder` makes that folder first.
            make_folder(folder_of(&place)).map_err(LogError::Folders)?;
            // A new file is refused where its place is taken, so that it
            // replaces neither the log itself nor the file of an earlier
            // event, which never changes. Only the server writes a
            // thread's folder, so nothing takes the place between the look
            // and the write.
            // The look does not follow a link, because the write would
            // replace a link at the place by a file.
            // A look that fails counts as a free place, and the write then
            // says what is wrong there.
            if place.symlink_metadata().is_ok() {
                return Err(LogError::PlaceTaken { place });
            }
            write_whole(&place, &bytes).map_err(LogError::Folders)?;
            // The size and the SHA-256 are taken from the bytes that were
            // written, so the event names the file as the caller gave it.
            Ok(file_ref_of(path, &bytes))
        }
    }
}

/// Appends `line` to the log's file and has the system write the log to
/// the disk. Fails with the system's error of the write or of the sync.
fn append_line(file: &mut File, line: &[u8]) -> io::Result<()> {
    file.write_all(line)?;
    file.sync_all()
}

/// Puts together what a line holds under `meta`: the log's thread, what
/// the caller knows of the session and of the cause, and this katai's
/// version.
fn meta_of<L: Log>(log: &L, o: Origin) -> Meta {
    Meta {
        thread: log.thread().cloned(),
        agent: o.agent,
        folder: o.folder,
        cause: o.cause,
        katai: KATAI_VERSION.to_owned(),
    }
}

impl<L: Log> OpenLog<L> {
    /// Returns the folder that holds the log, which the paths of an
    /// event's files are relative to.
    pub fn folder(&self) -> &Path {
        folder_of(&self.place)
    }

    /// Returns the place of the log's file, which names the log in what a
    /// caller reports of it.
    pub fn place(&self) -> &Path {
        &self.place
    }

    /// Records an event of the kind `k`: writes the files that it brings,
    /// reads the files that it names as already there, then appends its
    /// line, and returns the log and the event as it was recorded.
    /// Fails with `Folders`, `PlaceTaken`, `NamedFileNotThere`,
    /// `NotEncoded` or `NotAppended`, and the log is then gone, so the
    /// caller opens it again.
    fn append_event<K: Kind<Log = L>>(
        mut self,
        k: K,
        o: Origin,
        files: Vec<EventFile>,
    ) -> Result<(Self, Recorded), LogError> {
        // An event is on the disk before the caller learns of it, and its
        // files are there before the event (ADR-5).
        //
        // 1. We write each file that the event brings below the log's
        //    folder, and read each file that it names as already there. A
        //    crash or a failure after a file is written leaves a file that
        //    no event names. Its place stays taken, so a caller that tries
        //    the event again names that file as already there, or picks
        //    another path.
        // 2. We make the event's id from the time that the caller passed,
        //    and fill in what the line holds under `meta`.
        // 3. We append the whole line and have the system write the log to
        //    the disk. A crash in this step leaves a part of the line,
        //    which the next open cuts.
        // 4. We give the log back. An earlier step that fails drops the
        //    log, so no event follows a line that may be half written.

        // 1. write or read each file
        let folder = self.folder();
        let files = files
            .into_iter()
            .map(|f| write_or_read_file(folder, f))
            .collect::<Result<Vec<_>, _>>()?;

        // 2. make the id and fill in `meta`
        let at = o.at;
        let r = Recorded {
            id: EventId::at(at),
            at,
            meta: meta_of(&self.log, o),
            files,
            event: k.into(),
        };

        // 3. append and sync
        let line = r.to_line().map_err(|source| LogError::NotEncoded {
            place: self.place.clone(),
            kind: K::NAME,
            source,
        })?;
        append_line(&mut self.file, &line).map_err(|source| LogError::NotAppended {
            place: self.place.clone(),
            id: r.id,
            source,
        })?;

        // 4. give the log back
        Ok((self, r))
    }
}

impl OpenLog<RootLog> {
    /// Records an event of the log without a thread, as `append_event`
    /// does. Such an event names no file, because files lie in a thread's
    /// folder. The compiler refuses a kind of a thread's log here.
    pub fn append(self, k: impl RootKind, o: Origin) -> Result<(Self, Recorded), LogError> {
        self.append_event(k, o, Vec::new())
    }
}

impl OpenLog<ThreadLog> {
    /// Records an event of a thread's log, as `append_event` does. The
    /// compiler refuses a kind of the log without a thread here.
    pub fn append(
        self,
        k: impl ThreadKind,
        o: Origin,
        files: Vec<EventFile>,
    ) -> Result<(Self, Recorded), LogError> {
        self.append_event(k, o, files)
    }
}
