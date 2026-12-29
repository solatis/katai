//! The owner's settings file, as typed values: the keys of the server, and the
//! model of each role of a subagent. A role is what a stage starts a subagent
//! for, such as to judge a plan. The settings file of a repository is read and
//! changed by this module too, with a parse of its own in the module
//! `setting_sources`. Both files are read strictly: a key that is unknown or
//! given twice, for example, is an error.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::{self, FromStr};

use url::Url;
use yaml_edit::validator::{Severity, Validator};
use yaml_edit::{
    Mapping, Scalar, ScalarValue, Sequence, TextPosition, YamlError, YamlFile, YamlNode,
    byte_offset_to_line_column,
};

use crate::adapter::CodingAgent;
use crate::event::Effort;
use crate::files::{self, FileError, LockedFile};
use crate::programs::escape_control_characters;
use crate::typed_key::is_single_word;
use crate::url_host::{UrlHost, parse_url_host};
use crate::word_enum::WordEnum;

#[cfg(test)]
pub(crate) mod tests;

/// The address that the server binds where the file names none (ADR-7).
const DEFAULT_BIND: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 5282);
/// The section of the file that holds the keys of the server (ADR-7).
const SERVER_SECTION: &str = "server";
/// The section of the file that holds the models, with a section per coding
/// agent in it, and in that a section per role (ADR-7).
pub(crate) const MODELS_SECTION: &str = "models";
/// The key of a role's model (ADR-7).
pub(crate) const MODEL_KEY: &str = "model";
/// The key of a role's effort (ADR-7).
pub(crate) const EFFORT_KEY: &str = "effort";
/// The word that the file has for the model of the session (ADR-7).
const SESSION_MODEL: &str = "session";
/// The schemes of a public URL, which are those a browser opens as a page.
const PUBLIC_URL_SCHEMES: [&str; 2] = ["http", "https"];

/// Spells the key `name` with its section in front, as `server.bind`.
pub(crate) fn join_key_path(section: &str, name: &str) -> String {
    format!("{section}.{name}")
}

/// What a subagent is started for. A stage starts each subagent for one of
/// these roles, and the owner picks the model of a role.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SubagentRole {
    /// Finds and reads files.
    Explore,
    /// Follows code across files.
    Trace,
    /// Judges a plan or a change critically.
    Judge,
    /// Writes code. No stage starts this role yet. The file takes it all the
    /// same, so that its keys stay as they are when a stage does.
    Developer,
}

impl WordEnum for SubagentRole {
    const ALL: &'static [Self] = &[Self::Explore, Self::Trace, Self::Judge, Self::Developer];

    fn word(self) -> &'static str {
        match self {
            Self::Explore => "explore",
            Self::Trace => "trace",
            Self::Judge => "judge",
            Self::Developer => "developer",
        }
    }
}

/// The model that a subagent runs on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentModel {
    /// The model of the session that starts the subagent, which the file
    /// writes as `session`.
    Inherit,
    Named(ModelName),
}

/// The word that a coding agent takes for a model when it starts a subagent.
/// katai checks it against no list, because it knows no agent's models. It is
/// never `session`: only `parse_subagent_model` makes a name, and it reads
/// that word as the session's model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelName(String);

/// Parses `text` as the model of a role, or returns `None` where it is no
/// single word. A model with a line break in it would break a line that
/// prints the model.
pub fn parse_subagent_model(text: &str) -> Option<SubagentModel> {
    is_single_word(text).then(|| {
        if text == SESSION_MODEL {
            SubagentModel::Inherit
        } else {
            SubagentModel::Named(ModelName(text.to_owned()))
        }
    })
}

impl SubagentModel {
    /// Returns the text that `parse_subagent_model` turns back into the same
    /// model.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Inherit => SESSION_MODEL,
            Self::Named(ModelName(name)) => name,
        }
    }
}

/// The model of a role and the effort it runs at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleModel {
    pub model: SubagentModel,
    /// `None` runs the subagent at the session's effort.
    pub effort: Option<Effort>,
}

/// Returns the path of the section that holds the roles of `coding_agent`, as
/// `models.claude-code`.
fn agent_section(coding_agent: CodingAgent) -> String {
    join_key_path(MODELS_SECTION, coding_agent.as_str())
}

/// A key of the owner's settings file that the program knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerSettingsKey {
    Bind,
    PublicUrl,
    Hosts,
    /// A role, as `models.claude-code.judge`. The keys `model` and `effort`
    /// below it count as one key here, because they are one choice.
    RoleModel {
        coding_agent: CodingAgent,
        role: SubagentRole,
    },
}

impl OwnerSettingsKey {
    // The keys of the section `server`. The error of an unknown key lists
    // the keys in this order, and a conflict names its keys in the same
    // order.
    const SERVER_KEYS: [OwnerSettingsKey; 3] = [Self::Bind, Self::PublicUrl, Self::Hosts];

    /// Returns the key's name inside its section, as `bind` or `judge`.
    fn name(self) -> &'static str {
        match self {
            Self::Bind => "bind",
            Self::PublicUrl => "public_url",
            Self::Hosts => "hosts",
            Self::RoleModel { role, .. } => role.word(),
        }
    }

    /// Returns the path of the key's section, as `server` or
    /// `models.claude-code`.
    fn section(self) -> String {
        match self {
            Self::Bind | Self::PublicUrl | Self::Hosts => SERVER_SECTION.to_owned(),
            Self::RoleModel { coding_agent, .. } => agent_section(coding_agent),
        }
    }

    /// Returns the key's name with its section in front, as `server.bind` or
    /// `models.claude-code.judge`.
    pub(crate) fn key_path(self) -> String {
        join_key_path(&self.section(), self.name())
    }
}

