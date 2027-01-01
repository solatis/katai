//! The events of katai: the closed list of the kinds of events, what every
//! recorded event has beside its kind, and the line of a log that a
//! recorded event is written as and read from.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use uuid::{NoContext, Uuid};

use crate::files::{ResolvedPath, WorkUnitKey};
use crate::word_enum::{UnknownWordError, WordEnum, parse_word};

mod repository;
mod run;
mod work_item;
mod work_unit;

#[cfg(test)]
pub(crate) mod tests;

pub use repository::RepositorySeen;
pub use run::{
    DeferredStart, RecordedCall, ReviewChange, RunEnded, RunId, RunStarted, StepInvoked,
    WorkItemReviewChange,
};
pub use work_item::{
    BriefStatus, CheckFindingCounts, LessonsStatus, LifecycleChange, StatusCorrected,
    StatusCorrection, WorkItem, WorkItemActivity, WorkItemActivityRecorded, WorkItemStatus,
    WorkItems, is_before_approval,
};
pub use work_unit::{
    WorkUnitAcquired, WorkUnitArchived, WorkUnitFinished, WorkUnitReleased, WorkUnitRestored,
    WorkUnitStarted,
};

/// Why a UUID is no id of an event.
#[derive(Debug)]
pub struct NotAnEventId {
    pub uuid: Uuid,
}

impl fmt::Display for NotAnEventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is no id of an event, which is a UUID version 7",
            self.uuid
        )
    }
}

/// The id of an event: a UUID version 7, which holds the time it was made
/// at in its first bits, so that ids sort by time (ADR-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "Uuid", into = "Uuid")]
pub struct EventId(Uuid);

impl TryFrom<Uuid> for EventId {
    type Error = NotAnEventId;

    /// Refuses a UUID that is not of version 7, because only that version
    /// holds the time that ids sort by.
    fn try_from(u: Uuid) -> Result<Self, Self::Error> {
        if u.get_version_num() == 7 {
            Ok(Self(u))
        } else {
            Err(NotAnEventId { uuid: u })
        }
    }
}

impl From<EventId> for Uuid {
    fn from(id: EventId) -> Self {
        id.0
    }
}

/// Makes a UUID version 7 of the time `t`, a new one at each call.
fn uuid_at(t: Timestamp) -> Uuid {
    // The time of a UUID has no sign. `jiff` gives the seconds and the
    // nanoseconds of a time the same sign, so before 1970 each conversion
    // fails or gives 0, and such a time counts as 1970. Only a clock that is
    // set wrong gives one, and the random bits still make the UUID unique.
    let seconds = u64::try_from(t.as_second()).unwrap_or(0);
    let nanoseconds = u32::try_from(t.subsec_nanosecond()).unwrap_or(0);
    // The random bits come from the system, through the `uuid` crate. They
    // only keep two UUIDs of one millisecond apart, and no code reads their
    // value.
    Uuid::new_v7(uuid::Timestamp::from_unix(NoContext, seconds, nanoseconds))
}

impl EventId {
    /// Makes the id of an event that happened at `t`. Two ids of one
    /// millisecond are different, and which of them sorts first says
    /// nothing.
    pub fn at(t: Timestamp) -> Self {
        Self(uuid_at(t))
    }

    /// Returns the time of the event, to the millisecond. For a clock before
    /// 1970 it is 1970, as `uuid_at` says. For an id whose time is past the
    /// range of `Timestamp`, which only an edited log holds, it is the latest
    /// time of the type.
    pub fn time(self) -> Timestamp {
        // `TryFrom` lets in only version 7, and each UUID of that version has a
        // time.
        let t = self.0.get_timestamp().expect("a version 7 UUID has a time");
        let (seconds, nanoseconds) = t.to_unix();
        let seconds = i64::try_from(seconds).expect("48 bits of milliseconds fit");
        let nanoseconds = i32::try_from(nanoseconds).expect("less than a second fits");
        // The 48 bits can name a time after the year 9999, which `Timestamp`
        // refuses.
        Timestamp::new(seconds, nanoseconds).unwrap_or(Timestamp::MAX)
    }
}

