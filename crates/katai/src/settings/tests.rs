//! The tests of the settings.
//!
//! A behavior that holds for every settings file is a property over drawn
//! files, which "Drawn files" below builds. A property runs on a text and
//! touches no disk. What only a real file shows, such as a missing file, a
//! link or two writers, is an example that runs through `read_settings` and
//! `change_settings` in a temporary folder.
//!
//! The tests of the server use the generators of an address, a host name and
//! a list of hosts too.

use super::*;
use proptest::prelude::*;
use proptest::sample::Index;
use std::thread;
use tempfile::TempDir;

// Drawn files
//
// A drawn file is a description of a settings file: the values that it
// names and how it spells them. The description gives the text and, apart
// from the text, the values that a read must find and the line of each
// value, so no property works out its expected result with the code under
// test.

/// The quotes around a value in the file.
#[derive(Debug, Clone, Copy)]
enum Quotes {
    None,
    Single,
    Double,
}

/// What a drawn file holds for `bind` or for `public_url`.
#[derive(Debug, Clone)]
enum DrawnKey<T> {
    /// The file has no line for the key.
    Absent,
    /// The file has the key with no value, as `bind:`.
    Bare,
    Named(T, Quotes),
}

impl<T: Clone> DrawnKey<T> {
    /// Returns the value that a read must find for the key.
    fn named(&self) -> Option<T> {
        match self {
            Self::Absent | Self::Bare => None,
            Self::Named(value, _) => Some(value.clone()),
        }
    }
}

/// A host name of a drawn file. `name` is what a read must find. The file
/// may spell it with capitals and with a dot at its end.
#[derive(Debug, Clone)]
pub(crate) struct DrawnHost {
    pub(crate) name: String,
    capitals: bool,
    dot: bool,
}

impl DrawnHost {
    pub(crate) fn spelled(&self) -> String {
        let name = if self.capitals {
            self.name.to_uppercase()
        } else {
            self.name.clone()
        };
        if self.dot { format!("{name}.") } else { name }
    }
}

/// A settings file in block style, with a comment above and beside each
/// value that it holds.
#[derive(Debug, Clone)]
struct DrawnFile {
    /// The number of comment lines above `server:`.
    top_comments: usize,
    bind: DrawnKey<SocketAddr>,
    /// The URL in the spelling of `PublicUrl::as_str`.
    public_url: DrawnKey<String>,
    hosts: Vec<DrawnHost>,
    /// Whether the lines end in CRLF.
    crlf: bool,
}

/// The lines of a drawn file, with the line of each value, counted from 1.
struct Layout {
    lines: Vec<String>,
    server: usize,
    bind: Option<usize>,
    public_url: Option<usize>,
    hosts: Vec<usize>,
}

fn quoted(text: &str, q: Quotes) -> String {
    match q {
        Quotes::None => text.to_owned(),
        Quotes::Single => format!("'{text}'"),
        Quotes::Double => format!("\"{text}\""),
    }
}

/// Appends the two lines of a key, its comment and its value, and returns
/// the line of the value. An absent key gets no line.
fn push_key<T>(
    lines: &mut Vec<String>,
    name: &str,
    k: &DrawnKey<T>,
    spell: impl Fn(&T, Quotes) -> String,
) -> Option<usize> {
    let value = match k {
        DrawnKey::Absent => return None,
        DrawnKey::Bare => String::new(),
        DrawnKey::Named(v, q) => format!(" {}", spell(v, *q)),
    };
    lines.push(format!("  # above {name}"));
    lines.push(format!("  {name}:{value} # beside {name}"));
    Some(lines.len())
}

impl DrawnFile {
    fn lines(&self) -> Layout {
        let mut lines: Vec<String> = (0..self.top_comments)
            .map(|i| format!("# top {i}"))
            .collect();
        lines.push("server:".to_owned());
        let server = lines.len();
        let bind = push_key(&mut lines, "bind", &self.bind, |a, q| {
            // An IPv6 address starts with `[`, which opens a list in YAML
            // unless the value is quoted.
            let q = match q {
                Quotes::None if a.is_ipv6() => Quotes::Double,
                q => q,
            };
            quoted(&a.to_string(), q)
        });
        let public_url = push_key(&mut lines, "public_url", &self.public_url, |u, q| {
            quoted(u, q)
        });
        let mut hosts = Vec::new();
        if !self.hosts.is_empty() {
            lines.push("  # above hosts".to_owned());
            lines.push("  hosts:".to_owned());
            for h in &self.hosts {
                lines.push(format!("    - {} # beside {}", h.spelled(), h.name));
                hosts.push(lines.len());
            }
        }
        lines.push("# end".to_owned());
        Layout {
            lines,
            server,
            bind,
            public_url,
            hosts,
        }
    }