/// Returns the host of the URL `u`, in the form of `UrlHost`, and its
/// port, or the default port of its scheme, as `katai.lan` and 443
/// for `https://KATAI.lan/`. Returns `None` where it has no host, as
/// `mailto:a@b.c`, where its host names no host, as for `http://./`, or
/// where it names no port and its scheme has no known default port.
pub(crate) fn host_and_port_of_url(u: &Url) -> Option<(UrlHost, u16)> {
    // The crate takes `.` as a domain, which `parse_url_host` refuses,
    // because it names no host.
    Some((parse_url_host(u.host_str()?)?, u.port_or_known_default()?))
}

/// The address that links are printed with: an `http` or `https` URL. It
/// keeps the URL's host, a host name or an IP address, in the form of
/// `UrlHost`, and its port, or the default port of its scheme where the
/// URL names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicUrl {
    url: Url,
    host: UrlHost,
    port: u16,
}

impl PublicUrl {
    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }

    pub(crate) fn host(&self) -> &UrlHost {
        &self.host
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }
}

/// Parses `text` as a public URL, or returns `None` where it is none, as
/// for `ftp://x.example` or `http://./`.
pub fn parse_public_url(text: &str) -> Option<PublicUrl> {
    // `ParseError::InvalidValue` says what the key takes, so this parse drops
    // the reason of a failure, as `parse_url_host` does, and as
    // `parse_bind_key` does with the error of `SocketAddr::from_str`.
    let url = Url::parse(text)
        .ok()
        // The crate also accepts `ftp://x.example` and `mailto:a@b.c`.
        .filter(|u| PUBLIC_URL_SCHEMES.contains(&u.scheme()))?;
    // A URL without a host and a port is refused here, so the server never
    // meets one.
    let (host, port) = host_and_port_of_url(&url)?;
    Some(PublicUrl { url, host, port })
}

/// The names of `hosts`, each once, in the order of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UrlHosts(Vec<UrlHost>);

impl UrlHosts {
    pub fn as_slice(&self) -> &[UrlHost] {
        &self.0
    }
}

/// The owner's settings as the file names them. A `bind` of `None` says that
/// the file names no address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnerSettings {
    /// The address that the server binds.
    pub bind: Option<SocketAddr>,
    pub public_url: Option<PublicUrl>,
    pub hosts: UrlHosts,
    /// The model of each role that the file names, per coding agent.
    pub role_models: BTreeMap<(CodingAgent, SubagentRole), RoleModel>,
}

impl OwnerSettings {
    /// Returns the address that the file names, or the default.
    pub fn bind_or_default(&self) -> SocketAddr {
        self.bind.unwrap_or(DEFAULT_BIND)
    }
}

/// What is wrong in the text of a file that a person or a session writes: a
/// settings file, or the header of a plan, whose keys stand in no section.
/// Both can have an unknown key, an invalid value and a missing key, so they
/// share one type. A line and a column count from 1.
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
    /// Something other than keys stands where keys belong: a list, a single
    /// value, as in `server: 5`, or an alias or a tag of YAML. `section` is
    /// the path of the section, or `None` for the whole file. `known_keys` lists
    /// the keys that the program knows at that place, each with its section.
    ExpectedMapping {
        section: Option<String>,
        line: usize,
        known_keys: Vec<String>,
    },
    /// `key` is the key's name with its section, as `server.bnid`, or alone
    /// where it stands at the top of the file. `known_keys` lists the keys that
    /// the program knows at that place, spelled in the same way.
    UnknownKey {
        key: String,
        line: usize,
        known_keys: Vec<String>,
    },
    /// `key` is spelled as in `UnknownKey`. `found` is the value's text
    /// as the file has it, as `yes` for `bind: yes`, and `expected` says what
    /// the key takes. An entry of `hosts` that names the host of an earlier
    /// entry is an invalid value too, and `line` is the line of the later
    /// entry.
    InvalidValue {
        key: String,
        line: usize,
        found: String,
        expected: String,
    },
    /// A section or the header of a plan lacks `key`, which it needs. For a
    /// section, `line` is the line of its first key, or of its `{` in flow
    /// style, and `key` is the key's name with its section. For a header,
    /// `line` is that of the first heading, above which the key can go, or
    /// the one after the last line where the text has no heading.
    MissingKey { key: String, line: usize },
    /// A line of a plan's header has no colon, or only whitespace in front of
    /// it.
    MalformedLine { line: usize, text: String },
    /// The header of a plan has a second line with the known key `key`, and
    /// `line` is that second line. A settings file gives `NotYaml` for this,
    /// because the YAML library finds it.
    DuplicateKey { key: String, line: usize },
}

