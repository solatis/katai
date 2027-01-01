//! The test of what the header of a plan may hold. It is a property over
//! drawn texts, which runs hundreds of cases, so it is a unit test of
//! `parse_plan_header`. The tests of `setting_sources` read a plan from a file.

use proptest::prelude::*;
use proptest::sample::Index;

use super::*;
use crate::programs::escape_control_characters;
use crate::settings::tests::join_lines;
use crate::slug::drawn_slug;

/// The keys of the header. Every plan depends on them, so the test writes them
/// out and does not take them from the program.
const KEYS: [&str; 4] = ["Branch", "Base", "Needs", "PR title"];

/// Draws a word that `BranchName` takes. It may hold a colon, which git
/// refuses in a branch, to show that a colon in a value ends no key.
fn drawn_branch() -> impl Strategy<Value = String> {
    "[a-z0-9#:][a-z0-9:/._-]{0,8}"
}

/// Draws the slugs of one to three needed work items. The slugs differ, and none of them is
/// `none`.
fn drawn_needs() -> impl Strategy<Value = Vec<Slug>> {
    let slug = drawn_slug().prop_filter("the word for no needs", |s| s.as_str() != "none");
    proptest::collection::btree_set(slug, 1..=3)
        .prop_map(Vec::from_iter)
        .prop_shuffle()
}

/// Writes `needs` as the value of `Needs:`, with `separator` between the slugs.
fn needs_value(needs: &[Slug], separator: &str) -> String {
    if needs.is_empty() {
        return "none".to_owned();
    }
    let slugs: Vec<_> = needs.iter().map(Slug::as_str).collect();
    slugs.join(separator)
}

/// Draws a value that `Needs:` refuses. It is the empty value, or a good one with one wrong
/// part more. That part is no slug, is `none`, or repeats a slug of the good value, which a
/// drawn `None` stands for.
fn drawn_wrong_needs() -> impl Strategy<Value = String> {
    let wrong_part = prop_oneof![
        Just(String::new()),
        Just("none".to_owned()),
        "[a-z]{1,4}[ \u{1b}][a-z]{1,4}|[A-Z_.][a-z]{0,4}",
    ];
    let with_wrong_part = (
        drawn_needs(),
        proptest::option::of(wrong_part),
        any::<Index>(),
    )
        .prop_map(|(needs, wrong_part, place)| {
            let mut parts: Vec<String> = needs.into_iter().map(String::from).collect();
            let wrong_part = wrong_part.unwrap_or_else(|| parts[0].clone());
            parts.insert(place.index(parts.len() + 1), wrong_part);
            parts.join(",")
        });
    prop_oneof![1 => Just(String::new()), 4 => with_wrong_part]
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

fn drawn_line_end() -> impl Strategy<Value = &'static str> {
    proptest::sample::select(&["\n", "\r\n"])
}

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