    /// Joins lines with the line end of this file.
    fn join(&self, lines: &[String]) -> String {
        let end = if self.crlf { "\r\n" } else { "\n" };
        lines.iter().flat_map(|l| [l.as_str(), end]).collect()
    }

    fn text(&self) -> String {
        self.join(&self.lines().lines)
    }

    /// The same values on one line in flow style, without comments.
    fn flow_text(&self) -> String {
        let hosts: Vec<String> = self.hosts.iter().map(DrawnHost::spelled).collect();
        let keys = [
            self.bind.named().map(|b| format!("bind: \"{b}\"")),
            self.public_url.named().map(|u| format!("public_url: {u}")),
            (!hosts.is_empty()).then(|| format!("hosts: [{}]", hosts.join(", "))),
        ];
        let keys: Vec<String> = keys.into_iter().flatten().collect();
        format!("server: {{{}}}\n", keys.join(", "))
    }

    fn host_names(&self) -> Vec<String> {
        self.hosts.iter().map(|h| h.name.clone()).collect()
    }
}

/// The three values of settings in the types of a drawn file: an address, a
/// URL's text and the host names.
type PlainSettings = (Option<SocketAddr>, Option<String>, Vec<String>);

fn plain_settings_of(s: &UserSettings) -> PlainSettings {
    (
        s.bind.map(BindAddress::socket_addr),
        s.public_url.as_ref().map(|u| u.as_str().to_owned()),
        s.hosts
            .as_slice()
            .iter()
            .map(|h| h.as_str().to_owned())
            .collect(),
    )
}

/// Draws an address to bind. The two addresses that bind every address of
/// the machine are drawn often, because a random address is almost never
/// one of them.
pub(crate) fn drawn_socket_addr() -> impl Strategy<Value = SocketAddr> {
    prop_oneof![
        8 => (any::<IpAddr>(), any::<u16>()).prop_map(|(ip, port)| SocketAddr::new(ip, port)),
        1 => Just(SocketAddr::from(([0, 0, 0, 0], 5282))),
        1 => Just(SocketAddr::from(([0u16; 8], 5282))),
    ]
}

/// Draws a host name in lower case. Its last label is a word, so that it is
/// a name and no IPv4 address.
pub(crate) fn drawn_host_name() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9]{0,7}\\.(lan|test|example)"
}

/// Draws a public URL in the spelling of `PublicUrl::as_str`, so that a
/// test can compare a read URL with the drawn text. That spelling ends the
/// address in `/` and leaves out the port that a scheme implies, 80 or 443,
/// so no port below 1024 is drawn. This limits the test's inputs only: the
/// program accepts any port.
fn drawn_public_url() -> impl Strategy<Value = String> {
    (
        prop::sample::select(PUBLIC_URL_SCHEMES.to_vec()),
        drawn_host_name(),
        prop::option::of(1024u16..),
        prop::option::of("[a-z]{1,6}"),
    )
        .prop_map(|(scheme, host, port, path)| {
            let port = port.map_or_default(|p| format!(":{p}"));
            let path = path.map_or_default(|p| format!("{p}/"));
            format!("{scheme}://{host}{port}/{path}")
        })
}

fn drawn_key<T: Clone + std::fmt::Debug>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = DrawnKey<T>> {
    let quotes = prop::sample::select(vec![Quotes::None, Quotes::Single, Quotes::Double]);
    prop_oneof![
        1 => Just(DrawnKey::Absent),
        1 => Just(DrawnKey::Bare),
        3 => (value, quotes).prop_map(|(v, q)| DrawnKey::Named(v, q)),
    ]
}

/// Draws up to four hosts with distinct names.
pub(crate) fn drawn_hosts() -> impl Strategy<Value = Vec<DrawnHost>> {
    prop::collection::btree_map(drawn_host_name(), any::<(bool, bool)>(), 0..=4)
        .prop_map(|m| {
            m.into_iter()
                .map(|(name, (capitals, dot))| DrawnHost {
                    name,
                    capitals,
                    dot,
                })
                .collect::<Vec<_>>()
        })
        .prop_shuffle()
}

