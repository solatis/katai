//! Where the values of each scope come from. A scope is where a setting holds,
//! as `SettingScope` lists them. The values of a work item come from its plan,
//! those of a repository and of the owner from a settings file each (ADR-19),
//! and those of a unit are handed in. Nothing here keeps a value, so an edit
//! of a file holds at the next lookup (ADR-7). `katai settings set` changes both
//! settings files, and the change is here too.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use yaml_edit::YamlFile;

use crate::adapter::CodingAgent;
use crate::files::{MainCheckoutPath, paths_eq_ignore_case, repository_settings_path};
use crate::plan_header::{PlanHeader, PlanReadError, read_plan_header};
use crate::settings::{
    EFFORT_KEY, MODEL_KEY, OwnerSettings, OwnerSettingsKey, ParseError, PreparedSettingsChange,
    RoleModel, SettingsFileError, SubagentRole, apply_role_change, canonicalize_existing_prefix,
    format_name_list, join_key_path, parse_key, parse_owner_settings, parse_owner_settings_yaml,
    parse_root_mapping, parse_strict_yaml, prepare_settings_change, read_settings_file,
};
use crate::stage_settings::{
    BASE_BRANCH, LayeredSettings, RoleModelUpdate, SettingScope, allowed_setting_keys,
    describe_expected_value, model_setting,
};
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// Parses the settings of a repository from `f`, the tree of the text `text`
/// of its settings file. Fails with a list or a single value at the top, then
/// with an unknown key, and then with the first invalid value in the order of
/// `ALL_SETTINGS`.
fn parse_repository_settings_yaml(text: &str, f: &YamlFile) -> Result<LayeredSettings, ParseError> {
    // 1. We read the keys at the top of the file. Only a setting that a
    //    repository may give is a known key, so a model in this file is an
    //    unknown key.
    // 2. We go through the list of the settings and parse the value of each
    //    one that the file names, because only that list says how the text
    //    of a value is parsed.

    // 1. read the keys
    let known_keys: Vec<&str> = allowed_setting_keys(SettingScope::Repository)
        .map(|s| s.name)
        .collect();
    let mut settings = LayeredSettings::default();
    let Some(root) = parse_root_mapping(text, f, &known_keys)? else {
        return Ok(settings);
    };

    // 2. parse each value
    for s in allowed_setting_keys(SettingScope::Repository) {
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

/// What a call of `katai settings set` did to one setting. The key is its path in
/// its file. A value is the parsed value written as text. The parse of a free
/// text drops the whitespace around it, so a call that differs from the file only
/// in that whitespace changes nothing.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppliedSettingChange {
    /// The call named the key. `old_value` is `None` where the file gave none, and
    /// equals `new_value` where the file had that value already.
    Set {
        key: String,
        old_value: Option<String>,
        new_value: String,
    },
    /// The call did not name the key. It is the effort of a role that got a
    /// model without one.
    Removed { key: String, old_value: String },
}

/// What a call did to one settings file.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsFileChanges {
    /// The text of the file's path, which the command only prints. A part of the
    /// path that is no UTF-8 is replaced in it.
    pub settings_file: String,
    pub changes: Vec<AppliedSettingChange>,
}

/// Why not all settings of a call were written. After a mistake, neither file has
/// changed. After a write that failed, which is a `File` too, a file may have its
/// new values.
#[derive(Debug)]
pub enum SettingsChangeError {
    File(SettingsFileError),
    /// The call sets the effort of these roles and not their model, and the
    /// owner's settings file `file` has none. The text names the key of each
    /// model that is missing.
    EffortWithoutModel {
        file: PathBuf,
        roles: Vec<(CodingAgent, SubagentRole)>,
    },
    /// The settings file of the repository and that of the owner are one file.
    SameSettingsFile {
        file: PathBuf,
    },
}

impl fmt::Display for SettingsChangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(e) => write!(f, "{e}"),
            Self::EffortWithoutModel { file, roles } => {
                let missing: Vec<String> = roles
                    .iter()
                    .map(|&(coding_agent, role)| OwnerSettingsKey::RoleModel { coding_agent, role })
                    .map(|k| join_key_path(&k.key_path(), MODEL_KEY))
                    .collect();
                write!(
                    f,
                    "an effort needs a model, and neither the call nor {} gives {}",
                    file.display(),
                    format_name_list(&missing)
                )
            }
            Self::SameSettingsFile { file } => write!(
                f,
                "one call cannot set settings of the owner and of the repository here, because {} is the settings file of both",
                file.display()
            ),
        }
    }
}

