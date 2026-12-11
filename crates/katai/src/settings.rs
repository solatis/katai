//! katai's settings file: the three keys of the server as typed values with
//! their defaults, and the change of single keys that keeps the user's
//! comments.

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

/// The address that the server binds where the file names none, which ADR-7
/// gives: the loopback address, port 5282.
const DEFAULT_BIND: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 5282);
/// The section of the file that holds every key the program knows (ADR-7).
const SERVER_SECTION: &str = "server";
/// The schemes that a public URL may have, which are those a browser
/// opens as a page. The parse and the message of a wrong value both read
/// them.
const PUBLIC_URL_SCHEMES: [&str; 2] = ["http", "https"];

/// Spells the key `name` with its section in front, as `server.bind`.
fn with_section(section: &str, name: &str) -> String {
    format!("{section}.{name}")
}

/// When a change of a key holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakesEffect {
    AtOnce,
    /// The server binds its address once, when it starts.
    AtNextStart,
}

/// One of the keys of the settings file that the program knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Bind,
    PublicUrl,
    Hosts,
}

impl Key {
    /// The keys that the program knows, which are the keys that `server` may
    /// hold.
    const ALL: [Key; 3] = [Key::Bind, Key::PublicUrl, Key::Hosts];

    /// Returns the key's name inside the `server` section, as the file spells it.
    fn name(self) -> &'static str {
        match self {
            Self::Bind => "bind",
            Self::PublicUrl => "public_url",
            Self::Hosts => "hosts",
        }
    }

    /// Returns the key's name with its section in front, as `server.bind`.
    fn name_with_section(self) -> String {
        with_section(SERVER_SECTION, self.name())
    }

    /// Says when a change of the key holds (ADR-7).
    pub fn takes_effect(self) -> TakesEffect {
        match self {
            // A new address can cut off the device that changed it, so it
            // waits for the next start.
            Self::Bind => TakesEffect::AtNextStart,
            Self::PublicUrl | Self::Hosts => TakesEffect::AtOnce,
        }
    }
}

/// The address that links are printed with: an absolute address with the
/// scheme `http` or `https` and a host. Only `parse_public_url` builds one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicUrl(Url);

impl PublicUrl {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// Parses `text` as a public URL. Returns `None` where it is no absolute
/// address, has another scheme or has no host.
pub fn parse_public_url(text: &str) -> Option<PublicUrl> {
    Url::parse(text)
        // The crate's reason is dropped, because `Mistake::WrongValue` names
        // the key, and its message says what the key takes.
        .ok()
        // The crate also accepts `ftp://x.example` and `mailto:a@b.c`, which
        // no browser opens as a page. The crate refuses an `http` or
        // `https` address without a host, so the scheme alone is checked.
        .filter(|u| PUBLIC_URL_SCHEMES.contains(&u.scheme()))
        .map(PublicUrl)
}

/// A name that the server answers under beside the loopback names, the
/// address of `bind` and the host of `public_url` (ADR-7): a host name, an
/// IPv4 address or an IPv6 address in brackets, in lower case. Only
/// `parse_host_name` builds one, so two names are equal when they name the
/// same host, and a name is written into the file in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostName(String);

impl HostName {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Parses `text` as a host name. Returns `None` where it holds a scheme, a
/// port, a path or a space, or is empty. A dot at the end of a name is left
/// out, so `katai.lan.` gives `katai.lan`.
pub fn parse_host_name(text: &str) -> Option<HostName> {
    // The crate lowers the case and writes a name outside ASCII as punycode,
    // so `Third.LAN` and `third.lan` become one name. Its reason for a
    // refusal is dropped, because `Mistake::WrongValue` names the key, and
    // its message says what the key takes.
    let name = Host::parse(text).ok()?.to_string();
    // The crate keeps the dot that ends a full name in DNS, and `katai.lan.`
    // names the same host as `katai.lan`. A text that is only a dot names
    // no host.
    let name = name.strip_suffix('.').unwrap_or(&name);
    (!name.is_empty()).then(|| HostName(name.to_owned()))
}

/// The address that the server binds, as the settings file can hold it: an
/// IPv4 or IPv6 address with a port. Only `parse_bind_address` builds one,
/// from a text, so it carries no flow information. The text of an address
/// cannot hold one, and an address that carried one would not read back
/// from the file as it was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindAddress(SocketAddr);

impl BindAddress {
    pub fn socket_addr(self) -> SocketAddr {
        self.0
    }
}

/// Parses `text` as an address to bind. Returns `None` where it is no IP
/// address with a port, as for a name such as `localhost:5282`.
pub fn parse_bind_address(text: &str) -> Option<BindAddress> {
    // The standard library's reason is dropped, because
    // `Mistake::WrongValue` names the key, and its message says what the
    // key takes.
    SocketAddr::from_str(text).ok().map(BindAddress)
}

/// The names of `hosts`, each once, in the order of the file. The default
/// is an empty list. Only `parse_hosts_key` builds a list with names, and
/// it refuses a name twice, so an edit by name always means one entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostNames(Vec<HostName>);

impl HostNames {
    pub fn as_slice(&self) -> &[HostName] {
        &self.0
    }
}

/// The settings of the server as the settings file names them. A `bind` of
/// `None` says that the file names no address. The default then holds, and
/// no change writes it into the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub bind: Option<BindAddress>,
    pub public_url: Option<PublicUrl>,
    pub hosts: HostNames,
}

impl Settings {
    /// Returns the address that the server binds: the one that the file
    /// names, or the loopback address on port 5282.
    pub fn bind_or_default(&self) -> SocketAddr {
        self.bind.map_or(DEFAULT_BIND, BindAddress::socket_addr)
    }
}

/// What is wrong in the text of a settings file. A line and a column count
/// from 1.
#[derive(Debug, PartialEq, Eq)]
pub enum Mistake {
    /// The file's bytes are no UTF-8 text. `line` is the line of the first
    /// byte that is none.
    NotUtf8 { line: usize },
    /// The text is no YAML: the library's parser refused it, or the
    /// library's validator, which is the strict check that runs after the
    /// parser. `line_and_column` is where the library gives a place.
    NotYaml {
        line_and_column: Option<(usize, usize)>,
        message: String,
    },
    /// The file holds more than one document. `line` is where the second
    /// one starts.
    SeveralDocuments { line: usize },
    /// The file's content is a list or a single value and no mapping of keys.
    RootNotMapping { line: usize },
    /// `server` holds a list or a single value and no mapping of keys.
    ServerNotMapping { line: usize },
    /// The file holds a key that the program does not know. `key` is its
    /// name with its section, as `server.bnid`, or alone where it stands at
    /// the top of the file.
    UnknownKey { key: String, line: usize },
    /// A known key holds a value of the wrong kind, such as `bind: yes`.
    /// `found` is the value's text as the file has it.
    WrongValue {
        key: Key,
        line: usize,
        found: String,
    },
    /// `hosts` lists a name twice. `line` is the line of the second entry.
    HostListedTwice { name: HostName, line: usize },
}

/// Says what the file may hold as the value of key `k`, for the message of
/// a wrong value.
fn expected_value(k: Key) -> String {
    match k {
        Key::Bind => format!("a socket address such as `{DEFAULT_BIND}`"),
        Key::PublicUrl => {
            let [first, second] = PUBLIC_URL_SCHEMES;
            format!("an address that starts with `{first}://` or `{second}://`")
        }
        Key::Hosts => "a list of host names, each without a scheme, a port or a path".to_owned(),
    }
}

impl fmt::Display for Mistake {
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
                Key::ALL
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
                Key::Hosts.name_with_section(),
                name.as_str()
            ),
        }
    }
}

/// What failed while katai read or changed the settings file.
#[derive(Debug)]
pub enum SettingsError {
    Mistake {
        file: PathBuf,
        mistake: Mistake,
    },
    /// The path of the settings file cannot be resolved, as when the file
    /// is a link that points at nothing or lies in a folder that may not be
    /// read. `part` is the file or the folder on the way to it that could
    /// not be resolved.
    PathUnresolved {
        file: PathBuf,
        part: PathBuf,
        source: io::Error,
    },
    /// The text that a change would write does not read as settings, so
    /// nothing was written. The file at `file` is as it was, and the mistake
    /// is in `text`, which katai made.
    ChangedTextRefused {
        file: PathBuf,
        text: String,
        mistake: Mistake,
    },
    /// The folders module could not read, lock or write the file.
    Folders(FoldersError),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mistake { file, mistake } => write!(f, "{}: {mistake}", file.display()),
            Self::PathUnresolved { file, part, source } => write!(
                f,
                "cannot find the file that the settings file {} leads to, because {} cannot be resolved: {source}",
                file.display(),
                part.display()
            ),
            Self::ChangedTextRefused { file, mistake, .. } => write!(
                f,
                "the change of {} was not written and the file is unchanged, because the text that katai made for it does not read as settings: {mistake}",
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
            Self::Mistake { .. } | Self::ChangedTextRefused { .. } => None,
        }
    }
}

/// Returns the line of `text`, counted from 1, at which `range` starts.
fn line_of(text: &str, range: TextPosition) -> usize {
    byte_offset_to_line_column(text, range.start as usize).line
}

/// Builds the mistake of a text that the library's parser refused.
fn parser_mistake(e: YamlError) -> Mistake {
    match e {
        YamlError::Parse {
            message,
            line,
            column,
        } => Mistake::NotYaml {
            line_and_column: line.zip(column),
            message,
        },
        // The parse of a text fails only with `Parse`. The other cases
        // belong to other calls of the library, such as a read of a file.
        // The match has to name them, and they give a mistake without a
        // place.
        other => Mistake::NotYaml {
            line_and_column: None,
            message: other.to_string(),
        },
    }
}