fn drawn_file() -> impl Strategy<Value = DrawnFile> {
    (
        0usize..3,
        drawn_key(drawn_socket_addr()),
        drawn_key(drawn_public_url()),
        drawn_hosts(),
        any::<bool>(),
    )
        .prop_map(|(top_comments, bind, public_url, hosts, crlf)| DrawnFile {
            top_comments,
            bind,
            public_url,
            hosts,
            crlf,
        })
}

// The read

/// The keys of the section `server` as an error lists them.
const SERVER_KEY_NAMES: [&str; 3] = ["server.bind", "server.public_url", "server.hosts"];

proptest! {
    /// A read finds the values that the file names, however the file
    /// spells them: in block or flow style, with or without quotes, a host
    /// name with capitals or a dot at its end, and a key without a value as
    /// no value.
    #[test]
    fn parse_user_settings_reads_what_the_file_names(file in drawn_file(), flow in any::<bool>()) {
        let text = if flow { file.flow_text() } else { file.text() };

        let s = parse_user_settings(&text).unwrap();

        let expected = (file.bind.named(), file.public_url.named(), file.host_names());
        prop_assert_eq!(plain_settings_of(&s), expected);
        // A file that names no address binds the default of ADR-7.
        let default = SocketAddr::from(([127, 0, 0, 1], 5282));
        prop_assert_eq!(s.bind_or_default(), file.bind.named().unwrap_or(default));
    }

    /// A value that is none of its key's kind is refused with the key, the
    /// line of the value and the value's text.
    #[test]
    fn a_wrong_value_is_refused_with_its_key_and_its_line(
        file in drawn_file(),
        target in any::<Index>(),
        wrong in any::<Index>(),
    ) {
        let Layout { mut lines, bind, public_url, hosts, .. } = file.lines();
        // Each line that holds a value, with its key, its indentation up to
        // the value and the texts that the key refuses.
        let host_lines = hosts.iter().map(|&l| ("server.hosts", l, "    - ", &["katai.lan:8080", "a/b", "a b"][..]));
        let targets: Vec<_> = [
            bind.map(|l| ("server.bind", l, "  bind: ", &["yes", "localhost:5282", "127.0.0.1"][..])),
            // `http://./` is a URL whose host names no host.
            public_url.map(|l| ("server.public_url", l, "  public_url: ", &["12", "ftp://x.example", "x.example", "http://./"][..])),
        ]
        .into_iter()
        .flatten()
        .chain(host_lines)
        .collect();
        prop_assume!(!targets.is_empty());
        let (key, line, indent, wrongs) = *target.get(&targets);
        let found = *wrong.get(wrongs);
        lines[line - 1] = format!("{indent}{found}");

        let error = parse_user_settings(&file.join(&lines)).unwrap_err();

        prop_assert!(error.to_string().contains(key));
        // What the key takes is wording, so `expected` is not compared.
        let ParseError::WrongValue { key: named, line: at, found: shown, .. } = error else {
            panic!("got {error:?}");
        };
        prop_assert_eq!((named.as_str(), at, shown.as_str()), (key, line, found));
    }

    /// A key that the program does not know is refused with its name, its line
    /// and the keys that belong there, at the top of the file and inside
    /// `server`.
    #[test]
    fn an_unknown_key_is_refused_with_its_name_and_its_line(
        file in drawn_file(),
        name in "[a-z]{3,10}".prop_filter("a known name", |n| {
            !["server", "bind", "hosts"].contains(&n.as_str())
        }),
        in_section in any::<bool>(),
    ) {
        let Layout { mut lines, server, .. } = file.lines();
        // The key goes directly below `server:` or directly above it.
        let (at, entry, key, known) = if in_section {
            (server, format!("  {name}: x"), format!("server.{name}"), SERVER_KEY_NAMES.map(str::to_owned).to_vec())
        } else {
            (server - 1, format!("{name}: x"), name.clone(), vec!["server".to_owned()])
        };
        lines.insert(at, entry);

        let error = parse_user_settings(&file.join(&lines)).unwrap_err();

        prop_assert!(error.to_string().contains(&key));
        // The lines of `Layout` count from 0, and the line of an error
        // counts from 1.
        prop_assert_eq!(error, ParseError::UnknownKey { key, line: at + 1, known });
    }

    /// A host name that is listed a second time is refused with the line of
    /// the second entry, also where the two entries differ in case.
    #[test]
    fn a_host_name_listed_twice_is_refused(file in drawn_file(), twice in any::<Index>()) {
        prop_assume!(!file.hosts.is_empty());
        let Layout { mut lines, hosts, .. } = file.lines();
        let name = &twice.get(&file.hosts).name;
        let last = hosts[hosts.len() - 1];
        lines.insert(last, format!("    - {}", name.to_uppercase()));

        let error = parse_user_settings(&file.join(&lines)).unwrap_err();

        let expected = ParseError::HostListedTwice { name: host(name), line: last + 1 };
        prop_assert_eq!(error, expected);
    }
}

