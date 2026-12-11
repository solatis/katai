//! katai's settings file: the three keys of the server as typed values with
//! their defaults.

use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::{self, FromStr};

use url::{Host, Url};
use yaml_edit::{
    Mapping, Scalar, TextPosition, YamlError, YamlFile, YamlNode, byte_offset_to_line_column,
};

use crate::folders::{self, FoldersError};

/// The address that the server binds where the file names none, which ADR-7
/// gives: the loopback address, port 5282.
const DEFAULT_BIND: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 5282);
/// The section of the file that holds every key the program knows (ADR-7).
const SERVER_SECTION: &str = "server";
/// The schemes that a public address may have, which are those a browser
/// opens as a page. The parse and the line of a mistake both read them.
const PUBLIC_URL_SCHEMES: [&str; 2] = ["http", "https"];

/// One of the keys of the settings file that the program knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Bind,
    PublicUrl,
    Hosts,
}

impl Key {
    /// Returns the key's name inside the `server` section, as the file spells it.
    fn name(self) -> &'static str {
        match self {
            Self::Bind => "bind",
            Self::PublicUrl => "public_url",
            Self::Hosts => "hosts",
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

/// Parses `text` as a public address. Returns `None` where it is no
/// absolute address, has another scheme or has no host.
pub fn parse_public_url(text: &str) -> Option<PublicUrl> {
    Url::parse(text)
        .ok()
        // The crate also accepts `ftp://x.example` and `mailto:a@b.c`, which
        // no browser opens as a page.
        .filter(|u| PUBLIC_URL_SCHEMES.contains(&u.scheme()) && u.has_host())
        .map(PublicUrl)
}

/// A further name that the server answers under: a host name, an IPv4
/// address or an IPv6 address in brackets, in lower case. Only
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
/// port, a path or a space, or is empty.
pub fn parse_host_name(text: &str) -> Option<HostName> {
    // The crate lowers the case and writes a name outside ASCII as punycode,
    // so `Third.LAN` and `third.lan` become one name.
    Host::parse(text).ok().map(|h| HostName(h.to_string()))
}

/// The address that the server binds, as the settings file can hold it: an
/// IPv4 or IPv6 address with a port. Only `parse_bind_address` builds one,
/// from a text, so it carries no flow information, which the text of an
/// address cannot hold.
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
    SocketAddr::from_str(text).ok().map(BindAddress)
}

/// The further names that the server answers under, in the order of the
/// file. Only `parse_hosts_key` builds one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostNames(Vec<HostName>);

impl HostNames {
    pub fn as_slice(&self) -> &[HostName] {
        &self.0
    }
}

/// The settings of the server as the settings file names them. A `bind` of
/// `None` says that the file names no address, so the default holds and is
/// not written.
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

/// What is wrong in the text of a settings file. A line counts from 1.
#[derive(Debug, PartialEq, Eq)]
pub enum Mistake {
    /// The file's bytes are no UTF-8 text. `line` is the line of the first
    /// byte that is none.
    NotUtf8 { line: usize },
    /// The text is no YAML: the parser refused it. `line_and_column` is
    /// where the library gives a place.
    NotYaml {
        line_and_column: Option<(usize, usize)>,
        message: String,
    },
    /// The file's content is a list or a single value and no mapping of keys.
    RootNotMapping { line: usize },
    /// `server` holds a list or a single value and no mapping of keys.
    ServerNotMapping { line: usize },
    /// A known key holds a value of the wrong kind, such as `bind: yes`.
    /// `found` is the value's text as the file has it.
    WrongValue {
        key: Key,
        line: usize,
        found: String,
    },
}

/// Says what the file may hold as the value of key `k`, for the line of a
/// wrong value.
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
            Self::RootNotMapping { line } => write!(
                f,
                "line {line}: the file holds a list or a single value, and katai expects the key `{SERVER_SECTION}`"
            ),
            Self::ServerNotMapping { line } => write!(
                f,
                "line {line}: `{SERVER_SECTION}` holds a list or a single value, and katai expects its keys below it"
            ),
            Self::WrongValue { key, line, found } => write!(
                f,
                "line {line}: `{SERVER_SECTION}.{}` holds `{found}`, and katai expects {}",
                key.name(),
                expected_value(*key)
            ),
        }
    }
}

/// What failed while katai read the settings file.
#[derive(Debug)]
pub enum SettingsError {
    Mistake {
        file: PathBuf,
        mistake: Mistake,
    },
    /// The folders module could not read the file.
    Folders(FoldersError),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mistake { file, mistake } => write!(f, "{}: {mistake}", file.display()),
            Self::Folders(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Folders(e) => Some(e),
            Self::Mistake { .. } => None,
        }
    }
}

/// Returns the line of `text`, counted from 1, at which `range` starts.
fn line_of(text: &str, range: TextPosition) -> usize {
    byte_offset_to_line_column(text, range.start as usize).line
}

/// Parses `text` as a settings file. Fails with `NotYaml` where the parser
/// refuses the text.
fn parse_strict_yaml(text: &str) -> Result<YamlFile, Mistake> {
    YamlFile::from_str(text).map_err(|e| match e {
        YamlError::Parse {
            message,
            line,
            column,
        } => Mistake::NotYaml {
            line_and_column: line.zip(column),
            message,
        },
        // The parse of a text reads no file and resolves no alias, so it
        // fails with no other case.
        other => Mistake::NotYaml {
            line_and_column: None,
            message: other.to_string(),
        },
    })
}