/// Lists `names`, such as keys or the words of a value, for a message, as
/// `` `server.bind`, `server.hosts` ``.
pub(crate) fn format_name_list(names: &[impl AsRef<str>]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{}`", n.as_ref())).collect();
    quoted.join(", ")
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
            Self::ExpectedMapping {
                section: None,
                line,
                known_keys,
            } => write!(
                f,
                "line {line}: the file holds a list or a single value, and katai expects keys in it: {}",
                format_name_list(known_keys)
            ),
            Self::ExpectedMapping {
                section: Some(section),
                line,
                known_keys,
            } => write!(
                f,
                "line {line}: `{section}` holds something other than keys, and katai expects its keys below it: {}",
                format_name_list(known_keys)
            ),
            Self::UnknownKey {
                key,
                line,
                known_keys,
            } => write!(
                f,
                "line {line}: katai does not know the key `{}`, and it knows {}",
                // A key or a value of the file can span several lines, and
                // the error is one line.
                escape_control_characters(key),
                format_name_list(known_keys)
            ),
            Self::InvalidValue {
                key,
                line,
                found,
                expected,
            } => write!(
                f,
                "line {line}: `{key}` holds `{}`, and katai expects {expected}",
                escape_control_characters(found)
            ),
            // The line is the start of a section or the heading below a
            // plan's header, so the text names neither.
            Self::MissingKey { key, line } => {
                write!(f, "line {line}: the key `{key}` is missing here")
            }
            Self::MalformedLine { line, text } => write!(
                f,
                "line {line}: katai expects a key, a colon and a value, and the line is `{}`",
                escape_control_characters(text)
            ),
            Self::DuplicateKey { key, line } => {
                write!(f, "line {line}: an earlier line has the key `{key}` too")
            }
        }
    }
}

/// What failed while katai read or changed a settings file. `file` is
/// the path as the caller gave it.
#[derive(Debug)]
pub enum SettingsFileError {
    Parse {
        file: PathBuf,
        error: ParseError,
    },
    /// `unresolved_prefix`, a leading piece of the path, could not be
    /// resolved, as for a link that points at nothing.
    PathUnresolved {
        file: PathBuf,
        unresolved_prefix: PathBuf,
        source: io::Error,
    },
    /// The text that a change would write does not read as settings.
    /// Nothing was written. The error carries `text`, what katai made, as
    /// the value that caused it, and its one-line message leaves the text
    /// out.
    RoundTripFailed {
        file: PathBuf,
        text: String,
        // The box keeps the error below the 128 bytes at which clippy
        // refuses a `Result`.
        error: Box<ParseError>,
    },
    File(FileError),
}

impl fmt::Display for SettingsFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { file, error } => write!(f, "{}: {error}", file.display()),
            Self::PathUnresolved {
                file,
                unresolved_prefix,
                source,
            } => write!(
                f,
                "cannot find the file that the settings file {} leads to, because {} cannot be resolved: {source}",
                file.display(),
                unresolved_prefix.display()
            ),
            Self::RoundTripFailed { file, error, .. } => write!(
                f,
                "the change of {} was not written and the file is unchanged, because the text that katai made for it does not read as settings: {error}",
                file.display()
            ),
            Self::File(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SettingsFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::PathUnresolved { source, .. } => Some(source),
            Self::File(e) => Some(e),
            Self::Parse { .. } | Self::RoundTripFailed { .. } => None,
        }
    }
}

/// Returns the line of `text`, counted from 1, at which `range` starts.
fn line_number_of(text: &str, range: TextPosition) -> usize {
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
pub(crate) fn parse_strict_yaml(text: &str) -> Result<YamlFile, ParseError> {
    // We let the library parse the text, and then refuse what its parser lets
    // through.
    //
    // 1. We parse the text.
    // 2. We run the library's strict check. The parser accepts a tab as
    //    indentation and a key given twice, and reads the first of two
    //    equal keys, so a second `bind` would be ignored without a word.
    // 3. We refuse a second document, which neither the parser nor the
    //    strict check reports.

    // 1. parse the text
    let f = YamlFile::from_str(text).map_err(convert_parser_error)?;

    // 2. run the strict check
    let violations = f
        .documents()
        .flat_map(|d| Validator::new().validate(&d))
        // A warning marks valid YAML, such as the word `yes`, which an
        // older YAML read as a boolean.
        .filter(|v| v.severity == Severity::Error);
    // The owner fixes the file from the top, so the first violation in the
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
            line: line_number_of(text, second.byte_range()),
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

/// Spells the key `name` for an error: with the path of its section in front,
/// or alone where it stands at the top of the file.
fn key_path_in(section: Option<&str>, name: &str) -> String {
    section.map_or_else(|| name.to_owned(), |s| join_key_path(s, name))
}

/// Returns the key path of each of `names`, which share one section, as
/// `key_path_in` does.
fn key_paths_in(section: Option<&str>, names: &[&str]) -> Vec<String> {
    names.iter().map(|n| key_path_in(section, n)).collect()
}

/// Fails with `UnknownKey` for the first key of `m` that is not in
/// `known_keys`. `section` is the path of `m` where `m` is a section.
fn refuse_unknown_keys(
    text: &str,
    m: &Mapping,
    section: Option<&str>,
    known_keys: &[&str],
) -> Result<(), ParseError> {
    for k in m.keys() {
        // A key that is no scalar, such as a list, is named by its text.
        let name = scalar_text(&k).unwrap_or_else(|| k.to_string().trim().to_owned());
        if !known_keys.contains(&name.as_str()) {
            return Err(ParseError::UnknownKey {
                key: key_path_in(section, &name),
                line: line_number_of(text, k.byte_range()),
                known_keys: key_paths_in(section, known_keys),
            });
        }
    }
    Ok(())
}

/// Returns the keys at the top of the file, or `None` for a file that holds
/// none. Fails with `ExpectedMapping`, or with `UnknownKey` for a key that is
/// not in `known_keys`.
pub(crate) fn parse_root_mapping(
    text: &str,
    f: &YamlFile,
    known_keys: &[&str],
) -> Result<Option<Mapping>, ParseError> {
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
            Err(ParseError::ExpectedMapping {
                section: None,
                // The document's own range starts at the comments above
                // its content.
                line: line_number_of(text, n.byte_range()),
                known_keys: key_paths_in(None, known_keys),
            })
        });
    };
    refuse_unknown_keys(text, &root, None, known_keys)?;
    Ok(Some(root))
}

/// Returns the value of the key `name` of `m`, or `None` where the key is
/// absent or has no value, as `bind:` with nothing after it.
fn value_of(m: &Mapping, name: &str) -> Option<YamlNode> {
    m.get(name)
        .filter(|n| !n.as_scalar().is_some_and(Scalar::is_null))
}

/// Returns the section `name` of `parent`, or `None` where it is absent or
/// has no value. An error names the section by `path`, which is its name with
/// the sections above it. Fails with `ExpectedMapping`, or with `UnknownKey`
/// for a key that is not in `known_keys`.
fn parse_section(
    text: &str,
    parent: &Mapping,
    name: &str,
    path: &str,
    known_keys: &[&str],
) -> Result<Option<Mapping>, ParseError> {
    // A section with every line under it commented out has no value, which
    // is how an owner's template starts.
    let Some(n) = value_of(parent, name) else {
        return Ok(None);
    };
    let Some(section) = n.as_mapping() else {
        return Err(ParseError::ExpectedMapping {
            section: Some(path.to_owned()),
            line: line_number_of(text, n.byte_range()),
            known_keys: key_paths_in(Some(path), known_keys),
        });
    };
    refuse_unknown_keys(text, section, Some(path), known_keys)?;
    Ok(Some(section.clone()))
}

/// Builds the parse error of value `n` of the key whose path is `path`.
/// `expected` says what the key takes.
fn invalid_value(text: &str, path: &str, n: &YamlNode, expected: &str) -> ParseError {
    ParseError::InvalidValue {
        key: path.to_owned(),
        line: line_number_of(text, n.byte_range()),
        found: n.to_string().trim().to_owned(),
        expected: expected.to_owned(),
    }
}

/// Parses value `n` of the key whose path is `path` with `parse`. Fails with
/// `InvalidValue`, which says `expected`, where `n` is no scalar or `parse`
/// refuses its text.
fn parse_scalar<T>(
    text: &str,
    path: &str,
    n: &YamlNode,
    expected: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, ParseError> {
    scalar_text(n)
        .and_then(|t| parse(&t))
        .ok_or_else(|| invalid_value(text, path, n, expected))
}

/// Parses the value of the key `name` of `m`, whose path is `path`, as
/// `parse_scalar` does. Returns `None` where the key is absent or has no
/// value.
pub(crate) fn parse_key<T>(
    text: &str,
    m: &Mapping,
    name: &str,
    path: &str,
    expected: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<Option<T>, ParseError> {
    value_of(m, name)
        .map(|n| parse_scalar(text, path, &n, expected, parse))
        .transpose()
}

fn parse_bind_key(text: &str, server: &Mapping) -> Result<Option<SocketAddr>, ParseError> {
    let key = OwnerSettingsKey::Bind;
    parse_key(
        text,
        server,
        key.name(),
        &key.key_path(),
        &format!("a socket address such as `{DEFAULT_BIND}`"),
        // A name such as `localhost:5282` is refused (ADR-7), because this
        // parse resolves no name.
        |t| SocketAddr::from_str(t).ok(),
    )
}

fn parse_public_url_key(text: &str, server: &Mapping) -> Result<Option<PublicUrl>, ParseError> {
    let key = OwnerSettingsKey::PublicUrl;
    let [first, second] = PUBLIC_URL_SCHEMES;
    parse_key(
        text,
        server,
        key.name(),
        &key.key_path(),
        &format!("an address that starts with `{first}://` or `{second}://`"),
        parse_public_url,
    )
}