fn host(name: &str) -> HostName {
    parse_host_name(name).unwrap()
}

fn bind(text: &str) -> BindAddress {
    parse_bind_address(text).unwrap()
}

/// Makes a temporary folder and the path of a settings file in it, which
/// holds `bytes` or is missing for `None`.
fn settings_file(bytes: Option<&[u8]>) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config.yaml");
    if let Some(b) = bytes {
        fs::write(&file, b).unwrap();
    }
    (tmp, file)
}

#[test]
fn read_settings_names_nothing_for_a_file_without_a_value() {
    let rows: [(&str, Option<&[u8]>); 6] = [
        ("a missing file", None),
        ("a file with no content", Some(b"")),
        ("only comments", Some(b"# katai\n# server:\n")),
        ("only the start of a document", Some(b"---\n")),
        ("server alone", Some(b"server:\n")),
        (
            "server with only commented-out keys",
            Some(b"server:\n  # bind: 127.0.0.1:5282\n"),
        ),
    ];
    for (name, bytes) in rows {
        let (_tmp, file) = settings_file(bytes);
        assert_eq!(
            read_settings(&file).unwrap(),
            UserSettings::default(),
            "{name}"
        );
    }
}

/// The parse errors in the form of a file, which no drawn file has. The
/// properties above cover a parse error in a value or a key.
#[test]
fn read_settings_refuses_a_file_of_the_wrong_form() {
    let not_yaml_at = |line| ParseError::NotYaml {
        line_and_column: Some((line, 0)),
        message: String::new(),
    };
    let expected_mapping =
        |section: Option<&str>, line, known: &[&str]| ParseError::ExpectedMapping {
            section: section.map(str::to_owned),
            line,
            known: known.iter().map(|&k| k.to_owned()).collect(),
        };
    let rows: [(&str, &[u8], ParseError); 8] = [
        ("bytes that are no UTF-8", b"server:\n  bind: \xff\n", ParseError::NotUtf8 { line: 2 }),
        // The parser misses the bracket where the text ends, on line 3.
        ("an unclosed bracket", b"server:\n  hosts: [katai.lan\n", not_yaml_at(3)),
        ("a tab as indentation", b"server:\n\tbind: 127.0.0.1:5282\n", not_yaml_at(2)),
        // The second `hosts` is the first fault in the file, although the
        // program reads `bind` before `hosts`.
        (
            "two keys given twice",
            b"server:\n  hosts: [a.lan]\n  hosts: [b.lan]\n  bind: 127.0.0.1:1\n  bind: 127.0.0.1:2\n",
            not_yaml_at(3),
        ),
        ("two documents", b"server:\n---\nserver:\n", ParseError::SeveralDocuments { line: 2 }),
        ("a root that is a list", b"# katai\n- server\n", expected_mapping(None, 2, &["server"])),
        ("a root that is a single value", b"# katai\nserver\n", expected_mapping(None, 2, &["server"])),
        ("a server that is a number", b"server: 5\n", expected_mapping(Some("server"), 1, &SERVER_KEY_NAMES)),
    ];
    for (name, bytes, expected) in rows {
        let (_tmp, file) = settings_file(Some(bytes));
        let error = read_settings(&file).unwrap_err();
        // The error's line names the file.
        assert!(
            error.to_string().contains(&file.display().to_string()),
            "{name}"
        );
        let SettingsError::Parse {
            file: named,
            error: parse_error,
        } = error
        else {
            panic!("{name}: got {error:?}");
        };
        assert_eq!(named, file, "{name}");
        // The library's message and its column are its own, so a `NotYaml`
        // is compared by its line.
        match (parse_error, expected) {
            (
                ParseError::NotYaml {
                    line_and_column: Some((got, _)),
                    ..
                },
                ParseError::NotYaml {
                    line_and_column: Some((line, _)),
                    ..
                },
            ) => assert_eq!(got, line, "{name}"),
            (parse_error, expected) => assert_eq!(parse_error, expected, "{name}"),
        }
    }
}

