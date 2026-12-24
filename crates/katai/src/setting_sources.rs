//! Where the values of each scope come from. A scope is where a setting holds,
//! as `SettingScope` lists them. The values of a work item come from its plan,
//! those of a repository and of the user from a settings file each (ADR-19),
//! and those of a unit are handed in. Nothing here keeps a value, so an edit
//! of a file holds at the next lookup (ADR-7).

use std::error::Error;
use std::fmt;
use std::path::Path;

use crate::adapter::CodingAgent;
use crate::folders::{MainCheckoutPath, repository_settings_path};
use crate::plan_header::{PlanHeader, PlanReadError, read_plan_header};
use crate::settings::{
    ParseError, RoleModel, SettingsError, SubagentRole, UserSettings, parse_key,
    parse_root_mapping, parse_strict_yaml, parse_user_settings, read_settings_file,
};
use crate::stage_settings::{
    ALL_SETTINGS, BASE_BRANCH, DEVELOPER_MODEL, EXPLORE_MODEL, JUDGE_MODEL, LayeredSettings,
    SettingDefinition, SettingKey, SettingScope, TRACE_MODEL, describe_expected_value,
};
use crate::typed_key::UntypedKey;
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// Returns the settings that a repository may give, in the order of
/// `ALL_SETTINGS`.
fn settings_of_a_repository() -> impl Iterator<Item = &'static UntypedKey<SettingDefinition>> {
    ALL_SETTINGS.iter().copied().filter(|s| {
        s.attributes
            .allowed_scopes
            .contains(&SettingScope::Repository)
    })
}

/// Parses the settings of a repository from the text of its settings file.
/// A text without keys gives no value. Fails with the first error of three
/// kinds, in this order: a text whose form is wrong, such as a second document
/// or a list at its top, an unknown key, and a wrong value. Of several wrong
/// values, the first in the order of `ALL_SETTINGS` is reported.
pub fn parse_repository_settings(text: &str) -> Result<LayeredSettings, ParseError> {
    // The file knows the lines and the list of the settings knows the types,
    // so we go through the settings and look each one up in the file.
    //
    // 1. We read the keys at the top of the file. Only a setting that a
    //    repository may give is a known key, so a model in this file is an
    //    unknown key.
    // 2. We parse the value of each setting that the file names, and put it
    //    in.

    // 1. read the keys
    let known_keys: Vec<&str> = settings_of_a_repository().map(|s| s.name).collect();
    let mut settings = LayeredSettings::default();
    let Some(root) = parse_root_mapping(text, &parse_strict_yaml(text)?, &known_keys)? else {
        return Ok(settings);
    };

    // 2. parse each value
    for s in settings_of_a_repository() {
        let expected = describe_expected_value(s);
        // The key stands in no section, so its path is its name.
        parse_key(text, &root, s.name, s.name, &expected, |value| {
            // Only `InvalidValue` can be dropped here, because each of these
            // settings may be given by a repository. `parse_key` turns it into
            // a `WrongValue` with the line.
            settings
                .parse_and_insert(SettingScope::Repository, s, value)
                .ok()
        })?;
    }
    Ok(settings)
}

/// Reads the settings of the repository with the main checkout `c`. A missing
/// file gives no value. Fails as `read_settings_file` does.
pub fn read_repository_settings(c: &MainCheckoutPath) -> Result<LayeredSettings, SettingsError> {
    read_settings_file(&repository_settings_path(c), parse_repository_settings)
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
    Settings(SettingsError),
    Plan(PlanReadError),
}

impl fmt::Display for SettingsLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings(e) => write!(f, "{e}"),
            Self::Plan(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SettingsLoadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Settings(e) => Some(e),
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
pub fn load_settings(s: SettingSources) -> Result<LayeredSettings, SettingsLoadError> {
    let user = read_settings_file(s.user_settings_file, parse_user_settings)
        .map_err(SettingsLoadError::Settings)?;
    let repository =
        read_repository_settings(s.main_checkout).map_err(SettingsLoadError::Settings)?;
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
