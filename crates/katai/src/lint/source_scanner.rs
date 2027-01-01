//! The scanner of source code. It says of each line whether it holds code or a comment. It
//! knows how a language writes its comments and its strings, and no grammar beyond that, so
//! a new language is one more entry of `COMMENT_SYNTAXES`.
//!
//! Known limits:
//! - The text of a block comment is not read, and a block comment inside another one ends
//!   both.
//! - The scanner does not recognize a text block of YAML, after `|` or `>`, so a line in it
//!   that starts with `#` counts as a comment.
//! - The tag of a heredoc in a shell script has to be in upper case, as `EOF`. `<<` in front
//!   of another name can be an operator. The scanner keeps only the second of two heredocs on
//!   one line, and it loses a heredoc whose line ends inside a string.
//! - A quote inside `@"..."` of C# is written twice, which reads as the end of the string and
//!   the start of a plain one. So where the string goes on over further lines, `//` in them
//!   counts as a comment.
//! - Of the words of JavaScript that can have a regular expression behind them only `return` is
//!   known.

use std::path::Path;

/// Where the marker of a line comment opens one.
#[derive(Clone, Copy)]
enum MarkerPlace {
    Anywhere,
    /// Only at the start of a word. In a shell `$#` and `a#b` are code.
    WordStart,
    /// Not where a sign follows. In Haskell `-->` is an operator.
    BeforeNoSign,
}

/// A form of a string or of a character that can hold the marker of a comment.
enum StringSyntax {
    Quoted {
        open: &'static str,
        close: &'static str,
        /// Whether a backslash takes its meaning from the next character.
        has_escapes: bool,
        /// Whether such a string may go over several lines. Where it may not, a quote without
        /// its partner, as in `don't`, hides only the rest of its line.
        is_multiline: bool,
    },
    /// `r"a"` and `r#"a"#` of Rust.
    RustRaw,
    /// `R"(a)"` and `R"sql(a)sql"` of C++.
    CppRaw,
    /// `<<EOF` of a shell, whose text starts on the next line.
    Heredoc,
    /// A character literal, as `'"'` or `'\''`. The name of a lifetime in Rust, as `'a`, has
    /// one quote, so it is none.
    Character,
    /// A backslash with the character behind it, as `\"`, outside a string.
    Backslash,
    /// A character literal of Erlang, as `$"` or `$\n`.
    DollarCharacter,
    /// A regular expression of JavaScript, as `/["/]/`.
    Regex,
}

/// A line that a formatter puts further out than the code around it.
enum OutdentedLine {
    /// A name with a colon, as `retry:` or `public:`.
    Label,
    /// A line of the preprocessor, as `#ifdef DEBUG`.
    Preprocessor,
}

/// Says whether `c` can stand in a name of most languages.
pub fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// How a group of languages writes comments and strings, and what tells a comment that
/// documents an item from one in a body.
pub struct CommentSyntax {
    line_comment: &'static str,
    marker_place: MarkerPlace,
    /// How a comment starts that documents an item, such as `///`. Each starts with
    /// `line_comment`, because only a line comment is held against them.
    doc_comments: &'static [&'static str],
    /// The first form that fits wins, so `"""` comes before `"`.
    strings: &'static [StringSyntax],
    /// How a block comment opens and closes.
    block_comment: Option<(&'static str, &'static str)>,
    /// What the line below a comment starts with where the comment documents that line, such
    /// as `def` and `@` in Python.
    declaration_prefixes: &'static [&'static str],
    outdented_lines: &'static [OutdentedLine],
    /// Whether a comment at the first column can list the steps of the file, as in a shell
    /// script. In the other languages it is taken to document the file or an item, also where
    /// code can run at the first column, as in JavaScript.
    pub has_top_level_statements: bool,
}

impl CommentSyntax {
    /// Returns the text of `comment` behind its marker, or `None` where it starts with none. A
    /// marker of one character can be repeated, as `;;` in Lisp.
    pub fn strip_marker<'a>(&self, comment: &'a str) -> Option<&'a str> {
        let text = comment.strip_prefix(self.line_comment)?;
        Some(if self.line_comment.len() == 1 {
            text.trim_start_matches(self.line_comment)
        } else {
            text
        })
    }

    /// Says whether the line of code `line` starts as a declaration does, so that a comment
    /// above it documents it.
    pub fn starts_declaration(&self, line: &str) -> bool {
        self.declaration_prefixes.iter().any(|prefix| {
            line.strip_prefix(prefix)
                // `default` does not start with the word `def`.
                .is_some_and(|rest| {
                    !(prefix.ends_with(is_identifier_char) && rest.starts_with(is_identifier_char))
                })
        })
    }
}

