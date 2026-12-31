//! The read and the edits of the text of a coding agent's settings file, which
//! is `settings.json` for Claude Code and `config.toml` for Codex. An edit keeps
//! the owner's keys, comments and layout, with these exceptions (ADR-12). An undone
//! edit also removes the list and the section that it leaves empty, even where the
//! owner had them empty before, unless they hold a comment. `toml_edit` writes Unix
//! line ends, ends the last line and moves the dotted keys of one table together. A
//! JSON object on one line gets a line for each of its keys once katai adds one.

use std::error::Error;
use std::fmt;
use std::path::Path;

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstArray, CstInputValue, CstNode, CstObject, CstRootNode};
use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, RawString, Table, TableLike, Value, table, value};

use crate::files::paths_eq_ignore_case;

#[cfg(test)]
mod tests;

/// One setting in an agent's settings file. Each lies in a section at the top of
/// the file: an object in JSON, a table in TOML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentSetting {
    /// The list `list` holds `entry`.
    JsonListEntry {
        section: String,
        list: String,
        entry: String,
    },
    /// The same as `JsonListEntry`, in TOML.
    TomlListEntry {
        section: String,
        list: String,
        entry: String,
    },
    /// `key` is true, or is a table whose `enabled` is true. `default` is what the
    /// agent itself assumes where `key` or its `enabled` is missing.
    TomlSwitch {
        section: String,
        key: String,
        default: bool,
    },
}

/// One thing that an agent's settings must hold for katai to work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiredAgentSetting {
    /// What the setting is for, in words for the owner.
    pub reason: String,
    pub setting: AgentSetting,
    /// Whether katai asks the owner before it writes this setting or takes it back.
    /// It does not ask about the approval of its own commands (ADR-12).
    pub needs_consent: bool,
}

/// What katai did to the text of a settings file, for an uninstall to undo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum AgentSettingEdit {
    JsonEntryAdded {
        section: String,
        list: String,
        entry: String,
    },
    TomlEntryAdded {
        section: String,
        list: String,
        entry: String,
    },
    /// Where the key was not missing, the switch was off.
    TomlSwitchedOn {
        section: String,
        key: String,
        key_was_missing: bool,
    },
}

/// A setting that katai wrote into an agent's settings file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenAgentSetting {
    /// `reason` and `needs_consent` are copies of the fields of the
    /// `RequiredAgentSetting`. A later katai may no longer need the setting, and
    /// its uninstall still names the setting to the owner.
    pub reason: String,
    pub needs_consent: bool,
    pub edit: AgentSettingEdit,
}

/// Why the text of an agent's settings file cannot be read or changed.
#[derive(Debug, PartialEq, Eq)]
pub enum AgentSettingsParseError {
    /// `line` counts from 1. It is `None` where the parser names no place.
    InvalidSyntax {
        line: Option<usize>,
        message: String,
    },
    /// `key` holds a value of another type than `expected`, such as `a list`.
    /// `key` is spelled with its section.
    WrongType { key: String, expected: &'static str },
}

impl fmt::Display for AgentSettingsParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax {
                line: Some(line),
                message,
            } => write!(f, "line {line}: {message}"),
            Self::InvalidSyntax {
                line: None,
                message,
            } => write!(f, "{message}"),
            Self::WrongType { key, expected } => write!(f, "`{key}` is not {expected}"),
        }
    }
}

impl Error for AgentSettingsParseError {}

fn wrong_type(key: impl Into<String>, expected: &'static str) -> AgentSettingsParseError {
    AgentSettingsParseError::WrongType {
        key: key.into(),
        expected,
    }
}

/// Says whether two entries of a list are the same one.
fn are_same_entry(a: &str, b: &str) -> bool {
    // Two paths of a folder count as one also where only their case differs. An
    // entry that is no path, such as a rule on a command, is compared as it is,
    // because an agent may tell its case apart.
    a == b
        || (Path::new(a).is_absolute()
            && Path::new(b).is_absolute()
            && paths_eq_ignore_case(Path::new(a), Path::new(b)))
}

// JSON

/// Parses the text of a settings file in JSON. An empty text has no value at its
/// root. Fails with `InvalidSyntax`.
fn parse_json(text: &str) -> Result<CstRootNode, AgentSettingsParseError> {
    // The parser takes many loose forms by default, and we turn each of them
    // off. Claude Code ignores a file that has a comment or a comma after the
    // last entry, and says nothing (ADR-12). katai's settings in such a file
    // would have no effect, so the owner reads which line to mend.
    let strict = ParseOptions {
        allow_comments: false,
        allow_loose_object_property_names: false,
        allow_trailing_commas: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    };
    CstRootNode::parse(text, &strict).map_err(|e| AgentSettingsParseError::InvalidSyntax {
        line: Some(e.line_display()),
        message: e.kind().to_string(),
    })
}