// The change

/// What a drawn change does with a host name that the file lists.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    Stays,
    Removed,
    /// The name is changed into `renamed(name)`.
    Renamed,
}

/// Returns the name that a drawn change gives a renamed host. No drawn
/// host name holds a `-`, so the new name is no other drawn name.
fn renamed(name: &str) -> String {
    format!("new-{name}")
}

/// The new value that a drawn change gives `bind` or `public_url`.
#[derive(Debug, Clone)]
enum NewValue<T> {
    /// The change does not name the key.
    NotNamed,
    /// The change removes the key from the file.
    Removed,
    Set(T),
}

impl<T: Clone> NewValue<T> {
    /// Returns the value that the file names after the change, where it
    /// named `before`.
    fn after(&self, before: Option<T>) -> Option<T> {
        match self {
            Self::NotNamed => before,
            Self::Removed => None,
            Self::Set(value) => Some(value.clone()),
        }
    }

    /// Builds the change of the key as a caller does that expects
    /// `expected`.
    fn key_change<V>(
        &self,
        expected: Option<V>,
        typed: impl Fn(&T) -> V,
    ) -> Option<KeyChange<Option<V>>> {
        let new = match self {
            Self::NotNamed => return None,
            Self::Removed => None,
            Self::Set(value) => Some(typed(value)),
        };
        Some(KeyChange { expected, new })
    }
}

/// A change of a drawn file.
#[derive(Debug, Clone)]
struct DrawnChange {
    bind: NewValue<SocketAddr>,
    public_url: NewValue<String>,
    /// One role per host of the file, in the file's order, and the names
    /// that the change adds. `None` leaves `hosts` out of the change.
    hosts: Option<(Vec<Role>, Vec<String>)>,
}

impl DrawnChange {
    /// Builds the change as a caller does that read `read` from the file.
    fn change(&self, file: &DrawnFile, read: &UserSettings) -> Change {
        let hosts = self.hosts.as_ref().map(|(roles, added)| {
            let edits_of_listed = file.hosts.iter().zip(roles).filter_map(|(h, r)| match r {
                Role::Stays => None,
                Role::Removed => Some(HostEdit::Remove(host(&h.name))),
                Role::Renamed => Some(HostEdit::Rename {
                    from: host(&h.name),
                    to: host(&renamed(&h.name)),
                }),
            });
            let adds = added.iter().map(|n| HostEdit::Add(host(n)));
            HostsChange {
                expected: read.hosts.clone(),
                edits: edits_of_listed.chain(adds).collect(),
            }
        });
        Change {
            bind: self.bind.key_change(read.bind, |a| bind(&a.to_string())),
            public_url: self
                .public_url
                .key_change(read.public_url.clone(), |u| parse_public_url(u).unwrap()),
            hosts,
        }
    }

    /// Returns the values that the file must name after the change: each
    /// new value, and each value of a key that the change leaves out. A
    /// renamed host keeps its position, and an added one goes to the end.
    fn values_after(&self, file: &DrawnFile) -> PlainSettings {
        let hosts = match &self.hosts {
            None => file.host_names(),
            Some((roles, added)) => {
                let listed = file.hosts.iter().zip(roles).filter_map(|(h, r)| match r {
                    Role::Stays => Some(h.name.clone()),
                    Role::Removed => None,
                    Role::Renamed => Some(renamed(&h.name)),
                });
                listed.chain(added.iter().cloned()).collect()
            }
        };
        (
            self.bind.after(file.bind.named()),
            self.public_url.after(file.public_url.named()),
            hosts,
        )
    }

    /// Returns the comments that the file must still hold after the
    /// change: every comment on a line of its own, and the comment beside
    /// each value that the change does not remove.
    fn comments_after(&self, file: &DrawnFile) -> Vec<String> {
        let mut kept: Vec<String> = (0..file.top_comments)
            .map(|i| format!("# top {i}"))
            .collect();
        kept.push("# end".to_owned());
        // A key without a value is absent for the change, so a removal
        // leaves its line.
        let bind_goes = matches!(
            (&file.bind, &self.bind),
            (DrawnKey::Named(..), NewValue::Removed)
        );
        if !matches!(file.bind, DrawnKey::Absent) && !bind_goes {
            kept.push("# beside bind".to_owned());
        }
        let url_goes = matches!(
            (&file.public_url, &self.public_url),
            (DrawnKey::Named(..), NewValue::Removed)
        );
        if !matches!(file.public_url, DrawnKey::Absent) && !url_goes {
            kept.push("# beside public_url".to_owned());
        }
        for (i, h) in file.hosts.iter().enumerate() {
            let role = self
                .hosts
                .as_ref()
                .map_or(Role::Stays, |(roles, _)| roles[i]);
            if role != Role::Removed {
                kept.push(format!("# beside {}", h.name));
            }
        }
        kept
    }
}

