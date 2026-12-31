//! The tests of the edits of an agent's settings file. They run on the settings
//! that katai needs in each agent and on drawn texts, because a file per drawn
//! text would be slow.

use proptest::option;
use proptest::prelude::*;
use proptest::sample::select;

use super::*;
use crate::adapter::CodingAgent;
use crate::event::tests::resolved_path_of;
use crate::word_enum::WordEnum;

// Drawn files
//
// A drawn file has the owner's keys, entries and comments around the place of
// one setting. Each of them has a number of its own, so the test finds each in
// the text and sees their order.

/// Something that makes a settings file unreadable.
#[derive(Clone, Copy, Debug)]
enum Damage {
    /// A text stands in place of the list or the switch.
    ValueIsText,
    /// A number stands in place of the section.
    SectionIsNumber,
    /// The last bracket is missing.
    BracketMissing,
    /// A comment in JSON.
    CommentInJson,
}

/// How a TOML file spells the section of the setting.
#[derive(Clone, Copy, Debug)]
enum SectionForm {
    Header,
    Dotted,
    Inline,
}

/// What the section of the setting holds in a drawn file.
#[derive(Clone, Debug)]
struct DrawnSection {
    form: SectionForm,
    has_other_key: bool,
    /// The number of the owner's entries in the list, and whether each has a line
    /// of its own. For a switch the two choose the form of a switch that is off.
    /// `None` where the list or the switch is missing.
    value: Option<(usize, bool)>,
}

/// A drawn settings file.
#[derive(Clone, Debug)]
struct DrawnFile {
    keys_before: usize,
    section: Option<DrawnSection>,
    keys_after: usize,
    newline: &'static str,
}

fn a_drawn_file() -> impl Strategy<Value = DrawnFile> {
    let section = (
        select(&[
            SectionForm::Header,
            SectionForm::Dotted,
            SectionForm::Inline,
        ]),
        any::<bool>(),
        option::of((1..4_usize, any::<bool>())),
    )
        .prop_map(|(form, has_other_key, value)| DrawnSection {
            form,
            // A section without a key is one that katai would take away.
            has_other_key: has_other_key || value.is_none(),
            value,
        });
    (
        0..3_usize,
        option::of(section),
        0..3_usize,
        select(&["\n", "\r\n"]),
    )
        .prop_map(|(keys_before, section, keys_after, newline)| DrawnFile {
            keys_before,
            section,
            keys_after,
            newline,
        })
}

/// A setting that katai needs in one of the agents and that a file can miss.
fn a_required_setting() -> impl Strategy<Value = RequiredAgentSetting> {
    let data_folder = resolved_path_of("/data/katai");
    let git_folder = resolved_path_of("/store/feed/.git");
    let settings: Vec<_> = CodingAgent::ALL
        .iter()
        .flat_map(|a| a.required_settings(&data_folder, Some(&git_folder)))
        .collect();
    select(settings)
}

/// The text of a drawn file, with the parts of the owner's in their order.
#[derive(Debug, Default)]
struct DrawnText {
    text: String,
    parts: Vec<String>,
}

impl DrawnText {
    /// Returns a new part of the owner's, which starts with `kind`.
    fn part(&mut self, kind: &str) -> String {
        let p = format!("{kind}{}", self.parts.len());
        self.parts.push(p.clone());
        p
    }
}

fn render_json(f: &DrawnFile, section: &str, list: &str, damage: Option<Damage>) -> DrawnText {
    let mut t = DrawnText::default();
    let mut members = Vec::new();
    for _ in 0..f.keys_before {
        members.push(format!("  \"{}\": {{ \"a\": [1, 2] }}", t.part("before-")));
    }
    if let Some(s) = &f.section {
        let mut inner = Vec::new();
        if s.has_other_key {
            inner.push(format!("    \"{}\": true", t.part("other-")));
        }
        if let Some((count, has_lines)) = s.value {
            let entries: Vec<_> = (0..count)
                .map(|_| format!("\"{}\"", t.part("/owner/")))
                .collect();
            let value = match (damage, has_lines) {
                (Some(Damage::ValueIsText), _) => "\"text\"".to_owned(),
                (_, true) => format!("[\n      {}\n    ]", entries.join(",\n      ")),
                (_, false) => format!("[{}]", entries.join(", ")),
            };
            inner.push(format!("    \"{list}\": {value}"));
        }
        members.push(match damage {
            Some(Damage::SectionIsNumber) => format!("  \"{section}\": 1"),
            _ => format!("  \"{section}\": {{\n{}\n  }}", inner.join(",\n")),
        });
    }
    for _ in 0..f.keys_after {
        members.push(format!("  \"{}\": null", t.part("after-")));
    }
    let start = match damage {
        Some(Damage::CommentInJson) => "// a comment\n",
        _ => "",
    };
    let end = match damage {
        Some(Damage::BracketMissing) => "",
        _ => "}\n",
    };
    if !members.is_empty() {
        t.text = format!("{start}{{\n{}\n{end}", members.join(",\n"));
    }
    t.text = t.text.replace('\n', f.newline);
    t
}