/// Returns the object at the root of the file, made where the file is empty.
/// Fails with `InvalidSyntax` where the root is another value.
fn open_json_root(root: &CstRootNode) -> Result<CstObject, AgentSettingsParseError> {
    root.object_value_or_create()
        .ok_or_else(|| AgentSettingsParseError::InvalidSyntax {
            line: None,
            message: "the file holds no object".to_owned(),
        })
}

/// Returns the list `list` of the section `section`, each made where it is
/// missing. Fails with `WrongType`, and as `open_json_root` does.
fn open_json_list(
    root: &CstRootNode,
    section: &str,
    list: &str,
) -> Result<CstArray, AgentSettingsParseError> {
    open_json_root(root)?
        .object_value_or_create(section)
        .ok_or_else(|| wrong_type(section, "an object"))?
        .array_value_or_create(list)
        .ok_or_else(|| wrong_type(format!("{section}.{list}"), "a list"))
}

/// Returns the node of the entry `entry` in `list`.
fn find_json_entry(list: &CstArray, entry: &str) -> Option<CstNode> {
    list.elements().into_iter().find(|n| {
        n.as_string_lit()
            .and_then(|s| s.decoded_value().ok())
            .is_some_and(|s| are_same_entry(&s, entry))
    })
}

/// Removes the key `key` of `object` where its value is an empty object or an empty
/// list.
fn remove_empty_json_key(object: &CstObject, key: &str) {
    let is_empty = |n: &CstNode| n.children_exclude_trivia_and_tokens().is_empty();
    if let Some(p) = object.get(key)
        && p.value().is_some_and(|v| is_empty(&v))
    {
        p.remove();
    }
}

// TOML

/// Parses the text of a settings file in TOML. Fails with `InvalidSyntax`.
fn parse_toml(text: &str) -> Result<DocumentMut, AgentSettingsParseError> {
    text.parse::<DocumentMut>()
        .map_err(|e| AgentSettingsParseError::InvalidSyntax {
            // The line of the error is the number of lines that start before it. The
            // crate gives its place in bytes.
            line: e
                .span()
                .map(|s| text.as_bytes()[..s.start].split(|b| *b == b'\n').count()),
            // An error ends a run with one line, and the crate can put what it
            // expected on lines of its own.
            message: e.message().lines().collect::<Vec<_>>().join(", "),
        })
}

/// Returns the table `section`, made where it is missing. Fails with `WrongType`.
fn open_toml_section<'a>(
    d: &'a mut DocumentMut,
    section: &str,
) -> Result<&'a mut dyn TableLike, AgentSettingsParseError> {
    d.entry(section)
        .or_insert_with(table)
        .as_table_like_mut()
        .ok_or_else(|| wrong_type(section, "a table"))
}

/// Returns the list `list` of the section `section`, each made where it is
/// missing. Fails with `WrongType`.
fn open_toml_list<'a>(
    d: &'a mut DocumentMut,
    section: &str,
    list: &str,
) -> Result<&'a mut Array, AgentSettingsParseError> {
    open_toml_section(d, section)?
        .entry(list)
        .or_insert_with(|| value(Array::new()))
        .as_array_mut()
        .ok_or_else(|| wrong_type(format!("{section}.{list}"), "a list"))
}

/// Returns the position of the entry `entry` in `list`.
fn find_toml_entry(list: &Array, entry: &str) -> Option<usize> {
    list.iter()
        .position(|v| v.as_str().is_some_and(|s| are_same_entry(s, entry)))
}

/// A switch in a TOML file: the key that turns it on or off, and the table that
/// the key stands in.
struct TomlSwitchKey<'a> {
    table: &'a mut dyn TableLike,
    key: &'a str,
    /// What the key holds, or `None` where it is missing.
    state: Option<bool>,
}