/// What a line holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// Nothing, or a part of a block comment.
    Blank,
    Code,
    Comment,
    /// A comment that documents an item, by its marker.
    DocComment,
}

/// A line of a source file.
#[derive(Debug)]
pub struct SourceLine {
    /// From 1.
    pub number: usize,
    /// What `measure_indent` returns for it.
    pub indent: usize,
    pub kind: LineKind,
    /// Whether the indent of this line of code says nothing of the code around it, as for
    /// `#ifdef` and for the text of a string over several lines.
    pub has_arbitrary_indent: bool,
    /// The byte at which a line comment starts, also one behind code.
    pub comment_start: Option<usize>,
}

/// A string that ends on its line. Only a backslash at the end of the line lets it go on.
const fn one_line(open: &'static str) -> StringSyntax {
    StringSyntax::Quoted {
        open,
        close: open,
        has_escapes: true,
        is_multiline: false,
    }
}

/// A string that may go over several lines, in which a backslash escapes.
const fn several_lines(open: &'static str) -> StringSyntax {
    StringSyntax::Quoted {
        open,
        close: open,
        has_escapes: true,
        is_multiline: true,
    }
}

/// A string that may go over several lines, in which a backslash is a plain character.
const fn raw(open: &'static str, close: &'static str) -> StringSyntax {
    StringSyntax::Quoted {
        open,
        close,
        has_escapes: false,
        is_multiline: true,
    }
}

const C_BLOCK_COMMENT: Option<(&str, &str)> = Some(("/*", "*/"));

/// What a declaration starts with in the languages with the syntax of C.
const C_DECLARATION_PREFIXES: &[&str] = &[
    "template",
    "class",
    "struct",
    "enum",
    "union",
    "namespace",
    "interface",
    "typedef",
    "public",
    "private",
    "protected",
    "internal",
    "virtual",
    "inline",
    "explicit",
    "export",
    "function",
    "fun",
    "func",
    "override",
    "@",
    "[[",
];