/// The id of a kept copy of an artifact. It is a UUID version 7, so that the
/// names of an artifact's copies sort by the time of their events. Which of
/// two copies of one millisecond sorts first says nothing. Only the path of
/// the copy holds the id.
#[derive(Clone, Copy, Debug)]
pub struct ArtifactVersionId(Uuid);

impl ArtifactVersionId {
    /// Makes the id of a copy whose event has the time `t`, a new one at
    /// each call. So a copy that a crash left without an event never has
    /// the path of a later copy.
    pub fn at(t: Timestamp) -> Self {
        Self(uuid_at(t))
    }
}

/// How hard an agent was asked to reason, on katai's own scale (ADR-5). An
/// event and the owner's settings file name a level of the scale by the same
/// word. Where katai tells a session to start a subagent, it names the effort by
/// this word too, whatever the words of the agent are. A session whose tool does
/// not take the word leaves the effort out (ADR-3). An agent's own value, where
/// it differs, is turned into a level by the code that reads it from that agent,
/// and no such code exists yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Effort {
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl WordEnum for Effort {
    const ALL: &'static [Self] = &[
        Self::None,
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }
}

impl TryFrom<String> for Effort {
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "effort")
    }
}

impl From<Effort> for String {
    fn from(e: Effort) -> Self {
        e.word().to_owned()
    }
}

/// The coding agent's session that caused an event, or that calls a command.
/// Only the name and the session's id are always known. An event without a
/// version, a model or an effort says nothing new of them, so what the last
/// event of the same session said of each still holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSession {
    /// The agent's name, as `claude-code`.
    pub name: String,
    /// The id of the session in that agent.
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

impl AgentSession {
    /// Returns the session `session` of the agent `name`, with no version,
    /// model or effort. The server reads a session from two headers, which
    /// hold none of the three.
    pub fn new(name: String, session: String) -> Self {
        Self {
            name,
            session,
            version: None,
            model: None,
            effort: None,
        }
    }

    /// Returns which session this is, without what may change while it runs.
    pub fn key(&self) -> AgentSessionKey {
        AgentSessionKey {
            name: self.name.clone(),
            session: self.session.clone(),
        }
    }
}

/// Identifies a session by the agent's name and the id that the agent gave
/// it. Two events are of one session where their keys are equal,
/// whatever version, model or effort each names (ADR-22).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSessionKey {
    /// The agent's name, as `claude-code`.
    pub name: String,
    /// The id of the session in that agent.
    pub session: String,
}

/// The cause of an event: the event that it is a direct answer to, and
/// the first event of that chain (ADR-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cause {
    pub causation: EventId,
    pub correlation: EventId,
}

/// What katai knows of where an event came from, which a line holds under
/// `meta`, so that an event describes itself (ADR-5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// The unit of the log, in every event of a unit's log and in no
    /// event of the root log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_unit: Option<WorkUnitKey>,
    /// The session that caused the event, where one did. The owner's
    /// reply on the web has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentSession>,
    /// The session's working folder, where one is known, which
    /// tells a linked worktree from the main worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_folder: Option<ResolvedPath>,
    /// What the event answers, where it answers one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// The version of the katai that wrote the line.
    pub katai_version: String,
}

/// The name of the folder in a unit's folder that holds the kept copies of
/// the unit's artifacts.
const VERSIONS_FOLDER: &str = "versions";

/// Why a text is no path of an event's file.
#[derive(Debug)]
pub struct NotAnEventFilePath {
    pub text: String,
}

impl Error for NotAnEventFilePath {}

impl fmt::Display for NotAnEventFilePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no path of an event's file, which is relative, has forward slashes and no colon, and has no part `.` or `..`",
            self.text
        )
    }
}

/// The path of a file that an event names: relative to the folder of the
/// event's log, with forward slashes on every system, without a colon and
/// without a part `.` or `..`, so that it stays inside that folder (ADR-5).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EventFilePath(String);

impl TryFrom<String> for EventFilePath {
    type Error = NotAnEventFilePath;