/// Returns the `server` section of a parsed file, or `None` where the file
/// has no content, no `server` key or a `server` key with no value. Fails
/// with `RootNotMapping` or `ServerNotMapping` where one of the two holds a
/// list or a single value.
fn server_section(text: &str, f: &YamlFile) -> Result<Option<Mapping>, Mistake> {
    // A file that is empty or holds only comments has no document, and reads
    // as the defaults.
    let Some(d) = f.document() else {
        return Ok(None);
    };
    let Some(root) = d.as_mapping() else {
        // A file that is only `---` has a document with no content.
        let has_content =
            d.as_sequence().is_some() || d.as_scalar().is_some() || d.as_tagged().is_some();
        return if has_content {
            Err(Mistake::RootNotMapping {
                line: line_of(text, d.byte_range()),
            })
        } else {
            Ok(None)
        };
    };
    let Some(server) = root.get(SERVER_SECTION) else {
        return Ok(None);
    };
    // YAML reads `server:` with every line under it commented out as null,
    // which is how a user's template starts.
    if server.as_scalar().is_some_and(Scalar::is_null) {
        return Ok(None);
    }
    match server.as_mapping() {
        Some(section) => Ok(Some(section.clone())),
        None => Err(Mistake::ServerNotMapping {
            line: line_of(text, server.byte_range()),
        }),
    }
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

/// Returns the text of a plain or quoted scalar, or `None` for a list, a
/// mapping, a tagged value or an alias.
fn scalar_text(n: &YamlNode) -> Option<String> {
    // The text is returned as written, so `12` and `yes` reach the key's own
    // parse as text and fail there, and YAML's own typing of a value plays
    // no part.
    n.as_scalar().map(Scalar::as_string)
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

/// Parses the address to bind from the `server` section. Returns `None`
/// where the key is absent, and fails with `WrongValue` where its value is
/// no socket address.
fn parse_bind_key(text: &str, server: &Mapping) -> Result<Option<BindAddress>, Mistake> {
    value_of(server, Key::Bind)
        .map(|n| {
            scalar_text(&n)
                .and_then(|t| parse_bind_address(&t))
                .ok_or_else(|| wrong_value(text, Key::Bind, &n))
        })
        .transpose()
}

/// Parses the public address from the `server` section. Returns `None`
/// where the key is absent, and fails with `WrongValue` where its value is
/// no public address.
fn parse_public_url_key(text: &str, server: &Mapping) -> Result<Option<PublicUrl>, Mistake> {
    value_of(server, Key::PublicUrl)
        .map(|n| {
            scalar_text(&n)
                .and_then(|t| parse_public_url(&t))
                .ok_or_else(|| wrong_value(text, Key::PublicUrl, &n))
        })
        .transpose()
}

/// Parses the further host names from the `server` section, in the order of
/// the file. Returns an empty list where the key is absent. Fails with
/// `WrongValue` where the value is no list or an entry is no host name.
fn parse_hosts_key(text: &str, server: &Mapping) -> Result<HostNames, Mistake> {
    let Some(n) = value_of(server, Key::Hosts) else {
        return Ok(HostNames::default());
    };
    let list = n
        .as_sequence()
        .ok_or_else(|| wrong_value(text, Key::Hosts, &n))?;
    list.values()
        .map(|entry| {
            // The line is the entry's own and not the key's, so the user
            // finds the bad name in a long list.
            scalar_text(&entry)
                .and_then(|t| parse_host_name(&t))
                .ok_or_else(|| wrong_value(text, Key::Hosts, &entry))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(HostNames)
}

/// Parses the three settings from a parsed file. Fails with the first
/// mistake.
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

/// Reads the settings from the file at `file`. A missing file gives the
/// settings that name nothing. Takes no lock. Fails with `Folders` where
/// the file cannot be read, or with `Mistake`, which names the file, where
/// the file has a mistake.
pub fn read_settings(file: &Path) -> Result<Settings, SettingsError> {
    // A read that no write follows takes no lock, because the file is
    // replaced by a rename and is never half written.
    let bytes = folders::read_whole(file).map_err(SettingsError::Folders)?;
    text_of(bytes.as_deref())
        .and_then(settings_of_text)
        .map_err(|mistake| SettingsError::Mistake {
            file: file.to_path_buf(),
            mistake,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::fs;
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

    /// Draws the text of a public address: a scheme, a host, and a port and
    /// a path as drawn.
    fn drawn_public_url_text() -> impl Strategy<Value = String> {
        (
            prop::sample::select(PUBLIC_URL_SCHEMES.to_vec()),
            drawn_host_name_text(),
            prop::option::of(1u16..),
            prop::option::of("[a-z]{1,6}"),
        )
            .prop_map(|(scheme, host, port, path)| {
                let port = port.map_or_default(|p| format!(":{p}"));
                let path = path.map_or_default(|p| format!("/{p}/"));
                format!("{scheme}://{host}{port}{path}")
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
            prop_assert_eq!(&s.public_url, &public_url.as_deref().and_then(parse_public_url));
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
            assert_eq!(s.hosts.as_slice(), names(expected.hosts), "{name}");
        }
    }
}