/// The languages that the linter knows, as the endings of their files and their syntax.
const COMMENT_SYNTAXES: &[(&[&str], CommentSyntax)] = &[
    // Rust
    (
        &["rs"],
        CommentSyntax {
            line_comment: "//",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["///", "//!"],
            strings: &[
                StringSyntax::RustRaw,
                StringSyntax::Character,
                several_lines("\""),
            ],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: false,
        },
    ),
    // Go
    (
        &["go"],
        CommentSyntax {
            line_comment: "//",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &[],
            strings: &[raw("`", "`"), StringSyntax::Character, one_line("\"")],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: &[],
            outdented_lines: &[OutdentedLine::Label],
            has_top_level_statements: false,
        },
    ),
    // C and C++
    (
        &["c", "h", "cc", "cpp", "cxx", "hh", "hpp", "hxx"],
        CommentSyntax {
            line_comment: "//",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["///", "//!"],
            strings: &[
                StringSyntax::CppRaw,
                StringSyntax::Character,
                one_line("\""),
            ],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: C_DECLARATION_PREFIXES,
            outdented_lines: &[OutdentedLine::Label, OutdentedLine::Preprocessor],
            has_top_level_statements: false,
        },
    ),
    // Java, Kotlin and Swift
    (
        &["java", "kt", "kts", "swift"],
        CommentSyntax {
            line_comment: "//",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["///"],
            strings: &[
                several_lines("\"\"\""),
                StringSyntax::Character,
                one_line("\""),
            ],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: C_DECLARATION_PREFIXES,
            outdented_lines: &[OutdentedLine::Label],
            has_top_level_statements: false,
        },
    ),
    // C#
    (
        &["cs"],
        CommentSyntax {
            line_comment: "//",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["///"],
            strings: &[
                raw("\"\"\"", "\"\"\""),
                raw("@\"", "\""),
                StringSyntax::Character,
                one_line("\""),
            ],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: C_DECLARATION_PREFIXES,
            outdented_lines: &[OutdentedLine::Label, OutdentedLine::Preprocessor],
            has_top_level_statements: false,
        },
    ),
    // JavaScript and TypeScript. A file with markup, as `.jsx`, is not here, because `//` can
    // be plain text in it.
    (
        &["js", "mjs", "cjs", "ts"],
        CommentSyntax {
            line_comment: "//",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["///"],
            strings: &[
                StringSyntax::Regex,
                several_lines("`"),
                one_line("\""),
                one_line("'"),
            ],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: C_DECLARATION_PREFIXES,
            outdented_lines: &[OutdentedLine::Label],
            has_top_level_statements: false,
        },
    ),
    // Python
    (
        &["py", "pyi"],
        CommentSyntax {
            line_comment: "#",
            marker_place: MarkerPlace::Anywhere,
            // The first line of a script.
            doc_comments: &["#!"],
            strings: &[
                several_lines("\"\"\""),
                several_lines("'''"),
                one_line("\""),
                one_line("'"),
            ],
            block_comment: None,
            declaration_prefixes: &["async def", "def", "class", "@"],
            outdented_lines: &[],
            has_top_level_statements: true,
        },
    ),
    // Shell
    (
        &["sh", "bash", "zsh"],
        CommentSyntax {
            line_comment: "#",
            marker_place: MarkerPlace::WordStart,
            doc_comments: &["#!"],
            strings: &[
                StringSyntax::Heredoc,
                StringSyntax::Backslash,
                several_lines("\""),
                StringSyntax::Quoted {
                    open: "$'",
                    close: "'",
                    has_escapes: true,
                    is_multiline: true,
                },
                raw("'", "'"),
            ],
            block_comment: None,
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: true,
        },
    ),
    // YAML and TOML
    (
        &["yml", "yaml", "toml"],
        CommentSyntax {
            line_comment: "#",
            marker_place: MarkerPlace::WordStart,
            doc_comments: &[],
            strings: &[
                several_lines("\"\"\""),
                raw("'''", "'''"),
                one_line("\""),
                StringSyntax::Quoted {
                    open: "'",
                    close: "'",
                    has_escapes: false,
                    is_multiline: false,
                },
            ],
            block_comment: None,
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: true,
        },
    ),
    // Haskell
    (
        &["hs"],
        CommentSyntax {
            line_comment: "--",
            marker_place: MarkerPlace::BeforeNoSign,
            doc_comments: &["-- |", "-- ^", "-- $", "-- *", "---"],
            strings: &[StringSyntax::Character, one_line("\"")],
            block_comment: Some(("{-", "-}")),
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: false,
        },
    ),
    // SQL. A quote inside a string is written twice, which reads as two strings.
    (
        &["sql"],
        CommentSyntax {
            line_comment: "--",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &[],
            strings: &[raw("'", "'"), raw("\"", "\"")],
            block_comment: C_BLOCK_COMMENT,
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: true,
        },
    ),
    // Lua
    (
        &["lua"],
        CommentSyntax {
            line_comment: "--",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["---"],
            strings: &[raw("[[", "]]"), one_line("\""), one_line("'")],
            block_comment: Some(("--[[", "]]")),
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: true,
        },
    ),
    // Clojure, Emacs Lisp and Common Lisp
    (
        &["clj", "cljs", "cljc", "edn", "el", "lisp"],
        CommentSyntax {
            line_comment: ";",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &[],
            strings: &[StringSyntax::Backslash, several_lines("\"")],
            block_comment: None,
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: false,
        },
    ),
    // Erlang
    (
        &["erl", "hrl"],
        CommentSyntax {
            line_comment: "%",
            marker_place: MarkerPlace::Anywhere,
            doc_comments: &["% @", "%% @", "%%% @"],
            strings: &[
                StringSyntax::DollarCharacter,
                several_lines("\""),
                one_line("'"),
            ],
            block_comment: None,
            declaration_prefixes: &[],
            outdented_lines: &[],
            has_top_level_statements: false,
        },
    ),
];