    /// Takes `messages/a.md`, and refuses an empty text, `/a.md`,
    /// `messages\a.md`, `a//b.md`, `../a.md` and `C:/a.md`.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        // A backslash is refused on every system, because a log is the same
        // bytes on Windows, where it would be a separator.
        // A colon is refused, because on Windows `C:` names a drive, which
        // would replace the folder that the path is joined to, and `a:b`
        // names a stream of the file `a`.
        let has_no_backslash_or_colon = !s.contains(['\\', ':']);
        // An empty part covers a leading slash, a trailing slash and a
        // doubled one, and the empty text is one empty part.
        let stays_below = s.split('/').all(|part| !matches!(part, "" | "." | ".."));
        if has_no_backslash_or_colon && stays_below {
            Ok(Self(s))
        } else {
            Err(NotAnEventFilePath { text: s })
        }
    }
}

impl From<EventFilePath> for String {
    fn from(p: EventFilePath) -> Self {
        p.0
    }
}

impl EventFilePath {
    /// Returns the file's path below `folder`.
    pub fn resolve_against(&self, folder: &Path) -> PathBuf {
        // Each part is joined on its own, so that the path has the
        // separator of the system, which on Windows is a backslash.
        self.0
            .split('/')
            .fold(folder.to_path_buf(), |path, part| path.join(part))
    }
}

/// The path of an artifact, a file that a stage writes for its unit. It is
/// relative to the folder `artifacts` of the unit, as `checks/a.md`, and
/// follows the rules of an `EventFilePath`, which is relative to the folder
/// of the log.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArtifactPath(EventFilePath);

impl TryFrom<String> for ArtifactPath {
    type Error = NotAnEventFilePath;

    /// Refuses each text that `EventFilePath` refuses.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        EventFilePath::try_from(s).map(Self)
    }
}

impl ArtifactPath {
    /// Returns the path of the copy `id` of this artifact. The copies of one
    /// artifact lie in one folder, so a listing of it shows how the artifact
    /// changed. The copy of `checks/a.md` is `versions/checks/a.md/<id>.md`,
    /// and the copy of `v1.2/notes` is `versions/v1.2/notes/<id>`.
    pub fn version_path(&self, id: ArtifactVersionId) -> EventFilePath {
        let Self(EventFilePath(artifact)) = self;
        // The copy keeps the extension, so that an editor opens it as it
        // opens the artifact. `Path::extension` looks at the last part
        // alone, so the dot in `v1.2` gives none. A name whose only dot is
        // its first character, as `.DS_Store`, has no extension either. The
        // path is a `String`, so its extension is UTF-8 and
        // `to_string_lossy` loses nothing.
        let extension = Path::new(artifact)
            .extension()
            .map_or_default(|e| format!(".{}", e.to_string_lossy()));
        // The parts of a checked path stay valid below `versions/`, so the
        // text needs no second check.
        EventFilePath(format!("{VERSIONS_FOLDER}/{artifact}/{}{extension}", id.0))
    }
}

impl EventFilePath {
    /// Returns the artifact that the file at this path is a copy of, as
    /// `checks/a.md` for `versions/checks/a.md/<id>.md`, or `None` for a
    /// path that lies in no folder of copies, as `messages/a.md`. The name of
    /// the copy is not checked.
    fn artifact_path(&self) -> Option<ArtifactPath> {
        let (artifact, _) = self
            .0
            .strip_prefix(VERSIONS_FOLDER)?
            .strip_prefix('/')?
            .rsplit_once('/')?;
        // The path is built from the parts of a checked one, so the text
        // needs no second check.
        Some(ArtifactPath(EventFilePath(artifact.to_owned())))
    }
}

/// Why a text is no SHA-256 in hex.
#[derive(Debug)]
pub struct NotASha256 {
    pub text: String,
}

impl fmt::Display for NotASha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no SHA-256, which is 64 hex characters in lower case",
            self.text
        )
    }
}

/// The SHA-256 of a file's bytes, as 64 hex characters in lower case.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Hex(String);

impl Sha256Hex {
    /// Takes the digest of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        let hex = Sha256::digest(bytes)
            .iter()
            .fold(String::with_capacity(64), |mut hex, b| {
                // A write into a `String` cannot fail.
                let _ = write!(hex, "{b:02x}");
                hex
            });
        Self(hex)
    }
}

