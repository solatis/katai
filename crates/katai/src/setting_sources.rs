//! Where the values of each scope come from. A scope is where a setting holds,
//! as `SettingScope` lists them. The values of a work item come from its plan,
//! those of a repository and of the user from a settings file each (ADR-19),
//! and those of a unit are handed in. Nothing here keeps a value, so an edit
//! of a file holds at the next lookup (ADR-7). The settings file of a
//! repository is changed here too.

use std::convert::Infallible;
use std::error::Error;
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use yaml_edit::YamlFile;

use crate::adapter::CodingAgent;
use crate::folders::{MainCheckoutPath, repository_settings_path};
use crate::plan_header::{PlanHeader, PlanReadError, read_plan_header};
use crate::settings::{
    ChangeOutcome, ParseError, RoleModel, SettingsFileError, SubagentRole, UserSettings,
    change_settings_file, parse_key, parse_root_mapping, parse_strict_yaml, parse_user_settings,
    read_settings_file,
};
use crate::stage_settings::{
    BASE_BRANCH, DEVELOPER_MODEL, EXPLORE_MODEL, JUDGE_MODEL, LayeredSettings, SettingKey,
    SettingScope, TRACE_MODEL, describe_expected_value, repository_setting_keys,
};
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// Parses the settings of a repository from `f`, the tree of the text `text`
/// of its settings file. Fails with a list or a single value at the top, then
/// with an unknown key, and then with the first invalid value in the order of
/// `ALL_SETTINGS`.
fn parse_repository_settings_yaml(text: &str, f: &YamlFile) -> Result<LayeredSettings, ParseError> {
    // Only the list of the settings says how the text of a value is parsed, so
    // we go through that list and look each setting up in the file.
    //
    // 1. We read the keys at the top of the file. Only a setting that a
    //    repository may give is a known key, so a model in this file is an
    //    unknown key.
    // 2. We parse the value of each setting that the file names, and put it
    //    in.

    // 1. read the keys
    let known_keys: Vec<&str> = repository_setting_keys().map(|s| s.name).collect();
    let mut settings = LayeredSettings::default();
    let Some(root) = parse_root_mapping(text, f, &known_keys)? else {
        return Ok(settings);
    };

    // 2. parse each value
    for s in repository_setting_keys() {
        let expected = describe_expected_value(s);
        // The key stands in no section, so its path is its name.
        parse_key(text, &root, s.name, s.name, &expected, |value| {
            // Only `SettingValueError::InvalidValue` can be dropped here,
            // because each of these settings may be given by a repository.
            // `parse_key` turns it into a `ParseError::InvalidValue` with the
            // line.
            settings
                .parse_and_insert(SettingScope::Repository, s, value)
                .ok()
        })?;
    }
    Ok(settings)
}

/// Parses the settings of a repository from the text of its settings file.
/// A text without keys gives no value. Fails with the first error of three
/// kinds, in this order: a text whose form is wrong, such as a second document
/// or a list at its top, an unknown key, and an invalid value. Of several
/// invalid values, the first in the order of `ALL_SETTINGS` is reported.
pub fn parse_repository_settings(text: &str) -> Result<LayeredSettings, ParseError> {
    parse_repository_settings_yaml(text, &parse_strict_yaml(text)?)
}

/// Reads the settings of the repository with the main checkout `c`. A missing
/// file gives no value. Fails as `read_settings_file` does.
pub fn read_repository_settings(
    c: &MainCheckoutPath,
) -> Result<LayeredSettings, SettingsFileError> {
    read_settings_file(&repository_settings_path(c), parse_repository_settings)
}

/// What a call did to one setting. `old_value` is the value that the file gave
/// `key`, or `None` where it gave none, and `new_value` the value that it gives
/// now. Both are parsed values written as text. The parse of a free text drops
/// the whitespace around it, so a call that differs from the file only in that
/// whitespace changes nothing.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedSettingChange {
    pub key: String,
    pub old_value: Option<String>,
    pub new_value: String,
}

/// Sets each value that `new` has at the scope of the repository in the tree
/// `f`, which reads as `in_file`. Returns one change per value, also for a
/// value that the file already had.
fn apply_repository_settings_to_yaml(
    f: &YamlFile,
    in_file: &LayeredSettings,
    new: &LayeredSettings,
) -> Vec<AppliedSettingChange> {
    let mut changes = Vec::new();
    for key in repository_setting_keys() {
        let Some(new_value) = new.value_as_text(SettingScope::Repository, key) else {
            continue;
        };
        let old_value = in_file.value_as_text(SettingScope::Repository, key);
        // A value that the file already has keeps its line, with the quotes
        // that the user wrote.
        if old_value.as_ref() != Some(&new_value) {
            // The settings of a repository stand at the top of the file, and
            // this makes the mapping there where the file has none.
            f.set(key.name, new_value.as_str());
        }
        changes.push(AppliedSettingChange {
            key: key.name.to_owned(),
            old_value,
            new_value,
        });
    }
    changes
}