impl Error for SettingsChangeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::File(e) => Some(e),
            Self::EffortWithoutModel { .. } | Self::SameSettingsFile { .. } => None,
        }
    }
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
    for key in allowed_setting_keys(SettingScope::Repository) {
        let Some(new_value) = new.value_as_text(SettingScope::Repository, key) else {
            continue;
        };
        let old_value = in_file.value_as_text(SettingScope::Repository, key);
        // A value that the file already has keeps its line, with the quotes
        // that the owner wrote.
        if old_value.as_ref() != Some(&new_value) {
            // The settings of a repository stand at the top of the file, and
            // this makes the mapping there where the file has none.
            f.set(key.name, new_value.as_str());
        }
        changes.push(AppliedSettingChange::Set {
            key: key.name.to_owned(),
            old_value,
            new_value,
        });
    }
    changes
}

/// Sets each role that `updates` names in the tree `f`, which reads as
/// `in_file`. Returns the changes in the order of the agents and the roles.
/// Fails with the roles that lack a model, and then changes nothing.
fn apply_role_models_to_yaml(
    f: &YamlFile,
    in_file: &OwnerSettings,
    updates: &BTreeMap<(CodingAgent, SubagentRole), RoleModelUpdate>,
) -> Result<Vec<AppliedSettingChange>, Vec<(CodingAgent, SubagentRole)>> {
    // We work out the new model of each role, and then change the tree.
    //
    // 1. We join each update with the role in the file and collect the roles
    //    that lack a model. This comes first, because a change that fails must
    //    leave the tree as it was.
    // 2. We change each role and list what became of its keys.

    // 1. join with the file
    let mut new_models = BTreeMap::new();
    let mut roles_without_model = Vec::new();
    for (&role, u) in updates {
        match (u, in_file.role_models.get(&role)) {
            (RoleModelUpdate::Replace(new), _) => {
                new_models.insert(role, new.clone());
            }
            (RoleModelUpdate::SetEffort(e), Some(old)) => {
                let new = RoleModel {
                    model: old.model.clone(),
                    effort: Some(*e),
                };
                new_models.insert(role, new);
            }
            (RoleModelUpdate::SetEffort(_), None) => roles_without_model.push(role),
        }
    }
    if !roles_without_model.is_empty() {
        return Err(roles_without_model);
    }

    // 2. change the tree
    let mut changes = Vec::new();
    for ((coding_agent, role), new) in new_models {
        let old = in_file.role_models.get(&(coding_agent, role));
        apply_role_change(f, coding_agent, role, &new, old);

        let section = OwnerSettingsKey::RoleModel { coding_agent, role }.key_path();
        // A call that names only an effort leaves the model alone, so the answer
        // does not list it.
        if let RoleModelUpdate::Replace(_) = updates[&(coding_agent, role)] {
            changes.push(AppliedSettingChange::Set {
                key: join_key_path(&section, MODEL_KEY),
                old_value: old.map(|m| m.model.as_str().to_owned()),
                new_value: new.model.as_str().to_owned(),
            });
        }
        let key = join_key_path(&section, EFFORT_KEY);
        let old_effort = old.and_then(|m| m.effort).map(|e| e.word().to_owned());
        match (new.effort, old_effort) {
            (Some(e), old_value) => changes.push(AppliedSettingChange::Set {
                key,
                old_value,
                new_value: e.word().to_owned(),
            }),
            // No assignment of the call names this effort, so the answer has to
            // say that it is gone.
            (None, Some(old_value)) => {
                changes.push(AppliedSettingChange::Removed { key, old_value });
            }
            (None, None) => {}
        }
    }
    Ok(changes)
}

/// Works out the change of the owner's settings file at `file` by `updates`.
/// Fails with `File` where `prepare_settings_change` fails, and with
/// `EffortWithoutModel`.
fn prepare_owner_change(
    file: &Path,
    updates: &BTreeMap<(CodingAgent, SubagentRole), RoleModelUpdate>,
) -> Result<(PreparedSettingsChange<OwnerSettings>, SettingsFileChanges), SettingsChangeError> {
    // The preparation returns only the settings after the change, so the closure
    // keeps the list with the old values here.
    let mut changes = Vec::new();
    let prepared = prepare_settings_change(file, parse_owner_settings_yaml, |f, in_file| {
        changes = apply_role_models_to_yaml(f, in_file, updates)?;
        Ok(())
    })
    .map_err(SettingsChangeError::File)?
    .map_err(|roles| SettingsChangeError::EffortWithoutModel {
        file: file.to_path_buf(),
        roles,
    })?;
    let settings_file = file.to_string_lossy().into_owned();
    Ok((
        prepared,
        SettingsFileChanges {
            settings_file,
            changes,
        },
    ))
}

/// Works out the change of the repository's settings file by the values `new`.
fn prepare_repository_change(
    c: &MainCheckoutPath,
    new: &LayeredSettings,
) -> Result<(PreparedSettingsChange<LayeredSettings>, SettingsFileChanges), SettingsChangeError> {
    let file = repository_settings_path(c);
    let mut changes = Vec::new();
    // The closure never fails, so its error has a type without a value, and the
    // pattern covers every inner result.
    let Ok(prepared) =
        prepare_settings_change(&file, parse_repository_settings_yaml, |f, in_file| {
            changes = apply_repository_settings_to_yaml(f, in_file, new);
            Ok::<(), Infallible>(())
        })
        .map_err(SettingsChangeError::File)?;
    let settings_file = file.to_string_lossy().into_owned();
    Ok((
        prepared,
        SettingsFileChanges {
            settings_file,
            changes,
        },
    ))
}

