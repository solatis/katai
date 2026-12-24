//! katai's settings file: the three keys of the server as typed values, and
//! the change of single keys that keeps the user's comments.

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::{self, FromStr};

use url::{Host, Url};
use yaml_edit::validator::{Severity, Validator};
use yaml_edit::{
    Mapping, Scalar, Sequence, TextPosition, YamlError, YamlFile, YamlNode,
    byte_offset_to_line_column,
};

use crate::folders::{self, FoldersError};

#[cfg(test)]
pub(crate) mod tests;

/// The address that the server binds where the file names none (ADR-7).
const DEFAULT_BIND: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 5282);
/// The section of the file that holds every key the program knows (ADR-7).
const SERVER_SECTION: &str = "server";
/// The schemes of a public URL, which are those a browser opens as a page.
const PUBLIC_URL_SCHEMES: [&str; 2] = ["http", "https"];

/// Spells the key `name` with its section in front, as `server.bind`.
fn with_section(section: &str, name: &str) -> String {
    format!("{section}.{name}")
}

/// A key of the settings file that the program knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserSettingsKey {
    Bind,
    PublicUrl,
    Hosts,
}

impl UserSettingsKey {
    // `UnknownKey` lists the keys in this order, and a conflict names its
    // keys in the same order.
    const ALL: [UserSettingsKey; 3] = [
        UserSettingsKey::Bind,
        UserSettingsKey::PublicUrl,
        UserSettingsKey::Hosts,
    ];

    /// Returns the key's name inside the `server` section.
    fn name(self) -> &'static str {
        match self {
            Self::Bind => "bind",
            Self::PublicUrl => "public_url",
            Self::Hosts => "hosts",
        }
    }

    /// Returns the key's name with its section in front, as `server.bind`.
    pub(crate) fn name_with_section(self) -> String {
        with_section(SERVER_SECTION, self.name())
    }
}

/// A name of `hosts`: a host name, an IPv4 address or an IPv6 address in
/// brackets. It is in lower case, so two names that name one host are
/// equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostName(String);

impl HostName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Parses `text` as a host name, or returns `None` where it is none, as
/// for a text with a scheme, a port or a path.
pub fn parse_host_name(text: &str) -> Option<HostName> {
    // The crate lowers the case and writes a name outside ASCII as punycode.
    let name = Host::parse(text).ok()?.to_string();
    // `katai.lan.`, the full form in DNS, names the same host as
    // `katai.lan`. A text that is only a dot names no host.
    let name = name.strip_suffix('.').unwrap_or(&name);
    (!name.is_empty()).then(|| HostName(name.to_owned()))
}

/// Returns the address of the URL `u`: its host in the form of `HostName`
/// and its port, or the default port of its scheme, as `katai.lan` and 443
/// for `https://KATAI.lan/`. Returns `None` where it has no host, as
/// `mailto:a@b.c`, where its host names no host, as for `http://./`, or
/// where it names no port and its scheme has no known default port.
pub(crate) fn address_of_url(u: &Url) -> Option<(HostName, u16)> {
    // The crate takes `.` as a domain, which `parse_host_name` refuses,
    // because it names no host.
    Some((parse_host_name(u.host_str()?)?, u.port_or_known_default()?))
}

/// The address that links are printed with: an `http` or `https` URL. It
/// keeps the URL's host, a host name or an IP address, in the form of
/// `HostName`, and its port, or the default port of its scheme where the
/// URL names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicUrl {
    url: Url,
    host: HostName,
    port: u16,
}

impl PublicUrl {
    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }

    pub(crate) fn host(&self) -> &HostName {
        &self.host
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }
}

/// Parses `text` as a public URL, or returns `None` where it is none, as
/// for `ftp://x.example` or `http://./`.
pub fn parse_public_url(text: &str) -> Option<PublicUrl> {
    // `ParseError::WrongValue` says what the key takes, so this parse drops the
    // reason of a failure, as `parse_host_name` and `parse_bind_address`
    // do.
    let url = Url::parse(text)
        .ok()
        // The crate also accepts `ftp://x.example` and `mailto:a@b.c`.
        .filter(|u| PUBLIC_URL_SCHEMES.contains(&u.scheme()))?;
    // A URL without an address is refused here, so the server never meets
    // one.
    let (host, port) = address_of_url(&url)?;
    Some(PublicUrl { url, host, port })
}