impl TryFrom<String> for Sha256Hex {
    type Error = NotASha256;

    /// Refuses a text that is not 64 characters of `0-9` and `a-f`.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            Ok(Self(s))
        } else {
            Err(NotASha256 { text: s })
        }
    }
}

impl From<Sha256Hex> for String {
    fn from(d: Sha256Hex) -> Self {
        d.0
    }
}

/// A file that an event names, as the log found it when the event was
/// written (ADR-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRef {
    pub path: EventFilePath,
    /// The file's length in bytes.
    pub size: u64,
    pub sha256: Sha256Hex,
}

/// Each artifact of a unit, by its path, with its latest kept copy.
pub type ArtifactManifest = BTreeMap<ArtifactPath, FileRef>;

/// Returns the artifacts whose copies are among `files`, the files of an
/// event. The event of a step names one copy of every artifact of the unit,
/// so for such an event these are all the artifacts as they stood at the
/// step. A file that is no copy of an artifact, such as the document of a
/// message, is left out.
pub fn artifact_manifest_of(files: &[FileRef]) -> ArtifactManifest {
    files
        .iter()
        .filter_map(|f| Some((f.path.artifact_path()?, f.clone())))
        .collect()
}

/// Which of the two logs: the root log, or a unit's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogType {
    Root,
    WorkUnit,
}

/// One of the two logs. A kind of event names the type of the log that it
/// belongs in, and a log that is open for the next event carries that
/// type, so the compiler tells the two logs apart. A `WorkUnitLog` holds
/// the key of its unit, and a `RootLog` holds nothing.
pub trait Log {
    const TYPE: LogType;

    /// Returns the unit of this log, or `None` for the root log.
    fn work_unit(&self) -> Option<&WorkUnitKey>;
}

/// The root log, `<data>/events.jsonl`.
#[derive(Clone, Debug)]
pub struct RootLog;

impl Log for RootLog {
    const TYPE: LogType = LogType::Root;

    fn work_unit(&self) -> Option<&WorkUnitKey> {
        None
    }
}

/// The log of one unit, `events.jsonl` in the unit's folder.
#[derive(Clone, Debug)]
pub struct WorkUnitLog(pub WorkUnitKey);

impl Log for WorkUnitLog {
    const TYPE: LogType = LogType::WorkUnit;

    fn work_unit(&self) -> Option<&WorkUnitKey> {
        Some(&self.0)
    }
}

/// Every kind of event, each with its data in its newest version. A kind
/// that a part of the program adds gets its type in the file below
/// `event/` that holds the kinds about its subject, such as
/// `repository.rs`, with the frozen types of its older versions beside it,
/// and a case here, in `Event::from_data` and in `RecordedEvent::to_line`.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    RepositorySeen(RepositorySeen),
    WorkUnitStarted(WorkUnitStarted),
    WorkUnitAcquired(WorkUnitAcquired),
    WorkUnitReleased(WorkUnitReleased),
    WorkUnitArchived(WorkUnitArchived),
    WorkUnitRestored(WorkUnitRestored),
    WorkUnitFinished(WorkUnitFinished),
    RunStarted(RunStarted),
    /// In a box, because this kind is much larger than the others, and an enum is as large
    /// as its largest case.
    StepInvoked(Box<StepInvoked>),
    RunEnded(RunEnded),
    WorkItemActivityRecorded(WorkItemActivityRecorded),
    StatusCorrected(StatusCorrected),
}

/// The version that every kind starts at.
pub const FIRST_VERSION: u32 = 1;

/// One version of the data of a kind: its number, which a line carries in
/// `v`, and the version before it, which converts into it. The newest
/// version is the kind's own type, and each older one is a frozen copy of
/// the type as it was (ADR-5).
/// A first version names `NoPreviousVersion` as the version before it.
pub trait KindVersion: DeserializeOwned {
    const VERSION: u32;
    type Previous: KindVersion + Into<Self>;
}

/// The version before a kind's first version, which no katai writes. It has
/// no value, so no data reads as it, and no conversion into a first version
/// ever runs.
#[derive(Deserialize)]
pub enum NoPreviousVersion {}