/// The values of a switch that is off.
const SWITCHES_THAT_ARE_OFF: [&str; 3] = [
    "false",
    "{ enabled = false }",
    "{ enabled = false, max = 3 }",
];

fn render_toml(f: &DrawnFile, s: &AgentSetting, damage: Option<Damage>) -> DrawnText {
    let (section, key, is_list) = match s {
        AgentSetting::TomlListEntry { section, list, .. } => (section, list, true),
        AgentSetting::TomlSwitch { section, key, .. } => (section, key, false),
        AgentSetting::JsonListEntry { .. } => unreachable!("the caller passes a setting in TOML"),
    };
    let mut t = DrawnText::default();
    // A key at the top of a file stands before the first header.
    let mut top = Vec::new();
    let mut tables = Vec::new();
    for _ in 0..f.keys_before {
        top.push(t.part("# note-"));
        top.push(format!("{} = 1", t.part("before-")));
    }
    if let Some(drawn) = &f.section {
        let header = match drawn.form {
            SectionForm::Header => format!("[{section}] {}", t.part("# note-")),
            SectionForm::Dotted | SectionForm::Inline => String::new(),
        };
        let mut lines = Vec::new();
        if drawn.has_other_key {
            lines.push(format!("{} = true", t.part("other-")));
        }
        if let Some((count, has_lines)) = drawn.value {
            let value = match (damage, drawn.form) {
                (Some(Damage::ValueIsText), _) => "\"text\"".to_owned(),
                _ if !is_list => SWITCHES_THAT_ARE_OFF[count - 1].to_owned(),
                // An inline table with a line break inside is no TOML 1.0.
                (_, SectionForm::Header | SectionForm::Dotted) if has_lines => {
                    let entries: Vec<_> = (0..count)
                        .map(|_| format!("  \"{}\", {}", t.part("/owner/"), t.part("# note-")))
                        .collect();
                    format!("[\n{}\n]", entries.join("\n"))
                }
                _ => {
                    let entries: Vec<_> = (0..count)
                        .map(|_| format!("\"{}\"", t.part("/owner/")))
                        .collect();
                    format!("[{}]", entries.join(", "))
                }
            };
            lines.push(format!("{key} = {value}"));
        }
        match (damage, drawn.form) {
            (Some(Damage::SectionIsNumber), _) => top.push(format!("{section} = 1")),
            (_, SectionForm::Header) => {
                tables.push(format!("\n{header}"));
                tables.extend(lines);
            }
            (_, SectionForm::Dotted) => {
                top.extend(lines.iter().map(|l| format!("{section}.{l}")));
            }
            (_, SectionForm::Inline) => {
                top.push(format!("{section} = {{ {} }}", lines.join(", ")));
            }
        }
    }
    for _ in 0..f.keys_after {
        tables.push(format!("\n{}", t.part("# note-")));
        tables.push(format!("[{}]\na = 1", t.part("after-")));
    }
    if matches!(damage, Some(Damage::BracketMissing)) {
        tables.push("[last".to_owned());
    }
    top.extend(tables);
    t.text = top.iter().map(|l| l.clone() + "\n").collect();
    t
}

fn render(f: &DrawnFile, s: &AgentSetting, damage: Option<Damage>) -> DrawnText {
    match s {
        AgentSetting::JsonListEntry { section, list, .. } => render_json(f, section, list, damage),
        _ => render_toml(f, s, damage),
    }
}

/// Says whether the text of a settings file holds the setting `s`, without the
/// lookups of the module.
fn stands_in(text: &str, s: &AgentSetting) -> bool {
    match s {
        AgentSetting::JsonListEntry {
            section,
            list,
            entry,
        } => {
            let v: serde_json::Value = serde_json::from_str(text).unwrap();
            let entries = v[section][list].as_array().unwrap();
            entries.iter().any(|e| e == entry)
        }
        AgentSetting::TomlListEntry {
            section,
            list,
            entry,
        } => {
            let d: DocumentMut = text.parse().unwrap();
            let entries = d[section][list].as_array().unwrap();
            entries.iter().any(|e| e.as_str() == Some(entry))
        }
        AgentSetting::TomlSwitch { section, key, .. } => {
            let d: DocumentMut = text.parse().unwrap();
            let switch = &d[section][key];
            let is_on = switch.as_bool();
            is_on.unwrap_or_else(|| switch["enabled"].as_bool().unwrap())
        }
    }
}

/// Says whether `parts` stand in `text` in their order.
fn stand_in_order(text: &str, parts: &[String]) -> bool {
    let mut rest = text;
    parts.iter().all(|p| {
        rest.split_once(p.as_str()).is_some_and(|(_, after)| {
            rest = after;
            true
        })
    })
}