/// Returns how the language of the file at `path` writes comments, by the ending of its name,
/// or `None` for a language that the linter does not know.
pub fn find_comment_syntax(path: &Path) -> Option<&'static CommentSyntax> {
    let ending = path.extension()?.to_str()?.to_lowercase();
    COMMENT_SYNTAXES
        .iter()
        .find(|(endings, _)| endings.contains(&ending.as_str()))
        .map(|(_, s)| s)
}

/// A string or a block comment whose end is not reached yet.
enum Open {
    BlockComment {
        close: &'static str,
    },
    Text {
        close: String,
        has_escapes: bool,
        is_multiline: bool,
    },
    /// It ends with a line that holds only the tag.
    Heredoc {
        tag: String,
    },
}

/// Returns the length of the regular expression at the start of `rest`, or `None` where there
/// is none. `in_front` is the line up to there, and it tells the expression from a division,
/// which has a value in front of it.
fn measure_regex(in_front: &str, rest: &str) -> Option<usize> {
    let in_front = in_front.trim_end();
    let follows_value =
        in_front.ends_with(|c: char| is_identifier_char(c) || ")]}\"'`".contains(c));
    if follows_value && !in_front.ends_with("return") {
        return None;
    }
    let pattern = rest.strip_prefix('/')?;
    let mut characters = pattern.char_indices();
    // A slash between `[` and `]` is a plain character.
    let mut is_in_class = false;
    while let Some((i, c)) = characters.next() {
        match c {
            '\\' => {
                characters.next();
            }
            '[' => is_in_class = true,
            ']' => is_in_class = false,
            '/' if !is_in_class => return Some("/".len() + i + "/".len()),
            _ => {}
        }
    }
    None
}

/// Returns what opens at the start of `rest` where it has the form `s`, or `None` where it has
/// another form. With it comes how far the scan goes on: behind the opening of a string, and
/// behind the end of a character literal or a regular expression, after which nothing is open.
/// `in_front` is the line up to there.
fn open_string(s: &StringSyntax, in_front: &str, rest: &str) -> Option<(usize, Option<Open>)> {
    let before = in_front.chars().next_back();
    let text = |close: String| {
        Some(Open::Text {
            close,
            has_escapes: false,
            is_multiline: true,
        })
    };
    let length_of_first = |t: &str| t.chars().next().map(char::len_utf8);
    match s {
        StringSyntax::Quoted {
            open,
            close,
            has_escapes,
            is_multiline,
        } => rest.starts_with(open).then(|| {
            let opened = Open::Text {
                close: (*close).to_owned(),
                has_escapes: *has_escapes,
                is_multiline: *is_multiline,
            };
            (open.len(), Some(opened))
        }),
        // The `r` of `var"` ends a name and opens nothing.
        StringSyntax::RustRaw | StringSyntax::CppRaw if before.is_some_and(is_identifier_char) => {
            None
        }
        StringSyntax::RustRaw => {
            let after_r = rest
                .strip_prefix(['b', 'c'])
                .unwrap_or(rest)
                .strip_prefix('r')?;
            let after_hashes = after_r.trim_start_matches('#');
            let hashes = &after_r[..after_r.len() - after_hashes.len()];
            let content = after_hashes.strip_prefix('"')?;
            Some((rest.len() - content.len(), text(format!("\"{hashes}"))))
        }
        StringSyntax::CppRaw => {
            let prefix = ["u8", "u", "U", "L"].iter().find(|p| rest.starts_with(**p));
            let after_r = rest[prefix.map_or(0, |p| p.len())..].strip_prefix("R\"")?;
            let (delimiter, content) = after_r.split_once('(')?;
            let is_delimiter = !delimiter.contains(['"', ')', '\\', ' ']);
            is_delimiter.then(|| {
                let length = rest.len() - content.len();
                (length, text(format!("){delimiter}\"")))
            })
        }
        StringSyntax::Heredoc => {
            // `<<<` is a string on the same line. The scan comes to its second `<` too, and
            // the character in front tells that one.
            let after = rest.strip_prefix("<<").filter(|a| !a.starts_with('<'))?;
            let after = after.strip_prefix('-').unwrap_or(after).trim_start();
            let tag = after.trim_start_matches(['\'', '"', '\\']);
            let end = tag
                .find(|c: char| !is_identifier_char(c))
                .unwrap_or(tag.len());
            let tag = &tag[..end];
            let is_tag = tag.starts_with(|c: char| c.is_ascii_uppercase() || c == '_')
                && !tag.contains(|c: char| c.is_ascii_lowercase());
            (is_tag && before != Some('<')).then(|| {
                let tag = tag.to_owned();
                // The rest of the line is code, also the tag.
                ("<<".len(), Some(Open::Heredoc { tag }))
            })
        }
        StringSyntax::Character => {
            let content = rest.strip_prefix('\'')?;
            let first = length_of_first(content)?;
            let length = if let Some(escaped) = content.strip_prefix('\\') {
                // The quote right behind the backslash is the character itself. What follows
                // can be longer than one, as in `'\u{1f600}'`.
                let second = length_of_first(escaped)?;
                1 + second + escaped[second..].find('\'')?
            } else {
                content[first..].starts_with('\'').then_some(first)?
            };
            Some((1 + length + 1, None))
        }
        StringSyntax::Backslash => {
            let escaped = rest.strip_prefix('\\')?;
            Some((1 + length_of_first(escaped).unwrap_or(0), None))
        }
        StringSyntax::DollarCharacter => {
            let character = rest.strip_prefix('$')?;
            let backslash = usize::from(character.starts_with('\\'));
            let last = length_of_first(&character[backslash..]).unwrap_or(0);
            Some((1 + backslash + last, None))
        }
        StringSyntax::Regex => measure_regex(in_front, rest).map(|length| (length, None)),
    }
}