/// Finds the switch `key` of the section `section`, which is made where it is
/// missing. Fails with `WrongType`.
fn open_toml_switch<'a>(
    d: &'a mut DocumentMut,
    section: &str,
    key: &'a str,
) -> Result<TomlSwitchKey<'a>, AgentSettingsParseError> {
    // Codex takes the feature `multi_agent_v2` as a boolean and as a table with
    // the key `enabled`. We keep the form that is there, because the table can
    // hold other keys of the owner's.
    let section_table = open_toml_section(d, section)?;
    let is_table = section_table.get(key).is_some_and(Item::is_table_like);
    let (table, key, full_key) = if is_table {
        let inner = section_table
            .get_mut(key)
            .and_then(Item::as_table_like_mut)
            .expect("the key was just seen to hold a table");
        (inner, "enabled", format!("{section}.{key}.enabled"))
    } else {
        (section_table, key, format!("{section}.{key}"))
    };
    let state = table
        .get(key)
        .map(|i| {
            i.as_bool()
                .ok_or_else(|| wrong_type(full_key, "true or false"))
        })
        .transpose()?;
    Ok(TomlSwitchKey { table, key, state })
}

impl TomlSwitchKey<'_> {
    /// Sets the switch, and keeps a comment beside its value.
    fn set(&mut self, is_on: bool) {
        if let Some(v) = self.table.get_mut(self.key).and_then(Item::as_value_mut) {
            let decor = v.decor().clone();
            *v = Value::from(is_on);
            *v.decor_mut() = decor;
        } else {
            self.table.insert(self.key, value(is_on));
        }
    }
}

/// Returns the whitespace and the comments that `r` holds.
fn raw_text(r: Option<&RawString>) -> &str {
    r.and_then(RawString::as_str).unwrap_or_default()
}

/// Removes the entry at `index` from `list`, and keeps the comments around it.
fn remove_toml_entry(list: &mut Array, index: usize) {
    // The crate keeps a comment with the entry that follows it, so the comment
    // on the line of one entry goes with the next entry.
    let removed = list.remove(index);
    let d = removed.decor();
    let around = format!("{}{}", raw_text(d.prefix()), raw_text(d.suffix()));
    // Whitespace alone goes with the entry, because it would leave an empty line.
    if !around.contains('#') {
        return;
    }
    if let Some(next) = list.get_mut(index) {
        let prefix = around + raw_text(next.decor().prefix());
        next.decor_mut().set_prefix(prefix);
    } else {
        let trailing = around + raw_text(Some(list.trailing()));
        list.set_trailing(trailing);
    }
}

/// Removes the key `key` of `table`, unless a comment stands above it, beside it
/// or in its value, which would go with it.
fn remove_uncommented_toml_key(table: &mut dyn TableLike, key: &str) {
    let Some((k, item)) = table.get_key_value(key) else {
        return;
    };
    // The text of the item has the comments beside and in the value. It leaves out
    // the one above the key and those around the header of a table, which the crate
    // keeps in the decors.
    let decors = [Some(k.leaf_decor()), item.as_table().map(Table::decor)];
    let has_comment = decors
        .into_iter()
        .flatten()
        .flat_map(|d| [raw_text(d.prefix()), raw_text(d.suffix())])
        .any(|s| s.contains('#'))
        || item.to_string().contains('#');
    if !has_comment {
        table.remove(key);
    }
}

// The edits

/// Says whether the settings file with the text `text` holds the setting `s`.
/// Fails with `InvalidSyntax` or with `WrongType`.
pub fn has_setting(text: &str, s: &AgentSetting) -> Result<bool, AgentSettingsParseError> {
    // The lookups make what is missing. That changes only the parsed document,
    // which ends here.
    match s {
        AgentSetting::JsonListEntry {
            section,
            list,
            entry,
        } => {
            let root = parse_json(text)?;
            let list = open_json_list(&root, section, list)?;
            Ok(find_json_entry(&list, entry).is_some())
        }
        AgentSetting::TomlListEntry {
            section,
            list,
            entry,
        } => {
            let mut d = parse_toml(text)?;
            let list = open_toml_list(&mut d, section, list)?;
            Ok(find_toml_entry(list, entry).is_some())
        }
        AgentSetting::TomlSwitch {
            section,
            key,
            default,
        } => {
            let mut d = parse_toml(text)?;
            let switch = open_toml_switch(&mut d, section, key)?;
            Ok(switch.state.unwrap_or(*default))
        }
    }
}