proptest! {
    #[test]
    fn a_setting_that_is_added_and_reverted_leaves_the_text_as_it_was(
        f in a_drawn_file(),
        r in a_required_setting(),
    ) {
        let drawn = render(&f, &r.setting, None);
        prop_assert!(stand_in_order(&drawn.text, &drawn.parts), "{}", drawn.text);
        let Some((new_text, written)) = add_setting(&drawn.text, &r).unwrap() else {
            // Only a switch that is on by default is there already.
            let is_on_by_default =
                matches!(r.setting, AgentSetting::TomlSwitch { default: true, .. });
            prop_assert!(is_on_by_default, "{}", drawn.text);
            prop_assert!(f.section.is_none_or(|s| s.value.is_none()), "{}", drawn.text);
            return Ok(());
        };
        prop_assert!(stands_in(&new_text, &r.setting), "{new_text}");
        prop_assert!(stand_in_order(&new_text, &drawn.parts), "{new_text}");
        prop_assert_eq!(add_setting(&new_text, &r).unwrap(), None);
        prop_assert_eq!(revert_setting(&new_text, &written).unwrap(), Some(drawn.text));
    }

    #[test]
    fn a_damaged_settings_file_is_refused_by_its_damage(
        mut f in a_drawn_file(),
        r in a_required_setting(),
        damage in select(&[
            Damage::ValueIsText,
            Damage::SectionIsNumber,
            Damage::BracketMissing,
            Damage::CommentInJson,
        ]),
    ) {
        f.section.get_or_insert(DrawnSection {
            form: SectionForm::Header,
            has_other_key: false,
            value: None,
        }).value.get_or_insert((1, false));
        let drawn = render(&f, &r.setting, Some(damage));
        let result = add_setting(&drawn.text, &r);
        let (section, key, expected_section, expected_value) = match &r.setting {
            AgentSetting::JsonListEntry { section, list, .. } => {
                (section, list, "an object", "a list")
            }
            AgentSetting::TomlListEntry { section, list, .. } => {
                (section, list, "a table", "a list")
            }
            AgentSetting::TomlSwitch { section, key, .. } => {
                (section, key, "a table", "true or false")
            }
        };
        match (damage, &r.setting) {
            (Damage::ValueIsText, _) => prop_assert_eq!(
                result,
                Err(wrong_type(format!("{section}.{key}"), expected_value))
            ),
            (Damage::SectionIsNumber, _) => {
                prop_assert_eq!(result, Err(wrong_type(section, expected_section)));
            }
            (Damage::CommentInJson, AgentSetting::JsonListEntry { .. }) => prop_assert!(
                matches!(
                    result,
                    Err(AgentSettingsParseError::InvalidSyntax { line: Some(1), .. })
                ),
                "{result:?}"
            ),
            // A comment is no damage in TOML.
            (Damage::CommentInJson, _) => prop_assert!(result.is_ok(), "{result:?}"),
            (Damage::BracketMissing, _) => prop_assert!(
                matches!(
                    result,
                    Err(AgentSettingsParseError::InvalidSyntax { line: Some(_), .. })
                ),
                "{result:?}"
            ),
        }
    }
}

#[test]
fn an_owners_comment_beside_what_katai_wrote_outlives_the_revert() {
    let root_added = AgentSettingEdit::TomlEntryAdded {
        section: "sandbox".to_owned(),
        list: "roots".to_owned(),
        entry: "/data".to_owned(),
    };
    let network_on = AgentSettingEdit::TomlSwitchedOn {
        section: "sandbox".to_owned(),
        key: "network".to_owned(),
        key_was_missing: true,
    };
    let rows = [
        (
            "between two entries",
            &root_added,
            "[sandbox]\nroots = [\n  \"/a\", # a\n  \"/data\", # katai\n  \"/b\", # b\n]\n",
            "[sandbox]\nroots = [\n  \"/a\", # a\n   # katai\n  \"/b\", # b\n]\n",
        ),
        (
            "in a list that is then empty",
            &root_added,
            "[sandbox]\nroots = [\n  # katai\n  \"/data\"\n]\n",
            "[sandbox]\nroots = [\n  # katai\n  \n]\n",
        ),
        (
            "above a switch",
            &network_on,
            "[sandbox]\n# for katai\nnetwork = true\n",
            "[sandbox]\n# for katai\nnetwork = false\n",
        ),
        (
            "above a section that is then empty",
            &network_on,
            "# for katai\n[sandbox]\nnetwork = true\n",
            "# for katai\n[sandbox]\n",
        ),
    ];
    for (place, edit, text, expected) in rows {
        let written = WrittenAgentSetting {
            reason: String::new(),
            needs_consent: true,
            edit: edit.clone(),
        };
        assert_eq!(
            revert_setting(text, &written).unwrap().as_deref(),
            Some(expected),
            "{place}"
        );
    }
}