/// What the rest of a line holds of something that is open.
enum Rest {
    /// The byte behind its end.
    EndsAt(usize),
    /// It goes on. `is_escaped` says that the last character of the line is a backslash that
    /// escapes the end of the line.
    GoesOn { is_escaped: bool },
}

/// Finds the end of `o` in `line`, from the byte `from` on.
fn find_end(o: &Open, line: &str, from: usize) -> Rest {
    let (close, has_escapes) = match o {
        Open::BlockComment { close } => (*close, false),
        Open::Text {
            close, has_escapes, ..
        } => (close.as_str(), *has_escapes),
        Open::Heredoc { tag } => {
            return if line.trim() == tag {
                Rest::EndsAt(line.len())
            } else {
                Rest::GoesOn { is_escaped: false }
            };
        }
    };
    let mut characters = line[from..].char_indices();
    while let Some((i, c)) = characters.next() {
        if has_escapes && c == '\\' {
            // The next character cannot end the string.
            if characters.next().is_none() {
                return Rest::GoesOn { is_escaped: true };
            }
        } else if line[from + i..].starts_with(close) {
            return Rest::EndsAt(from + i + close.len());
        }
    }
    Rest::GoesOn { is_escaped: false }
}

/// Says whether a line comment starts at the start of `rest`. `before` is the character in
/// front.
fn starts_comment(s: &CommentSyntax, before: Option<char>, rest: &str) -> bool {
    rest.strip_prefix(s.line_comment)
        .is_some_and(|text| match s.marker_place {
            MarkerPlace::Anywhere => true,
            MarkerPlace::WordStart => before.is_none_or(char::is_whitespace),
            MarkerPlace::BeforeNoSign => {
                // More hyphens belong to the marker, as in `---`.
                let text = text.trim_start_matches('-');
                !text.starts_with(|c: char| "!#$%&*+./<=>?@\\^|~:".contains(c))
            }
        })
}

/// What a line holds, and what is open at its end.
struct LineScan {
    /// The text of a string that a line above opened does not count.
    has_code: bool,
    comment_start: Option<usize>,
    open: Option<Open>,
}

