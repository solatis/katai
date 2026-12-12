//! The log of events: one line per event in `events.jsonl`, and the read
//! that cuts an unfinished end, names a line it cannot read and names a
//! file that an event names and that is gone.
//!
//! Only the server writes a log, one server at a time (ADR-7), so the cut
//! of an unfinished end takes no lock.

use std::error::Error;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use crate::event::{EventId, FilePath, LineError, Log, Recorded, RootLog, ThreadLog};
#[cfg(unix)]
use crate::folders::flush_folder;
use crate::folders::{
    FoldersError, ThreadKey, folder_of, make_folder, read_whole, root_log_place, thread_log_place,
};

#[cfg(test)]
mod tests;

/// What failed while katai read or wrote a log.
#[derive(Debug)]
pub enum LogError {
    /// The folders code failed: the log could not be read, or a folder
    /// could not be made.
    Folders(FoldersError),
    /// A line that ends with its line feed cannot be read. `line` counts
    /// from 1. The file is as it was found.
    UnreadableLine {
        place: PathBuf,
        line: usize,
        source: LineError,
    },
    /// The log's file could not be opened or made, or its folder could
    /// not be flushed after the file was made.
    NotOpened { place: PathBuf, source: io::Error },
    /// The end without a line feed could not be cut out of the file.
    NotCut { place: PathBuf, source: io::Error },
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
        }
    }
}

impl Error for LogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Folders(e) => Some(e),
            Self::UnreadableLine { source, .. } => Some(source),
            Self::NotOpened { source, .. } | Self::NotCut { source, .. } => Some(source),
        }
    }
}

/// A log that is open for the next event. `L` is `RootLog` or `ThreadLog`.
/// Only `open_root_log` and `open_thread_log` make one, after they read
/// the log and cut it to its last whole line (ADR-5).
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
    // event was flushed before that event. On Linux and macOS a new file
    // survives a crash once its folder is flushed, and Windows logs it by
    // itself.
    if holds_no_event {
        file.sync_all().map_err(not_opened)?;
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
    // A log that ends with a line feed is not written at all, so a second
    // start changes no file.
    let cut = if cut.length == 0 {
        None
    } else {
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
/// folder, as `open_log` does. The folder exists, because the claim of the
/// thread's number made it, so this makes none. Each line of the log names
/// `t`.
pub fn open_thread_log(data_folder: &Path, t: &ThreadKey) -> Result<Opened<ThreadLog>, LogError> {
    open_log(&thread_log_place(data_folder, t), ThreadLog(t.clone()))
}