/// Parses `text` as a settings file. Fails with `NotYaml` where the parser
/// or the strict check refuses the text, and with `SeveralDocuments` where
/// the text holds more than one document.
fn parse_strict_yaml(text: &str) -> Result<YamlFile, Mistake> {
    // The library's parser is lenient, so the text passes three checks
    // before a tree is returned.
    //
    // 1. We parse the text, and the parser's own error is the mistake.
    // 2. We run the library's strict check on each document. The parser
    //    accepts a tab as indentation and a key given twice, and reads the
    //    first of two equal keys, so without this check a second `bind`
    //    would be ignored without a word.
    // 3. We refuse a file with more than one document, which neither check
    //    reports. This comes last, so a file whose second document holds an
    //    error is reported with that error.

    // 1. parse the text
    let f = YamlFile::from_str(text).map_err(parser_mistake)?;

    // 2. run the strict check
    let violations = f
        .documents()
        .flat_map(|d| Validator::new().validate(&d))
        // A warning of the check marks text that is valid YAML, such as the
        // word `yes`, which an older YAML read as a boolean, so only an
        // error refuses the file.
        .filter(|v| v.severity == Severity::Error);
    // One line names one mistake, and the user fixes the file from the top,
    // so the violation that starts first is the one reported. A violation
    // for which the library gives no place counts as the first.
    if let Some(v) = violations.min_by_key(|v| v.text_range.map(|r| r.start)) {
        return Err(Mistake::NotYaml {
            line_and_column: v.text_range.map(|r| {
                let p = byte_offset_to_line_column(text, r.start as usize);
                (p.line, p.column)
            }),
            message: v.message,
        });
    }

    // 3. refuse several documents
    if let Some(second) = f.documents().nth(1) {
        return Err(Mistake::SeveralDocuments {
            line: line_of(text, second.byte_range()),
        });
    }
    Ok(f)
}

/// Returns the text of a plain or quoted scalar, or `None` for a list, a
/// mapping, a tagged value or an alias.
fn scalar_text(n: &YamlNode) -> Option<String> {
    // The text is returned as written, so `12` and `yes` reach the key's own
    // parse as text and fail there, and YAML's own typing of a value plays
    // no part.
    n.as_scalar().map(Scalar::as_string)
}

/// Checks that mapping `m` holds no key other than `known`. Fails with
/// `UnknownKey` for the first other key, named with `section` in front
/// where `m` is a section.
fn refuse_unknown_keys(
    text: &str,
    m: &Mapping,
    section: Option<&str>,
    known: &[&str],
) -> Result<(), Mistake> {
    for k in m.keys() {
        // A key that is no scalar, such as a list used as a key, is unknown
        // too, and the mistake names it by its text as the file has it.
        let name = scalar_text(&k).unwrap_or_else(|| k.to_string().trim().to_owned());
        if !known.contains(&name.as_str()) {
            return Err(Mistake::UnknownKey {
                line: line_of(text, k.byte_range()),
                key: section.map_or(name.clone(), |s| with_section(s, &name)),
            });
        }
    }
    Ok(())
}

/// Returns the `server` section of a parsed file, or `None` where the file
/// has no content, no `server` key or a `server` key with no value. Fails
/// with `RootNotMapping` or `ServerNotMapping` where one of the two holds a
/// list or a single value, and with `UnknownKey` where the file or the
/// section holds a key that the program does not know.
fn server_section(text: &str, f: &YamlFile) -> Result<Option<Mapping>, Mistake> {
    // A file that is empty or holds only comments has no document, and reads
    // as the defaults.
    let Some(d) = f.document() else {
        return Ok(None);
    };
    let Some(root) = d.as_mapping() else {
        // The document gives a value with a tag, such as `!!str katai`, as
        // the list or the scalar inside it.
        let content = d
            .as_sequence()
            .map(YamlNode::Sequence)
            .or_else(|| d.as_scalar().map(YamlNode::Scalar));
        // A file that is only `---` has a document with no content. The
        // strict check of `parse_strict_yaml` already refused an alias, the
        // only other content, because the file holds no anchor for it.
        return content.map_or(Ok(None), |n| {
            Err(Mistake::RootNotMapping {
                // The document's own range starts at the comments above
                // its content, so the line is that of the content itself.
                line: line_of(text, n.byte_range()),
            })
        });
    };
    // `server` is the one key that the top of the file may hold, so a `bind`
    // outside its section is named as unknown and does not pass without
    // effect.
    refuse_unknown_keys(text, &root, None, &[SERVER_SECTION])?;
    let Some(server) = root.get(SERVER_SECTION) else {
        return Ok(None);
    };
    // YAML reads `server:` with every line under it commented out as null,
    // which is how a user's template starts.
    if server.as_scalar().is_some_and(Scalar::is_null) {
        return Ok(None);
    }
    let Some(section) = server.as_mapping() else {
        return Err(Mistake::ServerNotMapping {
            line: line_of(text, server.byte_range()),
        });
    };
    refuse_unknown_keys(
        text,
        section,
        Some(SERVER_SECTION),
        &Key::ALL.map(Key::name),
    )?;
    Ok(Some(section.clone()))
}

/// Returns the value of key `k` in the `server` section, or `None` where the
/// key is absent or has no value.
fn value_of(server: &Mapping, k: Key) -> Option<YamlNode> {
    server
        .get(k.name())
        // `bind:` with nothing after it reads as the default, as an absent
        // key does.
        .filter(|n| !n.as_scalar().is_some_and(Scalar::is_null))
}

/// Builds the mistake of value `n` of key `k`, with the value's line and
/// its text as the file has it.
fn wrong_value(text: &str, k: Key, n: &YamlNode) -> Mistake {
    Mistake::WrongValue {
        key: k,
        line: line_of(text, n.byte_range()),
        found: n.to_string().trim().to_owned(),
    }
}

/// Parses value `n` of key `k` with `parse`, which takes the text of a
/// scalar. Fails with `WrongValue` where `n` is no scalar or `parse`
/// refuses its text.
fn parse_scalar<T>(
    text: &str,
    k: Key,
    n: &YamlNode,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<T, Mistake> {
    scalar_text(n)
        .and_then(|t| parse(&t))
        .ok_or_else(|| wrong_value(text, k, n))
}

/// Parses the address to bind from the `server` section. Returns `None`
/// where the key is absent, and fails with `WrongValue` where its value is
/// no socket address.
fn parse_bind_key(text: &str, server: &Mapping) -> Result<Option<BindAddress>, Mistake> {
    value_of(server, Key::Bind)
        .map(|n| parse_scalar(text, Key::Bind, &n, parse_bind_address))
        .transpose()
}

/// Parses the public URL from the `server` section. Returns `None` where
/// the key is absent, and fails with `WrongValue` where its value is no
/// public URL.
fn parse_public_url_key(text: &str, server: &Mapping) -> Result<Option<PublicUrl>, Mistake> {
    value_of(server, Key::PublicUrl)
        .map(|n| parse_scalar(text, Key::PublicUrl, &n, parse_public_url))
        .transpose()
}

/// Parses the further host names from the `server` section, in the order of
/// the file. Returns an empty list where the key is absent. Fails with
/// `WrongValue` where the value is no list or an entry is no host name, and
/// with `HostListedTwice` where two entries are one name.
fn parse_hosts_key(text: &str, server: &Mapping) -> Result<HostNames, Mistake> {
    let Some(n) = value_of(server, Key::Hosts) else {
        return Ok(HostNames::default());
    };
    let list = n
        .as_sequence()
        .ok_or_else(|| wrong_value(text, Key::Hosts, &n))?;
    let mut names = Vec::new();
    for entry in list.values() {
        // The line is the entry's own and not the key's, so the user finds
        // the bad name in a long list.
        let name = parse_scalar(text, Key::Hosts, &entry, parse_host_name)?;
        // The parsed names are compared, so `Katai.LAN` and `katai.lan`
        // count as one name.
        if names.contains(&name) {
            return Err(Mistake::HostListedTwice {
                name,
                line: line_of(text, entry.byte_range()),
            });
        }
        names.push(name);
    }
    Ok(HostNames(names))
}

/// Parses the three settings from a parsed file. Fails with the first
/// mistake, in this order: the form of the file, an unknown key at the top,
/// the form of `server`, an unknown key in `server`, then `bind`,
/// `public_url` and `hosts`.
fn parse_settings(text: &str, f: &YamlFile) -> Result<Settings, Mistake> {
    let Some(server) = server_section(text, f)? else {
        return Ok(Settings::default());
    };
    Ok(Settings {
        bind: parse_bind_key(text, &server)?,
        public_url: parse_public_url_key(text, &server)?,
        hosts: parse_hosts_key(text, &server)?,
    })
}

/// Reads the settings from the text of a settings file. An empty text gives
/// the settings that name nothing. Fails with the first `Mistake` and reads
/// no key of a file that has one.
pub fn settings_of_text(text: &str) -> Result<Settings, Mistake> {
    parse_settings(text, &parse_strict_yaml(text)?)
}

/// Returns the bytes of a settings file as text, or the empty text where no
/// file was there. Fails with `NotUtf8`.
fn text_of(bytes: Option<&[u8]>) -> Result<&str, Mistake> {
    // A server without a settings file is the simple case, so a missing
    // file reads as an empty one.
    let bytes = bytes.unwrap_or_default();
    str::from_utf8(bytes).map_err(|e| Mistake::NotUtf8 {
        // The bytes before the first bad one end in the line that holds it.
        line: bytes[..e.valid_up_to()].split(|b| *b == b'\n').count(),
    })
}

/// Returns the file that the settings are read from and written to: the
/// path of `file` with every symbolic link in it followed, as far as the
/// path exists. Fails with `PathUnresolved` where the file, or a folder on
/// the way to it, is a link that points at nothing, or where the path
/// cannot be looked at.
fn resolve_link(file: &Path) -> Result<PathBuf, SettingsError> {
    // We resolve the part of the path that exists and put the rest back
    // behind it.
    //
    // 1. We walk from the file up to the first part of the path that has an
    //    entry on the disk, a link that points at nothing included. A user's
    //    whole settings folder can be a link into dotfiles that are not
    //    there yet, and the file itself then has no entry.
    // 2. We resolve that part, which follows every link in it and fails
    //    where one points at nothing.
    // 3. We join the names below that part to the resolved path, so that a
    //    file that is not there yet keeps its name in its real folder.
    let unresolved = |part: &Path, source| SettingsError::PathUnresolved {
        file: file.to_path_buf(),
        part: part.to_path_buf(),
        source,
    };

    // 1. find the part that exists
    let existing = file
        .ancestors()
        // The check does not follow a link, so a link that points at
        // nothing counts as there.
        .find_map(|part| match fs::symlink_metadata(part) {
            Ok(_) => Some(Ok(part)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            // Another fault, such as a folder that the user may not read,
            // would fail a read or a write of that path too.
            Err(source) => Some(Err(unresolved(part, source))),
        })
        .transpose()?;
    // Only a relative path gets here, such as `a/config.yaml` where no `a`
    // exists, because an absolute path always has its root. Such a path
    // holds no link.
    let Some(existing) = existing else {
        return Ok(file.to_path_buf());
    };

    // 2. resolve it
    // The path is resolved by dunce, which is how the folders module
    // resolves a path, so the crate resolves a path in one way.
    let resolved = dunce::canonicalize(existing).map_err(|source| unresolved(existing, source))?;

    // 3. join the rest
    let below = file.components().skip(existing.components().count());
    Ok(below.fold(resolved, |path, name| path.join(name)))
}

/// Reads the settings from the file at `file`, through a link where it is
/// one. A missing file gives the settings that name nothing. Takes no lock.
/// Fails with `PathUnresolved`, with `Folders` where the file cannot be
/// read, or with `Mistake`, which names the file, where the file has a
/// mistake.
pub fn read_settings(file: &Path) -> Result<Settings, SettingsError> {
    // A link that points at nothing would otherwise read as a missing file
    // and give the defaults, while a change of the same path is refused, so
    // the read refuses it too.
    let place = resolve_link(file)?;
    // A read that no write follows takes no lock, because the file is
    // replaced by a rename and is never half written.
    let bytes = folders::read_whole(&place).map_err(SettingsError::Folders)?;
    text_of(bytes.as_deref())
        .and_then(settings_of_text)
        // The error names the path as the caller gave it, which is the one
        // that the user knows, and not the file that a link leads to.
        .map_err(|mistake| SettingsError::Mistake {
            file: file.to_path_buf(),
            mistake,
        })
}

/// A change of one key: the value that the caller read and the value that
/// it wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChange<T> {
    pub read: T,
    pub wanted: T,
}

/// One edit of the list of host names. Each is defined by what holds after
/// it, so it is valid on any list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEdit {
    /// After it the name is listed. A new name goes to the end.
    Add(HostName),
    /// After it the name is not listed.
    TakeOut(HostName),
    /// Changes the name `from` into `to`. After it `from` is not listed
    /// and `to` is. The entry keeps its place where `from` was listed and
    /// `to` was not. Where `from` and `to` are one name, nothing changes.
    Rename { from: HostName, to: HostName },
}