fn drawn_new_value<T: Clone + std::fmt::Debug>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = NewValue<T>> {
    prop_oneof![
        Just(NewValue::NotNamed),
        Just(NewValue::Removed),
        value.prop_map(NewValue::Set),
    ]
}

/// Draws a file and a change of it. An added name is none that the file
/// lists.
fn drawn_file_and_change() -> impl Strategy<Value = (DrawnFile, DrawnChange)> {
    let role = prop::sample::select(vec![Role::Stays, Role::Removed, Role::Renamed]);
    drawn_file()
        .prop_flat_map(move |file| {
            let roles = prop::collection::vec(role.clone(), file.hosts.len());
            let added = prop::collection::btree_set(drawn_host_name(), 0..=2)
                .prop_map(|s| s.into_iter().collect::<Vec<_>>());
            let change = (
                drawn_new_value(drawn_socket_addr()),
                drawn_new_value(drawn_public_url()),
                prop::option::of((roles, added)),
            )
                .prop_map(|(bind, public_url, hosts)| DrawnChange {
                    bind,
                    public_url,
                    hosts,
                });
            (Just(file), change)
        })
        .prop_filter("an added name is not listed", |(file, change)| {
            let listed = file.host_names();
            change
                .hosts
                .iter()
                .all(|(_, added)| added.iter().all(|n| !listed.contains(n)))
        })
}