/// Parses the key `hosts`. Returns no names where the key is absent or has no
/// value. Fails with `InvalidValue` where the value is no list, an entry is no
/// host name, or an entry names the host of an earlier entry.
fn parse_hosts_key(text: &str, server: &Mapping) -> Result<UrlHosts, ParseError> {
    let key = OwnerSettingsKey::Hosts;
    let path = key.key_path();
    let expected = "a list of host names, each without a scheme, a port or a path";
    let Some(n) = value_of(server, key.name()) else {
        return Ok(UrlHosts::default());
    };
    let list = n
        .as_sequence()
        .ok_or_else(|| invalid_value(text, &path, &n, expected))?;
    let mut names = Vec::new();
    for entry in list.values() {
        let name = parse_scalar(text, &path, &entry, expected, parse_url_host)?;
        // The parsed names are compared, so `Katai.LAN` and `katai.lan`
        // count as one name.
        if names.contains(&name) {
            let listed_once = "a host name that no earlier entry lists";
            return Err(invalid_value(text, &path, &entry, listed_once));
        }
        names.push(name);
    }
    Ok(UrlHosts(names))
}

/// Says what the key `model` of a role takes, for the error of a wrong value.
pub(crate) fn describe_expected_model() -> String {
    format!(
        "one word, which is the name of a model or `{SESSION_MODEL}` for the session's own model"
    )
}

/// Says what the key `effort` of a role takes, for the error of a wrong value.
pub(crate) fn describe_expected_effort() -> String {
    format!("one of {}", Effort::words().join(", "))
}

/// Parses one role, whose keys are `m` and whose path is `path`. Returns
/// `None` where it names neither a model nor an effort. Fails with
/// `InvalidValue`, or with `MissingKey` for an effort without a model.
fn parse_role_model(text: &str, m: &Mapping, path: &str) -> Result<Option<RoleModel>, ParseError> {
    let model_path = join_key_path(path, MODEL_KEY);
    let model = parse_key(
        text,
        m,
        MODEL_KEY,
        &model_path,
        &describe_expected_model(),
        parse_subagent_model,
    )?;
    let effort = parse_key(
        text,
        m,
        EFFORT_KEY,
        &join_key_path(path, EFFORT_KEY),
        &describe_expected_effort(),
        Effort::from_word,
    )?;
    match (model, effort) {
        (Some(model), effort) => Ok(Some(RoleModel { model, effort })),
        (None, None) => Ok(None),
        // The file has an effort and does not say for which model. An owner who
        // means the session's model writes `model: session`.
        (None, Some(_)) => Err(ParseError::MissingKey {
            key: model_path,
            line: line_number_of(text, m.byte_range()),
        }),
    }
}