impl KindVersion for NoPreviousVersion {
    // The version before the first keeps the chain counting down by one. It
    // is the lowest number that `v` can hold, so the upcaster, `upcast`,
    // ends at this type.
    const VERSION: u32 = FIRST_VERSION - 1;
    type Previous = Self;
}

/// What every kind of event has beside its versions: the name that a line
/// of a log carries in `kind`, and the log that it belongs in (ADR-5). A
/// kind is written as a JSON object, under `data`, in its newest version.
pub trait EventKind: KindVersion + Serialize + Into<Event> {
    const NAME: &'static str;
    /// The log that the kind belongs in, which a kind names here alone, so
    /// that a bound such as `EventKind<Log = RootLog>` takes the kinds of
    /// that log.
    type Log: Log;
}

/// Why a line of a log cannot be read as an event.
#[derive(Debug)]
pub enum LineError {
    /// The line is no JSON object of the line's form, because a field is
    /// missing, is not known or has a wrong value, such as an id that is
    /// no UUID or a file's path that leaves the folder.
    MalformedLine {
        source: serde_json::Error,
    },
    /// The line names another unit than the log's, or a unit in the
    /// root log, or none in a unit's log.
    WrongWorkUnit {
        found: Option<WorkUnitKey>,
    },
    UnknownKind {
        kind: String,
    },
    /// The kind belongs in the other log.
    KindInWrongLog {
        kind: &'static str,
    },
    /// The line names a version of its kind that is higher than the one
    /// this program knows, so a newer katai wrote it.
    NewerVersion {
        kind: &'static str,
        version: u32,
    },
    /// A line of the root log names files, which only a
    /// unit's event does.
    FilesInRootLog,
    /// The object under `data` is not the data of the line's kind at the
    /// line's version. No object is the data of a version below the first,
    /// which no katai writes.
    InvalidData {
        kind: &'static str,
        version: u32,
        source: serde_json::Error,
    },
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedLine { source } => write!(f, "the line is no event: {source}"),
            Self::WrongWorkUnit { found: Some(u) } => write!(
                f,
                "the line names unit {} of {}, which is not the unit of this log",
                u.number, u.repository_folder_name
            ),
            Self::WrongWorkUnit { found: None } => {
                write!(f, "the line names no unit, and it lies in a unit's log")
            }
            Self::UnknownKind { kind } => write!(f, "katai does not know the kind `{kind}`"),
            Self::KindInWrongLog { kind } => {
                write!(f, "an event of the kind `{kind}` belongs in the other log")
            }
            Self::NewerVersion { kind, version } => write!(
                f,
                "version {version} of the kind `{kind}` is newer than this katai knows"
            ),
            Self::FilesInRootLog => write!(f, "the line names files, and it lies in the root log"),
            Self::InvalidData {
                kind,
                version,
                source,
            } => write!(
                f,
                "`data` does not hold the data of version {version} of the kind `{kind}`: {source}"
            ),
        }
    }
}

impl Error for LineError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::MalformedLine { source } | Self::InvalidData { source, .. } => Some(source),
            Self::WrongWorkUnit { .. }
            | Self::UnknownKind { .. }
            | Self::KindInWrongLog { .. }
            | Self::NewerVersion { .. }
            | Self::FilesInRootLog => None,
        }
    }
}

/// Reads `data`, which a line of the kind `kind` holds at the version `v`,
/// as the newest version `V` of that kind. Fails with `NewerVersion` where
/// `v` is above `V`'s version, and with `InvalidData` where `data` is
/// not the data of version `v`. No data is that of a version below the
/// first.
pub(crate) fn upcast<V: KindVersion>(
    kind: &'static str,
    v: u32,
    data: Map<String, Value>,
) -> Result<V, LineError> {
    // A chain that skips a version, such as a version 3 that converts from
    // version 1, fails to build here. The upcaster is built, with this
    // check, for `NoPreviousVersion` too, which names itself as the version
    // before it, so the check starts above the first version.
    const { assert!(V::VERSION <= FIRST_VERSION || V::Previous::VERSION + 1 == V::VERSION) };
    match v.cmp(&V::VERSION) {
        Ordering::Greater => Err(LineError::NewerVersion { kind, version: v }),
        Ordering::Equal => serde_json::from_value::<V>(Value::Object(data)).map_err(|source| {
            LineError::InvalidData {
                kind,
                version: v,
                source,
            }
        }),
        // Reads the line as the version before `V` and converts the result
        // one version up, so a line of version 1 read as version 3 passes
        // through version 2. A line of a version below the first walks down
        // to `NoPreviousVersion`, whose version is 0. That call takes the
        // `Equal` arm, and its read fails, because the type has no value.
        Ordering::Less => upcast::<V::Previous>(kind, v, data).map(Into::into),
    }
}

