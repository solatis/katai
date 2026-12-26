//! The tests of the settings.
//!
//! A behavior that holds for every settings file is a property over drawn
//! files, which "Drawn files" below builds. A property runs on a text and
//! touches no disk. What only a real file shows, such as a missing file, a
//! link or two writers, is an example that runs through `read_settings_file`
//! and `change_settings_file` in a temporary folder.
//!
//! The tests of the server use the generators of an address, a host name and
//! a list of hosts too. Those of `plan_header` use `join_lines`, and those of
//! `setting_sources` use it, the drawn key, the quotes and
//! `find_agent_by_name`.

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
pub(crate) enum Quotes {
    None,
    Single,
    Double,
}

/// What a drawn file holds for one key, such as `bind` or the effort of a
/// role.
#[derive(Debug, Clone)]
pub(crate) enum DrawnKey<T> {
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

// The words that the file has for the agents, the roles and the efforts.
// They are written out here and not taken from the program, so that a changed
// word fails a test.
const AGENT_WORDS: [&str; 2] = ["claude-code", "codex"];
const ROLE_WORDS: [&str; 4] = ["explore", "trace", "judge", "developer"];
const EFFORT_WORDS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// The names of models that YAML would read as null, a number or a boolean
/// where they stand without quotes, and one whose brackets need quotes in
/// flow style.
const MODELS_THAT_NEED_QUOTES: [&str; 5] = ["null", "~", "12", "yes", "opus[1m]"];

/// A coding agent and a role, by their words.
type RoleWords = (&'static str, &'static str);

/// The model of a role by the word that the file has, which is `session` for
/// the session's model, and the word of its effort.
type RoleValue = (String, Option<&'static str>);

/// What a drawn file holds for one role.
#[derive(Debug, Clone)]
struct DrawnRole {
    /// The name of a model, or `session`.
    model: String,
    model_quotes: Quotes,
    effort: DrawnKey<&'static str>,
}

/// A settings file in block style. It has comments above its keys, beside
/// them and beside its hosts, and each comment names what it belongs to, so
/// that a test can look for it after a change.
#[derive(Debug, Clone)]
struct DrawnFile {
    /// The number of comment lines at the top of the file.
    top_comments: usize,
    /// The section `server`, or `None` for a file without it.
    server: Option<DrawnServer>,
    /// The file has no section `models` where this is empty.
    roles: BTreeMap<RoleWords, DrawnRole>,
    /// Whether the lines end in CRLF.
    crlf: bool,
}

/// What a drawn file holds in its section `server`.
#[derive(Debug, Clone)]
struct DrawnServer {
    bind: DrawnKey<SocketAddr>,
    /// The URL in the spelling of `PublicUrl::as_str`.
    public_url: DrawnKey<String>,
    hosts: Vec<DrawnHost>,
}

/// The lines of a drawn file, with the line of each section and of each
/// value, counted from 1.
#[derive(Default)]
struct Layout {
    lines: Vec<String>,
    server: Option<usize>,
    bind: Option<usize>,
    public_url: Option<usize>,
    hosts: Vec<usize>,
    models: Option<usize>,
    agents: Vec<(&'static str, usize)>,
    roles: Vec<RoleLayout>,
}

/// The lines of one role.
struct RoleLayout {
    /// The role's name with its sections, as `models.codex.judge`.
    path: String,
    line: usize,
    model: usize,
    effort: Option<usize>,
}

pub(crate) fn quoted(text: &str, q: Quotes) -> String {
    match q {
        Quotes::None => text.to_owned(),
        Quotes::Single => format!("'{text}'"),
        Quotes::Double => format!("\"{text}\""),
    }
}

/// Joins `lines` into a text in which each line has the end `line_end`.
pub(crate) fn join_lines(lines: &[String], line_end: &str) -> String {
    lines.iter().flat_map(|l| [l.as_str(), line_end]).collect()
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

impl DrawnServer {
    /// Appends the lines of the section to `l`.
    fn push_lines(&self, l: &mut Layout) {
        l.lines.push("server:".to_owned());
        l.server = Some(l.lines.len());
        l.bind = push_key(&mut l.lines, "bind", &self.bind, |a, q| {
            // An IPv6 address starts with `[`, which opens a list in YAML
            // unless the value is quoted.
            let q = match q {
                Quotes::None if a.is_ipv6() => Quotes::Double,
                q => q,
            };
            quoted(&a.to_string(), q)
        });
        l.public_url = push_key(&mut l.lines, "public_url", &self.public_url, |u, q| {
            quoted(u, q)
        });
        if !self.hosts.is_empty() {
            l.lines.push("  # above hosts".to_owned());
            l.lines.push("  hosts:".to_owned());
            for h in &self.hosts {
                l.lines
                    .push(format!("    - {} # beside {}", h.spelled(), h.name));
                l.hosts.push(l.lines.len());
            }
        }
    }

    /// Writes the same values on one line in flow style, without comments. A
    /// key without a value is left out, which a read takes for the same.
    fn flow_line(&self) -> String {
        let hosts: Vec<String> = self.hosts.iter().map(DrawnHost::spelled).collect();
        let keys = [
            self.bind.named().map(|b| format!("bind: \"{b}\"")),
            self.public_url.named().map(|u| format!("public_url: {u}")),
            (!hosts.is_empty()).then(|| format!("hosts: [{}]", hosts.join(", "))),
        ];
        let keys: Vec<String> = keys.into_iter().flatten().collect();
        format!("server: {{{}}}\n", keys.join(", "))
    }
}

impl DrawnRole {
    fn spelled_model(&self) -> String {
        let q = match self.model_quotes {
            Quotes::None if MODELS_THAT_NEED_QUOTES.contains(&self.model.as_str()) => {
                Quotes::Double
            }
            q => q,
        };
        quoted(&self.model, q)
    }

    /// Returns what stands after `effort:`, which is nothing for a bare key,
    /// or `None` where the file has no line for it.
    fn spelled_effort(&self) -> Option<String> {
        match self.effort {
            DrawnKey::Absent => None,
            DrawnKey::Bare => Some(String::new()),
            DrawnKey::Named(e, q) => Some(format!(" {}", quoted(e, q))),
        }
    }

    /// Appends the lines of the role of `words` to `l`: a comment above it,
    /// beside it and on a line of its own inside it, and one beside each of
    /// its keys.
    fn push_lines(&self, l: &mut Layout, words: RoleWords) {
        let (agent, role) = words;
        l.lines.push(format!("    # above {agent} {role}"));
        l.lines.push(format!("    {role}: # beside {agent} {role}"));
        let line = l.lines.len();
        l.lines.push(format!("      # inside {agent} {role}"));
        l.lines.push(format!(
            "      model: {} # model of {agent} {role}",
            self.spelled_model()
        ));
        let model = l.lines.len();
        let effort = self.spelled_effort().map(|e| {
            l.lines
                .push(format!("      effort:{e} # effort of {agent} {role}"));
            l.lines.len()
        });
        l.roles.push(RoleLayout {
            path: format!("models.{agent}.{role}"),
            line,
            model,
            effort,
        });
    }

    /// Writes the same role on one line in flow style, without comments.
    fn flow_text(&self, role: &str) -> String {
        let effort = self
            .spelled_effort()
            .map_or_default(|e| format!(", effort:{e}"));
        format!("{role}: {{model: {}{effort}}}", self.spelled_model())
    }

    fn value(&self) -> RoleValue {
        (self.model.clone(), self.effort.named())
    }

    /// Returns the model, which is `None` for the session's, and the effort
    /// that a read must find.
    fn plain(&self) -> PlainRole {
        let (model, effort) = self.value();
        plain_role(&model, effort)
    }
}

impl DrawnFile {
    /// Returns the roles of the agent `agent` that the file names.
    fn roles_of(&self, agent: &'static str) -> impl Iterator<Item = (&'static str, &DrawnRole)> {
        self.roles
            .iter()
            .filter(move |((a, _), _)| *a == agent)
            .map(|((_, role), drawn)| (*role, drawn))
    }

    fn lines(&self) -> Layout {
        let mut l = Layout {
            lines: (0..self.top_comments)
                .map(|i| format!("# top {i}"))
                .collect(),
            ..Layout::default()
        };
        if let Some(server) = &self.server {
            server.push_lines(&mut l);
        }
        if !self.roles.is_empty() {
            l.lines.push("models:".to_owned());
            l.models = Some(l.lines.len());
        }
        for agent in AGENT_WORDS {
            if self.roles_of(agent).next().is_some() {
                l.lines.push(format!("  {agent}:"));
                l.agents.push((agent, l.lines.len()));
            }
            for (role, drawn) in self.roles_of(agent) {
                drawn.push_lines(&mut l, (agent, role));
            }
        }
        l.lines.push("# end".to_owned());
        l
    }

    /// Joins lines with the line end of this file.
    fn join(&self, lines: &[String]) -> String {
        join_lines(lines, if self.crlf { "\r\n" } else { "\n" })
    }

    fn text(&self) -> String {
        self.join(&self.lines().lines)
    }

    /// Writes the same values with each section on one line in flow style,
    /// without comments. It names both agents, so that a read also meets an
    /// agent without a role, as `codex: {}`.
    fn flow_text(&self) -> String {
        let server = self.server.as_ref().map_or_default(DrawnServer::flow_line);
        let agents: Vec<String> = AGENT_WORDS
            .into_iter()
            .map(|agent| {
                let roles: Vec<String> = self
                    .roles_of(agent)
                    .map(|(role, drawn)| drawn.flow_text(role))
                    .collect();
                format!("{agent}: {{{}}}", roles.join(", "))
            })
            .collect();
        format!("{server}models: {{{}}}\n", agents.join(", "))
    }

    fn bind(&self) -> Option<SocketAddr> {
        self.server.as_ref().and_then(|s| s.bind.named())
    }

    fn public_url(&self) -> Option<String> {
        self.server.as_ref().and_then(|s| s.public_url.named())
    }

    fn hosts(&self) -> &[DrawnHost] {
        self.server.as_ref().map_or(&[], |s| &s.hosts)
    }

    fn host_names(&self) -> Vec<String> {
        self.hosts().iter().map(|h| h.name.clone()).collect()
    }

    fn plain_roles(&self) -> PlainRoles {
        self.roles.iter().map(|(w, r)| (*w, r.plain())).collect()
    }
}

/// A role in the types of a drawn file: the name of its model, which is
/// `None` for the session's model, and the word of its effort. A read that
/// took `session` for a name would give `Some`.
type PlainRole = (Option<String>, Option<&'static str>);
type PlainRoles = BTreeMap<RoleWords, PlainRole>;

/// Builds the plain role of the file's word `model` and of `effort`.
fn plain_role(model: &str, effort: Option<&'static str>) -> PlainRole {
    ((model != "session").then(|| model.to_owned()), effort)
}

/// The values of settings in the types of a drawn file: an address, a URL's
/// text, the host names and the roles.
type PlainSettings = (Option<SocketAddr>, Option<String>, Vec<String>, PlainRoles);

fn plain_settings_of(s: &UserSettings) -> PlainSettings {
    let role_models = s.role_models.iter().map(|((agent, role), m)| {
        let model = match &m.model {
            SubagentModel::Inherit => None,
            SubagentModel::Named(ModelName(name)) => Some(name.clone()),
        };
        let words = (agent.as_str(), role.word());
        (words, (model, m.effort.map(Effort::word)))
    });
    (
        s.bind.map(BindAddress::socket_addr),
        s.public_url.as_ref().map(|u| u.as_str().to_owned()),
        s.hosts
            .as_slice()
            .iter()
            .map(|h| h.as_str().to_owned())
            .collect(),
        role_models.collect(),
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

fn drawn_quotes() -> impl Strategy<Value = Quotes> {
    prop::sample::select(vec![Quotes::None, Quotes::Single, Quotes::Double])
}

pub(crate) fn drawn_key<T: Clone + std::fmt::Debug>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = DrawnKey<T>> {
    prop_oneof![
        1 => Just(DrawnKey::Absent),
        1 => Just(DrawnKey::Bare),
        3 => (value, drawn_quotes()).prop_map(|(v, q)| DrawnKey::Named(v, q)),
    ]
}

/// Draws the word of a role's model: a name, `session`, or a name that needs
/// quotes. A name of the pattern ends in a digit, so it is no word of YAML.
fn drawn_model() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[a-z][a-z.-]{0,10}[0-9]",
        1 => Just("session".to_owned()),
        1 => prop::sample::select(&MODELS_THAT_NEED_QUOTES[..]).prop_map(str::to_owned),
    ]
}

fn drawn_effort() -> impl Strategy<Value = Option<&'static str>> {
    prop::option::of(prop::sample::select(&EFFORT_WORDS[..]))
}

fn drawn_role() -> impl Strategy<Value = DrawnRole> {
    let effort = drawn_key(prop::sample::select(&EFFORT_WORDS[..]));
    (drawn_model(), drawn_quotes(), effort).prop_map(|(model, model_quotes, effort)| DrawnRole {
        model,
        model_quotes,
        effort,
    })
}

/// Draws an agent and a role by their words.
fn drawn_role_words() -> impl Strategy<Value = RoleWords> {
    (
        prop::sample::select(&AGENT_WORDS[..]),
        prop::sample::select(&ROLE_WORDS[..]),
    )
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

fn drawn_server() -> impl Strategy<Value = DrawnServer> {
    (
        drawn_key(drawn_socket_addr()),
        drawn_key(drawn_public_url()),
        drawn_hosts(),
    )
        .prop_map(|(bind, public_url, hosts)| DrawnServer {
            bind,
            public_url,
            hosts,
        })
}

fn drawn_file() -> impl Strategy<Value = DrawnFile> {
    (
        0usize..3,
        // Most files have the section, because the tests of its keys and its
        // hosts say nothing on a file without it.
        prop::option::weighted(0.85, drawn_server()),
        prop::collection::btree_map(drawn_role_words(), drawn_role(), 0..=4),
        any::<bool>(),
    )
        .prop_map(|(top_comments, server, roles, crlf)| DrawnFile {
            top_comments,
            server,
            roles,
            crlf,
        })
}

// The read
//
// What a read finds in a file without a mistake is checked together with the
// change, below.

/// The keys of the section `server` as an error lists them.
const SERVER_KEY_NAMES: [&str; 3] = ["server.bind", "server.public_url", "server.hosts"];
/// The keys of the section `models` as an error lists them.
const AGENT_KEY_NAMES: [&str; 2] = ["models.claude-code", "models.codex"];

/// Returns `names` as an error lists them below the section `path`.
fn names_below(path: &str, names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("{path}.{n}")).collect()
}

/// The texts that are no single word, so a model and an effort refuse each.
/// The last text is a list over two lines, which an error still shows in one
/// line.
const NO_SINGLE_WORD: [&str; 6] = [
    "two words",
    "[a]",
    "''",
    r#""a\tb""#,
    r#""a\nb""#,
    "[a,\n        b]",
];

proptest! {
    #[test]
    fn a_wrong_value_an_unknown_key_and_a_host_listed_twice_are_each_refused_with_its_line(
        file in drawn_file(),
        // The line that gets a wrong value, and which of the values that its
        // key refuses.
        target in any::<Index>(),
        wrong in any::<Index>(),
        // The name of the unknown key, and the place that it goes to.
        name in "[a-z]{3,10}".prop_filter("a known name", |n| {
            // The pattern has no `_`, so it never draws `public_url`.
            let known = ["server", "bind", "hosts", "models", "model", "effort"];
            !known.iter().chain(&AGENT_WORDS).chain(&ROLE_WORDS).any(|k| k == n)
        }),
        place in any::<Index>(),
        // The host that is listed a second time.
        twice in any::<Index>(),
    ) {
        // Each step puts its mistake into a copy of these lines, so the text
        // that is read holds one mistake.
        let Layout { lines, server, bind, public_url, hosts, models, agents, roles } = file.lines();

        // A value that is none of its key's kind is refused with the key, the
        // line of the value and the value's text, and the error is one line.

        // Each entry of `targets` is a line that holds a value: the key, the
        // line, the text of the line up to the value, and the values that the
        // key refuses.
        let server_lines = [
            bind.map(|l| ("server.bind".to_owned(), l, "  bind: ", vec!["yes", "localhost:5282", "127.0.0.1"])),
            // `http://./` is a URL whose host names no host.
            public_url.map(|l| ("server.public_url".to_owned(), l, "  public_url: ", vec!["12", "ftp://x.example", "x.example", "http://./"])),
        ];
        let host_lines = hosts.iter().map(|&l| ("server.hosts".to_owned(), l, "    - ", vec!["katai.lan:8080", "a/b", "a b"]));
        let model_lines = roles.iter().map(|r| (format!("{}.model", r.path), r.model, "      model: ", NO_SINGLE_WORD.to_vec()));
        let effort_lines = roles.iter().filter_map(|r| {
            let wrongs = [&["hgih"], &NO_SINGLE_WORD[..]].concat();
            r.effort.map(|l| (format!("{}.effort", r.path), l, "      effort: ", wrongs))
        });
        let targets: Vec<_> = server_lines
            .into_iter()
            .flatten()
            .chain(host_lines)
            .chain(model_lines)
            .chain(effort_lines)
            .collect();
        // A file that names no value has no line for this step.
        if !targets.is_empty() {
            let (key, line, indent, wrongs) = target.get(&targets);
            let found = *wrong.get(wrongs);
            let mut changed = lines.clone();
            changed[line - 1] = format!("{indent}{found}");

            let error = parse_user_settings(&file.join(&changed)).unwrap_err();

            let shown = error.to_string();
            prop_assert!(shown.contains(key));
            prop_assert!(!shown.contains(char::is_control), "{:?}", shown);
            // What the key takes is wording, so `expected` is not compared.
            let ParseError::WrongValue { key: named, line: at, found: got, .. } = error else {
                panic!("got {error:?}");
            };
            prop_assert_eq!((&named, at, got.as_str()), (key, *line, found));
        }

        // A key that the program does not know is refused with its name, its
        // line and the keys that belong there, at the top of the file and
        // inside each section.

        // Each entry of `places` is a place that a key can go to: the line
        // that the key goes below, its indentation, its path up to its name,
        // and the keys that the error lists.
        let top = (file.top_comments, "", String::new(), vec!["server".to_owned(), "models".to_owned()]);
        let places: Vec<_> = [
            Some(top),
            server.map(|l| (l, "  ", "server.".to_owned(), SERVER_KEY_NAMES.map(str::to_owned).to_vec())),
            models.map(|l| (l, "  ", "models.".to_owned(), AGENT_KEY_NAMES.map(str::to_owned).to_vec())),
        ]
        .into_iter()
        .flatten()
        .chain(agents.iter().map(|(agent, l)| {
            let path = format!("models.{agent}");
            (*l, "    ", format!("{path}."), names_below(&path, &ROLE_WORDS))
        }))
        .chain(roles.iter().map(|r| {
            (r.line, "      ", format!("{}.", r.path), names_below(&r.path, &["model", "effort"]))
        }))
        .collect();
        let (at, indent, path, known_keys) = place.get(&places).clone();
        let key = format!("{path}{name}");
        let mut changed = lines.clone();
        changed.insert(at, format!("{indent}{name}: x"));

        let error = parse_user_settings(&file.join(&changed)).unwrap_err();

        prop_assert!(error.to_string().contains(&key));
        // The key went on the line below line `at`.
        prop_assert_eq!(error, ParseError::UnknownKey { key, line: at + 1, known_keys });

        // A host name that is listed a second time is refused with the line of
        // the second entry, also where the two entries differ in case. A file
        // without a host has no entry for this step.
        if let Some(&last) = hosts.last() {
            let listed = &twice.get(file.hosts()).name;
            let mut changed = lines.clone();
            changed.insert(last, format!("    - {}", listed.to_uppercase()));

            let error = parse_user_settings(&file.join(&changed)).unwrap_err();

            let expected = ParseError::HostListedTwice { name: host(listed), line: last + 1 };
            prop_assert_eq!(error, expected);
        }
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
    let rows: [(&str, Option<&[u8]>); 7] = [
        ("a missing file", None),
        ("a file with no content", Some(b"")),
        ("only comments", Some(b"# katai\n# server:\n")),
        ("only the start of a document", Some(b"---\n")),
        (
            "server with only commented-out keys",
            Some(b"server:\n  # bind: 127.0.0.1:5282\n"),
        ),
        ("an agent alone", Some(b"models:\n  codex:\n")),
        ("a role alone", Some(b"models:\n  codex:\n    judge:\n")),
    ];
    for (name, bytes) in rows {
        let (_tmp, file) = settings_file(bytes);
        assert_eq!(
            read_settings_file(&file, parse_user_settings).unwrap(),
            UserSettings::default(),
            "{name}"
        );
    }
}

/// A file is refused with the error and the line of its row, in one line that
/// names the file. No property above draws one of these faults.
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
            known_keys: known.iter().map(|&k| k.to_owned()).collect(),
        };
    let judge_keys = ["models.codex.judge.model", "models.codex.judge.effort"];
    let rows: [(&str, &[u8], ParseError); 16] = [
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
        ("a root that is a list", b"# katai\n- server\n", expected_mapping(None, 2, &["server", "models"])),
        ("a root that is a single value", b"# katai\nserver\n", expected_mapping(None, 2, &["server", "models"])),
        ("a server that is a number", b"server: 5\n", expected_mapping(Some("server"), 1, &SERVER_KEY_NAMES)),
        ("models that are a list", b"models:\n  - codex\n", expected_mapping(Some("models"), 2, &AGENT_KEY_NAMES)),
        (
            "an agent that is a single value",
            b"models:\n  codex: opus\n",
            expected_mapping(
                Some("models.codex"),
                2,
                &["models.codex.explore", "models.codex.trace", "models.codex.judge", "models.codex.developer"],
            ),
        ),
        (
            "a role that is a single word",
            b"models:\n  codex:\n    judge: opus\n",
            expected_mapping(Some("models.codex.judge"), 3, &judge_keys),
        ),
        (
            "a role that is an alias of another",
            b"models:\n  codex:\n    explore: &small\n      model: haiku\n    judge: *small\n",
            expected_mapping(Some("models.codex.judge"), 5, &judge_keys),
        ),
        (
            "a key whose text holds a line break",
            b"server:\n  \"a\\nb\": x\n",
            ParseError::UnknownKey {
                key: "server.a\nb".to_owned(),
                line: 2,
                known_keys: SERVER_KEY_NAMES.map(str::to_owned).to_vec(),
            },
        ),
        // The error names the line where the role's section starts: that of
        // its first key, or of the bracket in flow style.
        (
            "an effort without a model",
            b"models:\n  codex:\n    judge:\n      effort: high\n",
            ParseError::MissingKey { key: "models.codex.judge.model".to_owned(), line: 4 },
        ),
        (
            "an effort without a model in flow style, below its bracket",
            b"models:\n  codex:\n    judge: {\n      effort: high}\n",
            ParseError::MissingKey { key: "models.codex.judge.model".to_owned(), line: 3 },
        ),
        (
            "a role with a tag",
            b"models:\n  codex:\n    judge: !!map {model: opus}\n",
            expected_mapping(Some("models.codex.judge"), 3, &judge_keys),
        ),
    ];
    for (name, bytes, expected) in rows {
        let (_tmp, file) = settings_file(Some(bytes));
        let error = read_settings_file(&file, parse_user_settings).unwrap_err();
        // The error is one line, which names the file.
        let shown = error.to_string();
        assert!(shown.contains(&file.display().to_string()), "{name}");
        assert!(!shown.contains(char::is_control), "{name}: {shown:?}");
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
enum HostFate {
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

/// The new value that a drawn change gives `bind`, `public_url` or a role of
/// a subagent.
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
    fn compare_and_set<V>(
        &self,
        expected: Option<V>,
        typed: impl Fn(&T) -> V,
    ) -> Option<CompareAndSet<Option<V>>> {
        let new = match self {
            Self::NotNamed => return None,
            Self::Removed => None,
            Self::Set(value) => Some(typed(value)),
        };
        Some(CompareAndSet { expected, new })
    }
}

/// A change of a drawn file.
#[derive(Debug, Clone)]
struct DrawnChange {
    bind: NewValue<SocketAddr>,
    public_url: NewValue<String>,
    /// One fate per host of the file, in the file's order, and the names
    /// that the change adds. `None` leaves `hosts` out of the change.
    hosts: Option<(Vec<HostFate>, Vec<String>)>,
    /// The new value of each role of a subagent.
    roles: BTreeMap<RoleWords, NewValue<RoleValue>>,
}

/// Returns every pair of an agent and a role, in the order in which a
/// conflict names them.
fn every_role() -> impl Iterator<Item = RoleWords> {
    AGENT_WORDS
        .into_iter()
        .flat_map(|agent| ROLE_WORDS.into_iter().map(move |role| (agent, role)))
}

/// Returns the coding agent with the name `name`.
pub(crate) fn find_agent_by_name(name: &str) -> CodingAgent {
    let found = CodingAgent::all().into_iter().find(|a| a.as_str() == name);
    found.expect("the agent has an adapter")
}

/// Returns the agent and the role of the program that `words` name.
fn agent_and_role(words: RoleWords) -> (CodingAgent, SubagentRole) {
    let (agent, role) = words;
    (
        find_agent_by_name(agent),
        SubagentRole::from_word(role).unwrap(),
    )
}

fn role_model(value: &RoleValue) -> RoleModel {
    let (model, effort) = value;
    RoleModel {
        model: parse_subagent_model(model).unwrap(),
        effort: effort.map(|e| Effort::from_word(e).unwrap()),
    }
}

impl DrawnChange {
    /// Builds the change for a caller that found the settings `read` in the
    /// file and expects them there.
    fn change(&self, file: &DrawnFile, read: &UserSettings) -> UserSettingsPatch {
        let hosts = self.hosts.as_ref().map(|(fates, added)| {
            let edits_of_listed = file.hosts().iter().zip(fates).filter_map(|(h, f)| match f {
                HostFate::Stays => None,
                HostFate::Removed => Some(HostEdit::Remove(host(&h.name))),
                HostFate::Renamed => Some(HostEdit::Rename {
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
        let role_changes = self.roles.iter().filter_map(|(words, new)| {
            let key = agent_and_role(*words);
            let expected = read.role_models.get(&key).cloned();
            Some((key, new.compare_and_set(expected, role_model)?))
        });
        UserSettingsPatch {
            bind: self
                .bind
                .compare_and_set(read.bind, |a| bind(&a.to_string())),
            public_url: self
                .public_url
                .compare_and_set(read.public_url.clone(), |u| parse_public_url(u).unwrap()),
            hosts,
            role_models: role_changes.collect(),
        }
    }

    /// Returns the values that the file must name after the change: each
    /// new value, and each value of a key that the change leaves out. A
    /// renamed host keeps its position, and an added one goes to the end.
    fn values_after(&self, file: &DrawnFile) -> PlainSettings {
        let hosts = match &self.hosts {
            None => file.host_names(),
            Some((fates, added)) => {
                let listed = file.hosts().iter().zip(fates).filter_map(|(h, f)| match f {
                    HostFate::Stays => Some(h.name.clone()),
                    HostFate::Removed => None,
                    HostFate::Renamed => Some(renamed(&h.name)),
                });
                listed.chain(added.iter().cloned()).collect()
            }
        };
        let roles = self.roles.iter().filter_map(|(words, new)| {
            let before = file.roles.get(words).map(DrawnRole::value);
            let (model, effort) = new.after(before)?;
            Some((*words, plain_role(&model, effort)))
        });
        (
            self.bind.after(file.bind()),
            self.public_url.after(file.public_url()),
            hosts,
            roles.collect(),
        )
    }

    /// Returns the comments that the change takes out of the file: the one
    /// beside a value that it removes, and those beside a removed role and
    /// inside it.
    fn removed_comments(&self, file: &DrawnFile) -> Vec<String> {
        // A key without a value is absent for the change, so a removal leaves
        // its line.
        let bind_goes = file.bind().is_some() && matches!(self.bind, NewValue::Removed);
        let url_goes = file.public_url().is_some() && matches!(self.public_url, NewValue::Removed);
        let fates = self.hosts.iter().flat_map(|(fates, _)| fates);
        let hosts = file.hosts().iter().zip(fates);
        let removed_hosts = hosts.filter(|(_, fate)| **fate == HostFate::Removed);
        let of_roles = file.roles.iter().flat_map(|((agent, name), role)| {
            let places: &[&str] = match &self.roles[&(*agent, *name)] {
                NewValue::Removed => &["beside", "inside", "model of", "effort of"],
                NewValue::Set((_, None)) if role.effort.named().is_some() => &["effort of"],
                NewValue::Set(_) | NewValue::NotNamed => &[],
            };
            places.iter().map(move |p| format!("{p} {agent} {name}"))
        });
        let beside_bind = bind_goes.then(|| "beside bind".to_owned());
        let beside_url = url_goes.then(|| "beside public_url".to_owned());
        beside_bind
            .into_iter()
            .chain(beside_url)
            .chain(removed_hosts.map(|(h, _)| format!("beside {}", h.name)))
            .chain(of_roles)
            .collect()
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

fn drawn_role_value() -> impl Strategy<Value = RoleValue> {
    (drawn_model(), drawn_effort())
}

/// Draws the new value of every role.
fn drawn_new_roles() -> impl Strategy<Value = BTreeMap<RoleWords, NewValue<RoleValue>>> {
    let count = every_role().count();
    prop::collection::vec(drawn_new_value(drawn_role_value()), count)
        .prop_map(|values| every_role().zip(values).collect())
}

/// Draws a file and a change of it. An added name is none that the file
/// lists.
fn drawn_file_and_change() -> impl Strategy<Value = (DrawnFile, DrawnChange)> {
    let fate = prop::sample::select(vec![HostFate::Stays, HostFate::Removed, HostFate::Renamed]);
    drawn_file()
        .prop_flat_map(move |file| {
            let fates = prop::collection::vec(fate.clone(), file.hosts().len());
            let added = prop::collection::btree_set(drawn_host_name(), 0..=2)
                .prop_map(|s| s.into_iter().collect::<Vec<_>>());
            let change = (
                drawn_new_value(drawn_socket_addr()),
                drawn_new_value(drawn_public_url()),
                prop::option::of((fates, added)),
                drawn_new_roles(),
            )
                .prop_map(|(bind, public_url, hosts, roles)| DrawnChange {
                    bind,
                    public_url,
                    hosts,
                    roles,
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

/// Returns a value of a role that differs from `in_file`: `drawn`, or
/// another one where the two are equal. A `prop_assume` would drop each draw
/// in which one of the eight roles is equal, which is most of them, because
/// a role is often absent on both sides.
fn unlike(in_file: Option<&RoleModel>, drawn: Option<RoleModel>) -> Option<RoleModel> {
    if drawn.as_ref() != in_file {
        return drawn;
    }
    match in_file {
        Some(_) => None,
        None => Some(role_model(&("session".to_owned(), None))),
    }
}

/// Applies the patch `p` to the text of a user's file.
fn patch_user_text(
    text: &str,
    p: &UserSettingsPatch,
) -> Result<TextChangeOutcome<UserSettings, Vec<UserSettingsKey>>, TextChangeError> {
    change_settings_text(text, parse_user_settings_yaml, |f, in_file| {
        apply_user_settings_patch(f, p, in_file)
    })
}

/// Returns the comments of a drawn text in their order, without the `# `. No
/// drawn value holds a `#`.
fn comments_of(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|l| l.split_once("# ").map(|(_, comment)| comment))
        .collect()
}

proptest! {
    /// A read finds the values that the file names, however the file
    /// spells them: in block or flow style, with or without quotes, a host
    /// name with capitals or a dot at its end, and a key without a value as
    /// no value. A file that names no address binds 127.0.0.1:5282. After a
    /// change, the text names each new value and each value that the change
    /// left out, and a read of the text gives the settings that the change
    /// returned. The text keeps its line ends and every comment, except
    /// those that go with a removed value.
    #[test]
    fn a_read_finds_what_the_file_names_and_a_changed_text_reads_as_the_new_settings(
        (file, drawn) in drawn_file_and_change(),
    ) {
        for text in [file.text(), file.flow_text()] {
            let read = parse_user_settings(&text).unwrap();

            // The read finds what the file names, in block and in flow style.
            let expected = (file.bind(), file.public_url(), file.host_names(), file.plain_roles());
            prop_assert_eq!(plain_settings_of(&read), expected);
            // A file that names no address binds the default of ADR-7.
            let default = SocketAddr::from(([127, 0, 0, 1], 5282));
            prop_assert_eq!(read.bind_or_default(), file.bind().unwrap_or(default));

            let outcome = patch_user_text(&text, &drawn.change(&file, &read)).unwrap();

            let (new_text, settings) = match outcome {
                TextChangeOutcome::Changed { text, settings } => (text, settings),
                TextChangeOutcome::Unchanged(settings) => (text.clone(), settings),
                // The change expects the values that the text names, so it
                // meets no conflict.
                TextChangeOutcome::Conflict(conflict) => panic!("conflict: {conflict:?}"),
            };
            prop_assert_eq!(plain_settings_of(&settings), drawn.values_after(&file));
            prop_assert_eq!(parse_user_settings(&new_text).unwrap(), settings);

            let removed = drawn.removed_comments(&file);
            let mut kept = comments_of(&text);
            kept.retain(|c| !removed.iter().any(|r| r == c));
            prop_assert_eq!(comments_of(&new_text), kept, "{:?}", new_text);
            if text.contains('\r') {
                prop_assert!(!new_text.replace("\r\n", "").contains('\n'), "{:?}", new_text);
            } else {
                prop_assert!(!new_text.contains('\r'), "{:?}", new_text);
            }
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
        // Each entry says the same two things of a role, and holds what a
        // stale read of the role gives.
        roles in prop::collection::vec(
            (any::<bool>(), any::<bool>(), prop::option::of(drawn_role_value())),
            every_role().count(),
        ),
    ) {
        let text = file.text();
        let in_file = parse_user_settings(&text).unwrap();
        let read_stale = parse_user_settings(&other.text()).unwrap();
        // A stale read differs from the text in every key of the server.
        prop_assume!(read_stale.bind != in_file.bind);
        prop_assume!(read_stale.public_url != in_file.public_url);
        prop_assume!(read_stale.hosts != in_file.hosts);
        let read = |key: usize| if stale[key] { &read_stale } else { &in_file };
        // Each key's change sets the value that the caller read. The edits
        // of `hosts` change no list: they remove a name that is not listed
        // and rename it to itself.
        let unlisted = host("not-listed.lan");
        // Each entry holds a named role, whether its read is stale, and its
        // change.
        let role_changes: Vec<_> = every_role()
            .zip(&roles)
            .filter(|(_, (named, ..))| *named)
            .map(|(words, (_, is_stale, drawn))| {
                let key = agent_and_role(words);
                let value = in_file.role_models.get(&key).cloned();
                let read_value = if *is_stale {
                    unlike(value.as_ref(), drawn.as_ref().map(role_model))
                } else {
                    value
                };
                (key, *is_stale, CompareAndSet { expected: read_value.clone(), new: read_value })
            })
            .collect();
        let p = UserSettingsPatch {
            bind: named[0].then(|| CompareAndSet { expected: read(0).bind, new: read(0).bind }),
            public_url: named[1].then(|| CompareAndSet {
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
            role_models: role_changes.iter().map(|(key, _, change)| (*key, change.clone())).collect(),
        };

        let outcome = patch_user_text(&text,&p).unwrap();

        let stale_roles = role_changes.iter().filter(|(_, is_stale, _)| *is_stale).map(
            |&((coding_agent, role), ..)| UserSettingsKey::RoleModel { coding_agent, role },
        );
        let keys: Vec<UserSettingsKey> = UserSettingsKey::SERVER_KEYS
            .into_iter()
            .enumerate()
            .filter_map(|(i, k)| (named[i] && stale[i]).then_some(k))
            .chain(stale_roles)
            .collect();
        if keys.is_empty() {
            prop_assert_eq!(outcome, TextChangeOutcome::Unchanged(in_file));
        } else {
            prop_assert_eq!(outcome, TextChangeOutcome::Conflict(Conflict { keys, current: in_file }));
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
            let p = UserSettingsPatch {
                hosts: Some(HostsChange { expected: before.clone(), edits: vec![e.clone()] }),
                ..UserSettingsPatch::default()
            };

            if let TextChangeOutcome::Changed { text: new_text, .. } = patch_user_text(&text,&p).unwrap() {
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

/// What a change of a user's file on the disk returns.
type PatchResult = Result<ChangeOutcome<UserSettings, Vec<UserSettingsKey>>, SettingsError>;

/// Applies the patch `p` to the user's settings file at `file`.
fn patch_user_file(file: &Path, p: &UserSettingsPatch) -> PatchResult {
    change_settings_file(file, parse_user_settings_yaml, |f, in_file| {
        apply_user_settings_patch(f, p, in_file)
    })
}

fn change_of_bind(expected: Option<&str>, new: Option<&str>) -> UserSettingsPatch {
    UserSettingsPatch {
        bind: Some(CompareAndSet {
            expected: expected.map(bind),
            new: new.map(bind),
        }),
        ..UserSettingsPatch::default()
    }
}

/// Builds the change of the role of `words` from `expected` to `new`.
fn change_of_role(
    words: RoleWords,
    expected: Option<&RoleValue>,
    new: Option<&RoleValue>,
) -> UserSettingsPatch {
    let change = CompareAndSet {
        expected: expected.map(role_model),
        new: new.map(role_model),
    };
    UserSettingsPatch {
        role_models: BTreeMap::from([(agent_and_role(words), change)]),
        ..UserSettingsPatch::default()
    }
}

/// A user's file with comments above its keys, beside them and between hosts.
const COMMENTED: &str = "\
# katai's settings
server:
  # where the server listens
  bind: 127.0.0.1:5282 # loopback
  public_url: https://katai.example.net/ # behind the proxy
  hosts:
    - katai.lan # the laptop
    # the desk
    - desk.lan # the desktop
# which model each subagent runs on
models: # per agent
  # the agent at work
  claude-code: # two roles
    # reads a lot
    explore: # cheap
      # small and fast
      model: haiku # the smallest
    # reads with care
    judge: # expensive
      # the best one
      model: opus # the largest
      # as hard as it goes
      effort: max # slow
  # the agent at home
  codex: # one role
    # reads with care too
    judge: # the default
      # whatever runs
      model: session # inherited
# the end
";

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a row per change of a user's file on the disk"
)]
fn a_change_keeps_each_comment_makes_its_sections_and_writes_nothing_where_it_is_not_made() {
    // The type of `written` is written out, so that the closure of each later
    // row becomes a `fn` of the same type and the rows are one array.
    let written: fn(&PatchResult) -> bool = |r| matches!(r, Ok(ChangeOutcome::Written(_)));
    let opus = ("opus".to_owned(), Some("max"));
    let sonnet = ("sonnet".to_owned(), Some("high"));
    let first_role = || change_of_role(("claude-code", "judge"), None, Some(&opus));
    let made = "models:\n  claude-code:\n    judge:\n      model: opus\n      effort: max\n";
    let to_port_9000 = || change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));
    let misspelled = "server:\n  bnid: 127.0.0.1:5282\n";
    let by_hand = "server:\n  bind: 127.0.0.1:5283 # by hand\n";
    // A row has its name, the text of the file before the change, the change,
    // the check of what the change returns, and the text of the file after
    // it. `None` in place of a text is a missing file.
    let rows = [
        // A change of one key leaves every other key and every comment where
        // it was.
        (
            "bind, in a file with comments",
            Some(COMMENTED),
            to_port_9000(),
            written,
            Some(COMMENTED.replace("bind: 127.0.0.1:5282 #", "bind: 0.0.0.0:9000 #")),
        ),
        (
            "one role, in a file with comments",
            Some(COMMENTED),
            change_of_role(("claude-code", "judge"), Some(&opus), Some(&sonnet)),
            written,
            Some(
                COMMENTED
                    .replace("model: opus #", "model: sonnet #")
                    .replace("effort: max #", "effort: high #"),
            ),
        ),
        // The first role that is set makes the sections that it needs, in a
        // file that lacks some or all of them. The file names no default.
        (
            "a missing file",
            None,
            first_role(),
            written,
            Some(made.to_owned()),
        ),
        (
            "an empty file",
            Some(""),
            first_role(),
            written,
            Some(made.to_owned()),
        ),
        (
            "only the start of a document",
            Some("---\n"),
            first_role(),
            written,
            Some(format!("---\n{made}")),
        ),
        (
            "server alone",
            Some("server:\n  bind: 127.0.0.1:5282 # loopback\n"),
            first_role(),
            written,
            Some(format!(
                "server:\n  bind: 127.0.0.1:5282 # loopback\n{made}"
            )),
        ),
        (
            "models with only commented-out keys",
            Some("models:\n  # codex:\n  #   judge:\n"),
            first_role(),
            written,
            Some(format!("{made}  # codex:\n  #   judge:\n")),
        ),
        // A section in flow style takes the role in the same style.
        (
            "an agent with no role",
            Some("models:\n  claude-code: {}\n"),
            first_role(),
            written,
            Some("models:\n  claude-code: {judge: {model: opus, effort: max}}\n".to_owned()),
        ),
        // The first key of the server makes its section too.
        (
            "the first key of the server, in a missing file",
            None,
            change_of_bind(None, Some("0.0.0.0:9000")),
            written,
            Some("server:\n  bind: 0.0.0.0:9000\n".to_owned()),
        ),
        (
            "the first key of the server, in a file with only the start of a document",
            Some("---\n"),
            change_of_bind(None, Some("0.0.0.0:9000")),
            written,
            Some("---\nserver:\n  bind: 0.0.0.0:9000\n".to_owned()),
        ),
        // A change that is not made leaves the file as it was.
        (
            "a file with a parse error",
            Some(misspelled),
            to_port_9000(),
            |r| matches!(r, Err(SettingsError::Parse { .. })),
            Some(misspelled.to_owned()),
        ),
        // The caller expects port 5282, and the file names 5283 by now.
        (
            "a key that conflicts",
            Some(by_hand),
            to_port_9000(),
            |r| matches!(r, Ok(ChangeOutcome::Conflict(c)) if c.keys == [UserSettingsKey::Bind]),
            Some(by_hand.to_owned()),
        ),
        // A change that sets nothing makes no file where none is.
        (
            "a change that sets nothing, in a missing file",
            None,
            change_of_bind(None, None),
            |r| matches!(r, Ok(ChangeOutcome::Unchanged(_))),
            None,
        ),
    ];
    for (name, before, change, returned, after) in rows {
        // The file lies in the temporary folder, and once more in a folder
        // below it, which is there only where the row gives the file a text.
        // So a missing file is changed with its folder and without it.
        for path in ["config.yaml", "settings/config.yaml"] {
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join(path);
            if let Some(text) = before {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(&file, text).unwrap();
            }

            let got = patch_user_file(&file, &change);

            assert!(returned(&got), "{name} at {path}: got {got:?}");
            let text = file.exists().then(|| fs::read_to_string(&file).unwrap());
            assert_eq!(text, after, "{name} at {path}");
        }
    }
}

/// A change of one key leaves every other key and every comment of a user's
/// file where it was.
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
# which model each subagent runs on
models: # per agent
  # the agent at work
  claude-code: # two roles
    # reads a lot
    explore: # cheap
      # small and fast
      model: haiku # the smallest
    # reads with care
    judge: # expensive
      # the best one
      model: opus # the largest
      # as hard as it goes
      effort: max # slow
  # the agent at home
  codex: # one role
    # reads with care too
    judge: # the default
      # whatever runs
      model: session # inherited
# the end
";
    let opus = ("opus".to_owned(), Some("max"));
    let sonnet = ("sonnet".to_owned(), Some("high"));
    // Each row has the change, and the lines that it replaces with the lines
    // that it writes.
    let rows = [
        (
            "bind",
            change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000")),
            vec![("bind: 127.0.0.1:5282 #", "bind: 0.0.0.0:9000 #")],
        ),
        (
            "one role",
            change_of_role(("claude-code", "judge"), Some(&opus), Some(&sonnet)),
            vec![
                ("model: opus #", "model: sonnet #"),
                ("effort: max #", "effort: high #"),
            ],
        ),
    ];
    for (name, change, replaced) in rows {
        let (_tmp, file) = settings_file(Some(before.as_bytes()));

        let outcome = patch_user_file(&file, &change).unwrap();

        assert!(
            matches!(outcome, ChangeOutcome::Written(_)),
            "{name}: {outcome:?}"
        );
        let after = replaced
            .into_iter()
            .fold(before.to_owned(), |text, (old, new)| text.replace(old, new));
        assert_eq!(fs::read_to_string(&file).unwrap(), after, "{name}");
    }
}

/// The first role that is set makes the sections that it needs, in a file
/// that lacks some or all of them, and so does the first key of the server.
/// The file names no default.
#[test]
fn the_first_model_makes_its_sections() {
    let made = "models:\n  claude-code:\n    judge:\n      model: opus\n      effort: max\n";
    let rows = [
        ("a missing file", None, made.to_owned()),
        ("an empty file", Some(""), made.to_owned()),
        (
            "only the start of a document",
            Some("---\n"),
            format!("---\n{made}"),
        ),
        (
            "server alone",
            Some("server:\n  bind: 127.0.0.1:5282 # loopback\n"),
            format!("server:\n  bind: 127.0.0.1:5282 # loopback\n{made}"),
        ),
        (
            "models with only commented-out keys",
            Some("models:\n  # codex:\n  #   judge:\n"),
            format!("{made}  # codex:\n  #   judge:\n"),
        ),
        // A section in flow style takes the role in the same style.
        (
            "an agent with no role",
            Some("models:\n  claude-code: {}\n"),
            "models:\n  claude-code: {judge: {model: opus, effort: max}}\n".to_owned(),
        ),
    ];
    for (name, before, after) in rows {
        let (_tmp, file) = settings_file(before.map(str::as_bytes));
        let opus = ("opus".to_owned(), Some("max"));
        let change = change_of_role(("claude-code", "judge"), None, Some(&opus));

        let outcome = patch_user_file(&file, &change).unwrap();

        assert!(
            matches!(outcome, ChangeOutcome::Written(_)),
            "{name}: {outcome:?}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), after, "{name}");
    }

    // The first key of the server, in a file whose folder is missing too.
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings").join("config.yaml");
    let outcome = patch_user_file(&file, &change_of_bind(None, Some("0.0.0.0:9000"))).unwrap();
    assert!(matches!(outcome, ChangeOutcome::Written(_)), "{outcome:?}");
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

        let got = patch_user_file(&file, &change);

        match got {
            Ok(ChangeOutcome::Conflict(conflict)) if conflicts => {
                assert_eq!(conflict.keys, [UserSettingsKey::Bind], "{name}");
            }
            Err(SettingsError::Parse { .. }) if !conflicts => {}
            got => panic!("{name}: got {got:?}"),
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), before, "{name}");
    }

    // A change that sets nothing makes no file where none is.
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings").join("config.yaml");
    let outcome = patch_user_file(&file, &change_of_bind(None, None)).unwrap();
    assert!(
        matches!(outcome, ChangeOutcome::Unchanged(_)),
        "{outcome:?}"
    );
    assert!(!file.exists());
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
            for port in ports.clone() {
                let new = Some(bind(&format!("127.0.0.1:{port}")));
                let p = UserSettingsPatch {
                    bind: Some(CompareAndSet { expected, new }),
                    ..UserSettingsPatch::default()
                };
                let ChangeOutcome::Written(settings) = patch_user_file(&file, &p).unwrap() else {
                    panic!("port {port}:the change was not written");
                };
                expected = settings.bind;
            }
        });
        s.spawn(|| {
            let mut expected = HostNames::default();
            for h in &hosts {
                let edits = vec![HostEdit::Add(host(h))];
                let p = UserSettingsPatch {
                    hosts: Some(HostsChange { expected, edits }),
                    ..UserSettingsPatch::default()
                };
                let ChangeOutcome::Written(settings) = patch_user_file(&file, &p).unwrap() else {
                    panic!("host {h}: the change was not written");
                };
                expected = settings.hosts;
            }
        });
    });

    let (bound, _, listed, _) =
        plain_settings_of(&read_settings_file(&file, parse_user_settings).unwrap());
    assert_eq!(bound, Some(SocketAddr::from(([127, 0, 0, 1], 6019))));
    assert_eq!(listed, hosts);
}

#[cfg(unix)]
#[test]
fn the_read_and_the_change_refuse_a_link_that_points_at_nothing_and_go_through_one_with_a_target() {
    // A row has its name and three paths below the temporary folder: the
    // link, the settings file's path through the link, and the file behind
    // the link once its target is there.
    let rows = [
        (
            "a link at the file",
            ["config.yaml", "config.yaml", "dotfiles/katai"],
        ),
        (
            "a link at the file's folder",
            ["katai", "katai/config.yaml", "dotfiles/katai/config.yaml"],
        ),
    ];
    for (name, paths) in rows {
        let tmp = tempfile::tempdir().unwrap();
        let [link, file, behind] = paths.map(|p| tmp.path().join(p));
        // Each link points at `dotfiles/katai`, which is not there yet: the
        // file itself in the first row, and the file's folder in the second.
        let target = tmp.path().join("dotfiles/katai");
        fs::create_dir(target.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();

        // While the link points at nothing, the read and the change are
        // refused with the link.
        let results = [
            read_settings_file(&file, parse_user_settings).map(|_| ()),
            patch_user_file(&file, &change_of_bind(None, Some("0.0.0.0:9000"))).map(|_| ()),
        ];
        for r in results {
            assert!(
                matches!(&r, Err(SettingsError::PathUnresolved { part, .. }) if *part == link),
                "{name}: got {r:?}"
            );
        }
        // The change makes nothing at the path that the link names.
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink(), "{name}");
        assert!(!target.exists(), "{name}");

        // With its target, the link leads the read to the file behind it.
        fs::create_dir_all(behind.parent().unwrap()).unwrap();
        fs::write(&behind, "server:\n  bind: 127.0.0.1:5282 # loopback\n").unwrap();
        let read = read_settings_file(&file, parse_user_settings).unwrap();
        assert_eq!(read.bind, Some(bind("127.0.0.1:5282")), "{name}");

        // The change writes that file and leaves the link in its place.
        let change = change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));
        let got = patch_user_file(&file, &change).unwrap();
        assert!(matches!(got, ChangeOutcome::Written(_)), "{name}: {got:?}");
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink(), "{name}");
        let after = "server:\n  bind: 0.0.0.0:9000 # loopback\n";
        assert_eq!(fs::read_to_string(&behind).unwrap(), after, "{name}");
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

    let read = read_settings_file(&link, parse_user_settings).unwrap();
    let change = change_of_bind(Some("127.0.0.1:5282"), Some("0.0.0.0:9000"));
    let outcome = patch_user_file(&link, &change).unwrap();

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
            read_settings_file(&file, parse_user_settings).map(|_| ()),
            patch_user_file(&file, &change_of_bind(None, Some("0.0.0.0:9000"))).map(|_| ()),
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