/// Parses the section `models`, and returns the model of each role that the
/// file names. Fails with `UnknownKey` for an unknown agent before it reads
/// any role, and for an unknown role or an unknown key of a role. It also
/// fails with `ExpectedMapping`, `InvalidValue` or `MissingKey`.
fn parse_role_models(
    text: &str,
    root: &Mapping,
) -> Result<BTreeMap<(CodingAgent, SubagentRole), RoleModel>, ParseError> {
    let mut role_models = BTreeMap::new();
    let agent_names = CodingAgent::all().map(CodingAgent::as_str);
    let Some(models) = parse_section(text, root, MODELS_SECTION, MODELS_SECTION, &agent_names)?
    else {
        return Ok(role_models);
    };
    let role_names = SubagentRole::words();
    for coding_agent in CodingAgent::all() {
        let Some(roles) = parse_section(
            text,
            &models,
            coding_agent.as_str(),
            &agent_section(coding_agent),
            &role_names,
        )?
        else {
            continue;
        };
        for &role in SubagentRole::ALL {
            let key = OwnerSettingsKey::RoleModel { coding_agent, role };
            let path = key.key_path();
            let keys = parse_section(text, &roles, key.name(), &path, &[MODEL_KEY, EFFORT_KEY])?;
            let role_model = keys
                .map(|m| parse_role_model(text, &m, &path))
                .transpose()?;
            // A role is absent where its section has no value, and also where
            // the section names neither a model nor an effort.
            if let Some(role_model) = role_model.flatten() {
                role_models.insert((coding_agent, role), role_model);
            }
        }
    }
    Ok(role_models)
}

/// Parses the settings from a parsed file. Fails with the first parse
/// error, in the order that `parse_owner_settings` gives.
pub(crate) fn parse_owner_settings_yaml(
    text: &str,
    f: &YamlFile,
) -> Result<OwnerSettings, ParseError> {
    // Only the sections may stand at the top of the file. A `bind` there is
    // refused as an unknown key, because it would have no effect.
    let Some(root) = parse_root_mapping(text, f, &[SERVER_SECTION, MODELS_SECTION])? else {
        return Ok(OwnerSettings::default());
    };
    let server_keys = OwnerSettingsKey::SERVER_KEYS.map(OwnerSettingsKey::name);
    let section = parse_section(text, &root, SERVER_SECTION, SERVER_SECTION, &server_keys)?;
    let server_settings = match section {
        Some(server) => OwnerSettings {
            bind: parse_bind_key(text, &server)?,
            public_url: parse_public_url_key(text, &server)?,
            hosts: parse_hosts_key(text, &server)?,
            ..OwnerSettings::default()
        },
        None => OwnerSettings::default(),
    };
    Ok(OwnerSettings {
        role_models: parse_role_models(text, &root)?,
        ..server_settings
    })
}

/// Parses the text of the owner's settings file. Fails with the first parse
/// error of the text: one in the form of the file, then one in the keys of
/// the server, then one in the models of the roles.
pub fn parse_owner_settings(text: &str) -> Result<OwnerSettings, ParseError> {
    parse_owner_settings_yaml(text, &parse_strict_yaml(text)?)
}

/// Returns the bytes of a settings file or a plan as text. Fails with
/// `NotUtf8`.
pub(crate) fn decode_utf8(bytes: Option<&[u8]>) -> Result<&str, ParseError> {
    // A missing settings file, which is `None`, reads as an empty one. A
    // server without one is the simple case (ADR-7), and a repository without
    // one gives no value (ADR-19).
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
pub(crate) fn canonicalize_existing_prefix(file: &Path) -> Result<PathBuf, SettingsFileError> {
    // We resolve the part of the path that exists, and keep the rest as it is.
    //
    // 1. We walk from the file up to the first part that has an entry on
    //    the disk. An owner's whole settings folder can be a link into
    //    dotfiles that are not there yet, and the file then has no entry.
    // 2. We resolve that part, which fails for a link that points at
    //    nothing.
    // 3. We join the names below that part to the resolved path.
    let unresolved = |prefix: &Path, source| SettingsFileError::PathUnresolved {
        file: file.to_path_buf(),
        unresolved_prefix: prefix.to_path_buf(),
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

/// Reads the settings file at `file` with `parse`, which gets its text. A
/// missing file reads as an empty one. Fails with `Parse`, `PathUnresolved`
/// or `File`.
pub fn read_settings_file<T>(
    file: &Path,
    parse: impl FnOnce(&str) -> Result<T, ParseError>,
) -> Result<T, SettingsFileError> {
    // Without this, a link that points at nothing would read as a missing
    // file.
    let path = canonicalize_existing_prefix(file)?;
    // A read takes no lock. katai replaces the file by a rename, and an
    // editor that writes the file takes no lock of katai's.
    let bytes = files::read_file(&path).map_err(SettingsFileError::File)?;
    decode_utf8(bytes.as_deref())
        .and_then(parse)
        .map_err(|error| SettingsFileError::Parse {
            file: file.to_path_buf(),
            error,
        })
}

/// Sets the value of one key, and only where the file still holds the value
/// that the caller expects. Where it holds another value, the whole change
/// is a conflict and nothing is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareAndSet<T> {
    pub expected: T,
    pub new: T,
}

/// One edit of the list of host names. Each is valid on any list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEdit {
    /// After it the name is listed. A new name goes to the end.
    Add(UrlHost),
    /// After it the name is not listed.
    Remove(UrlHost),
    /// After it `from` is not listed and `to` is. Where `to` is not listed
    /// yet, `to` takes the position of `from`, and otherwise `from` goes and
    /// `to` stays where it is. Where the two are one name, nothing changes.
    Rename { from: UrlHost, to: UrlHost },
}

/// A change of the host names: the list that the caller expects the file
/// to hold, and the edits in the order they apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostsChange {
    pub expected: UrlHosts,
    pub edits: Vec<HostEdit>,
}

