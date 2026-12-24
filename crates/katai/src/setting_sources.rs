//! Where the values of the settings of a scope come from: the settings file of
//! a repository, in its main checkout (ADR-19).

use crate::folders::{MainCheckoutPath, repository_settings_path};
use crate::settings::{
    ParseError, SettingsError, parse_key, parse_root_mapping, parse_strict_yaml, read_settings_file,
};
use crate::stage_settings::{
    ALL_SETTINGS, LayeredSettings, SettingDefinition, SettingScope, describe_expected_value,
};
use crate::typed_key::UntypedKey;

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
/// Fails with the error of the form of the file, then with the first unknown
/// key, and then with the first wrong value in the order of `ALL_SETTINGS`.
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