/// Returns `text` with the setting of `r` added, and what katai wrote. Returns
/// `None` where the text holds the setting already. Fails as `has_setting` does.
pub fn add_setting(
    text: &str,
    r: &RequiredAgentSetting,
) -> Result<Option<(String, WrittenAgentSetting)>, AgentSettingsParseError> {
    if has_setting(text, &r.setting)? {
        return Ok(None);
    }
    let (new_text, edit) = match r.setting.clone() {
        AgentSetting::JsonListEntry {
            section,
            list,
            entry,
        } => {
            let root = parse_json(text)?;
            open_json_list(&root, &section, &list)?.append(CstInputValue::String(entry.clone()));
            let edit = AgentSettingEdit::JsonEntryAdded {
                section,
                list,
                entry,
            };
            (root.to_string(), edit)
        }
        AgentSetting::TomlListEntry {
            section,
            list,
            entry,
        } => {
            let mut d = parse_toml(text)?;
            open_toml_list(&mut d, &section, &list)?.push(&entry);
            let edit = AgentSettingEdit::TomlEntryAdded {
                section,
                list,
                entry,
            };
            (d.to_string(), edit)
        }
        AgentSetting::TomlSwitch { section, key, .. } => {
            let mut d = parse_toml(text)?;
            let mut switch = open_toml_switch(&mut d, &section, &key)?;
            let key_was_missing = switch.state.is_none();
            switch.set(true);
            let edit = AgentSettingEdit::TomlSwitchedOn {
                section,
                key,
                key_was_missing,
            };
            (d.to_string(), edit)
        }
    };
    let written = WrittenAgentSetting {
        reason: r.reason.clone(),
        needs_consent: r.needs_consent,
        edit,
    };
    Ok(Some((new_text, written)))
}

/// Removes the section `section` of `d` where it is empty and has no comment, and
/// returns the text. Fails with `WrongType`.
fn finish_toml_revert(
    mut d: DocumentMut,
    section: &str,
) -> Result<String, AgentSettingsParseError> {
    if open_toml_section(&mut d, section)?.is_empty() {
        remove_uncommented_toml_key(d.as_table_mut(), section);
    }
    let text = d.to_string();
    // A file without a key and a comment counts as empty, so that the uninstall
    // removes it.
    Ok(if text.trim().is_empty() {
        String::new()
    } else {
        text
    })
}

/// Returns `text` with the edit of `w` undone. Returns `None` where the text no
/// longer holds what katai wrote, because the owner changed it since. A list or a
/// section that is then empty and has no comment goes too, also where the owner had
/// it empty before katai wrote into it (ADR-12). A file of which only `{}` would be
/// left gets the empty text. Fails as `has_setting` does.
pub fn revert_setting(
    text: &str,
    w: &WrittenAgentSetting,
) -> Result<Option<String>, AgentSettingsParseError> {
    match &w.edit {
        AgentSettingEdit::JsonEntryAdded {
            section,
            list,
            entry,
        } => {
            let root = parse_json(text)?;
            let entries = open_json_list(&root, section, list)?;
            let Some(node) = find_json_entry(&entries, entry) else {
                return Ok(None);
            };
            node.remove();
            let top = open_json_root(&root)?;
            if let Some(section_object) = top.object_value(section) {
                remove_empty_json_key(&section_object, list);
            }
            remove_empty_json_key(&top, section);
            Ok(Some(if top.properties().is_empty() {
                String::new()
            } else {
                root.to_string()
            }))
        }
        AgentSettingEdit::TomlEntryAdded {
            section,
            list,
            entry,
        } => {
            let mut d = parse_toml(text)?;
            let entries = open_toml_list(&mut d, section, list)?;
            let Some(index) = find_toml_entry(entries, entry) else {
                return Ok(None);
            };
            remove_toml_entry(entries, index);
            if entries.is_empty() {
                remove_uncommented_toml_key(open_toml_section(&mut d, section)?, list);
            }
            Ok(Some(finish_toml_revert(d, section)?))
        }
        AgentSettingEdit::TomlSwitchedOn {
            section,
            key,
            key_was_missing,
        } => {
            let mut d = parse_toml(text)?;
            let mut switch = open_toml_switch(&mut d, section, key)?;
            // Where the key is missing, the owner took it out. Nothing of katai's is
            // then left, also where the agent has the switch on by default (ADR-12).
            if switch.state != Some(true) {
                return Ok(None);
            }
            // The switch was off before katai wrote it, also where the key was
            // missing, because `add_setting` writes no switch that is on by default.
            // A key that stays for its comment is therefore off again.
            switch.set(false);
            if *key_was_missing {
                remove_uncommented_toml_key(switch.table, switch.key);
            }
            Ok(Some(finish_toml_revert(d, section)?))
        }
    }
}
