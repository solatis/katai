//! The tests of the reader of a plan's header. The reader takes a text and
//! touches nothing outside the process, and no command calls it yet, so the
//! tests are unit tests of `parse_plan_header`.

use proptest::prelude::*;

use super::*;
use crate::programs::escape_control_characters;

/// The keys of the header. Every plan depends on them, so the test writes them
/// out and does not take them from the program.
const KEYS: [&str; 3] = ["Branch", "Base", "PR title"];

/// Draws a word that `BranchName` takes. It may hold a colon, which git
/// refuses in a branch, to show that a colon in a value ends no key.
fn drawn_branch() -> impl Strategy<Value = String> {
    "[a-z0-9#:][a-z0-9:/._-]{0,8}"
}

/// Draws a title, which may hold colons and has no whitespace at its ends.
fn drawn_title() -> impl Strategy<Value = String> {
    "[!-~]([ -~]{0,16}[!-~])?"
}

/// Draws the blank lines that stand before a line. They may hold spaces.
fn drawn_blank_lines() -> impl Strategy<Value = Vec<String>> {
    proptest::collection::vec("[ \t]{0,2}", 0..=2)
}

/// Draws a line that ends the header, which is any line with `#` at its
/// start.
fn drawn_heading() -> impl Strategy<Value = String> {
    "#{1,3} [A-Z][a-z]{0,8}|#[ -~]{0,8}"
}

/// Draws the end of a line.
fn drawn_line_end() -> impl Strategy<Value = &'static str> {
    proptest::sample::select(&["\n", "\r\n"])
}

/// Joins `lines` into a text in which each line has the end `line_end`.
fn text_of(lines: &[String], line_end: &str) -> String {
    lines.iter().flat_map(|l| [l.as_str(), line_end]).collect()
}

// A good header

/// Draws the plan below the header: nothing, or a heading and lines that may
/// have the form of a header's line.
fn drawn_body() -> impl Strategy<Value = Vec<String>> {
    let line = prop_oneof![
        Just("Base: other".to_owned()),
        Just("Reviewer: someone".to_owned()),
        "[ -~]{0,12}",
    ];
    let with_heading = (drawn_heading(), proptest::collection::vec(line, 0..=3)).prop_map(
        |(heading, mut lines)| {
            lines.insert(0, heading);
            lines
        },
    );
    prop_oneof![1 => Just(Vec::new()), 4 => with_heading]
}

proptest! {
    #[test]
    fn a_header_reads_as_it_was_written(
        (branch, base, title) in (drawn_branch(), drawn_branch(), drawn_title()),
        order in Just([0, 1, 2]).prop_shuffle(),
        around in proptest::array::uniform3(("[ \t]{0,2}", "[ \t]{0,2}")),
        blank_lines in proptest::array::uniform4(drawn_blank_lines()),
        line_end in drawn_line_end(),
        body in drawn_body(),
    ) {
        let values = [&branch, &base, &title];
        let mut lines = Vec::new();
        // `around` has the whitespace before and after the value of each line.
        // The fourth entry of `blank_lines` stands below the last line.
        for ((field, (before, after)), blank) in order.into_iter().zip(&around).zip(&blank_lines) {
            lines.extend_from_slice(blank);
            lines.push(format!("{}:{before}{}{after}", KEYS[field], values[field]));
        }
        lines.extend_from_slice(&blank_lines[3]);
        lines.extend(body);

        let expected = PlanHeader {
            branch: BranchName::parse(&branch).expect("a drawn branch is a branch"),
            base: BranchName::parse(&base).expect("a drawn base is a branch"),
            pr_title: FreeText::parse(&title).expect("a drawn title is a text"),
        };
        prop_assert_eq!(parse_plan_header(&text_of(&lines, line_end)), Ok(expected));
    }
}

// The errors