/// Reads the data of the kind `K` at the version `v`, from a line of one
/// of the two logs, as the newest version of `K`. Fails with
/// `KindInWrongLog` where `K` belongs in the other log, and as
/// `upcast` does.
fn read_kind<K: EventKind>(
    which: LogType,
    v: u32,
    data: Map<String, Value>,
) -> Result<Event, LineError> {
    // The read refuses a kind of the other log, so the code that applies an
    // event to the read model meets no such kind.
    if K::Log::TYPE != which {
        return Err(LineError::KindInWrongLog { kind: K::NAME });
    }
    upcast::<K>(K::NAME, v, data).map(Into::into)
}

impl Event {
    /// Turns the kind's name, its version and its data, as a line of one
    /// of the two logs holds them, into the typed event. Fails with
    /// `UnknownKind` for a name that is not in the list, and as
    /// `read_kind` does.
    fn from_data(
        which: LogType,
        kind: &str,
        v: u32,
        data: Map<String, Value>,
    ) -> Result<Self, LineError> {
        // Each case names its kind by `EventKind::NAME`, so a kind's name has
        // one home.
        match kind {
            RepositorySeen::NAME => read_kind::<RepositorySeen>(which, v, data),
            WorkUnitStarted::NAME => read_kind::<WorkUnitStarted>(which, v, data),
            WorkUnitAcquired::NAME => read_kind::<WorkUnitAcquired>(which, v, data),
            WorkUnitReleased::NAME => read_kind::<WorkUnitReleased>(which, v, data),
            WorkUnitArchived::NAME => read_kind::<WorkUnitArchived>(which, v, data),
            WorkUnitRestored::NAME => read_kind::<WorkUnitRestored>(which, v, data),
            WorkUnitFinished::NAME => read_kind::<WorkUnitFinished>(which, v, data),
            RunStarted::NAME => read_kind::<RunStarted>(which, v, data),
            StepInvoked::NAME => read_kind::<StepInvoked>(which, v, data),
            RunEnded::NAME => read_kind::<RunEnded>(which, v, data),
            WorkItemActivityRecorded::NAME => read_kind::<WorkItemActivityRecorded>(which, v, data),
            StatusCorrected::NAME => read_kind::<StatusCorrected>(which, v, data),
            // A name outside the list fails, also the name of a kind that a
            // newer katai wrote.
            _ => Err(LineError::UnknownKind {
                kind: kind.to_owned(),
            }),
        }
    }
}

/// A recorded event: what happened, with what the log gave it when it was
/// written, which is its id, what `meta` holds, and the size and the
/// digest of each of its files (ADR-5).
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedEvent {
    pub id: EventId,
    /// When it happened, as the caller's clock said. Inside a log the
    /// order of the events is the order of the lines, whatever their times
    /// say.
    pub at: Timestamp,
    pub meta: Meta,
    /// The files that it names, which were on the disk before its line. The
    /// event brought each of them, or an earlier event of the log did.
    pub files: Vec<FileRef>,
    pub event: Event,
}

impl Cause {
    /// Returns the cause of an event that follows `earlier`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no event has another event as its cause yet")
    )]
    pub fn after(earlier: &RecordedEvent) -> Self {
        Self {
            causation: earlier.id,
            // An event that itself has a cause passes the first event of its
            // chain on, and one without a cause is the first event.
            correlation: earlier.meta.cause.map_or(earlier.id, |c| c.correlation),
        }
    }
}