/// The address that the server binds: an IPv4 or IPv6 address with a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindAddress(SocketAddr);

impl BindAddress {
    pub fn socket_addr(self) -> SocketAddr {
        self.0
    }
}

/// Parses `text` as an address to bind, or returns `None` where it is
/// none, as for a name such as `localhost:5282`.
pub fn parse_bind_address(text: &str) -> Option<BindAddress> {
    SocketAddr::from_str(text).ok().map(BindAddress)
}

/// The names of `hosts`, each once, in the order of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostNames(Vec<HostName>);

impl HostNames {
    pub fn as_slice(&self) -> &[HostName] {
        &self.0
    }
}

/// The settings as the file names them. A `bind` of `None` says that the
/// file names no address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserSettings {
    pub bind: Option<BindAddress>,
    pub public_url: Option<PublicUrl>,
    pub hosts: HostNames,
}

impl UserSettings {
    /// Returns the address that the file names, or the default.
    pub fn bind_or_default(&self) -> SocketAddr {
        self.bind.map_or(DEFAULT_BIND, BindAddress::socket_addr)
    }
}

/// What is wrong in the text of a settings file. A line and a column count
/// from 1.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    /// `line` holds the first byte that is no UTF-8.
    NotUtf8 { line: usize },
    /// The YAML library refused the text.
    NotYaml {
        line_and_column: Option<(usize, usize)>,
        message: String,
    },
    /// `line` is where the second document starts.
    SeveralDocuments { line: usize },
    /// The file holds a list or a single value and no keys.
    RootNotMapping { line: usize },
    /// `server` holds a list or a single value and no keys.
    ServerNotMapping { line: usize },
    /// `key` is the key's name with its section, as `server.bnid`, or alone
    /// where it stands at the top of the file.
    UnknownKey { key: String, line: usize },
    /// `found` is the value's text as the file has it, as `yes` for
    /// `bind: yes`.
    WrongValue {
        key: UserSettingsKey,
        line: usize,
        found: String,
    },
    /// `line` is the line of the second entry.
    HostListedTwice { name: HostName, line: usize },
}

/// Says what the file may hold as the value of key `k`.
fn expected_value(k: UserSettingsKey) -> String {
    match k {
        UserSettingsKey::Bind => format!("a socket address such as `{DEFAULT_BIND}`"),
        UserSettingsKey::PublicUrl => {
            let [first, second] = PUBLIC_URL_SCHEMES;
            format!("an address that starts with `{first}://` or `{second}://`")
        }
        UserSettingsKey::Hosts => {
            "a list of host names, each without a scheme, a port or a path".to_owned()
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtf8 { line } => write!(f, "line {line}: the file is not UTF-8 text"),
            Self::NotYaml {
                line_and_column: Some((line, column)),
                message,
            } => write!(
                f,
                "line {line}, column {column}: the file is not YAML: {message}"
            ),
            Self::NotYaml {
                line_and_column: None,
                message,
            } => write!(f, "the file is not YAML: {message}"),
            Self::SeveralDocuments { line } => write!(
                f,
                "line {line}: a second YAML document starts here, and katai reads a file with one"
            ),
            Self::RootNotMapping { line } => write!(
                f,
                "line {line}: the file holds a list or a single value, and katai expects the key `{SERVER_SECTION}`"
            ),
            Self::ServerNotMapping { line } => write!(
                f,
                "line {line}: `{SERVER_SECTION}` holds a list or a single value, and katai expects its keys below it"
            ),
            Self::UnknownKey { key, line } => write!(
                f,
                "line {line}: katai does not know the key `{key}`, and it knows {}",
                UserSettingsKey::ALL
                    .map(|k| format!("`{}`", k.name_with_section()))
                    .join(", ")
            ),
            Self::WrongValue { key, line, found } => write!(
                f,
                "line {line}: `{}` holds `{found}`, and katai expects {}",
                key.name_with_section(),
                expected_value(*key)
            ),
            Self::HostListedTwice { name, line } => write!(
                f,
                "line {line}: `{}` lists `{}` twice",
                UserSettingsKey::Hosts.name_with_section(),
                name.as_str()
            ),
        }
    }
}