/// The keys that a caller changes. A key that is `None`, or a role that is
/// not in `role_models`, is not changed. A new value of `None` removes
/// `bind`, `public_url` or the role from the file.
/// A role changes as a whole, because its model and its effort are one
/// choice: a new model with the old effort is a pair that nobody chose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnerSettingsPatch {
    pub bind: Option<CompareAndSet<Option<SocketAddr>>>,
    pub public_url: Option<CompareAndSet<Option<PublicUrl>>>,
    pub hosts: Option<HostsChange>,
    pub role_models: BTreeMap<(CodingAgent, SubagentRole), CompareAndSet<Option<RoleModel>>>,
}

/// The conflict of a patch: the keys whose value in the file differs from the
/// value that the caller expected, and the current settings of the file.
#[derive(Debug, PartialEq, Eq)]
pub struct Conflict {
    pub keys: Vec<OwnerSettingsKey>,
    pub current: OwnerSettings,
}

/// What a change did to the file. Each case has the settings of the file.
#[derive(Debug, PartialEq, Eq)]
pub enum ChangeOutcome<T> {
    Written(T),
    /// The change asked for what the file already holds.
    Unchanged(T),
}

/// What a change does to the text of a file.
#[derive(Debug, PartialEq, Eq)]
struct TextChange<T> {
    /// `None` where the change asked for what the file already holds.
    new_text: Option<String>,
    /// The settings of the file after the change.
    settings: T,
}

/// Why the new text of a change could not be worked out.
#[derive(Debug, PartialEq, Eq)]
enum TextChangeError {
    InvalidCurrentText(ParseError),
    /// The text that the change made does not read as settings.
    RoundTripFailed {
        text: String,
        error: ParseError,
    },
}

/// Finds each key that `p` names whose value in `in_file` differs from the
/// value that the caller expected.
fn find_conflicting_keys(p: &OwnerSettingsPatch, in_file: &OwnerSettings) -> Vec<OwnerSettingsKey> {
    // Typed values are compared, so other quotes in the file, or capitals
    // in a host name, are no change.
    let differs_by_key = [
        (
            OwnerSettingsKey::Bind,
            p.bind
                .as_ref()
                .is_some_and(|change| change.expected != in_file.bind),
        ),
        (
            OwnerSettingsKey::PublicUrl,
            p.public_url
                .as_ref()
                .is_some_and(|change| change.expected != in_file.public_url),
        ),
        (
            OwnerSettingsKey::Hosts,
            p.hosts
                .as_ref()
                .is_some_and(|h| h.expected != in_file.hosts),
        ),
    ];
    let role_differs = p.role_models.iter().map(|(&(coding_agent, role), change)| {
        (
            OwnerSettingsKey::RoleModel { coding_agent, role },
            change.expected.as_ref() != in_file.role_models.get(&(coding_agent, role)),
        )
    });
    differs_by_key
        .into_iter()
        .chain(role_differs)
        .filter_map(|(k, differs)| differs.then_some(k))
        .collect()
}