/// Draws a line with a mistake and the errors that it gives, a `DuplicateKey`
/// first. Each error has the line 0 until the header is written.
fn drawn_mistake() -> impl Strategy<Value = (String, Vec<ParseError>)> {
    let duplicate = |key: &str| ParseError::DuplicateKey {
        key: key.to_owned(),
        line: 0,
    };
    let branch_key = proptest::sample::select(&["Branch", "Base"]);
    let good_value = prop_oneof![
        2 => (branch_key.clone(), drawn_branch()),
        1 => (Just("Needs"), drawn_needs().prop_map(|n| needs_value(&n, ","))),
        1 => (Just("PR title"), drawn_title()),
    ];
    let second =
        good_value.prop_map(move |(key, value)| (format!("{key}: {value}"), vec![duplicate(key)]));

    // A title is wrong only where it is empty. A branch is also wrong with two
    // words or with `-` in front. The escape and the bell are control
    // characters, which the text of an error must not print as they are.
    let wrong_branch = "|[a-z]{1,4}[ \t][a-z\u{1b}\u{7}]{1,4}|-[a-z\u{1b}]{0,4}";
    let invalid_value = prop_oneof![
        2 => (branch_key, wrong_branch),
        1 => (Just("Needs"), drawn_wrong_needs()),
        1 =>(Just("PR title"), Just(String::new())),
    ];
    let wrong = (invalid_value, any::<bool>()).prop_map(move |((key, found), is_second)| {
        let text = format!("{key}: {found}");
        let expected = match key {
            "Needs" => describe_expected_field(PlanHeaderField::Needs),
            "PR title" => describe_expected_field(PlanHeaderField::PrTitle),
            _ => describe_expected_value(BASE_BRANCH.untyped_key()),
        };
        let mut errors = Vec::from_iter(is_second.then(|| duplicate(key)));
        errors.push(ParseError::InvalidValue {
            key: key.to_owned(),
            line: 0,
            found,
            expected,
        });
        (text, errors)
    });

    let near_miss =
        proptest::sample::select(&["branch", "Branch ", " Base", "Bases", "PR Title", "Ticket"]);
    let unknown_key = prop_oneof![
        near_miss.prop_map(str::to_owned),
        "[A-Za-z][A-Za-z \u{1b}]{0,8}"
            .prop_filter("the header has the key", |k| !KEYS.contains(&k.as_str())),
    ];
    let unknown = (unknown_key, "[ -~]{0,8}").prop_map(|(key, value)| {
        let text = format!("{key}:{value}");
        let error = ParseError::UnknownKey {
            key,
            line: 0,
            known_keys: KEYS.map(str::to_owned).to_vec(),
        };
        (text, vec![error])
    });

    // A malformed line has no colon, or nothing but blanks in front of it. A
    // `#` after a blank starts no heading.
    let malformed = "[a-z][a-z \u{1b}]{0,12}|[ \t]{1,2}# [a-z]{0,8}|[ \t]{0,2}:[ -~]{0,8}"
        .prop_map(|text| {
            let line = text.clone();
            (line, vec![ParseError::MalformedLine { line: 0, text }])
        });

    prop_oneof![1 => second, 2 => wrong, 1 => unknown, 1 => malformed]
}

/// Returns what the text of `e` has to name for the session to find the
/// mistake: the line, and the key or the text that is there.
fn place_of(e: &mut ParseError) -> (&mut usize, &str) {
    match e {
        ParseError::MalformedLine { line, text } => (line, text),
        ParseError::UnknownKey { key, line, .. }
        | ParseError::DuplicateKey { key, line }
        | ParseError::InvalidValue { key, line, .. }
        | ParseError::MissingKey { key, line } => (line, key),
        other => panic!("a header has no such error: {other:?}"),
    }
}