/// What failed while katai read or changed the settings file. `file` is
/// the path as the caller gave it.
#[derive(Debug)]
pub enum SettingsError {
    Parse {
        file: PathBuf,
        error: ParseError,
    },
    /// `part` of the path could not be resolved, as for a link that points
    /// at nothing.
    PathUnresolved {
        file: PathBuf,
        part: PathBuf,
        source: io::Error,
    },
    /// The text that a change would write does not read as settings.
    /// Nothing was written. The error carries `text`, what katai made, as
    /// the value that caused it, and its one-line message leaves the text
    /// out.
    RoundTripFailed {
        file: PathBuf,
        text: String,
        error: ParseError,
    },
    Folders(FoldersError),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { file, error } => write!(f, "{}: {error}", file.display()),
            Self::PathUnresolved { file, part, source } => write!(
                f,
                "cannot find the file that the settings file {} leads to, because {} cannot be resolved: {source}",
                file.display(),
                part.display()
            ),
            Self::RoundTripFailed { file, error, .. } => write!(
                f,
                "the change of {} was not written and the file is unchanged, because the text that katai made for it does not read as settings: {error}",
                file.display()
            ),
            Self::Folders(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::PathUnresolved { source, .. } => Some(source),
            Self::Folders(e) => Some(e),
            Self::Parse { .. } | Self::RoundTripFailed { .. } => None,
        }
    }
}

/// Returns the line of `text`, counted from 1, at which `range` starts.
fn line_of(text: &str, range: TextPosition) -> usize {
    byte_offset_to_line_column(text, range.start as usize).line
}

/// Converts the error of the library's parser into the parse error of the
/// text that it refused.
fn convert_parser_error(e: YamlError) -> ParseError {
    match e {
        YamlError::Parse {
            message,
            line,
            column,
        } => ParseError::NotYaml {
            line_and_column: line.zip(column),
            message,
        },
        // The parse of a text fails only with `Parse`. The other cases
        // belong to other calls of the library, such as a read of a file.
        other => ParseError::NotYaml {
            line_and_column: None,
            message: other.to_string(),
        },
    }
}

/// Parses `text` as one YAML document. Fails with `NotYaml` or
/// `SeveralDocuments`.
fn parse_strict_yaml(text: &str) -> Result<YamlFile, ParseError> {
    // The library's parser is lenient, so the text passes three checks.
    //
    // 1. We parse the text.
    // 2. We run the library's strict check. The parser accepts a tab as
    //    indentation and a key given twice, and reads the first of two
    //    equal keys, so a second `bind` would be ignored without a word.
    // 3. We refuse a second document, which neither check reports.

    // 1. parse the text
    let f = YamlFile::from_str(text).map_err(convert_parser_error)?;

    // 2. run the strict check
    let violations = f
        .documents()
        .flat_map(|d| Validator::new().validate(&d))
        // A warning marks valid YAML, such as the word `yes`, which an
        // older YAML read as a boolean.
        .filter(|v| v.severity == Severity::Error);
    // The user fixes the file from the top, so the first violation in the
    // file is reported. One without a position counts as the first.
    if let Some(v) = violations.min_by_key(|v| v.text_range.map(|r| r.start)) {
        return Err(ParseError::NotYaml {
            line_and_column: v.text_range.map(|r| {
                let p = byte_offset_to_line_column(text, r.start as usize);
                (p.line, p.column)
            }),
            message: v.message,
        });
    }

    // 3. refuse a second document
    if let Some(second) = f.documents().nth(1) {
        return Err(ParseError::SeveralDocuments {
            line: line_of(text, second.byte_range()),
        });
    }
    Ok(f)
}

/// Returns the text of a scalar as written, or `None` for any other node.
fn scalar_text(n: &YamlNode) -> Option<String> {
    // `12` and `yes` reach the key's own parse as text and fail there, so
    // YAML's own typing of a value plays no part.
    n.as_scalar().map(Scalar::as_string)
}