proptest! {
    /// After a change, the text names each new value and each value that
    /// the change left out, and a read of the text gives the settings that
    /// the change returned.
    #[test]
    fn a_changed_text_reads_as_the_new_settings(
        (file, drawn) in drawn_file_and_change(),
        flow in any::<bool>(),
    ) {
        let text = if flow { file.flow_text() } else { file.text() };
        let read = parse_user_settings(&text).unwrap();

        let outcome = changed_text(&text, &drawn.change(&file, &read)).unwrap();

        let (new_text, settings) = match outcome {
            TextChange::Changed { text, settings } => (text, settings),
            TextChange::Unchanged(settings) => (text, settings),
            // The change expects the values that the text names, so it
            // meets no conflict.
            TextChange::Conflict(conflict) => panic!("conflict: {conflict:?}"),
        };
        prop_assert_eq!(plain_settings_of(&settings), drawn.values_after(&file));
        prop_assert_eq!(parse_user_settings(&new_text).unwrap(), settings);
    }

    /// A change keeps every comment of the file, except the comment beside
    /// a value that it removes, and it keeps the file's line ends.
    #[test]
    fn a_change_keeps_the_comments_and_the_line_ends((file, drawn) in drawn_file_and_change()) {
        let text = file.text();
        let read = parse_user_settings(&text).unwrap();

        let outcome = changed_text(&text, &drawn.change(&file, &read)).unwrap();

        let new_text = match outcome {
            TextChange::Changed { text, .. } => text,
            _ => text,
        };
        for comment in drawn.comments_after(&file) {
            prop_assert!(new_text.contains(&comment), "{} is gone from {:?}", comment, new_text);
        }
        if file.crlf {
            prop_assert!(!new_text.replace("\r\n", "").contains('\n'), "{:?}", new_text);
        } else {
            prop_assert!(!new_text.contains('\r'), "{:?}", new_text);
        }
    }

    /// A change reports a conflict with exactly the keys that it names and
    /// whose expected value differs from the text. A change without a
    /// conflict that asks for what the text holds changes nothing.
    #[test]
    fn a_change_conflicts_on_the_named_keys_whose_expected_value_differs(
        file in drawn_file(),
        // What the caller read, where its read is stale.
        other in drawn_file(),
        // Per key, in the order bind, public_url, hosts: whether the change
        // names the key, and whether the caller's read of it is stale.
        named in any::<[bool; 3]>(),
        stale in any::<[bool; 3]>(),
    ) {
        let text = file.text();
        let in_file = parse_user_settings(&text).unwrap();
        let read_stale = parse_user_settings(&other.text()).unwrap();
        // A stale read differs from the text in every key.
        prop_assume!(read_stale.bind != in_file.bind);
        prop_assume!(read_stale.public_url != in_file.public_url);
        prop_assume!(read_stale.hosts != in_file.hosts);
        let read = |key: usize| if stale[key] { &read_stale } else { &in_file };
        // Each key's change sets the value that the caller read. The edits
        // of `hosts` change no list: they remove a name that is not listed
        // and rename it to itself.
        let unlisted = host("not-listed.lan");
        let c = Change {
            bind: named[0].then(|| KeyChange { expected: read(0).bind, new: read(0).bind }),
            public_url: named[1].then(|| KeyChange {
                expected: read(1).public_url.clone(),
                new: read(1).public_url.clone(),
            }),
            hosts: named[2].then(|| HostsChange {
                expected: read(2).hosts.clone(),
                edits: vec![
                    HostEdit::Remove(unlisted.clone()),
                    HostEdit::Rename { from: unlisted.clone(), to: unlisted },
                ],
            }),
        };

        let outcome = changed_text(&text, &c).unwrap();

        let keys: Vec<UserSettingsKey> = UserSettingsKey::SERVER_KEYS
            .into_iter()
            .enumerate()
            .filter_map(|(i, k)| (named[i] && stale[i]).then_some(k))
            .collect();
        if keys.is_empty() {
            prop_assert_eq!(outcome, TextChange::Unchanged(in_file));
        } else {
            prop_assert_eq!(outcome, TextChange::Conflict(Conflict { keys, current: in_file }));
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
        name().prop_map(HostEdit::Remove),
        (name(), name()).prop_map(|(from, to)| HostEdit::Rename { from, to }),
    ]
}

/// Returns the names of `list` that edit `e` does not name.
fn not_named_by(list: &[HostName], e: &HostEdit) -> Vec<HostName> {
    let named = |n: &HostName| match e {
        HostEdit::Add(x) | HostEdit::Remove(x) => n == x,
        HostEdit::Rename { from, to } => n == from || n == to,
    };
    list.iter().filter(|n| !named(n)).cloned().collect()
}

proptest! {
    /// Each edit does what its definition says on any list, also where it
    /// names a host that is not listed or one that is listed already, and
    /// it leaves the other names in their order.
    #[test]
    fn host_edits_hold_their_definitions_on_any_list(
        listed in prop::sample::subsequence(POOL.to_vec(), 0..=POOL.len()).prop_shuffle(),
        edits in prop::collection::vec(drawn_host_edit(), 0..=6),
    ) {
        let entries: Vec<String> = listed.iter().map(|n| format!("    - {n}\n")).collect();
        let mut text = if entries.is_empty() {
            "server:\n".to_owned()
        } else {
            format!("server:\n  hosts:\n{}", entries.concat())
        };
        // The edits apply one by one, and each is checked on the list that
        // it met.
        for e in edits {
            let before = parse_user_settings(&text).unwrap().hosts;
            let c = Change {
                hosts: Some(HostsChange { expected: before.clone(), edits: vec![e.clone()] }),
                ..Change::default()
            };

            if let TextChange::Changed { text: new_text, .. } = changed_text(&text, &c).unwrap() {
                text = new_text;
            }

            // The read of the new text refuses a name twice, so the list
            // holds each name once.
            let after = parse_user_settings(&text).unwrap().hosts;
            let (before, after) = (before.as_slice(), after.as_slice());
            match &e {
                HostEdit::Add(n) => prop_assert!(after.contains(n)),
                HostEdit::Remove(n) => prop_assert!(!after.contains(n)),
                HostEdit::Rename { from, to } if from == to => prop_assert_eq!(after, before),
                HostEdit::Rename { from, to } => {
                    prop_assert!(!after.contains(from) && after.contains(to));
                }
            }
            prop_assert_eq!(not_named_by(after, &e), not_named_by(before, &e));
        }
    }
}

// The file on the disk

fn change_of_bind(expected: Option<&str>, new: Option<&str>) -> Change {
    Change {
        bind: Some(KeyChange {
            expected: expected.map(bind),
            new: new.map(bind),
        }),
        ..Change::default()
    }
}

/// The test that the milestone of the settings asks for: a change of one
/// key leaves every comment where it was.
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
    let (_tmp, file) = settings_file(Some(before.as_bytes()));
    let change = change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));

    let outcome = change_settings(&file, &change).unwrap();

    assert!(matches!(outcome, ChangeOutcome::Written(_)), "{outcome:?}");
    let after = before.replace("bind: 127.0.0.1:5282 #", "bind: 0.0.0.0:9000 #");
    assert_eq!(fs::read_to_string(&file).unwrap(), after);
}