/// Scans `line`, at whose start `open` is open.
fn scan_line(s: &CommentSyntax, line: &str, mut open: Option<Open>) -> LineScan {
    // We go through the line from one string or comment to the next.
    //
    // 1. Where something is open, we go to its end. Where it has none on this line, the line
    //    is done. A string of one line is closed there all the same, unless a backslash escapes
    //    the end of the line.
    // 2. Where a block comment starts, we go behind its opening. That can start with the marker
    //    of a line comment, as `--[[` does in Lua, so we look for it first.
    // 3. A line comment takes the rest of the line.
    // 4. Where a string starts, we go behind its opening. A character literal and a regular
    //    expression end on the line, so we go behind their end. The text of a heredoc starts on
    //    the next line, so we keep it until this one is done.
    // 5. Every other character but a space is code.

    let mut has_code = false;
    let mut heredoc = None;
    let mut at = 0;
    // A quote can be the last character of the line, and what it opened is then still to close.
    while at < line.len() || open.is_some() {
        // 1. go to the end of what is open
        if let Some(o) = open.take() {
            match find_end(&o, line, at) {
                Rest::EndsAt(end) => at = end,
                Rest::GoesOn { is_escaped } => {
                    let goes_on = match o {
                        Open::Text { is_multiline, .. } => is_multiline || is_escaped,
                        Open::BlockComment { .. } | Open::Heredoc { .. } => true,
                    };
                    open = goes_on.then_some(o);
                    break;
                }
            }
            continue;
        }
        let (in_front, rest) = line.split_at(at);

        // 2. open a block comment
        if let Some((start, close)) = s.block_comment
            && rest.starts_with(start)
        {
            open = Some(Open::BlockComment { close });
            at += start.len();
            continue;
        }

        // 3. stop at a line comment
        if starts_comment(s, in_front.chars().next_back(), rest) {
            return LineScan {
                has_code,
                comment_start: Some(at),
                open: heredoc,
            };
        }

        // 4. open a string or pass a literal
        let string = s
            .strings
            .iter()
            .find_map(|f| open_string(f, in_front, rest));
        if let Some((length, opened)) = string {
            has_code = true;
            at += length;
            if matches!(opened, Some(Open::Heredoc { .. })) {
                heredoc = opened;
            } else {
                open = opened;
            }
            continue;
        }

        // 5. pass over a character of code
        let c = rest
            .chars()
            .next()
            .expect("where nothing is open, the loop goes on only before the end of the line");
        has_code |= !c.is_whitespace();
        at += c.len_utf8();
    }
    LineScan {
        has_code,
        comment_start: None,
        open: open.or(heredoc),
    }
}

/// Returns the column of the first character of `line` that is no space. A tab goes to the next
/// multiple of four, because only the comparison of two lines matters.
pub fn measure_indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .fold(0, |column, c| {
            if c == '\t' {
                (column / 4 + 1) * 4
            } else {
                column + 1
            }
        })
}

/// Says whether the line of code `line` has the form `o`.
fn is_outdented_line(o: &OutdentedLine, line: &str) -> bool {
    let line = line.trim();
    match o {
        OutdentedLine::Label => line.strip_suffix(':').is_some_and(|name| {
            let name = name.trim_end();
            !name.is_empty() && name.chars().all(is_identifier_char)
        }),
        OutdentedLine::Preprocessor => line.starts_with('#'),
    }
}

/// Says of each line of `text` what it holds.
pub fn scan_source(s: &CommentSyntax, text: &str) -> Vec<SourceLine> {
    let mut lines = Vec::new();
    let mut open = None;
    for (number, line) in (1..).zip(text.lines()) {
        let starts_in_string = matches!(open, Some(Open::Text { .. } | Open::Heredoc { .. }));
        let scan = scan_line(s, line, open);
        let ends_in_string = matches!(scan.open, Some(Open::Text { .. }));
        let trimmed = line.trim_start();
        let kind = if scan.has_code || starts_in_string {
            LineKind::Code
        } else if scan.comment_start.is_none() {
            LineKind::Blank
        } else if s.doc_comments.iter().any(|d| trimmed.starts_with(d)) {
            LineKind::DocComment
        } else {
            LineKind::Comment
        };
        // The text of a string stands at any column, and so can the line that opens it, as
        // the argument of a macro in C. A line that opens a heredoc is an ordinary command.
        let has_arbitrary_indent = kind == LineKind::Code
            && (starts_in_string
                || ends_in_string
                || s.outdented_lines.iter().any(|o| is_outdented_line(o, line)));
        lines.push(SourceLine {
            number,
            indent: measure_indent(line),
            kind,
            has_arbitrary_indent,
            comment_start: scan.comment_start,
        });
        open = scan.open;
    }
    lines
}