/// Fails with `UnknownKey` for the first key of `m` that is not in `known`.
/// `section` is the name of `m` where `m` is a section.
fn refuse_unknown_keys(
    text: &str,
    m: &Mapping,
    section: Option<&str>,
    known: &[&str],
) -> Result<(), ParseError> {
    for k in m.keys() {
        // A key that is no scalar, such as a list, is named by its text.
        let name = scalar_text(&k).unwrap_or_else(|| k.to_string().trim().to_owned());
        if !known.contains(&name.as_str()) {
            return Err(ParseError::UnknownKey {
                line: line_of(text, k.byte_range()),
                key: section.map_or(name.clone(), |s| with_section(s, &name)),
            });
        }
    }
    Ok(())
}

/// Returns the `server` section, or `None` where the file names none.
/// Fails with `RootNotMapping`, `ServerNotMapping` or `UnknownKey`.
fn server_section(text: &str, f: &YamlFile) -> Result<Option<Mapping>, ParseError> {
    // A file that is empty or holds only comments has no document.
    let Some(d) = f.document() else {
        return Ok(None);
    };
    let Some(root) = d.as_mapping() else {
        // The library gives a value with a tag, such as `!!str katai`, as
        // the list or the scalar inside it.
        let content = d
            .as_sequence()
            .map(YamlNode::Sequence)
            .or_else(|| d.as_scalar().map(YamlNode::Scalar));
        // A file that is only `---` has a document with no content.
        return content.map_or(Ok(None), |n| {
            Err(ParseError::RootNotMapping {
                // The document's own range starts at the comments above
                // its content.
                line: line_of(text, n.byte_range()),
            })
        });
    };
    // A `bind` outside its section is unknown here, so it does not pass
    // without effect.
    refuse_unknown_keys(text, &root, None, &[SERVER_SECTION])?;
    let Some(server) = root.get(SERVER_SECTION) else {
        return Ok(None);
    };
    // `server:` with every line under it commented out is null, which is
    // how a user's template starts.
    if server.as_scalar().is_some_and(Scalar::is_null) {
        return Ok(None);
    }
    let Some(section) = server.as_mapping() else {
        return Err(ParseError::ServerNotMapping {
            line: line_of(text, server.byte_range()),
        });
    };
    refuse_unknown_keys(
        text,
        section,
        Some(SERVER_SECTION),
        &UserSettingsKey::ALL.map(UserSettingsKey::name),
    )?;
    Ok(Some(section.clone()))
}

/// Returns the value of key `k`, or `None` where the key is absent or has
/// no value, as `bind:` with nothing after it.
fn value_of(server: &Mapping, k: UserSettingsKey) -> Option<YamlNode> {
    server
        .get(k.name())
        .filter(|n| !n.as_scalar().is_some_and(Scalar::is_null))
}

/// Builds the parse error of value `n` of key `k`.
fn wrong_value(text: &str, k: UserSettingsKey, n: &YamlNode) -> ParseError {
    ParseError::WrongValue {
        key: k,
        line: line_of(text, n.byte_range()),
        found: n.to_string().trim().to_owned(),
    }
}