/// A change of the host names: the list that the caller read, and the edits
/// in the order they apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostsChange {
    pub read: HostNames,
    pub edits: Vec<HostEdit>,
}

/// The keys that a caller changes. A key that is `None` is not changed. For
/// `bind` and `public_url`, a wanted `None` takes the key out of the file,
/// which is back to the default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub bind: Option<KeyChange<Option<BindAddress>>>,
    pub public_url: Option<KeyChange<Option<PublicUrl>>>,
    pub hosts: Option<HostsChange>,
}

/// The refusal of a change. `keys` are the keys whose value in the file
/// differs from the value that the caller read, and `in_file` holds the
/// file's settings.
#[derive(Debug, PartialEq, Eq)]
pub struct ChangedMeanwhile {
    pub keys: Vec<Key>,
    pub in_file: Settings,
}

/// What a change did.
#[derive(Debug, PartialEq, Eq)]
pub enum ChangeOutcome {
    /// The file was written and now reads as these settings.
    Written(Settings),
    /// The change asked for what the file already holds, so nothing was
    /// written, and the file reads as these settings.
    Unchanged(Settings),
    /// Nothing was written, because a key changed meanwhile.
    Refused(ChangedMeanwhile),
}

/// What a change does to the text of a file: the new text with the
/// settings it reads as, the same text, or the refusal.
#[derive(Debug, PartialEq, Eq)]
enum TextChange {
    To { text: String, settings: Settings },
    Unchanged(Settings),
    Refused(ChangedMeanwhile),
}

/// Why the new text of a change could not be worked out.
#[derive(Debug, PartialEq, Eq)]
enum ChangeFault {
    /// The text of the file has a mistake.
    InFile(Mistake),
    /// The text that the change made does not read as settings.
    InChangedText { text: String, mistake: Mistake },
}

/// Returns each key that `c` names whose value in `in_file` differs from
/// the value that the caller read.
fn keys_changed_meanwhile(c: &Change, in_file: &Settings) -> Vec<Key> {
    // Typed values are compared, so a respelling in the file, such as other
    // quotes or capitals in a host name, is no change.
    let changed_meanwhile = [
        (
            Key::Bind,
            // A `bind` that the file does not name differs from one that it
            // names with the default's value.
            c.bind.as_ref().is_some_and(|k| k.read != in_file.bind),
        ),
        (
            Key::PublicUrl,
            c.public_url
                .as_ref()
                .is_some_and(|k| k.read != in_file.public_url),
        ),
        (
            Key::Hosts,
            c.hosts.as_ref().is_some_and(|h| h.read != in_file.hosts),
        ),
    ];
    changed_meanwhile
        .into_iter()
        .filter_map(|(k, changed_meanwhile)| changed_meanwhile.then_some(k))
        .collect()
}

/// Returns the position of the entry of list `s` that reads as name `n`.
fn position_of(s: &Sequence, n: &HostName) -> Option<usize> {
    // The file may spell the name with capitals, so each entry is parsed
    // and the parsed names are compared.
    //
    // Every entry parses and no name is listed twice, because
    // `changed_text` reads the settings before any edit, and that read
    // refuses either fault.
    s.values().position(|entry| {
        scalar_text(&entry)
            .and_then(|t| parse_host_name(&t))
            .as_ref()
            == Some(n)
    })
}

/// Applies edit `e` to list `s` of the file's tree, entry by entry, so that
/// the comment beside every other entry stays.
fn apply_host_edit(s: &Sequence, e: &HostEdit) {
    match e {
        HostEdit::Add(n) => {
            // A name that is listed is not added again, so the edit holds
            // on any list and the list keeps each name once.
            if position_of(s, n).is_none() {
                s.push(n.as_str());
            }
        }
        HostEdit::TakeOut(n) => {
            if let Some(i) = position_of(s, n) {
                s.remove(i);
            }
        }
        // The name is already what the edit asks for. A take-out followed
        // by an add would move the entry to the end without its comment.
        HostEdit::Rename { from, to } if from == to => {}
        HostEdit::Rename { from, to } => {
            // Where `from` is listed and `to` is not, the entry is set in
            // place, which keeps its place and the comment beside it.
            if let (Some(i), None) = (position_of(s, from), position_of(s, to)) {
                s.set(i, to.as_str());
            } else {
                apply_host_edit(s, &HostEdit::TakeOut(from.clone()));
                apply_host_edit(s, &HostEdit::Add(to.clone()));
            }
        }
    }
}

/// Says whether edit `e` adds a name to a list that holds none.
fn adds_a_name(e: &HostEdit) -> bool {
    match e {
        HostEdit::Add(_) => true,
        HostEdit::TakeOut(_) => false,
        HostEdit::Rename { from, to } => from != to,
    }
}

/// Applies the edits to the `hosts` key of the `server` section.
fn apply_host_edits(server: &Mapping, edits: &[HostEdit]) {
    // The clone is a second handle of the list in the file's tree, so an
    // edit of it changes the tree.
    let existing = value_of(server, Key::Hosts).and_then(|n| n.as_sequence().cloned());
    // An edit that adds no name does nothing to a key with no list, so that
    // katai writes no `hosts` that names nothing.
    if existing.is_none() && !edits.iter().any(adds_a_name) {
        return;
    }
    let made = || {
        // A `hosts` that is absent or has no value gets an empty list in
        // block style, so that the names are written one per line as a user
        // writes them, and the commented-out lines under a `hosts:` without
        // a value stay.
        server.set(Key::Hosts.name(), Sequence::new_pending_block());
        server.get_sequence(Key::Hosts.name())
    };
    // A list that the file holds is kept and edited, also an empty one such
    // as `[]`, so the comment lines around it stay. The key holds a list
    // here, because `made` set one where the file had none.
    let Some(list) = existing.or_else(made) else {
        return;
    };
    // The list of the file is edited and never replaced, because a new list
    // would lose the comments inside the old one. Edits that add a name and
    // take it out again leave `hosts: []`, which is how the library writes
    // a list without an entry.
    for e in edits {
        apply_host_edit(&list, e);
    }
}

/// Says whether change `c` puts a value into the file, as opposed to a
/// change that only takes values out or names no key.
fn sets_a_key(c: &Change) -> bool {
    c.bind.as_ref().is_some_and(|k| k.wanted.is_some())
        || c.public_url.as_ref().is_some_and(|k| k.wanted.is_some())
        || c.hosts
            .as_ref()
            .is_some_and(|h| h.edits.iter().any(adds_a_name))
}

/// Makes the `server` section in the tree of a file that has none, or whose
/// `server` has no value, and returns it. The section goes below the
/// comments that the file holds. Where `server:` has only commented-out
/// lines under it, those lines stay below the first key that the section
/// gets.
fn make_section(f: &YamlFile) -> Option<Mapping> {
    let d = f.ensure_document();
    // A file that is only `---` has a document with no mapping in it, so
    // the key is set on the document, which makes the mapping.
    if d.as_mapping().is_none() {
        d.set(SERVER_SECTION, Mapping::new());
    }
    // The document holds a mapping here, because the read of the file
    // refused every other content and the lines above made one where the
    // document had none.
    d.as_mapping()
        // The library puts the new mapping in the place of a `server` that
        // has no value.
        .map(|root| root.entry(SERVER_SECTION).or_insert_mapping())
}

/// Sets key `k` of the `server` section to `wanted`, or takes the key out
/// for `None`.
fn set_or_take_out(server: &Mapping, k: Key, wanted: Option<String>) {
    match wanted {
        // The library quotes a value that YAML would read as something
        // else, such as `[::]:5282`, which opens a list.
        Some(value) => server.set(k.name(), value),
        // The key is taken out, so that the file names only what the user
        // set and a default is never written.
        None => {
            server.remove(k.name());
        }
    }
}