/// One line of a header that may have mistakes.
#[derive(Clone, Debug)]
enum DrawnLine {
    Good { key: &'static str, value: String },
    Wrong { key: &'static str, value: String },
    Unknown { key: String, value: String },
    Malformed(String),
}

impl DrawnLine {
    fn text(&self) -> String {
        match self {
            Self::Good { key, value } | Self::Wrong { key, value } => format!("{key}: {value}"),
            Self::Unknown { key, value } => format!("{key}:{value}"),
            Self::Malformed(text) => text.clone(),
        }
    }

    /// Returns the key of the header that the line has, if it has one.
    fn key(&self) -> Option<&'static str> {
        match self {
            Self::Good { key, .. } | Self::Wrong { key, .. } => Some(key),
            Self::Unknown { .. } | Self::Malformed(_) => None,
        }
    }

    /// Returns the error of the line on its own, where it stands at `line`.
    /// The error of a wrong title has an empty `expected`, because what a
    /// title takes is wording, which the test does not compare.
    fn error_at(&self, line: usize) -> Option<ParseError> {
        match self {
            Self::Good { .. } => None,
            Self::Wrong { key, value } => Some(ParseError::WrongValue {
                key: (*key).to_owned(),
                line,
                found: value.clone(),
                expected: if *key == "PR title" {
                    String::new()
                } else {
                    describe_expected_value(BASE_BRANCH.untyped_key())
                },
            }),
            Self::Unknown { key, .. } => Some(ParseError::UnknownKey {
                key: key.clone(),
                line,
                known_keys: KEYS.map(str::to_owned).to_vec(),
            }),
            Self::Malformed(text) => Some(ParseError::MalformedLine {
                line,
                text: text.clone(),
            }),
        }
    }
}

/// Draws a line of `key` with a value that the key takes.
fn drawn_good_line(key: &'static str) -> impl Strategy<Value = DrawnLine> {
    let value = if key == "PR title" {
        drawn_title().boxed()
    } else {
        drawn_branch().boxed()
    };
    value.prop_map(move |value| DrawnLine::Good { key, value })
}

/// Draws a line of `key` with a value that the key does not take. A title is
/// wrong only where it is empty. A branch is also wrong with two words or
/// with `-` in front. The escape and the bell are control characters, which
/// the text of an error must not print as they are.
fn drawn_wrong_line(key: &'static str) -> impl Strategy<Value = DrawnLine> {
    let value = if key == "PR title" {
        Just(String::new()).boxed()
    } else {
        "|[a-z]{1,4}[ \t][a-z\u{1b}\u{7}]{1,4}|-[a-z\u{1b}]{0,4}".boxed()
    };
    value.prop_map(move |value| DrawnLine::Wrong { key, value })
}

/// Draws a line of a key that the header does not have, such as a misspelled
/// one.
fn drawn_unknown_line() -> impl Strategy<Value = DrawnLine> {
    let near_miss =
        proptest::sample::select(&["branch", "Branch ", " Base", "Bases", "PR Title", "Ticket"]);
    let key = prop_oneof![
        near_miss.prop_map(str::to_owned),
        "[A-Za-z][A-Za-z \u{1b}]{0,8}"
            .prop_filter("the header has the key", |k| !KEYS.contains(&k.as_str())),
    ];
    (key, "[ -~]{0,8}").prop_map(|(key, value)| DrawnLine::Unknown { key, value })
}

/// Draws a line without a colon, or with nothing but blanks in front of it. A
/// `#` after a blank starts no heading.
fn drawn_malformed_line() -> impl Strategy<Value = DrawnLine> {
    "[a-z][a-z \u{1b}]{0,12}|[ \t]{1,2}# [a-z]{0,8}|[ \t]{0,2}:[ -~]{0,8}"
        .prop_map(DrawnLine::Malformed)
}

/// Draws the lines of a header that may have mistakes, each with the blank
/// lines before it. Each key has a good line, a wrong one or none. Further
/// lines come on top, among them second lines of a key, and all are in any
/// order.
fn drawn_header_lines() -> impl Strategy<Value = Vec<(Vec<String>, DrawnLine)>> {
    let line_of_key = |key| {
        // Half of the lines are good, so that many headers have only one or
        // two mistakes.
        prop_oneof![
            4 => drawn_good_line(key).prop_map(Some),
            2 => drawn_wrong_line(key).prop_map(Some),
            2 => Just(None),
        ]
    };
    let further_line = prop_oneof![
        drawn_unknown_line(),
        drawn_malformed_line(),
        proptest::sample::select(&KEYS)
            .prop_flat_map(|key| prop_oneof![drawn_good_line(key), drawn_wrong_line(key)]),
    ];
    (
        KEYS.map(line_of_key),
        proptest::collection::vec(further_line, 0..=3),
    )
        .prop_map(|(of_keys, further)| {
            of_keys
                .into_iter()
                .flatten()
                .chain(further)
                .collect::<Vec<_>>()
        })
        .prop_shuffle()
        .prop_flat_map(|lines| {
            lines
                .into_iter()
                .map(|l| (drawn_blank_lines(), Just(l)))
                .collect::<Vec<_>>()
        })
}

/// Returns `e` with an empty `expected`, unless `expected` is the description
/// of the setting `BASE_BRANCH`. `DrawnLine::error_at` has that description
/// for a wrong branch and an empty text for a wrong title. So a title that
/// gets the description of a branch keeps it here, and the comparison fails.
fn without_title_wording(e: ParseError) -> ParseError {
    match e {
        ParseError::WrongValue {
            key,
            line,
            found,
            expected,
        } if expected != describe_expected_value(BASE_BRANCH.untyped_key()) => {
            ParseError::WrongValue {
                key,
                line,
                found,
                expected: String::new(),
            }
        }
        other => other,
    }
}

/// Returns what the text of `e` has to name for the session to find the
/// mistake: the line, and the key or the text that is there.
fn place_of(e: &ParseError) -> (usize, &str) {
    match e {
        ParseError::MalformedLine { line, text } => (*line, text),
        ParseError::UnknownKey { key, line, .. }
        | ParseError::DuplicateKey { key, line }
        | ParseError::WrongValue { key, line, .. }
        | ParseError::MissingKey { key, line } => (*line, key),
        other => panic!("a header has no such error: {other:?}"),
    }
}

proptest! {
    #[test]
    fn every_error_of_a_header_is_reported(
        drawn in drawn_header_lines(),
        blank_lines_at_end in drawn_blank_lines(),
        heading in proptest::option::of(drawn_heading()),
        line_end in drawn_line_end(),
    ) {
        // We write the drawn lines and note the errors of each as it goes in.
        //
        // 1. We write each line and note its errors. A second line of a key
        //    can have two: that the key is there twice, and then that its
        //    value is wrong.
        // 2. We end the header and note an error for each key without a line.
        //    It stands at the line below the header, which is the heading or,
        //    without one, the line after the last.
        // 3. We read the text and check that the text of each error is one
        //    that a session can use: it names the place and holds no control
        //    character. Then we compare the errors with those that we noted.

        // 1. write the lines
        let mut lines = Vec::new();
        let mut keys = Vec::new();
        let mut expected = Vec::new();
        for (blank_lines, l) in drawn {
            lines.extend(blank_lines);
            lines.push(l.text());
            let line = lines.len();
            if let Some(key) = l.key() {
                if keys.contains(&key) {
                    expected.push(ParseError::DuplicateKey { key: key.to_owned(), line });
                }
                keys.push(key);
            }
            expected.extend(l.error_at(line));
        }

        // 2. end the header
        lines.extend(blank_lines_at_end);
        let line = lines.len() + 1;
        for key in KEYS.into_iter().filter(|k| !keys.contains(k)) {
            expected.push(ParseError::MissingKey { key: key.to_owned(), line });
        }
        lines.extend(heading);

        // 3. read the text
        // A draw without a mistake reads, and then no error is expected.
        let errors = parse_plan_header(&text_of(&lines, line_end)).err().unwrap_or_default();
        for e in &errors {
            let shown = e.to_string();
            prop_assert!(!shown.contains(char::is_control), "{:?}", shown);
            let (line, name) = place_of(e);
            let name = escape_control_characters(name);
            prop_assert!(shown.contains(&name), "{:?}", shown);
            // The name can hold the digits of the line too, so the number is
            // looked for in the rest of the text.
            let rest = shown.replace(&name, "");
            prop_assert!(rest.contains(&line.to_string()), "{:?}", shown);
        }
        let errors: Vec<_> = errors.into_iter().map(without_title_wording).collect();
        prop_assert_eq!(errors, expected);
    }
}
