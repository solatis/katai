//! The tests of the sources of the settings. What the settings file of a
//! repository may hold is a property over drawn texts, which touches no disk.

use proptest::prelude::*;
use proptest::sample::{Index, select};

use super::*;
use crate::stage_settings::tests::{DOCUMENTED, DocumentedSetting};

// Drawn files

/// Returns the documented settings that a repository may give, or those that
/// it may not give.
fn documented(for_repository: bool) -> Vec<&'static DocumentedSetting> {
    DOCUMENTED
        .iter()
        .filter(|d| d.scopes.contains(&SettingScope::Repository) == for_repository)
        .collect()
}

/// Returns the setting of the program with the name `name`.
fn setting_named(name: &str) -> &'static UntypedKey<SettingDefinition> {
    let found = ALL_SETTINGS.iter().find(|s| s.name == name);
    found.expect("a documented setting is one of the program")
}

/// Spells `text` as a YAML value in double quotes.
fn in_double_quotes(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

/// Returns the ways to spell `text`, a text that a setting takes, on one line
/// of a file.
fn spellings_of(text: &str) -> Vec<String> {
    let double = in_double_quotes(text);
    if text.contains('\n') {
        vec![double]
    } else {
        vec![text.to_owned(), format!("'{text}'"), double]
    }
}

/// What a drawn file holds for one setting.
#[derive(Clone, Debug)]
enum DrawnKey {
    /// The file has no line for the setting.
    Absent,
    /// The file has the key with no value, as `base_branch:`.
    Bare,
    /// The file writes the value `text` as `spelled`.
    Named { text: &'static str, spelled: String },
}

fn drawn_key(d: &'static DocumentedSetting) -> impl Strategy<Value = (&'static str, DrawnKey)> {
    let named = select(d.texts).prop_flat_map(|text| {
        select(spellings_of(text)).prop_map(move |spelled| DrawnKey::Named { text, spelled })
    });
    let key = prop_oneof![
        1 => Just(DrawnKey::Absent),
        1 => Just(DrawnKey::Bare),
        3 => named,
    ];
    (Just(d.name), key)
}

/// Draws what a file holds for each setting that a repository may give, in any
/// order.
fn drawn_repository_file() -> impl Strategy<Value = Vec<(&'static str, DrawnKey)>> {
    documented(true)
        .into_iter()
        .map(drawn_key)
        .collect::<Vec<_>>()
        .prop_shuffle()
}

/// Writes the line of the key `name`, with a comment beside it.
fn line_of_key(name: &str, spelled: &str) -> String {
    format!("{name}: {spelled} # beside {name}")
}

/// Writes the lines of a file that holds `keys`, with a comment at its top.
fn lines_of(keys: &[(&'static str, DrawnKey)]) -> Vec<String> {
    let lines = keys.iter().filter_map(|(name, key)| match key {
        DrawnKey::Absent => None,
        DrawnKey::Bare => Some(line_of_key(name, "")),
        DrawnKey::Named { spelled, .. } => Some(line_of_key(name, spelled)),
    });
    std::iter::once("# the settings".to_owned())
        .chain(lines)
        .collect()
}

/// Joins `lines` into the text of a file.
fn text_of_lines(lines: &[String]) -> String {
    lines.iter().flat_map(|l| [l.as_str(), "\n"]).collect()
}

proptest! {
    #[test]
    fn a_repositorys_settings_read_as_the_file_names_them(file in drawn_repository_file()) {
        let mut expected = LayeredSettings::default();
        for (name, key) in &file {
            if let DrawnKey::Named { text, .. } = key {
                expected
                    .parse_and_insert(SettingScope::Repository, setting_named(name), text)
                    .expect("a documented text is a value of its setting");
            }
        }

        let read = parse_repository_settings(&text_of_lines(&lines_of(&file)));
        // The values have no `==`, because their types are not known. The
        // debug text shows each value with its name and scope, and nothing for
        // a setting that is missing.
        prop_assert_eq!(format!("{read:?}"), format!("{:?}", Ok::<_, ParseError>(expected)));
    }
}

// Wrong lines

/// One line that a repository's file must not have.
#[derive(Clone, Debug)]
enum WrongLine {
    /// The value of the setting `name` is none of its type.
    Value { name: &'static str, spelled: String },
    /// No repository may give the key.
    Key(String),
}

/// Draws a wrong line. A list and a mapping are no value of any setting. A
/// model is a setting that only the user gives.
fn drawn_wrong_line() -> impl Strategy<Value = WrongLine> {
    let value = select(documented(true)).prop_flat_map(|d| {
        prop_oneof![
            2 => d.wrong_text.prop_map(|text| in_double_quotes(&text)),
            1 => Just("[a, b]".to_owned()),
            1 => Just("{a: b}".to_owned()),
        ]
        .prop_map(|spelled| WrongLine::Value {
            name: d.name,
            spelled,
        })
    });
    let key = prop_oneof![
        select(documented(false)).prop_map(|d| d.name.to_owned()),
        "[a-z]{1,8}".prop_filter("the key is a setting", |k| {
            DOCUMENTED.iter().all(|d| d.name != k)
        }),
    ];
    prop_oneof![value, key.prop_map(WrongLine::Key)]
}

proptest! {
    #[test]
    fn a_wrong_line_of_a_repositorys_file_is_refused(
        mut file in drawn_repository_file(),
        wrong in drawn_wrong_line(),
        at in any::<Index>(),
    ) {
        // A second line of the setting would be refused for being there twice.
        if let WrongLine::Value { name, .. } = &wrong {
            file.retain(|(n, _)| n != name);
        }
        let mut lines = lines_of(&file);
        let position = at.index(lines.len() + 1);
        let line = position + 1;
        let (wrong_line, expected) = match wrong {
            WrongLine::Value { name, spelled } => (
                line_of_key(name, &spelled),
                ParseError::WrongValue {
                    key: name.to_owned(),
                    line,
                    found: spelled,
                    expected: describe_expected_value(setting_named(name)),
                },
            ),
            WrongLine::Key(key) => (
                line_of_key(&key, "x"),
                ParseError::UnknownKey {
                    key,
                    line,
                    known_keys: documented(true).iter().map(|d| d.name.to_owned()).collect(),
                },
            ),
        };
        lines.insert(position, wrong_line);

        let error = parse_repository_settings(&text_of_lines(&lines)).err();
        prop_assert_eq!(error, Some(expected));
    }
}