#[test]
fn a_missing_file_is_made_by_the_first_change_that_sets_a_key() {
    let tmp = tempfile::tempdir().unwrap();
    // The folder `settings` is missing too.
    let file = tmp.path().join("settings").join("config.yaml");

    // A change that sets nothing makes no file.
    let outcome = change_settings(&file, &change_of_bind(None, None)).unwrap();
    assert!(
        matches!(outcome, ChangeOutcome::Unchanged(_)),
        "{outcome:?}"
    );
    assert!(!file.exists());

    let outcome = change_settings(&file, &change_of_bind(None, Some("0.0.0.0:9000"))).unwrap();
    assert!(matches!(outcome, ChangeOutcome::Written(_)), "{outcome:?}");
    // The file names the key of the change and no default.
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "server:\n  bind: 0.0.0.0:9000\n"
    );
}

#[test]
fn a_change_that_is_not_made_leaves_the_file_as_it_was() {
    let rows = [
        (
            "a file with a parse error",
            "server:\n  bnid: 127.0.0.1:5282\n",
            false,
        ),
        // The caller expects port 5282, and the file names 5283 by now.
        (
            "a key that conflicts",
            "server:\n  bind: 127.0.0.1:5283 # by hand\n",
            true,
        ),
    ];
    for (name, before, conflicts) in rows {
        let (_tmp, file) = settings_file(Some(before.as_bytes()));
        let change = change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));

        let got = change_settings(&file, &change);

        match got {
            Ok(ChangeOutcome::Conflict(conflict)) if conflicts => {
                assert_eq!(conflict.keys, [UserSettingsKey::Bind], "{name}");
            }
            Err(SettingsError::Parse { .. }) if !conflicts => {}
            got => panic!("{name}: got {got:?}"),
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), before, "{name}");
    }
}

/// Two threads change two keys of one file at once. Without the lock from
/// the read to the write, one would write the file as it read it and lose
/// a change of the other.
#[test]
fn two_writers_of_different_keys_lose_no_change() {
    let (_tmp, file) = settings_file(None);
    let ports = 6000..6020u16;
    let hosts: Vec<String> = (0..20).map(|i| format!("h{i}.lan")).collect();
    // Each writer passes as `expected` what its last change returned for
    // its own key, as a caller does that changes a key again.
    thread::scope(|s| {
        s.spawn(|| {
            let mut expected = None;
            for p in ports.clone() {
                let new = Some(bind(&format!("127.0.0.1:{p}")));
                let c = Change {
                    bind: Some(KeyChange { expected, new }),
                    ..Change::default()
                };
                let ChangeOutcome::Written(settings) = change_settings(&file, &c).unwrap() else {
                    panic!("port {p}: the change was not written");
                };
                expected = settings.bind;
            }
        });
        s.spawn(|| {
            let mut expected = HostNames::default();
            for h in &hosts {
                let edits = vec![HostEdit::Add(host(h))];
                let c = Change {
                    hosts: Some(HostsChange { expected, edits }),
                    ..Change::default()
                };
                let ChangeOutcome::Written(settings) = change_settings(&file, &c).unwrap() else {
                    panic!("host {h}: the change was not written");
                };
                expected = settings.hosts;
            }
        });
    });

    let (bound, _, listed) = plain_settings_of(&read_settings(&file).unwrap());
    assert_eq!(bound, Some(SocketAddr::from(([127, 0, 0, 1], 6019))));
    assert_eq!(listed, hosts);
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

    let read = read_settings(&link).unwrap();
    let change = change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));
    let outcome = change_settings(&link, &change).unwrap();

    assert_eq!(read.bind, Some(bind("127.0.0.1:5282")));
    assert!(matches!(outcome, ChangeOutcome::Written(_)), "{outcome:?}");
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

        let results = [
            read_settings(&file).map(|_| ()),
            change_settings(&file, &change_of_bind(None, Some("0.0.0.0:9000"))).map(|_| ()),
        ];

        for r in results {
            assert!(
                matches!(&r, Err(SettingsError::PathUnresolved { part, .. }) if *part == link),
                "{name}: got {r:?}"
            );
        }
        // The change makes nothing at the path that the link names.
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink(), "{name}");
        assert!(!tmp.path().join("missing").exists(), "{name}");
    }
}