/// Parses value `n` of key `k` with `parse`. Fails with `WrongValue` where
/// `n` is no scalar or `parse` refuses its text.
fn parse_scalar<T>(
    text: &str,
    k: UserSettingsKey,
    n: &YamlNode,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<T, ParseError> {
    scalar_text(n)
        .and_then(|t| parse(&t))
        .ok_or_else(|| wrong_value(text, k, n))
}

fn parse_bind_key(text: &str, server: &Mapping) -> Result<Option<BindAddress>, ParseError> {
    value_of(server, UserSettingsKey::Bind)
        .map(|n| parse_scalar(text, UserSettingsKey::Bind, &n, parse_bind_address))
        .transpose()
}

fn parse_public_url_key(text: &str, server: &Mapping) -> Result<Option<PublicUrl>, ParseError> {
    value_of(server, UserSettingsKey::PublicUrl)
        .map(|n| parse_scalar(text, UserSettingsKey::PublicUrl, &n, parse_public_url))
        .transpose()
}

/// Fails with `WrongValue` where the value is no list or an entry is no
/// host name, and with `HostListedTwice`.
fn parse_hosts_key(text: &str, server: &Mapping) -> Result<HostNames, ParseError> {
    let Some(n) = value_of(server, UserSettingsKey::Hosts) else {
        return Ok(HostNames::default());
    };
    let list = n
        .as_sequence()
        .ok_or_else(|| wrong_value(text, UserSettingsKey::Hosts, &n))?;
    let mut names = Vec::new();
    for entry in list.values() {
        let name = parse_scalar(text, UserSettingsKey::Hosts, &entry, parse_host_name)?;
        // The parsed names are compared, so `Katai.LAN` and `katai.lan`
        // count as one name.
        if names.contains(&name) {
            return Err(ParseError::HostListedTwice {
                name,
                line: line_of(text, entry.byte_range()),
            });
        }
        names.push(name);
    }
    Ok(HostNames(names))
}

/// Parses the settings from a parsed file. Fails with the first parse
/// error.
fn parse_settings(text: &str, f: &YamlFile) -> Result<UserSettings, ParseError> {
    let Some(server) = server_section(text, f)? else {
        return Ok(UserSettings::default());
    };
    Ok(UserSettings {
        bind: parse_bind_key(text, &server)?,
        public_url: parse_public_url_key(text, &server)?,
        hosts: parse_hosts_key(text, &server)?,
    })
}

/// Reads the settings from the text of a settings file. Fails with the
/// first parse error of the text.
pub fn parse_user_settings(text: &str) -> Result<UserSettings, ParseError> {
    parse_settings(text, &parse_strict_yaml(text)?)
}

/// Returns the bytes of a settings file as text. Fails with `NotUtf8`.
fn text_of(bytes: Option<&[u8]>) -> Result<&str, ParseError> {
    // A missing file reads as an empty one, because a server without a
    // settings file is the simple case (ADR-7).
    let bytes = bytes.unwrap_or_default();
    str::from_utf8(bytes).map_err(|e| ParseError::NotUtf8 {
        // The bytes before the first bad one end in the line that holds it.
        line: bytes[..e.valid_up_to()].split(|b| *b == b'\n').count(),
    })
}

/// Returns the path of `file` with every symbolic link in it followed: the
/// canonical form of the longest prefix that exists, with the rest joined
/// on as it is. The file itself need not exist. Fails with
/// `PathUnresolved`.
fn canonicalize_existing_prefix(file: &Path) -> Result<PathBuf, SettingsError> {
    // We resolve the part of the path that exists and put the rest back
    // behind it.
    //
    // 1. We walk from the file up to the first part that has an entry on
    //    the disk. A user's whole settings folder can be a link into
    //    dotfiles that are not there yet, and the file then has no entry.
    // 2. We resolve that part, which fails for a link that points at
    //    nothing.
    // 3. We join the names below that part to the resolved path.
    let unresolved = |part: &Path, source| SettingsError::PathUnresolved {
        file: file.to_path_buf(),
        part: part.to_path_buf(),
        source,
    };

    // 1. find the part that exists
    let existing = file
        .ancestors()
        // The check follows no link, so a link that points at nothing
        // counts as there.
        .find_map(|part| match fs::symlink_metadata(part) {
            Ok(_) => Some(Ok(part)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(source) => Some(Err(unresolved(part, source))),
        })
        .transpose()?;
    // Only a relative path below a missing folder has no part that exists,
    // and it holds no link.
    let Some(existing) = existing else {
        return Ok(file.to_path_buf());
    };

    // 2. resolve it
    let resolved = dunce::canonicalize(existing).map_err(|source| unresolved(existing, source))?;

    // 3. join the rest
    let below = file.components().skip(existing.components().count());
    Ok(below.fold(resolved, |path, name| path.join(name)))
}

/// Reads the settings from the file at `file`. A missing file gives the
/// settings that name nothing. Fails with `Parse`, `PathUnresolved` or
/// `Folders`.
pub fn read_settings(file: &Path) -> Result<UserSettings, SettingsError> {
    // Without this, a link that points at nothing would read as a missing
    // file and give the defaults.
    let path = canonicalize_existing_prefix(file)?;
    // A read takes no lock, because a write replaces the file by a rename.
    let bytes =
        folders::read_from(&path, folders::FROM_THE_START).map_err(SettingsError::Folders)?;
    text_of(bytes.as_deref())
        .and_then(parse_user_settings)
        .map_err(|error| SettingsError::Parse {
            file: file.to_path_buf(),
            error,
        })
}

/// A compare-and-set of one key: the value that the caller expects the
/// file to hold, and the new value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChange<T> {
    pub expected: T,
    pub new: T,
}

/// One edit of the list of host names. Each is valid on any list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEdit {
    /// After it the name is listed. A new name goes to the end.
    Add(HostName),
    /// After it the name is not listed.
    Remove(HostName),
    /// After it `from` is not listed and `to` is. Where `to` is not listed
    /// yet, `to` takes the position of `from`, and otherwise `from` goes and
    /// `to` stays where it is. Where the two are one name, nothing changes.
    Rename { from: HostName, to: HostName },
}