/// Returns the position of the entry of list `s` that reads as name `n`.
fn position_of(s: &Sequence, n: &UrlHost) -> Option<usize> {
    // The file may spell a name with capitals, so the parsed names are
    // compared.
    s.values().position(|entry| {
        scalar_text(&entry)
            .and_then(|t| parse_url_host(&t))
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
            let renamed = position_of(s, from)
                .filter(|_| position_of(s, to).is_none())
                .and_then(|i| s.get(i));
            // Only the text of the name changes, so the entry keeps its position
            // and every comment, also where the name stands on a line below its
            // dash.
            if let Some(name) = renamed.as_ref().and_then(YamlNode::as_scalar) {
                // The name gets quotes where YAML would read it as something
                // else, as `[::1]`, which is a list. In a list on one line it
                // always gets them, because the crate does not see that a comma
                // or a brace ends a name there.
                let text = if s.is_flow_style() {
                    ScalarValue::double_quoted(to.as_str())
                } else {
                    ScalarValue::string(to.as_str())
                };
                name.set_value(&text.to_yaml_string());
            } else {
                // The new name is listed already, or the old one is not.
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
    let key = OwnerSettingsKey::Hosts.name();
    // The clone is a second handle of the list in the file's tree.
    let existing = value_of(server, key).and_then(|n| n.as_sequence().cloned());
    // katai adds no `hosts` that names nothing. A list that the file has
    // stays, also where the edits take its last name.
    if existing.is_none() && !edits.iter().any(adds_a_name) {
        return;
    }
    let made = || {
        // A list in block style holds one name per line, as an owner writes
        // it.
        server.set(key, Sequence::new_pending_block());
        server.get_sequence(key)
    };
    // The key always holds a list here, because `made` set one where the file
    // had none, so the edits are never dropped.
    let Some(list) = existing.or_else(made) else {
        return;
    };
    // The list of the file is edited and never replaced, because a new list
    // would lose the comments inside the old one.
    for e in edits {
        apply_host_edit(&list, e);
    }
}

/// Says whether the patch `p` puts a value into the section `server`.
fn sets_a_server_key(p: &OwnerSettingsPatch) -> bool {
    p.bind.as_ref().is_some_and(|k| k.new.is_some())
        || p.public_url.as_ref().is_some_and(|k| k.new.is_some())
        || p.hosts
            .as_ref()
            .is_some_and(|h| h.edits.iter().any(adds_a_name))
}

/// Returns the mapping at the top of the file's tree, or `None` where the
/// file holds none.
fn root_mapping(f: &YamlFile) -> Option<Mapping> {
    f.document().and_then(|d| d.as_mapping())
}

/// Returns the mapping at the top of the file's tree. Makes it where the file
/// holds none, with the empty section `first`, which is the one that the
/// caller changes next.
fn ensure_root_mapping(f: &YamlFile, first: &str) -> Option<Mapping> {
    let d = f.ensure_document();
    // A file that is only `---` has a document with no mapping in it, and
    // setting a key on the document makes the mapping.
    if d.as_mapping().is_none() {
        d.set(first, Mapping::new());
    }
    // The document holds a mapping here, because the read of the file
    // refused every other content, so no caller gets `None`.
    d.as_mapping()
}

/// Returns the section `name` of `parent`, and makes it where the key is
/// absent or has no value.
fn ensure_section(parent: &Mapping, name: &str) -> Mapping {
    parent.entry(name).or_insert_mapping()
}

/// Sets the key `name` of `m` to `new`, or removes the key for `None`.
fn set_or_remove(m: &Mapping, name: &str, new: Option<String>) {
    match new {
        Some(value) => m.set(name, value),
        // The file names only what the owner set, so a key that goes back to
        // its default is taken out and not written with the default.
        None => {
            m.remove(name);
        }
    }
}

/// Changes the key `name` of `m`, whose value the file reads as `in_file`,
/// to `new`, or removes it for `None`. `as_text` gives the text of a value.
fn apply_new_value<T: PartialEq>(
    m: &Mapping,
    name: &str,
    new: Option<&T>,
    in_file: Option<&T>,
    as_text: impl Fn(&T) -> String,
) {
    // Where the file already has the new value, its line stays as the owner
    // wrote it, with its quotes. The removal of a key without a value, such
    // as `bind:`, leaves its line too.
    if new != in_file {
        set_or_remove(m, name, new.map(as_text));
    }
}

/// Applies the keys of the server that `p` names to the tree of the file,
/// which reads as `in_file`.
fn apply_server_change(f: &YamlFile, p: &OwnerSettingsPatch, in_file: &OwnerSettings) {
    // A change that sets nothing adds no empty `server` to the file.
    let server = if sets_a_server_key(p) {
        ensure_root_mapping(f, SERVER_SECTION).map(|root| ensure_section(&root, SERVER_SECTION))
    } else {
        root_mapping(f).and_then(|root| root.get_mapping(SERVER_SECTION))
    };
    let Some(server) = server else {
        return;
    };
    if let Some(change) = &p.bind {
        apply_new_value(
            &server,
            OwnerSettingsKey::Bind.name(),
            change.new.as_ref(),
            in_file.bind.as_ref(),
            SocketAddr::to_string,
        );
    }
    if let Some(change) = &p.public_url {
        apply_new_value(
            &server,
            OwnerSettingsKey::PublicUrl.name(),
            change.new.as_ref(),
            in_file.public_url.as_ref(),
            |u| u.as_str().to_owned(),
        );
    }
    if let Some(h) = &p.hosts {
        apply_host_edits(&server, &h.edits);
    }
}

/// Sets the role `role` of `coding_agent` to `new`, or takes the role out of the
/// file for `None`. The file reads the role as `in_file`.
pub(crate) fn apply_role_change(
    f: &YamlFile,
    coding_agent: CodingAgent,
    role: SubagentRole,
    new: Option<&RoleModel>,
    in_file: Option<&RoleModel>,
) {
    // The whole role is compared first, because the removal below would also
    // take a role that reads as absent, such as `judge:` with a commented-out
    // model below it.
    if new == in_file {
        return;
    }
    let Some(new) = new else {
        // The role goes with the comments inside it. Its agent's section may
        // be left empty, which reads as an agent without a role. No section
        // is made for a removal.
        let roles = root_mapping(f)
            .and_then(|root| root.get_mapping(MODELS_SECTION))
            .and_then(|models| models.get_mapping(coding_agent.as_str()));
        if let Some(roles) = roles {
            roles.remove(role.word());
        }
        return;
    };
    // The root is always there, as `ensure_root_mapping` says.
    let Some(root) = ensure_root_mapping(f, MODELS_SECTION) else {
        return;
    };
    let models = ensure_section(&root, MODELS_SECTION);
    let roles = ensure_section(&models, coding_agent.as_str());
    let keys = ensure_section(&roles, role.word());
    // Each key is set in place, so the comment beside it stays. An effort
    // that goes takes its line and the comment beside it along.
    apply_new_value(
        &keys,
        MODEL_KEY,
        Some(&new.model),
        in_file.map(|m| &m.model),
        |m| m.as_str().to_owned(),
    );
    apply_new_value(
        &keys,
        EFFORT_KEY,
        new.effort.as_ref(),
        in_file.and_then(|m| m.effort.as_ref()),
        |e| e.word().to_owned(),
    );
}

/// Applies the patch `p` to the tree of the owner's file, which reads as
/// `in_file`. Fails with the conflict where a key has another value than the
/// caller expected, and then changes nothing (ADR-7).
pub(crate) fn apply_owner_settings_patch(
    f: &YamlFile,
    p: &OwnerSettingsPatch,
    in_file: &OwnerSettings,
    // The box keeps the error below the 128 bytes at which clippy refuses a
    // `Result`.
) -> Result<(), Box<Conflict>> {
    let keys = find_conflicting_keys(p, in_file);
    if !keys.is_empty() {
        return Err(Box::new(Conflict {
            keys,
            current: in_file.clone(),
        }));
    }
    apply_server_change(f, p, in_file);
    for (&(coding_agent, role), change) in &p.role_models {
        let role_in_file = in_file.role_models.get(&(coding_agent, role));
        apply_role_change(f, coding_agent, role, change.new.as_ref(), role_in_file);
    }
    Ok(())
}

/// Works out what `apply` does to the text of a settings file. `parse` reads
/// the settings from a tree. It also gets the text of that tree, to find the
/// line that an error names. `apply` changes the tree, or fails and changes
/// nothing. Returns the inner error where `apply` fails with it. Fails with
/// `InvalidCurrentText` where `text` has a parse error, and with
/// `RoundTripFailed` where the new text does not read as settings.
fn change_settings_text<T, E>(
    text: &str,
    parse: fn(&str, &YamlFile) -> Result<T, ParseError>,
    apply: impl FnOnce(&YamlFile, &T) -> Result<(), E>,
) -> Result<Result<TextChange<T>, E>, TextChangeError> {
    // We change the tree of the text, and check the text that comes out of it
    // before anybody writes it.
    //
    // 1. We parse the text into its tree and into its settings, so that a
    //    file with a parse error is refused before anything changes.
    // 2. We let the caller change the tree. An error of the caller ends the
    //    change here.
    // 3. We read the new text back. The YAML crate is young, and a text that
    //    does not read would stop the next command that needs the file. No
    //    known input makes the read fail.

    // 1. parse the text
    let f = parse_strict_yaml(text).map_err(TextChangeError::InvalidCurrentText)?;
    let in_file = parse(text, &f).map_err(TextChangeError::InvalidCurrentText)?;

    // 2. change the tree
    if let Err(e) = apply(&f, &in_file) {
        return Ok(Err(e));
    }
    let new_text = f.to_string();
    if new_text == text {
        return Ok(Ok(TextChange {
            new_text: None,
            settings: in_file,
        }));
    }

    // 3. read the new text back
    match parse_strict_yaml(&new_text).and_then(|f| parse(&new_text, &f)) {
        Ok(settings) => Ok(Ok(TextChange {
            new_text: Some(new_text),
            settings,
        })),
        Err(error) => Err(TextChangeError::RoundTripFailed {
            text: new_text,
            error,
        }),
    }
}

/// A change of a settings file whose new text is worked out and not written
/// yet. It holds the lock of the file until it is written or dropped, and a
/// drop writes nothing.
#[derive(Debug)]
pub(crate) struct PreparedSettingsChange<T> {
    locked: LockedFile,
    change: TextChange<T>,
}

/// Works out the change of the settings file at `file` by `apply`, and leaves
/// the file as it is. Makes the folder of the file and its lock file where they
/// are missing. `parse` and `apply` are those of `change_settings_text`.
///
/// The comments of the file stay, except these:
///
/// - A removal by `apply` takes comments along: the one beside the key or
///   host name that it removes, and those inside a role that it removes. A
///   comment on the line above stays, and so does one below the last key of
///   a removed role.
/// - A new value takes along the comments of an old value that stands on a
///   line below its key: those on lines of their own between the key and
///   the old value, and the one beside the old value. A removal takes them
///   along too.
/// - Where a host name stands on a line below its dash, a removal takes along
///   every comment from the dash to the name.
///
/// Returns the inner error where `apply` fails with it, and gives the lock
/// back. Fails with `Parse`, with `RoundTripFailed`, with `PathUnresolved`
/// where a link of the path points at nothing, and with `File` where the file
/// cannot be locked or read.
pub(crate) fn prepare_settings_change<T, E>(
    file: &Path,
    parse: fn(&str, &YamlFile) -> Result<T, ParseError>,
    apply: impl FnOnce(&YamlFile, &T) -> Result<(), E>,
) -> Result<Result<PreparedSettingsChange<T>, E>, SettingsFileError> {
    // We read the file under its lock and work out its new text.
    //
    // 1. We resolve a link first, so that the lock, the read and the write
    //    name the file that it points to. The write replaces a file by a
    //    rename, which would put a plain file where the link was.
    // 2. We read the file under its lock, so that no other change of katai
    //    lands between this read and the write.
    // 3. We work out the new text and hand it on with the lock.

    // The errors name the path as the caller gave it, and not the path that a
    // link resolves to.
    let parse_error_in = |error| SettingsFileError::Parse {
        file: file.to_path_buf(),
        error,
    };

    // 1. resolve a link
    let path = canonicalize_existing_prefix(file)?;

    // 2. lock and read
    let locked = files::lock_for_edit(&path).map_err(SettingsFileError::File)?;
    let text = decode_utf8(locked.bytes()).map_err(parse_error_in)?;

    // 3. work out the new text
    let change = change_settings_text(text, parse, apply).map_err(|error| match error {
        TextChangeError::InvalidCurrentText(error) => parse_error_in(error),
        TextChangeError::RoundTripFailed { text, error } => SettingsFileError::RoundTripFailed {
            file: file.to_path_buf(),
            text,
            error: Box::new(error),
        },
    })?;
    Ok(change.map(|change| PreparedSettingsChange { locked, change }))
}

impl<T> PreparedSettingsChange<T> {
    /// Replaces the file by its new text where it has one, makes the file where
    /// it is missing, and gives the lock back. Fails with `File`. The file may
    /// then already have its new text, where only the sync of its folder
    /// failed.
    pub(crate) fn write(self) -> Result<ChangeOutcome<T>, SettingsFileError> {
        let TextChange { new_text, settings } = self.change;
        let Some(text) = new_text else {
            return Ok(ChangeOutcome::Unchanged(settings));
        };
        self.locked
            .replace(text.as_bytes())
            .map_err(SettingsFileError::File)?;
        Ok(ChangeOutcome::Written(settings))
    }
}