proptest! {
    #[test]
    fn a_header_reads_as_it_was_written_and_every_mistake_made_in_it_is_reported(
        (branch, base, title) in (drawn_branch(), drawn_branch(), drawn_title()),
        needs in prop_oneof![Just(Vec::new()), drawn_needs()],
        separator in "[ \t]{0,2},[ \t]{0,2}",
        order in Just([0, 1, 2, 3]).prop_shuffle(),
        around in proptest::array::uniform4(prop_oneof![
            Just((" ".to_owned(), String::new())),
            ("[ \t]{0,2}", "[ \t]{0,2}"),
        ]),
        mistakes in proptest::collection::vec((drawn_mistake(), any::<Index>()), 0..=6),
        missing in prop_oneof![
            2 => Just(Vec::new()),
            1 => proptest::sample::subsequence(KEYS.to_vec(), 1..=4),
        ],
        blank_lines in proptest::array::uniform11(drawn_blank_lines()),
        line_end in drawn_line_end(),
        body in drawn_body(),
    ) {
        // The test reads a good header, and then the same header with the
        // drawn mistakes in it and without the lines of the missing keys.

        let values = [&branch, &base, &needs_value(&needs, &separator), &title];
        // `around` has the whitespace before and after the value of each line.
        // Half of the lines have the usual form, one space before the value
        // and nothing after it.
        let good_lines: Vec<_> = order
            .into_iter()
            .zip(&around)
            .map(|(i, (before, after))| format!("{}:{before}{}{after}", KEYS[i], values[i]))
            .collect();
        let mut good = Vec::new();
        for (line, blank) in good_lines.iter().zip(&blank_lines) {
            good.extend_from_slice(blank);
            good.push(line.clone());
        }
        // The last entry of `blank_lines` stands below the last line.
        good.extend_from_slice(&blank_lines[10]);
        good.extend_from_slice(&body);
        let header = PlanHeader {
            branch: BranchName::parse(&branch).expect("a drawn branch is a branch"),
            base_branch: BranchName::parse(&base).expect("a drawn base is a branch"),
            needs,
            pr_title: FreeText::parse(&title).expect("a drawn title is a text"),
        };
        // The good header gives the drawn values, whatever whitespace stands
        // around a value and whatever blank lines stand around a line.
        prop_assert_eq!(parse_plan_header(&join_lines(&good, line_end)), Ok(header));

        // Each drawn mistake goes into the good header. `lines` keeps each
        // line of the header beside the errors that it gives. A good line
        // gives none.
        let mut lines: Vec<_> = good_lines.into_iter().map(|line| (line, Vec::new())).collect();
        let has_key = |line: &str, key: &str| line.split(':').next() == Some(key);
        for ((text, mut errors), place) in mistakes {
            let (_, key) = place_of(&mut errors[0]);
            let first = lines.iter().position(|(line, _)| has_key(line, key));
            // A wrong line takes the place of the first line of its key, a
            // second line goes anywhere below that one, and any other line
            // goes anywhere.
            let above = match (&errors[0], first) {
                (ParseError::InvalidValue { .. }, Some(first)) => {
                    lines[first] = (text, errors);
                    continue;
                }
                (ParseError::DuplicateKey { .. }, Some(first)) => first + 1,
                _ => 0,
            };
            lines.insert(above + place.index(lines.len() + 1 - above), (text, errors));
        }

        // Every line of the missing keys is taken out.
        lines.retain(|(line, _)| !missing.iter().any(|key| has_key(line, key)));

        // The lines are written, and each error gets its line.
        let mut texts = Vec::new();
        let mut expected = Vec::new();
        for ((text, errors), blank) in lines.into_iter().zip(&blank_lines) {
            texts.extend_from_slice(blank);
            texts.push(text);
            for mut e in errors {
                *place_of(&mut e).0 = texts.len();
                expected.push(e);
            }
        }
        texts.extend_from_slice(&blank_lines[10]);
        // A missing key is reported last, at the line below the header, which
        // is the heading or, without one, the line after the last.
        let line = texts.len() + 1;
        expected.extend(missing.iter().map(|&k| ParseError::MissingKey { key: k.to_owned(), line }));
        texts.extend(body);

        // A draw without a mistake reads, and then no error is expected.
        let errors = parse_plan_header(&join_lines(&texts, line_end)).err().unwrap_or_default();
        prop_assert_eq!(&errors, &expected);
        // Each error names its place and prints no control character.
        for mut e in errors {
            let shown = e.to_string();
            prop_assert!(!shown.contains(char::is_control), "{:?}", shown);
            let (line, name) = place_of(&mut e);
            let name = escape_control_characters(name);
            prop_assert!(shown.contains(&name), "{:?}", shown);
            // The name can hold the digits of the line too, so the number is
            // looked for in the rest of the text.
            let rest = shown.replace(&name, "");
            prop_assert!(rest.contains(&line.to_string()), "{:?}", shown);
        }
        // A wrong title is not said to need a branch.
        prop_assert_ne!(
            describe_expected_field(PlanHeaderField::PrTitle),
            describe_expected_value(BASE_BRANCH.untyped_key())
        );
    }
}