/// Says whether a line leaves `files` out, which it does for an event that
/// names no file.
fn names_no_file(files: &&[FileRef]) -> bool {
    files.is_empty()
}

/// The form of a line as it is written: what katai adds under `meta`, the
/// files under `files` and the kind's own fields under `data`, so that no
/// field of a kind can take the name of one that katai adds. `LineIn` is
/// the same form as it is read.
#[derive(Serialize)]
struct LineOut<'a, K> {
    id: EventId,
    at: Timestamp,
    kind: &'static str,
    v: u32,
    meta: &'a Meta,
    #[serde(skip_serializing_if = "names_no_file")]
    files: &'a [FileRef],
    data: &'a K,
}

/// The form of a line as it is read, with the kind's name and its data
/// still untyped, because the name decides the type of the data. `LineOut`
/// is the same form as it is written.
#[derive(Deserialize)]
// A field that the read would drop is a mistake or comes from a newer
// katai, and the read shows both by refusing the line.
#[serde(deny_unknown_fields)]
struct LineIn {
    id: EventId,
    at: Timestamp,
    kind: String,
    v: u32,
    meta: Meta,
    #[serde(default)]
    files: Vec<FileRef>,
    data: Map<String, Value>,
}

/// Writes `r` with the data of its kind `k` as one line. `k` is the kind
/// that `r.event` holds, which `to_line` takes out of `r.event`.
fn line_of<K: EventKind>(r: &RecordedEvent, k: &K) -> Vec<u8> {
    let mut line = serde_json::to_vec(&LineOut {
        id: r.id,
        at: r.at,
        kind: K::NAME,
        v: K::VERSION,
        meta: &r.meta,
        files: &r.files,
        data: k,
    })
    .expect("an event encodes as JSON");
    // The line ends with a line feed and holds no other one, because JSON
    // writes a line feed inside a text as `\n`. So a reader finds the end
    // of an event by the line feed.
    line.push(b'\n');
    line
}

impl RecordedEvent {
    /// Writes the event as one line of a log: one JSON object and a line
    /// feed, on every system (ADR-5).
    pub fn to_line(&self) -> Vec<u8> {
        match &self.event {
            Event::RepositorySeen(k) => line_of(self, k),
            Event::WorkUnitStarted(k) => line_of(self, k),
            Event::WorkUnitAcquired(k) => line_of(self, k),
            Event::WorkUnitReleased(k) => line_of(self, k),
            Event::WorkUnitArchived(k) => line_of(self, k),
            Event::WorkUnitRestored(k) => line_of(self, k),
            Event::WorkUnitFinished(k) => line_of(self, k),
            Event::RunStarted(k) => line_of(self, k),
            Event::StepInvoked(k) => line_of(self, k.as_ref()),
            Event::RunEnded(k) => line_of(self, k),
            Event::WorkItemActivityRecorded(k) => line_of(self, k),
            Event::StatusCorrected(k) => line_of(self, k),
        }
    }

    /// Reads one line of the log `log`, with or without its line feed,
    /// as a recorded event. Fails with the `LineError` that says why the
    /// line is no event of this log.
    pub fn from_line<L: Log>(bytes: &[u8], log: &L) -> Result<Self, LineError> {
        let l: LineIn =
            serde_json::from_slice(bytes).map_err(|source| LineError::MalformedLine { source })?;
        // A line of a unit's log names its unit under `meta`, so a log
        // that was copied into the folder of another unit is refused.
        if l.meta.work_unit.as_ref() != log.work_unit() {
            return Err(LineError::WrongWorkUnit {
                found: l.meta.work_unit,
            });
        }
        // The folder of the root log is the whole data folder,
        // so a file of such an event could lie in a unit's folder, where
        // it would take the place of a file of that unit's events.
        if L::TYPE == LogType::Root && !l.files.is_empty() {
            return Err(LineError::FilesInRootLog);
        }
        let event = Event::from_data(L::TYPE, &l.kind, l.v, l.data)?;
        Ok(Self {
            id: l.id,
            at: l.at,
            meta: l.meta,
            files: l.files,
            event,
        })
    }
}
