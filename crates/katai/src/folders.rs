//! Where katai keeps its files: the data folder and the settings file of
//! each system or below a home folder, the folder of a repository and of a
//! thread, and the write that replaces a file whole.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use directories::BaseDirs;

/// The name of katai's folder inside each system folder, which is the
/// program's name.
const KATAI_FOLDER: &str = "katai";
/// The settings file's name, which ADR-7 gives.
const SETTINGS_FILE: &str = "config.yaml";

/// What failed while katai found or wrote one of its places.
#[derive(Debug)]
pub enum FoldersError {
    /// The system named no home folder, so no system folder can be found.
    NoHomeFolder,
    SettingsInsideData {
        settings_file: PathBuf,
        data_folder: PathBuf,
    },
}

impl fmt::Display for FoldersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHomeFolder => write!(
                f,
                "the system names no home folder, so katai cannot find its folders"
            ),
            Self::SettingsInsideData {
                settings_file,
                data_folder,
            } => write!(
                f,
                "the settings file {} lies inside the data folder {}, which sessions may write",
                settings_file.display(),
                data_folder.display()
            ),
        }
    }
}

impl Error for FoldersError {}

/// The two folders of the system that katai's own folders go into.
pub struct SystemFolders {
    /// `$XDG_DATA_HOME` on Linux, `~/Library/Application Support` on macOS
    /// and `%LOCALAPPDATA%` on Windows.
    pub data_folder: PathBuf,
    /// `$XDG_CONFIG_HOME` on Linux, `~/Library/Preferences` on macOS and
    /// `%APPDATA%` on Windows. On each system it lies outside the data
    /// folder, which sessions may write (ADR-12).
    pub settings_folder: PathBuf,
}

/// Asks the system for its data and settings folders, or `None` where it
/// names no home folder.
pub fn find_system_folders() -> Option<SystemFolders> {
    BaseDirs::new().map(|b| SystemFolders {
        data_folder: b.data_local_dir().to_path_buf(),
        settings_folder: b.preference_dir().to_path_buf(),
    })
}

/// katai's data folder and its settings file, the file outside the folder.
/// Only `katai_folders` builds one, and `data_folder()` and
/// `settings_file()` read it.
#[derive(Debug, PartialEq)]
pub struct KataiFolders {
    data_folder: PathBuf,
    settings_file: PathBuf,
}

impl KataiFolders {
    pub fn data_folder(&self) -> &PathBuf {
        &self.data_folder
    }

    pub fn settings_file(&self) -> &PathBuf {
        &self.settings_file
    }
}

/// Finds katai's data folder and settings file in the system's folders.
/// Fails with `NoHomeFolder` where the system named none, and with
/// `SettingsInsideData` where the settings file lies inside the data folder.
pub fn katai_folders(system: Option<&SystemFolders>) -> Result<KataiFolders, FoldersError> {
    let s = system.ok_or(FoldersError::NoHomeFolder)?;
    let data_folder = s.data_folder.join(KATAI_FOLDER);
    let settings_file = s.settings_folder.join(KATAI_FOLDER).join(SETTINGS_FILE);
    // Sessions may write the data folder, and on Linux the two XDG folders
    // can be one, as `~/.x/katai/config.yaml` inside `~/.x/katai`.
    if settings_file.starts_with(&data_folder) {
        return Err(FoldersError::SettingsInsideData {
            settings_file,
            data_folder,
        });
    }
    Ok(KataiFolders {
        data_folder,
        settings_file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a row of a table expects of `katai_folders`.
    enum Expected {
        Folders(&'static str, &'static str),
        NoHomeFolder,
        SettingsInsideData,
    }

    fn system(data: &str, settings: &str) -> SystemFolders {
        SystemFolders {
            data_folder: PathBuf::from(data),
            settings_folder: PathBuf::from(settings),
        }
    }

    fn check(name: &str, got: Result<KataiFolders, FoldersError>, expected: &Expected) {
        match (got, expected) {
            (Ok(f), Expected::Folders(data, settings)) => {
                assert_eq!(f.data_folder(), &PathBuf::from(data), "{name}");
                assert_eq!(f.settings_file(), &PathBuf::from(settings), "{name}");
            }
            (Err(FoldersError::NoHomeFolder), Expected::NoHomeFolder)
            | (Err(FoldersError::SettingsInsideData { .. }), Expected::SettingsInsideData) => {}
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }

    #[test]
    fn katai_folders_place_data_and_settings_by_system() {
        let rows = [
            (
                "system folders",
                Some(system("/sys/data", "/sys/prefs")),
                Expected::Folders("/sys/data/katai", "/sys/prefs/katai/config.yaml"),
            ),
            ("no system folders", None, Expected::NoHomeFolder),
            (
                "the system's two folders one",
                Some(system("/sys/x", "/sys/x")),
                Expected::SettingsInsideData,
            ),
        ];
        for (name, s, expected) in rows {
            check(name, katai_folders(s.as_ref()), &expected);
        }
    }
}