/// A change of the host names: the list that the caller expects the file
/// to hold, and the edits in the order they apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostsChange {
    pub expected: HostNames,
    pub edits: Vec<HostEdit>,
}

/// The keys that a caller changes. A key that is `None` is not changed. A
/// new value of `None` removes `bind` or `public_url` from the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub bind: Option<KeyChange<Option<BindAddress>>>,
    pub public_url: Option<KeyChange<Option<PublicUrl>>>,
    pub hosts: Option<HostsChange>,
}

/// The conflict of a change: the keys whose value in the file differs from
/// the value that the caller expected, and the current settings of the
/// file.
#[derive(Debug, PartialEq, Eq)]
pub struct Conflict {
    pub keys: Vec<UserSettingsKey>,
    pub current: UserSettings,
}

/// What a change did. Each case carries the settings of the file.
#[derive(Debug, PartialEq, Eq)]
pub enum ChangeOutcome {
    Written(UserSettings),
    /// The change asked for what the file already holds.
    Unchanged(UserSettings),
    Conflict(Conflict),
}

/// What a change does to the text of a file.
#[derive(Debug, PartialEq, Eq)]
enum TextChange {
    Changed {
        text: String,
        settings: UserSettings,
    },
    Unchanged(UserSettings),
    Conflict(Conflict),
}

/// Why the new text of a change could not be worked out.
#[derive(Debug, PartialEq, Eq)]
enum ChangeFault {
    InFile(ParseError),
    /// The text that the change made does not read as settings.
    InChangedText {
        text: String,
        error: ParseError,
    },
}

/// Finds each key that `c` names whose value in `in_file` differs from the
/// value that the caller expected.
fn find_conflicting_keys(c: &Change, in_file: &UserSettings) -> Vec<UserSettingsKey> {
    // Typed values are compared, so other quotes in the file, or capitals
    // in a host name, are no change.
    let differs_by_key = [
        (
            UserSettingsKey::Bind,
            c.bind
                .as_ref()
                .is_some_and(|change| change.expected != in_file.bind),
        ),
        (
            UserSettingsKey::PublicUrl,
            c.public_url
                .as_ref()
                .is_some_and(|change| change.expected != in_file.public_url),
        ),
        (
            UserSettingsKey::Hosts,
            c.hosts
                .as_ref()
                .is_some_and(|h| h.expected != in_file.hosts),
        ),
    ];
    differs_by_key
        .into_iter()
        .filter_map(|(k, differs)| differs.then_some(k))
        .collect()
}

/// Returns the position of the entry of list `s` that reads as name `n`.
fn position_of(s: &Sequence, n: &HostName) -> Option<usize> {
    // The file may spell a name with capitals, so the parsed names are
    // compared.
    s.values().position(|entry| {
        scalar_text(&entry)
            .and_then(|t| parse_host_name(&t))
            .as_ref()
            == Some(n)
    })
}