/// Sets each value that `new` has at the scope of the repository in the
/// settings file of the repository with the main checkout `c`. Keeps the other
/// settings, and the comments that `change_settings_file` keeps. Returns one
/// change per value, in the order of `ALL_SETTINGS`. Fails as
/// `change_settings_file` does.
pub fn change_repository_settings(
    c: &MainCheckoutPath,
    new: &LayeredSettings,
) -> Result<Vec<AppliedSettingChange>, SettingsFileError> {
    // `change_settings_file` returns only the settings after the change, so
    // the closure keeps the old values here.
    let mut changes = Vec::new();
    let outcome = change_settings_file(
        &repository_settings_path(c),
        parse_repository_settings_yaml,
        |f, in_file| {
            changes = apply_repository_settings_to_yaml(f, in_file, new);
            Ok::<(), Infallible>(())
        },
    )?;
    match outcome {
        ChangeOutcome::Written(_) | ChangeOutcome::Unchanged(_) => Ok(changes),
        // The change expects no value of the file, so it has no conflict, and
        // the type of the keys has no value.
        ChangeOutcome::Conflict(conflict) => match conflict.keys {},
    }
}

/// Returns the setting that holds the model of the role `r`.
fn model_setting(r: SubagentRole) -> &'static SettingKey<RoleModel> {
    match r {
        SubagentRole::Explore => &EXPLORE_MODEL,
        SubagentRole::Trace => &TRACE_MODEL,
        SubagentRole::Judge => &JUDGE_MODEL,
        SubagentRole::Developer => &DEVELOPER_MODEL,
    }
}

/// Returns the settings of the user's scope for a session of `coding_agent`:
/// the model of each role that the user's settings `s` name for it.
fn user_scope_settings(s: &UserSettings, coding_agent: CodingAgent) -> LayeredSettings {
    let mut settings = LayeredSettings::default();
    for &role in SubagentRole::ALL {
        // The models of the other agents are left out. A role that this agent
        // has no model for is missing, whatever another agent has.
        if let Some(model) = s.role_models.get(&(coding_agent, role)) {
            settings
                .insert(SettingScope::User, model_setting(role), model.clone())
                .expect("the user may give the model of a role");
        }
    }
    settings
}

/// Returns the settings of the work item's scope, which the header `h` of its
/// plan gives.
fn work_item_scope_settings(h: PlanHeader) -> LayeredSettings {
    let mut settings = LayeredSettings::default();
    settings
        .insert(SettingScope::WorkItem, &BASE_BRANCH, h.base)
        .expect("a work item may give the base branch");
    settings
}

/// Where the values of each scope come from for one lookup.
pub struct SettingSources<'a> {
    /// The agent of the calling session, whose models the user's scope gives.
    pub coding_agent: CodingAgent,
    pub user_settings_file: &'a Path,
    /// The main checkout of the session's folder. A linked worktree has no
    /// settings of its own, because a repository has one set (ADR-19).
    pub main_checkout: &'a MainCheckoutPath,
    /// The unit's values, which the caller hands in.
    pub work_unit_settings: LayeredSettings,
    /// The plan of the work item, or `None` where the lookup is for no work
    /// item or its plan is not written yet.
    pub plan_file: Option<&'a Path>,
}

/// What failed while katai read the values of a scope.
#[derive(Debug)]
pub enum SettingsLoadError {
    /// The user's or the repository's settings file.
    SettingsFile(SettingsFileError),
    Plan(PlanReadError),
}

impl fmt::Display for SettingsLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SettingsFile(e) => write!(f, "{e}"),
            Self::Plan(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SettingsLoadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SettingsFile(e) => Some(e),
            Self::Plan(e) => Some(e),
        }
    }
}

/// Reads the values of each scope for one lookup: the user's file, then the
/// repository's, then the plan. The order only decides which error is reported
/// where several files are wrong. A missing settings file gives no value, and a
/// missing plan is an error. Fails with the first file that the system does
/// not read or whose content is wrong. It hands no values on then,
/// because a lookup would find the value of a wider scope, which the owner did
/// not mean (ADR-19).
pub fn load_layered_settings(s: SettingSources) -> Result<LayeredSettings, SettingsLoadError> {
    let user = read_settings_file(s.user_settings_file, parse_user_settings)
        .map_err(SettingsLoadError::SettingsFile)?;
    let repository =
        read_repository_settings(s.main_checkout).map_err(SettingsLoadError::SettingsFile)?;
    let work_item = s
        .plan_file
        .map(read_plan_header)
        .transpose()
        .map_err(SettingsLoadError::Plan)?
        .map_or_default(work_item_scope_settings);
    // Each of the four sets fills a scope of its own, so the order of the
    // merges decides nothing. The lookup picks the narrowest scope.
    Ok(user_scope_settings(&user, s.coding_agent)
        .merge(repository)
        .merge(s.work_unit_settings)
        .merge(work_item))
}