/// Applies the change of key `k`, whose value the file reads as `in_file`,
/// to the `server` section. `as_text` gives the text that the file holds
/// for a value.
fn apply_key_change<T: PartialEq>(
    server: &Mapping,
    k: Key,
    change: Option<&KeyChange<Option<T>>>,
    in_file: Option<&T>,
    as_text: impl Fn(&T) -> String,
) {
    // A key whose wanted value the file already reads as stays as the file
    // spells it. Setting it again would respell it, as `https://k.example`
    // into `https://k.example/`, and taking out a key without a value, as
    // `bind: # later`, would lose its line.
    if let Some(c) = change.filter(|c| c.wanted.as_ref() != in_file) {
        set_or_take_out(server, k, c.wanted.as_ref().map(as_text));
    }
}

/// Applies each key that `c` names to the tree of the file, which reads as
/// `in_file`.
fn apply_change(f: &YamlFile, c: &Change, in_file: &Settings) {
    let existing = f
        .document()
        .and_then(|d| d.as_mapping())
        .and_then(|root| root.get_mapping(SERVER_SECTION));
    // A file with no content or no `server` gets the section. It is made
    // only where the change sets a key, so a change that sets nothing adds
    // no empty `server` to the file.
    let made = || sets_a_key(c).then(|| make_section(f)).flatten();
    let Some(server) = existing.or_else(made) else {
        return;
    };
    apply_key_change(
        &server,
        Key::Bind,
        c.bind.as_ref(),
        in_file.bind.as_ref(),
        |b| b.socket_addr().to_string(),
    );
    apply_key_change(
        &server,
        Key::PublicUrl,
        c.public_url.as_ref(),
        in_file.public_url.as_ref(),
        |u| u.as_str().to_owned(),
    );
    if let Some(h) = &c.hosts {
        apply_host_edits(&server, &h.edits);
    }
}

/// Works out what change `c` does to the text of a settings file. Returns
/// one of three results: `To` with the new text and the settings that it
/// reads as, `Unchanged` where the text stays the same, or `Refused` where
/// a key that `c` names has another value in `text` than the value that
/// the caller read. Fails with `InFile` where `text` has a mistake, so
/// that a file with a mistake is not changed, and with `InChangedText`
/// where the new text does not read as settings.
fn changed_text(text: &str, c: &Change) -> Result<TextChange, ChangeFault> {
    // We read the file's settings, refuse where a named key changed
    // meanwhile, change the tree and read the result back (ADR-7).
    //
    // 1. We parse the text and read its settings, so that a file with a
    //    mistake is refused before anything changes.
    // 2. We compare each key that the change names with the value that the
    //    caller read, and return the refusal where one differs. This comes
    //    before the first edit, so a refused change leaves the tree as it
    //    was.
    // 3. We apply the change to the tree and write the tree as text. Where
    //    that text is the old text, the change asked for what the file
    //    holds, and we return that nothing changes, so that the caller
    //    writes no file for it.
    // 4. We read the settings from the new text and return both. The caller
    //    then gets what a later read of the file gives. A new text that
    //    does not read as settings is katai's own fault, so it fails with a
    //    case of its own, which carries that text, and is never returned. No known input reaches that
    //    case. It guards against a fault of the YAML crate, which is young
    //    and could write a tree as a text that it does not read again.

    // 1. parse and read
    let f = parse_strict_yaml(text).map_err(ChangeFault::InFile)?;
    let in_file = parse_settings(text, &f).map_err(ChangeFault::InFile)?;

    // 2. refuse where a key changed meanwhile
    let keys = keys_changed_meanwhile(c, &in_file);
    if !keys.is_empty() {
        return Ok(TextChange::Refused(ChangedMeanwhile { keys, in_file }));
    }

    // 3. change the tree
    apply_change(&f, c, &in_file);
    let new_text = f.to_string();
    if new_text == text {
        return Ok(TextChange::Unchanged(in_file));
    }

    // 4. read the result back
    match settings_of_text(&new_text) {
        Ok(settings) => Ok(TextChange::To {
            text: new_text,
            settings,
        }),
        Err(mistake) => Err(ChangeFault::InChangedText {
            text: new_text,
            mistake,
        }),
    }
}