/// Applies edit `e` to list `s` of the file's tree.
fn apply_host_edit(s: &Sequence, e: &HostEdit) {
    match e {
        HostEdit::Add(n) => {
            if position_of(s, n).is_none() {
                s.push(n.as_str());
            }
        }
        HostEdit::Remove(n) => {
            if let Some(i) = position_of(s, n) {
                s.remove(i);
            }
        }
        // A remove followed by an add would move the entry to the end
        // without its comment.
        HostEdit::Rename { from, to } if from == to => {}
        HostEdit::Rename { from, to } => {
            // Setting the entry in place keeps its position and the comment
            // beside it.
            if let (Some(i), None) = (position_of(s, from), position_of(s, to)) {
                s.set(i, to.as_str());
            } else {
                apply_host_edit(s, &HostEdit::Remove(from.clone()));
                apply_host_edit(s, &HostEdit::Add(to.clone()));
            }
        }
    }
}

/// Says whether edit `e` adds a name to a list that holds none.
fn adds_a_name(e: &HostEdit) -> bool {
    match e {
        HostEdit::Add(_) => true,
        HostEdit::Remove(_) => false,
        HostEdit::Rename { from, to } => from != to,
    }
}

/// Applies the edits to the `hosts` key of the `server` section.
fn apply_host_edits(server: &Mapping, edits: &[HostEdit]) {
    // The clone is a second handle of the list in the file's tree.
    let existing = value_of(server, UserSettingsKey::Hosts).and_then(|n| n.as_sequence().cloned());
    // katai writes no `hosts` that names nothing.
    if existing.is_none() && !edits.iter().any(adds_a_name) {
        return;
    }
    let made = || {
        // A list in block style holds one name per line, as a user writes
        // it.
        server.set(UserSettingsKey::Hosts.name(), Sequence::new_pending_block());
        server.get_sequence(UserSettingsKey::Hosts.name())
    };
    // The key holds a list here, because `made` set one where the file had
    // none.
    let Some(list) = existing.or_else(made) else {
        return;
    };
    // The list of the file is edited and never replaced, because a new list
    // would lose the comments inside the old one.
    for e in edits {
        apply_host_edit(&list, e);
    }
}

/// Says whether change `c` puts a value into the file.
fn sets_a_key(c: &Change) -> bool {
    c.bind.as_ref().is_some_and(|k| k.new.is_some())
        || c.public_url.as_ref().is_some_and(|k| k.new.is_some())
        || c.hosts
            .as_ref()
            .is_some_and(|h| h.edits.iter().any(adds_a_name))
}

/// Makes the `server` section in the tree of a file that names none, and
/// returns it.
fn make_section(f: &YamlFile) -> Option<Mapping> {
    let d = f.ensure_document();
    // A file that is only `---` has a document with no mapping in it, and
    // setting the key on the document makes the mapping.
    if d.as_mapping().is_none() {
        d.set(SERVER_SECTION, Mapping::new());
    }
    // The document holds a mapping here, because the read of the file
    // refused every other content.
    d.as_mapping()
        .map(|root| root.entry(SERVER_SECTION).or_insert_mapping())
}

/// Sets key `k` of the `server` section to `new`, or removes the key for
/// `None`.
fn set_or_remove(server: &Mapping, k: UserSettingsKey, new: Option<String>) {
    match new {
        Some(value) => server.set(k.name(), value),
        // The file names only what the user set, so a default is never
        // written.
        None => {
            server.remove(k.name());
        }
    }
}

/// Applies the change of key `k`, whose value the file reads as `in_file`.
/// `as_text` gives the text of a value.
fn apply_key_change<T: PartialEq>(
    server: &Mapping,
    k: UserSettingsKey,
    change: Option<&KeyChange<Option<T>>>,
    in_file: Option<&T>,
    as_text: impl Fn(&T) -> String,
) {
    // A key that already reads as the new value keeps the user's spelling
    // of it, such as quotes, and a key without a value keeps its line.
    if let Some(c) = change.filter(|c| c.new.as_ref() != in_file) {
        set_or_remove(server, k, c.new.as_ref().map(as_text));
    }
}