/// Sets the values of a call in their files: those of the owner in the file at
/// the given path, and those of a repository in the file of its main checkout.
/// A file for which the call has no value is not read. Keeps what the call does
/// not name, except the effort of a role that gets a model without one, and keeps
/// the comments that `prepare_settings_change` keeps. Returns the changes of the
/// owner's file first.
/// Every mistake is found before the first write. Where the second write fails,
/// the first file keeps its new values, and the same call can be sent again
/// (ADR-19).
#[expect(
    clippy::type_complexity,
    reason = "a type alias would hide that the updates are a map by agent and role"
)]
pub fn change_settings_files(
    owner: Option<(
        &Path,
        &BTreeMap<(CodingAgent, SubagentRole), RoleModelUpdate>,
    )>,
    repository: Option<(&MainCheckoutPath, &LayeredSettings)>,
) -> Result<Vec<SettingsFileChanges>, SettingsChangeError> {
    // We work out both changes before we write one.
    //
    // 1. We refuse a call for both files where the two paths lead to one file.
    //    This comes before the locks, because the wait for the second lock would
    //    never end.
    // 2. We prepare the change of each file, the owner's first. Every mistake
    //    that is left shows here, and both locks are held from here on.
    // 3. We write the files in the same order.

    // 1. compare the two paths
    if let (Some((owner_file, _)), Some((c, _))) = (owner, repository) {
        // A link may lead from one path to the other, so both are resolved first.
        // Two paths that differ only in case count as one file, as katai compares
        // paths on every system.
        let resolve = |p: &Path| canonicalize_existing_prefix(p).map_err(SettingsChangeError::File);
        let resolved_owner_file = resolve(owner_file)?;
        let resolved_repository_file = resolve(&repository_settings_path(c))?;
        if paths_eq_ignore_case(&resolved_owner_file, &resolved_repository_file) {
            return Err(SettingsChangeError::SameSettingsFile {
                file: owner_file.to_path_buf(),
            });
        }
    }

    // 2. prepare both changes
    // The lock of the repository's file makes the folder `.katai`, and a mistake
    // in the owner's file must leave no such folder. Any function that takes both
    // locks has to take them in this order, or two calls could wait for each
    // other.
    let owner_change = owner
        .map(|(file, updates)| prepare_owner_change(file, updates))
        .transpose()?;
    let repository_change = repository
        .map(|(c, new)| prepare_repository_change(c, new))
        .transpose()?;

    // 3. write both files
    // `write` returns whether the text changed. The answer does not need it,
    // because `changes` has the old and the new value of each setting.
    let mut file_changes = Vec::new();
    if let Some((prepared, changes)) = owner_change {
        prepared.write().map_err(SettingsChangeError::File)?;
        file_changes.push(changes);
    }
    if let Some((prepared, changes)) = repository_change {
        prepared.write().map_err(SettingsChangeError::File)?;
        file_changes.push(changes);
    }
    Ok(file_changes)
}

/// Returns the settings of the owner's scope for a session of `coding_agent`:
/// the model of each role that the owner's settings `s` name for it.
fn owner_scope_settings(s: &OwnerSettings, coding_agent: CodingAgent) -> LayeredSettings {
    let mut settings = LayeredSettings::default();
    for &role in SubagentRole::ALL {
        // The models of the other agents are left out. A role that this agent
        // has no model for is missing, whatever another agent has.
        if let Some(model) = s.role_models.get(&(coding_agent, role)) {
            settings
                .insert(SettingScope::Owner, model_setting(role), model.clone())
                .expect("the owner may give the model of a role");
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
    /// The agent of the calling session, whose models the owner's scope gives.
    pub coding_agent: CodingAgent,
    pub owner_settings_file: &'a Path,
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
    /// The owner's or the repository's settings file.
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

/// Reads the values of each scope for one lookup. A missing settings file
/// gives no value, and a missing plan is an error.
///
/// Fails with the first file that the system does not read or whose content
/// is wrong: the owner's file comes first, then the repository's, then the
/// plan. It hands no values on then, so that no lookup finds the value of a
/// wider scope instead (ADR-19).
pub fn load_layered_settings(s: SettingSources) -> Result<LayeredSettings, SettingsLoadError> {
    let owner = read_settings_file(s.owner_settings_file, parse_owner_settings)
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
    Ok(owner_scope_settings(&owner, s.coding_agent)
        .merge(repository)
        .merge(s.work_unit_settings)
        .merge(work_item))
}