/// Changes the keys that `c` names in the settings file at `file` and
/// writes the file whole. Every comment stays in place, except the comment
/// beside a key or a host name that the change takes out. Holds the file's
/// lock from before the read until after the write, so that two changes do
/// not lose each other's work. Makes the file and its folder where they are
/// missing, and writes through a symbolic link. Returns `Refused`, and
/// writes nothing, where a key that `c` names was changed in the file since
/// the caller read it. Returns `Unchanged`, and writes nothing, where `c`
/// asks for what the file already holds. Fails with `Mistake` where the
/// file has one, with `ChangedTextRefused` where the new text does not read
/// as settings, with `PathUnresolved`, and with `Folders` for a fault of
/// the lock, the read or the write.
pub fn change_settings(file: &Path, c: &Change) -> Result<ChangeOutcome, SettingsError> {
    // We read the file again under its lock, work out the new text, and
    // replace the file that the path leads to (ADR-7).
    //
    // 1. We resolve a link to the file that it points to, first, so that
    //    the lock, the read and the write name one file. The write replaces
    //    a file by a rename, which would put a plain file where the link
    //    was.
    // 2. We take the file's lock and read the file under it, because the
    //    caller's own read may be old, and a second change must not read
    //    before this one wrote.
    // 3. We work out the new text.
    // 4. We replace the file with the new text, which also gives the lock
    //    back. Where a key changed meanwhile, or the change changes
    //    nothing, we write nothing, and returning drops the locked file,
    //    which gives the lock back too.

    // An error names the path as the caller gave it, which is the one that
    // the user knows, and not the file that a link leads to.
    let mistake_in = |mistake| SettingsError::Mistake {
        file: file.to_path_buf(),
        mistake,
    };

    // 1. resolve a link
    let place = resolve_link(file)?;

    // 2. lock and read
    let locked = folders::lock_for_edit(&place).map_err(SettingsError::Folders)?;
    let text = text_of(locked.bytes()).map_err(mistake_in)?;

    // 3. work out the new text
    let change = changed_text(text, c).map_err(|fault| match fault {
        ChangeFault::InFile(mistake) => mistake_in(mistake),
        ChangeFault::InChangedText { text, mistake } => SettingsError::ChangedTextRefused {
            file: file.to_path_buf(),
            text,
            mistake,
        },
    })?;

    // 4. replace the file
    match change {
        TextChange::To { text, settings } => {
            locked
                .replace(text.as_bytes())
                .map_err(SettingsError::Folders)?;
            Ok(ChangeOutcome::Written(settings))
        }
        TextChange::Unchanged(settings) => Ok(ChangeOutcome::Unchanged(settings)),
        TextChange::Refused(refusal) => Ok(ChangeOutcome::Refused(refusal)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::fs;
    use std::thread;
    use tempfile::TempDir;

    /// Makes a temporary folder and the path of a settings file in it,
    /// which holds `text` or is missing for `None`.
    fn settings_file(text: Option<&str>) -> (TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config.yaml");
        if let Some(t) = text {
            fs::write(&file, t).unwrap();
        }
        (tmp, file)
    }

    fn bind(text: &str) -> BindAddress {
        parse_bind_address(text).unwrap()
    }

    fn public_url(text: &str) -> PublicUrl {
        parse_public_url(text).unwrap()
    }

    fn names(texts: &[&str]) -> Vec<HostName> {
        texts.iter().map(|t| parse_host_name(t).unwrap()).collect()
    }

    /// Draws a socket address from an address and a port, so that it
    /// carries no flow information and no scope, which a text cannot hold
    /// or a system may not know.
    fn drawn_socket_addr() -> impl Strategy<Value = SocketAddr> {
        (any::<IpAddr>(), any::<u16>()).prop_map(|(ip, port)| SocketAddr::new(ip, port))
    }

    /// Draws the text of a public URL in the form that `PublicUrl::as_str`
    /// gives: a scheme, a host, and a port and a path as drawn. The port is
    /// above 1023, because the crate leaves out the port that a scheme has
    /// by itself, 80 or 443. The text ends in `/`, because the crate adds
    /// one to an address without a path and each drawn path is written
    /// with one.
    fn drawn_public_url_text() -> impl Strategy<Value = String> {
        (
            prop::sample::select(PUBLIC_URL_SCHEMES.to_vec()),
            drawn_host_name_text(),
            prop::option::of(1024u16..),
            prop::option::of("[a-z]{1,6}"),
        )
            .prop_map(|(scheme, host, port, path)| {
                let port = port.map_or_default(|p| format!(":{p}"));
                let path = path.map_or_default(|p| format!("{p}/"));
                format!("{scheme}://{host}{port}/{path}")
            })
    }

    /// Draws a host name in lower case whose last label is no number, so
    /// that it is a name and no IPv4 address.
    fn drawn_host_name_text() -> impl Strategy<Value = String> {
        "[a-z][a-z0-9]{0,7}\\.(lan|test|example)"
    }

    /// Draws up to four host names, each once.
    fn drawn_host_name_texts() -> impl Strategy<Value = Vec<String>> {
        prop::collection::btree_set(drawn_host_name_text(), 0..=4)
            .prop_map(|s| s.into_iter().collect::<Vec<_>>())
            .prop_shuffle()
    }

    /// Writes a settings file in block style that names each given value,
    /// and leaves out a key that is `None` or a list that is empty.
    fn block_text(bind: Option<SocketAddr>, public_url: Option<&str>, hosts: &[String]) -> String {
        // An IPv6 address starts with `[`, which opens a list in YAML unless
        // the value is quoted.
        let bind = bind.map_or_default(|b| format!("  bind: \"{b}\"\n"));
        let public_url = public_url.map_or_default(|u| format!("  public_url: {u}\n"));
        let entries: Vec<String> = hosts.iter().map(|h| format!("    - {h}\n")).collect();
        let hosts = if entries.is_empty() {
            String::new()
        } else {
            format!("  hosts:\n{}", entries.concat())
        };
        format!("server:\n{bind}{public_url}{hosts}")
    }

    proptest! {
        #[test]
        fn settings_of_text_reads_what_the_text_names(
            bind in prop::option::of(drawn_socket_addr()),
            public_url in prop::option::of(drawn_public_url_text()),
            hosts in drawn_host_name_texts(),
        ) {
            let text = block_text(bind, public_url.as_deref(), &hosts);
            let s = settings_of_text(&text).unwrap();
            prop_assert_eq!(s.bind.map(BindAddress::socket_addr), bind);
            prop_assert_eq!(s.public_url.as_ref().map(PublicUrl::as_str), public_url.as_deref());
            prop_assert_eq!(
                s.hosts.as_slice().iter().map(HostName::as_str).collect::<Vec<_>>(),
                hosts
            );
            // The loopback address on port 5282 is the default of ADR-7.
            let default = SocketAddr::from(([127, 0, 0, 1], 5282));
            prop_assert_eq!(s.bind_or_default(), bind.unwrap_or(default));
        }
    }

    #[test]
    fn read_settings_names_nothing_where_the_file_names_no_value() {
        let rows = [
            ("a missing file", None),
            ("a file with no content", Some("")),
            ("only comments", Some("# katai\n# server:\n")),
            ("only the start of a document", Some("---\n")),
            ("server alone", Some("server:\n")),
            (
                "server with a comment beside it",
                Some("server: # all defaults\n"),
            ),
            ("bind without a value", Some("server:\n  bind:\n")),
            (
                "public_url without a value",
                Some("server:\n  public_url:\n"),
            ),
            ("hosts without a value", Some("server:\n  hosts:\n")),
            (
                "hosts with only commented-out lines",
                Some("server:\n  hosts:\n    # - katai.lan\n"),
            ),
        ];
        for (name, text) in rows {
            let (_tmp, file) = settings_file(text);
            let s = read_settings(&file).unwrap();
            assert_eq!(s, Settings::default(), "{name}");
            assert_eq!(
                s.bind_or_default(),
                SocketAddr::from(([127, 0, 0, 1], 5282)),
                "{name}"
            );
        }
    }

    #[test]
    fn read_settings_reads_each_form_of_a_value() {
        /// What a row expects of the read: the values that the file names.
        struct Named {
            bind: Option<&'static str>,
            public_url: Option<&'static str>,
            hosts: &'static [&'static str],
        }
        let only_bind = |b| Named {
            bind: Some(b),
            public_url: None,
            hosts: &[],
        };
        let only_hosts = |h| Named {
            bind: None,
            public_url: None,
            hosts: h,
        };
        let rows = [
            (
                // The file names the address, so the read gives it as named
                // and not as absent, although it is the default's value.
                "a bind that names the default's own address",
                "server:\n  bind: 127.0.0.1:5282\n",
                only_bind("127.0.0.1:5282"),
            ),
            (
                "a bind of every IPv4 address",
                "server:\n  bind: 0.0.0.0:5282\n",
                only_bind("0.0.0.0:5282"),
            ),
            (
                "a bind of every IPv6 address",
                "server:\n  bind: \"[::]:5282\"\n",
                only_bind("[::]:5282"),
            ),
            (
                "a bind in single quotes",
                "server:\n  bind: '10.0.0.2:80'\n",
                only_bind("10.0.0.2:80"),
            ),
            (
                "a public_url with a port and a path",
                "server:\n  public_url: http://10.0.0.2:5282/katai/\n",
                Named {
                    bind: None,
                    public_url: Some("http://10.0.0.2:5282/katai/"),
                    hosts: &[],
                },
            ),
            (
                "hosts in block style",
                "server:\n  hosts:\n    - katai.lan\n    - 10.0.0.2\n    - \"[::1]\"\n",
                only_hosts(&["katai.lan", "10.0.0.2", "[::1]"]),
            ),
            (
                "hosts in flow style",
                "server: {hosts: [katai.lan, other.lan]}\n",
                only_hosts(&["katai.lan", "other.lan"]),
            ),
            (
                "a host name with capitals",
                "server:\n  hosts:\n    - Katai.LAN\n",
                only_hosts(&["katai.lan"]),
            ),
            (
                "a host name with a dot at its end",
                "server:\n  hosts:\n    - katai.lan.\n",
                only_hosts(&["katai.lan"]),
            ),
            (
                // The host of `public_url` counts as a name by itself, and
                // a file that lists it too must not be refused for a name
                // twice.
                "the host of public_url also listed in hosts",
                "server:\n  public_url: https://katai.example.net\n  hosts:\n    - katai.example.net\n",
                Named {
                    bind: None,
                    public_url: Some("https://katai.example.net"),
                    hosts: &["katai.example.net"],
                },
            ),
        ];
        for (name, text, expected) in rows {
            let (_tmp, file) = settings_file(Some(text));
            let s = read_settings(&file).unwrap();
            assert_eq!(s.bind, expected.bind.map(bind), "{name}");
            assert_eq!(s.public_url, expected.public_url.map(public_url), "{name}");
            // The names are compared as texts, because a parse of the
            // expected name would lower its case and drop its last dot too.
            let listed: Vec<&str> = s.hosts.as_slice().iter().map(HostName::as_str).collect();
            assert_eq!(listed, expected.hosts, "{name}");
        }
    }

    /// Reads a settings file that holds `bytes` and returns the file's
    /// path, the path that the error names and the mistake.
    fn mistake_of(name: &str, bytes: &[u8]) -> (PathBuf, PathBuf, Mistake) {
        let (_tmp, file) = settings_file(None);
        fs::write(&file, bytes).unwrap();
        match read_settings(&file) {
            Err(SettingsError::Mistake {
                file: named,
                mistake,
            }) => (file, named, mistake),
            other => panic!("{name}: got {other:?}"),
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one table with a row per kind of mistake"
    )]
    fn read_settings_refuses_each_mistake() {
        /// What a row expects: a text that is no YAML with the line of the
        /// fault, or one mistake whole.
        enum Expected {
            NotYamlAtLine(usize),
            Is(Mistake),
        }
        let wrong_value = |key, line, found: &str| {
            Expected::Is(Mistake::WrongValue {
                key,
                line,
                found: found.to_owned(),
            })
        };
        let unknown_key = |key: &str, line| {
            Expected::Is(Mistake::UnknownKey {
                key: key.to_owned(),
                line,
            })
        };
        let rows: Vec<(&str, &[u8], Expected)> = vec![
            (
                "bytes that are no UTF-8",
                b"server:\n  bind: \xff\n",
                Expected::Is(Mistake::NotUtf8 { line: 2 }),
            ),
            (
                // The parser misses the bracket where the text ends, which
                // is the start of line 3.
                "an unclosed bracket",
                b"server:\n  hosts: [katai.lan\n",
                Expected::NotYamlAtLine(3),
            ),
            (
                "a tab as indentation",
                b"server:\n\tbind: 127.0.0.1:5282\n",
                Expected::NotYamlAtLine(2),
            ),
            (
                "bind given twice",
                b"server:\n  bind: 127.0.0.1:5282\n  bind: 127.0.0.1:5283\n",
                Expected::NotYamlAtLine(3),
            ),
            (
                // The second `hosts` is the first fault in the file, on line
                // 3, although the program reads `bind` before `hosts`.
                "two keys given twice",
                b"server:\n  hosts: [a.lan]\n  hosts: [b.lan]\n  bind: 127.0.0.1:5282\n  bind: 127.0.0.1:5283\n",
                Expected::NotYamlAtLine(3),
            ),
            (
                "two documents",
                b"server:\n  bind: 127.0.0.1:5282\n---\nserver:\n",
                Expected::Is(Mistake::SeveralDocuments { line: 3 }),
            ),
            (
                "a root that is a list",
                b"# katai\n- server\n",
                Expected::Is(Mistake::RootNotMapping { line: 2 }),
            ),
            (
                "a root that is a single value",
                b"# katai\nserver\n",
                Expected::Is(Mistake::RootNotMapping { line: 2 }),
            ),
            (
                // The library gives a value with a tag as a tagged value
                // and also as the scalar inside it, and the read takes the
                // scalar.
                "a root that is a single value with a tag",
                b"# katai\n!!str server\n",
                Expected::Is(Mistake::RootNotMapping { line: 2 }),
            ),
            (
                "a server that is a number",
                b"server: 5\n",
                Expected::Is(Mistake::ServerNotMapping { line: 1 }),
            ),
            (
                "a section that the program does not know",
                b"server:\n  bind: 127.0.0.1:5282\neditor:\n  theme: dark\n",
                unknown_key("editor", 3),
            ),
            (
                "bind at the top of the file",
                b"bind: 127.0.0.1:5282\n",
                unknown_key("bind", 1),
            ),
            (
                "a misspelled key of server",
                b"server:\n  bnid: 127.0.0.1:5282\n",
                unknown_key("server.bnid", 2),
            ),
            (
                "a bind that is a word",
                b"server:\n  bind: yes\n",
                wrong_value(Key::Bind, 2, "yes"),
            ),
            (
                "a bind that names a host",
                b"server:\n  bind: localhost:5282\n",
                wrong_value(Key::Bind, 2, "localhost:5282"),
            ),
            (
                "a public_url that is a number",
                b"server:\n  public_url: 12\n",
                wrong_value(Key::PublicUrl, 2, "12"),
            ),
            (
                "a public_url with another scheme",
                b"server:\n  public_url: ftp://x.example\n",
                wrong_value(Key::PublicUrl, 2, "ftp://x.example"),
            ),
            (
                "hosts that is a single value",
                b"server:\n  hosts: one\n",
                wrong_value(Key::Hosts, 2, "one"),
            ),
            (
                "a host name with a port",
                b"server:\n  hosts:\n    - katai.lan\n    - katai.lan:8080\n",
                wrong_value(Key::Hosts, 4, "katai.lan:8080"),
            ),
            (
                "a host name that is a mapping",
                b"server:\n  hosts:\n    - name: katai.lan\n",
                wrong_value(Key::Hosts, 3, "name: katai.lan"),
            ),
            (
                "one host name in two spellings",
                b"server:\n  hosts:\n    - katai.lan\n    - Katai.LAN\n",
                Expected::Is(Mistake::HostListedTwice {
                    name: parse_host_name("katai.lan").unwrap(),
                    line: 4,
                }),
            ),
        ];
        for (name, bytes, expected) in rows {
            let (file, named, mistake) = mistake_of(name, bytes);
            assert_eq!(named, file, "{name}");
            match expected {
                Expected::Is(m) => assert_eq!(mistake, m, "{name}"),
                Expected::NotYamlAtLine(line) => assert!(
                    matches!(
                        mistake,
                        Mistake::NotYaml { line_and_column: Some((l, _)), .. } if l == line
                    ),
                    "{name}: got {mistake:?}"
                ),
            }
        }
    }

    #[test]
    fn the_line_of_a_mistake_names_the_file_the_line_and_the_key() {
        // Each text opens with six comment lines, so its mistake lies on
        // line 7, 8 or 10, and no value of a row holds one of these
        // numbers. The fault of the `NotYaml` row lies in column 1, and the
        // library's message for it holds no number. A number found in the
        // line of the error is then the line number.
        let rows: [(&str, &[u8], usize, Option<&str>); 9] = [
            ("NotUtf8", b"server:\n  bind: \xff\n", 8, None),
            ("NotYaml", b"server:\n\tbind: 0.0.0.0:1\n", 8, None),
            ("SeveralDocuments", b"server:\n---\nserver:\n", 8, None),
            ("RootNotMapping", b"- server\n", 7, None),
            ("ServerNotMapping", b"server: yes\n", 7, None),
            (
                "UnknownKey at the top",
                b"server:\neditor: dark\n",
                8,
                Some("editor"),
            ),
            (
                "UnknownKey in server",
                b"server:\n  bnid: 0.0.0.0:1\n",
                8,
                Some("server.bnid"),
            ),
            (
                "WrongValue",
                b"server:\n  bind: yes\n",
                8,
                Some("server.bind"),
            ),
            (
                "HostListedTwice",
                b"server:\n  hosts:\n    - a.lan\n    - A.LAN\n",
                10,
                Some("server.hosts"),
            ),
        ];
        for (name, bytes, line, key) in rows {
            let (_tmp, file) = settings_file(None);
            fs::write(&file, [b"# katai\n".repeat(6).as_slice(), bytes].concat()).unwrap();
            let error = read_settings(&file).unwrap_err().to_string();
            let path = file.display().to_string();
            assert!(error.contains(&path), "{name}: {error}");
            // The path can hold digits of its own, so it is taken out
            // before the line number is looked for.
            let rest = error.replace(&path, "");
            assert!(
                rest.split(|c: char| !c.is_ascii_digit())
                    .any(|digits| digits == line.to_string()),
                "{name}: {error}"
            );
            if let Some(k) = key {
                assert!(rest.contains(k), "{name}: {error}");
            }
        }
    }

    fn host(text: &str) -> HostName {
        parse_host_name(text).unwrap()
    }

    /// Reads a list of host names from a text, as a caller gets one from
    /// the settings that it read.
    fn host_names(texts: &[&str]) -> HostNames {
        let text = format!("server: {{hosts: [{}]}}\n", texts.join(", "));
        settings_of_text(&text).unwrap().hosts
    }

    fn change_of_bind(read: Option<&str>, wanted: Option<&str>) -> Change {
        Change {
            bind: Some(KeyChange {
                read: read.map(bind),
                wanted: wanted.map(bind),
            }),
            ..Change::default()
        }
    }

    fn change_of_public_url(read: Option<&str>, wanted: Option<&str>) -> Change {
        Change {
            public_url: Some(KeyChange {
                read: read.map(public_url),
                wanted: wanted.map(public_url),
            }),
            ..Change::default()
        }
    }

    fn change_of_hosts(read: &[&str], edits: Vec<HostEdit>) -> Change {
        Change {
            hosts: Some(HostsChange {
                read: host_names(read),
                edits,
            }),
            ..Change::default()
        }
    }

    fn rename(from: &str, to: &str) -> HostEdit {
        HostEdit::Rename {
            from: host(from),
            to: host(to),
        }
    }

    /// Changes the settings file and returns its text after the change.
    /// Panics where the change writes nothing.
    fn written_text(name: &str, file: &Path, c: &Change) -> String {
        match change_settings(file, c) {
            Ok(ChangeOutcome::Written(_)) => fs::read_to_string(file).unwrap(),
            other => panic!("{name}: got {other:?}"),
        }
    }

    #[test]
    fn a_change_of_one_key_keeps_each_comment() {
        let before = "\
# katai's settings
server:
  # where the server listens
  bind: 127.0.0.1:5282 # loopback
  public_url: https://katai.example.net/ # behind the proxy
  hosts:
    - katai.lan # the laptop
    # the desk
    - desk.lan # the desktop
# the end
";
        // Each row names the line that its change rewrites, counted from 0,
        // the value that the line then holds and the comment beside it.
        let rows = [
            (
                "bind",
                change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000")),
                3,
                "0.0.0.0:9000",
                "# loopback",
            ),
            (
                "public_url",
                change_of_public_url(
                    Some("https://katai.example.net/"),
                    Some("https://other.example.net/"),
                ),
                4,
                "https://other.example.net/",
                "# behind the proxy",
            ),
            (
                "a host name changed into another",
                change_of_hosts(
                    &["katai.lan", "desk.lan"],
                    vec![rename("katai.lan", "laptop.lan")],
                ),
                6,
                "laptop.lan",
                "# the laptop",
            ),
        ];
        for (name, change, changed, value, comment) in rows {
            let (_tmp, file) = settings_file(Some(before));
            let after = written_text(name, &file, &change);
            let (old, new): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
            assert_eq!(new.len(), old.len(), "{name}");
            // The expected text is the input itself: every other line is
            // the line that the file had.
            for (i, (o, n)) in old.iter().zip(&new).enumerate() {
                if i == changed {
                    assert!(n.contains(value) && n.ends_with(comment), "{name}: {n}");
                } else {
                    assert_eq!(n, o, "{name}");
                }
            }
        }
    }

    /// Writes a settings file in flow style that names each given value,
    /// and leaves out a key that is `None` or a list that is empty.
    fn flow_text(bind: Option<SocketAddr>, public_url: Option<&str>, hosts: &[String]) -> String {
        let keys = [
            bind.map(|b| format!("bind: \"{b}\"")),
            public_url.map(|u| format!("public_url: {u}")),
            (!hosts.is_empty()).then(|| format!("hosts: [{}]", hosts.join(", "))),
        ];
        let keys: Vec<String> = keys.into_iter().flatten().collect();
        format!("server: {{{}}}\n", keys.join(", "))
    }

    fn bind_of(a: SocketAddr) -> BindAddress {
        bind(&a.to_string())
    }

    /// The three values of settings, for a comparison with values that a
    /// test holds. A test builds no `HostNames` by itself, so it compares
    /// the names of the list.
    fn parts(s: &Settings) -> (Option<BindAddress>, Option<PublicUrl>, Vec<HostName>) {
        (s.bind, s.public_url.clone(), s.hosts.as_slice().to_vec())
    }

    /// What a drawn change does with a drawn host name.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Role {
        /// The file lists the name, and the change leaves it.
        Stays,
        /// The file lists the name, and the change takes it out.
        TakenOut,
        /// The file does not list the name, and the change adds it.
        Added,
    }

    /// Draws up to six host names, each once and each with its role.
    fn drawn_host_roles() -> impl Strategy<Value = Vec<(String, Role)>> {
        let role = prop::sample::select(vec![Role::Stays, Role::TakenOut, Role::Added]);
        prop::collection::btree_map(drawn_host_name_text(), role, 0..=6)
            .prop_map(|m| m.into_iter().collect::<Vec<_>>())
            .prop_shuffle()
    }

    fn with_role(names: &[(String, Role)], role: Role) -> Vec<String> {
        let of_role = names.iter().filter(|(_, r)| *r == role);
        of_role.map(|(n, _)| n.clone()).collect()
    }

    proptest! {
        #[test]
        fn a_changed_text_reads_as_the_wanted_settings(
            bind_before in prop::option::of(drawn_socket_addr()),
            url_before in prop::option::of(drawn_public_url_text()),
            // An outer `None` leaves the key out of the change, and an
            // inner `None` takes the key out of the file.
            bind_wanted in prop::option::of(prop::option::of(drawn_socket_addr())),
            url_wanted in prop::option::of(prop::option::of(drawn_public_url_text())),
            hosts in drawn_host_roles(),
            hosts_named in any::<bool>(),
            flow in any::<bool>(),
        ) {
            // The drawn values are written into a text, and the change is
            // built from the same values, so the expected settings are
            // known without the code under test.
            //
            // The text lists each name that stays or is taken out.
            let listed: Vec<String> =
                hosts.iter().filter(|(_, r)| *r != Role::Added).map(|(n, _)| n.clone()).collect();
            let text = if flow {
                flow_text(bind_before, url_before.as_deref(), &listed)
            } else {
                block_text(bind_before, url_before.as_deref(), &listed)
            };
            let before = settings_of_text(&text).unwrap();
            // Each name that is taken out or added gives one edit. The test
            // `host_edits_hold_their_definitions_on_any_list` draws a
            // change of a name into another.
            let edits = with_role(&hosts, Role::TakenOut)
                .iter()
                .map(|n| HostEdit::TakeOut(host(n)))
                .chain(with_role(&hosts, Role::Added).iter().map(|n| HostEdit::Add(host(n))))
                .collect();
            let c = Change {
                bind: bind_wanted.map(|w| KeyChange { read: before.bind, wanted: w.map(bind_of) }),
                public_url: url_wanted.clone().map(|w| KeyChange {
                    read: before.public_url.clone(),
                    wanted: w.as_deref().map(public_url),
                }),
                hosts: hosts_named.then(|| HostsChange { read: before.hosts.clone(), edits }),
            };
            // The names that stay keep their order, and the new names
            // follow them.
            let hosts_after: Vec<String> = if hosts_named {
                [with_role(&hosts, Role::Stays), with_role(&hosts, Role::Added)].concat()
            } else {
                listed
            };
            let expected = (
                bind_wanted.map_or(before.bind, |w| w.map(bind_of)),
                url_wanted.map_or(before.public_url.clone(), |w| w.as_deref().map(public_url)),
                hosts_after.iter().map(|n| host(n)).collect::<Vec<_>>(),
            );
            match changed_text(&text, &c).unwrap() {
                TextChange::To { text: new_text, settings } => {
                    prop_assert_eq!(parts(&settings), expected);
                    prop_assert_eq!(settings_of_text(&new_text).unwrap(), settings);
                }
                TextChange::Unchanged(settings) => {
                    prop_assert_eq!(&settings, &before);
                    prop_assert_eq!(parts(&settings), expected);
                }
                // Each `read` value of the change is the text's own.
                TextChange::Refused(refusal) => prop_assert!(false, "refused: {refusal:?}"),
            }
        }
    }

    /// The names that a drawn edit can name. The pool is small, so that an
    /// edit often meets a listed name.
    const POOL: [&str; 5] = ["a.lan", "b.lan", "c.lan", "d.lan", "e.lan"];

    fn drawn_host_edit() -> impl Strategy<Value = HostEdit> {
        let name = || prop::sample::select(POOL.to_vec()).prop_map(host);
        prop_oneof![
            name().prop_map(HostEdit::Add),
            name().prop_map(HostEdit::TakeOut),
            (name(), name()).prop_map(|(from, to)| HostEdit::Rename { from, to }),
        ]
    }

    /// Returns the names of `list` that edit `e` does not name.
    fn not_named_by(list: &[HostName], e: &HostEdit) -> Vec<HostName> {
        let named = |n: &HostName| match e {
            HostEdit::Add(x) | HostEdit::TakeOut(x) => n == x,
            HostEdit::Rename { from, to } => n == from || n == to,
        };
        list.iter().filter(|n| !named(n)).cloned().collect()
    }

    proptest! {
        #[test]
        fn host_edits_hold_their_definitions_on_any_list(
            listed in prop::sample::subsequence(POOL.to_vec(), 0..=POOL.len()).prop_shuffle(),
            edits in prop::collection::vec(drawn_host_edit(), 0..=6),
        ) {
            let listed: Vec<String> = listed.into_iter().map(str::to_owned).collect();
            let mut text = block_text(None, None, &listed);
            for e in edits {
                let before = settings_of_text(&text).unwrap().hosts;
                let c = Change {
                    hosts: Some(HostsChange { read: before.clone(), edits: vec![e.clone()] }),
                    ..Change::default()
                };
                // The `read` list is the text's own, so no change is
                // refused, and an edit that changes nothing leaves the
                // text.
                if let TextChange::To { text: new_text, .. } = changed_text(&text, &c).unwrap() {
                    text = new_text;
                }
                let after = settings_of_text(&text).unwrap().hosts;
                let (before, after) = (before.as_slice(), after.as_slice());
                match &e {
                    HostEdit::Add(n) => prop_assert!(after.contains(n)),
                    HostEdit::TakeOut(n) => prop_assert!(!after.contains(n)),
                    HostEdit::Rename { from, to } if from == to => prop_assert_eq!(after, before),
                    HostEdit::Rename { from, to } => {
                        prop_assert!(!after.contains(from) && after.contains(to));
                    }
                }
                // The names that the edit does not name keep their order.
                // That the list holds each name once needs no check of its
                // own, because the read of `after` refuses a name twice.
                prop_assert_eq!(not_named_by(after, &e), not_named_by(before, &e));
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one table with a row per case of an edit"
    )]
    fn host_edits_keep_the_comments_of_the_list() {
        /// One change of a row: the edits, the list that the file then
        /// reads as, and the texts that the file must still hold.
        type Step = (
            Vec<HostEdit>,
            &'static [&'static str],
            &'static [&'static str],
        );
        const TWO_NAMES: &str = "server:\n  hosts:\n    - a.lan # first\n    - b.lan # second\n";
        let rows: Vec<(&str, &str, Vec<Step>)> = vec![
            (
                "take out a name",
                TWO_NAMES,
                vec![(
                    vec![HostEdit::TakeOut(host("a.lan"))],
                    &["b.lan"],
                    &["- b.lan # second"],
                )],
            ),
            (
                "change a name into another",
                TWO_NAMES,
                vec![(
                    vec![rename("a.lan", "c.lan")],
                    &["c.lan", "b.lan"],
                    &["- c.lan # first", "- b.lan # second"],
                )],
            ),
            (
                "change a name into itself",
                TWO_NAMES,
                vec![(
                    vec![rename("a.lan", "a.lan")],
                    &["a.lan", "b.lan"],
                    &[TWO_NAMES],
                )],
            ),
            (
                // The edit finds the entry by its parsed name, which is in
                // lower case.
                "a name that the file spells with capitals",
                "server:\n  hosts:\n    - Katai.LAN # laptop\n    - b.lan # second\n",
                vec![(
                    vec![HostEdit::TakeOut(host("katai.lan"))],
                    &["b.lan"],
                    &["- b.lan # second"],
                )],
            ),
            (
                "add to a file without hosts",
                "server:\n  bind: 127.0.0.1:5282 # loopback\n",
                vec![(
                    vec![HostEdit::Add(host("a.lan")), HostEdit::Add(host("b.lan"))],
                    &["a.lan", "b.lan"],
                    &["bind: 127.0.0.1:5282 # loopback"],
                )],
            ),
            (
                "add to a flow list",
                "server:\n  hosts: [a.lan] # names\n",
                vec![(
                    vec![HostEdit::Add(host("b.lan"))],
                    &["a.lan", "b.lan"],
                    &["# names"],
                )],
            ),
            (
                "add to hosts with only commented-out lines",
                "server:\n  hosts:\n    # - old.lan\n",
                vec![(
                    vec![HostEdit::Add(host("a.lan"))],
                    &["a.lan"],
                    &["# - old.lan"],
                )],
            ),
            (
                "take out the last name, then add one",
                "server:\n  hosts:\n    # the names\n    - a.lan\n",
                vec![
                    (
                        vec![HostEdit::TakeOut(host("a.lan"))],
                        &[],
                        &["# the names"],
                    ),
                    (
                        vec![HostEdit::Add(host("b.lan"))],
                        &["b.lan"],
                        &["# the names"],
                    ),
                ],
            ),
        ];
        for (name, before, steps) in rows {
            let (_tmp, file) = settings_file(Some(before));
            for (edits, listed, kept) in steps {
                let read = read_settings(&file).unwrap().hosts;
                let c = Change {
                    hosts: Some(HostsChange { read, edits }),
                    ..Change::default()
                };
                // A step writes the file or, for a name changed into itself,
                // leaves it, so the test looks at the file and not at the
                // outcome.
                change_settings(&file, &c).unwrap();
                let after = fs::read_to_string(&file).unwrap();
                assert_eq!(
                    read_settings(&file).unwrap().hosts.as_slice(),
                    names(listed),
                    "{name}: {after}"
                );
                for k in kept {
                    assert!(after.contains(k), "{name}: {after}");
                }
            }
        }
    }

    #[test]
    fn a_change_keeps_the_form_of_the_file() {
        let url = "https://katai.example.net/";
        let rows: [(&str, &str, &[&str]); 3] = [
            (
                "only comments",
                "# katai\n# no settings yet\n",
                &["# katai\n# no settings yet\n"],
            ),
            (
                "CRLF line ends",
                "# katai\r\nserver:\r\n  bind: 127.0.0.1:5282 # loopback\r\n",
                &["# katai\r\n", "bind: 127.0.0.1:5282 # loopback\r\n"],
            ),
            (
                "server with only commented-out lines",
                "server:\n  # bind: 127.0.0.1:5282\n  # hosts:\n",
                &["# bind: 127.0.0.1:5282\n", "# hosts:\n"],
            ),
        ];
        for (name, before, kept) in rows {
            let (_tmp, file) = settings_file(Some(before));
            let after = written_text(name, &file, &change_of_public_url(None, Some(url)));
            assert_eq!(
                read_settings(&file).unwrap().public_url,
                Some(public_url(url)),
                "{name}"
            );
            for k in kept {
                assert!(after.contains(k), "{name}: {after:?}");
            }
            // A file with CRLF line ends has no line that ends without the
            // carriage return, also not the line that the change added.
            if before.contains("\r\n") {
                assert!(
                    !after.replace("\r\n", "").contains('\n'),
                    "{name}: {after:?}"
                );
            }
        }
    }

    #[test]
    fn the_first_change_makes_the_file_with_only_its_own_key() {
        let tmp = tempfile::tempdir().unwrap();
        // The folder `settings` is missing too, and the change makes it.
        let file = tmp.path().join("settings").join("config.yaml");
        let url = "https://katai.example.net/";
        let after = written_text("first", &file, &change_of_public_url(None, Some(url)));
        let s = read_settings(&file).unwrap();
        assert_eq!(s.public_url, Some(public_url(url)));
        // No default is written, so the file names no address to bind.
        assert_eq!(s.bind, None);
        assert!(!after.contains("bind"), "{after}");
    }

    #[test]
    fn a_change_that_sets_nothing_writes_nothing() {
        let named = "server:\n  bind: 127.0.0.1:5282 # loopback\n";
        let rows = [
            ("no key on a missing file", None, Change::default()),
            (
                "a bind that is not named and stays so",
                None,
                change_of_bind(None, None),
            ),
            (
                "a take-out of a host name on a file without hosts",
                Some(named),
                change_of_hosts(&[], vec![HostEdit::TakeOut(host("a.lan"))]),
            ),
            (
                "a host name changed into itself on a file without hosts",
                Some(named),
                change_of_hosts(&[], vec![rename("a.lan", "a.lan")]),
            ),
            (
                // katai spells the address with a `/` at its end, which the
                // file leaves out. The two read as one value, so the change
                // is not refused and writes nothing.
                "a public_url set to the address that the file spells another way",
                Some("server:\n  public_url: https://katai.example.net # proxy\n"),
                change_of_public_url(
                    Some("https://katai.example.net/"),
                    Some("https://katai.example.net/"),
                ),
            ),
            (
                "a bind without a value that stays not named",
                Some("server:\n  bind: # later\n"),
                change_of_bind(None, None),
            ),
            (
                "a bind set to the address that the file names",
                Some(named),
                change_of_bind(Some("127.0.0.1:5282"), Some("127.0.0.1:5282")),
            ),
        ];
        for (name, before, change) in rows {
            let (_tmp, file) = settings_file(before);
            let outcome = change_settings(&file, &change).unwrap();
            assert!(
                matches!(outcome, ChangeOutcome::Unchanged(_)),
                "{name}: {outcome:?}"
            );
            // A missing file is still missing, and a file keeps its bytes.
            assert_eq!(fs::read_to_string(&file).ok().as_deref(), before, "{name}");
        }
    }

    #[test]
    fn a_change_takes_a_key_out_of_the_file() {
        let two_keys = "\
# top
server:
  bind: 127.0.0.1:5282 # loopback
  # the address of links
  public_url: https://katai.example.net/ # proxy
";
        let url = "https://katai.example.net/";
        // Each row names the key that goes, the settings that the file then
        // reads as, and the texts that the file must still hold.
        let rows: [(&str, &str, Change, Settings, &[&str]); 3] = [
            (
                "bind",
                two_keys,
                change_of_bind(Some("127.0.0.1:5282"), None),
                Settings {
                    public_url: Some(public_url(url)),
                    ..Settings::default()
                },
                &[
                    "# top\n",
                    "# the address of links\n",
                    "public_url: https://katai.example.net/ # proxy\n",
                ],
            ),
            (
                "public_url",
                two_keys,
                change_of_public_url(Some(url), None),
                Settings {
                    bind: Some(bind("127.0.0.1:5282")),
                    ..Settings::default()
                },
                &[
                    "# top\n",
                    "bind: 127.0.0.1:5282 # loopback\n",
                    "# the address of links\n",
                ],
            ),
            (
                // The emptied `server` keeps its comment line, and the file
                // still reads.
                "the only key of a server that holds a comment line",
                "server:\n  # nothing else here\n  bind: 127.0.0.1:5282\n",
                change_of_bind(Some("127.0.0.1:5282"), None),
                Settings::default(),
                &["# nothing else here\n"],
            ),
        ];
        for (name, before, change, expected, kept) in rows {
            let (_tmp, file) = settings_file(Some(before));
            let after = written_text(name, &file, &change);
            assert_eq!(read_settings(&file).unwrap(), expected, "{name}: {after}");
            for k in kept {
                assert!(after.contains(k), "{name}: {after}");
            }
        }
    }

    #[test]
    fn two_writers_of_different_keys_lose_no_change() {
        // Each writer passes as `read` what its last change returned for
        // its own key, as a caller does that changes a key again.
        let (_tmp, file) = settings_file(None);
        let ports = 6000..6020u16;
        let hosts: Vec<String> = (0..20).map(|i| format!("h{i}.lan")).collect();
        thread::scope(|s| {
            s.spawn(|| {
                let mut read = None;
                for p in ports.clone() {
                    let wanted = Some(bind_of(SocketAddr::from(([127, 0, 0, 1], p))));
                    let c = Change {
                        bind: Some(KeyChange { read, wanted }),
                        ..Change::default()
                    };
                    let ChangeOutcome::Written(s) = change_settings(&file, &c).unwrap() else {
                        panic!("port {p}: the change was not written");
                    };
                    read = s.bind;
                }
            });
            s.spawn(|| {
                let mut read = HostNames::default();
                for h in &hosts {
                    let edits = vec![HostEdit::Add(host(h))];
                    let c = Change {
                        hosts: Some(HostsChange { read, edits }),
                        ..Change::default()
                    };
                    let ChangeOutcome::Written(s) = change_settings(&file, &c).unwrap() else {
                        panic!("host {h}: the change was not written");
                    };
                    read = s.hosts;
                }
            });
        });
        let s = read_settings(&file).unwrap();
        assert_eq!(s.bind, Some(bind("127.0.0.1:6019")));
        let listed: Vec<&str> = s.hosts.as_slice().iter().map(HostName::as_str).collect();
        assert_eq!(listed, hosts);
    }

    proptest! {
        #[test]
        fn a_change_is_refused_for_the_named_keys_that_changed_meanwhile(
            bind_in_text in prop::option::of(drawn_socket_addr()),
            url_in_text in prop::option::of(drawn_public_url_text()),
            hosts_in_text in drawn_host_name_texts(),
            // Per key, in the order bind, public_url, hosts: whether the
            // change names the key, and whether its `read` value is another
            // value than the text's.
            named in any::<[bool; 3]>(),
            stale in any::<[bool; 3]>(),
            other_bind in prop::option::of(drawn_socket_addr()),
            other_url in prop::option::of(drawn_public_url_text()),
            other_hosts in drawn_host_name_texts(),
        ) {
            // A value that is drawn as another value differs from the
            // text's. The same host names in another order are another
            // value, because a list is compared with its order.
            prop_assume!(other_bind != bind_in_text);
            prop_assume!(other_url != url_in_text);
            prop_assume!(other_hosts != hosts_in_text);
            let text = block_text(bind_in_text, url_in_text.as_deref(), &hosts_in_text);
            let in_file = settings_of_text(&text).unwrap();
            let other =
                settings_of_text(&block_text(other_bind, other_url.as_deref(), &other_hosts)).unwrap();
            let read = |key: usize| if stale[key] { &other } else { &in_file };
            // Each named key asks for the value that the caller read, so a
            // change that is not refused has nothing to write.
            let c = Change {
                bind: named[0].then(|| KeyChange { read: read(0).bind, wanted: read(0).bind }),
                public_url: named[1].then(|| KeyChange {
                    read: read(1).public_url.clone(),
                    wanted: read(1).public_url.clone(),
                }),
                hosts: named[2].then(|| HostsChange { read: read(2).hosts.clone(), edits: vec![] }),
            };
            let moved: Vec<Key> = [Key::Bind, Key::PublicUrl, Key::Hosts]
                .into_iter()
                .enumerate()
                .filter_map(|(i, k)| (named[i] && stale[i]).then_some(k))
                .collect();
            let outcome = changed_text(&text, &c).unwrap();
            if moved.is_empty() {
                prop_assert_eq!(outcome, TextChange::Unchanged(in_file));
            } else {
                prop_assert_eq!(
                    outcome,
                    TextChange::Refused(ChangedMeanwhile { keys: moved, in_file })
                );
            }
        }
    }

    #[test]
    fn a_change_is_not_refused_for_a_respelled_value() {
        let rows = [
            (
                "a value in other quotes",
                "server:\n  bind: '127.0.0.1:5282'\n",
                change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000")),
            ),
            (
                "a host name with capitals",
                "server:\n  hosts:\n    - Katai.LAN\n",
                change_of_hosts(&["katai.lan"], vec![HostEdit::Add(host("desk.lan"))]),
            ),
        ];
        for (name, before, change) in rows {
            let (_tmp, file) = settings_file(Some(before));
            // `written_text` panics where the change is refused.
            written_text(name, &file, &change);
        }
    }

    #[test]
    fn a_change_that_is_not_made_leaves_the_file_as_it_was() {
        /// What a row expects of the change.
        enum NotMade {
            Mistake,
            Refused(Vec<Key>),
        }
        let rows = [
            (
                "a file with a mistake",
                "server:\n  bnid: 127.0.0.1:5282\n",
                change_of_bind(None, Some("0.0.0.0:9000")),
                NotMade::Mistake,
            ),
            (
                // The caller read port 5282, and the file names 5283 by now.
                "a named key that changed meanwhile",
                "server:\n  bind: 127.0.0.1:5283 # edited by hand\n",
                change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000")),
                NotMade::Refused(vec![Key::Bind]),
            ),
        ];
        for (name, before, change, expected) in rows {
            let (_tmp, file) = settings_file(Some(before));
            match (change_settings(&file, &change), expected) {
                (Err(SettingsError::Mistake { .. }), NotMade::Mistake) => {}
                (Ok(ChangeOutcome::Refused(refusal)), NotMade::Refused(keys)) => {
                    assert_eq!(refusal.keys, keys, "{name}");
                    assert_eq!(refusal.in_file, read_settings(&file).unwrap(), "{name}");
                }
                (got, _) => panic!("{name}: got {got:?}"),
            }
            assert_eq!(fs::read_to_string(&file).unwrap(), before, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_read_and_the_change_go_through_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let dotfiles = tmp.path().join("dotfiles");
        fs::create_dir(&dotfiles).unwrap();
        let target = dotfiles.join("katai.yaml");
        fs::write(&target, "server:\n  bind: 127.0.0.1:5282 # loopback\n").unwrap();
        let link = tmp.path().join("config.yaml");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        assert_eq!(
            read_settings(&link).unwrap().bind,
            Some(bind("127.0.0.1:5282"))
        );
        let change = change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));
        written_text("through the link", &link, &change);

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "server:\n  bind: 0.0.0.0:9000 # loopback\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_points_at_nothing_is_refused_by_the_read_and_the_change() {
        // Each row gives the link's path and the settings file's path, both
        // below the temporary folder.
        let rows = [
            ("a link at the file", "config.yaml", "config.yaml"),
            ("a link at the file's folder", "katai", "katai/config.yaml"),
        ];
        for (name, link, file) in rows {
            let tmp = tempfile::tempdir().unwrap();
            let (link, file) = (tmp.path().join(link), tmp.path().join(file));
            std::os::unix::fs::symlink(tmp.path().join("missing"), &link).unwrap();
            let change = change_of_bind(None, Some("0.0.0.0:9000"));
            let results = [
                read_settings(&file).map(|_| ()),
                change_settings(&file, &change).map(|_| ()),
            ];
            for r in results {
                assert!(
                    matches!(&r, Err(SettingsError::PathUnresolved { part, .. }) if *part == link),
                    "{name}: got {r:?}"
                );
            }
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink(), "{name}");
            // The change cannot know where the user wants the file, so it
            // makes nothing at the place that the link names.
            assert!(!tmp.path().join("missing").exists(), "{name}");
        }
    }
}