/// Applies each key that `c` names to the tree of the file, which reads as
/// `in_file`.
fn apply_change(f: &YamlFile, c: &Change, in_file: &UserSettings) {
    let existing = f
        .document()
        .and_then(|d| d.as_mapping())
        .and_then(|root| root.get_mapping(SERVER_SECTION));
    // A change that sets nothing adds no empty `server` to the file.
    let made = || sets_a_key(c).then(|| make_section(f)).flatten();
    let Some(server) = existing.or_else(made) else {
        return;
    };
    apply_key_change(
        &server,
        UserSettingsKey::Bind,
        c.bind.as_ref(),
        in_file.bind.as_ref(),
        |b| b.socket_addr().to_string(),
    );
    apply_key_change(
        &server,
        UserSettingsKey::PublicUrl,
        c.public_url.as_ref(),
        in_file.public_url.as_ref(),
        |u| u.as_str().to_owned(),
    );
    if let Some(h) = &c.hosts {
        apply_host_edits(&server, &h.edits);
    }
}

/// Works out what change `c` does to the text of a settings file. Fails
/// with `InFile` where `text` has a parse error, and with `InChangedText`
/// where the text that the change made does not read as settings.
fn changed_text(text: &str, c: &Change) -> Result<TextChange, ChangeFault> {
    // We parse the text, report a conflict, apply the change to the tree and
    // read the new text back.
    //
    // 1. We read the text's settings, so that a file with a parse error is
    //    refused before anything changes.
    // 2. We report a conflict where a key that the change names differs
    //    from the value that the caller expected (ADR-7).
    // 3. We apply the change to the tree and write the tree as text.
    // 4. We read the new text back. The YAML crate is young, and a text
    //    that does not read would stop the server at its next start. No
    //    known input makes the read fail.

    // 1. parse and read
    let f = parse_strict_yaml(text).map_err(ChangeFault::InFile)?;
    let in_file = parse_settings(text, &f).map_err(ChangeFault::InFile)?;

    // 2. report a conflict
    let keys = find_conflicting_keys(c, &in_file);
    if !keys.is_empty() {
        return Ok(TextChange::Conflict(Conflict {
            keys,
            current: in_file,
        }));
    }

    // 3. change the tree
    apply_change(&f, c, &in_file);
    let new_text = f.to_string();
    if new_text == text {
        return Ok(TextChange::Unchanged(in_file));
    }

    // 4. read the result back
    match parse_user_settings(&new_text) {
        Ok(settings) => Ok(TextChange::Changed {
            text: new_text,
            settings,
        }),
        Err(error) => Err(ChangeFault::InChangedText {
            text: new_text,
            error,
        }),
    }
}

/// Changes the keys that `c` names in the settings file at `file` and
/// keeps the file's comments. Makes the file where it is missing. Returns
/// `Conflict` or `Unchanged` where it wrote nothing. Fails with `Parse`,
/// `RoundTripFailed`, `PathUnresolved` or `Folders`.
pub fn change_settings(file: &Path, c: &Change) -> Result<ChangeOutcome, SettingsError> {
    // 1. We resolve a link first, so that the lock, the read and the write
    //    name the file that it points to. The write replaces a file by a
    //    rename, which would put a plain file where the link was.
    // 2. We read the file again under its lock, because the caller's own
    //    read may be old.
    // 3. We work out the new text.
    // 4. We replace the file, which gives the lock back. Returning without
    //    a write gives it back too.

    // The errors name the path as the caller gave it, which the user typed,
    // and not the path that a link resolves to.
    let parse_error_in = |error| SettingsError::Parse {
        file: file.to_path_buf(),
        error,
    };

    // 1. resolve a link
    let path = canonicalize_existing_prefix(file)?;

    // 2. lock and read
    let locked = folders::lock_for_edit(&path).map_err(SettingsError::Folders)?;
    let text = text_of(locked.bytes()).map_err(parse_error_in)?;

    // 3. work out the new text
    let change = changed_text(text, c).map_err(|fault| match fault {
        ChangeFault::InFile(error) => parse_error_in(error),
        ChangeFault::InChangedText { text, error } => SettingsError::RoundTripFailed {
            file: file.to_path_buf(),
            text,
            error,
        },
    })?;

    // 4. replace the file
    match change {
        TextChange::Changed { text, settings } => {
            locked
                .replace(text.as_bytes())
                .map_err(SettingsError::Folders)?;
            Ok(ChangeOutcome::Written(settings))
        }
        TextChange::Unchanged(settings) => Ok(ChangeOutcome::Unchanged(settings)),
        TextChange::Conflict(conflict) => Ok(ChangeOutcome::Conflict(conflict)),
    }
}
