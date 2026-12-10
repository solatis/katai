//! Where katai keeps its files: the data folder and the settings file of
//! each system or below a home folder, the folder of a repository and of a
//! thread, and the write that replaces a file whole.

use std::env;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::{self, PathBuf};

use directories::BaseDirs;

/// The name of katai's folder inside each system folder, which is the
/// program's name.
const KATAI_FOLDER: &str = "katai";
/// The settings file's name, which ADR-7 gives, in the system's folder and
/// below a home.
const SETTINGS_FILE: &str = "config.yaml";
/// The data's own folder below a home, so that the settings file beside it
/// lies outside the folder that sessions may write.
const DATA_FOLDER: &str = "data";

/// What failed while katai found or wrote one of its places.
#[derive(Debug)]
pub enum FoldersError {
    /// The system named no home folder and no home was given, so no system
    /// folder can be found.
    NoHomeFolder,
    SettingsInsideData {
        settings_file: PathBuf,
        data_folder: PathBuf,
    },
    CurrentFolderUnreadable {
        given: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for FoldersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHomeFolder => write!(
                f,
                "the system names no home folder, so katai cannot find its folders; give --home or KATAI_HOME"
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
            Self::CurrentFolderUnreadable { given, source } => write!(
                f,
                "cannot make {} absolute, because the current folder cannot be read: {source}",
                given.display()
            ),
        }
    }
}

impl Error for FoldersError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CurrentFolderUnreadable { source, .. } => Some(source),
            Self::NoHomeFolder | Self::SettingsInsideData { .. } => None,
        }
    }
}

/// The values of `--home` and `--config`, or of `KATAI_HOME` and
/// `KATAI_CONFIG`, as they were given.
#[derive(Debug, Default, PartialEq)]
pub struct GivenPaths {
    pub home: Option<PathBuf>,
    pub config: Option<PathBuf>,
}

/// The folders that a user or a build moved katai to, each path non-empty
/// and absolute. Only this module builds one, from `GivenPaths`.
#[derive(Debug, PartialEq)]
pub struct Overrides {
    /// Everything moves below this folder: the data into `data/` and the
    /// settings file to `config.yaml`.
    home: Option<PathBuf>,
    /// The settings file, wherever the data lies.
    settings_file: Option<PathBuf>,
}

/// Drops an empty value, which is how a shell unsets a variable for one
/// command.
fn without_empty(g: GivenPaths) -> GivenPaths {
    let set = |p: Option<PathBuf>| p.filter(|p| !p.as_os_str().is_empty());
    GivenPaths {
        home: set(g.home),
        config: set(g.config),
    }
}

/// Combines the values of `--home` and `--config` with those of `KATAI_HOME`
/// and `KATAI_CONFIG`. An option beats its own variable, `--home` also beats
/// `KATAI_CONFIG`, and an empty value counts as unset.
fn combine(options: GivenPaths, variables: GivenPaths) -> GivenPaths {
    let o = without_empty(options);
    let v = without_empty(variables);
    // A build started with `--home` must not read the settings file that the
    // user's shell exports, so `KATAI_CONFIG` counts only without `--home`.
    let config_variable = if o.home.is_some() { None } else { v.config };
    GivenPaths {
        home: o.home.or(v.home),
        config: o.config.or(config_variable),
    }
}

/// Makes a given path absolute against the current folder, without touching
/// the disk, because the folder may not exist yet. Fixing it once lets the
/// process find the same files after it changes its folder.
fn make_absolute(p: PathBuf) -> Result<PathBuf, FoldersError> {
    path::absolute(&p).map_err(|source| FoldersError::CurrentFolderUnreadable { given: p, source })
}

/// Reads `KATAI_HOME` and `KATAI_CONFIG`, combines them with the values of
/// `--home` and `--config`, and makes each absolute against the current
/// folder. Fails with `CurrentFolderUnreadable` where the current folder
/// cannot be read.
pub fn read_overrides(options: GivenPaths) -> Result<Overrides, FoldersError> {
    let variables = GivenPaths {
        home: env::var_os("KATAI_HOME").map(PathBuf::from),
        config: env::var_os("KATAI_CONFIG").map(PathBuf::from),
    };
    let g = combine(options, variables);
    Ok(Overrides {
        home: g.home.map(make_absolute).transpose()?,
        settings_file: g.config.map(make_absolute).transpose()?,
    })
}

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

/// Finds katai's data folder and settings file from the overrides and the
/// system's folders. Fails with `NoHomeFolder` where a path needs the
/// system's folders and the system named none, and with
/// `SettingsInsideData` where the settings file lies inside the data folder.
pub fn katai_folders(
    o: &Overrides,
    system: Option<&SystemFolders>,
) -> Result<KataiFolders, FoldersError> {
    // Only a path that needs the system's folders fails where the system
    // named none, so a home alone works without them.
    let system = || system.ok_or(FoldersError::NoHomeFolder);
    // A home folder moves the data below it, and the system is not asked.
    let data_folder = match &o.home {
        Some(h) => h.join(DATA_FOLDER),
        None => system()?.data_folder.join(KATAI_FOLDER),
    };
    // A named settings file wins over the one of the home and the one of
    // the system.
    let settings_file = match (&o.settings_file, &o.home) {
        (Some(f), _) => f.clone(),
        (None, Some(h)) => h.join(SETTINGS_FILE),
        (None, None) => system()?
            .settings_folder
            .join(KATAI_FOLDER)
            .join(SETTINGS_FILE),
    };
    // Sessions may write the data folder. On Linux the two XDG folders can
    // be one, as `~/.x/katai/config.yaml` inside `~/.x/katai`, and
    // `--config` can name a file inside it.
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

    fn overrides(home: Option<&str>, settings_file: Option<&str>) -> Overrides {
        Overrides {
            home: home.map(PathBuf::from),
            settings_file: settings_file.map(PathBuf::from),
        }
    }

    fn given(home: Option<&str>, config: Option<&str>) -> GivenPaths {
        GivenPaths {
            home: home.map(PathBuf::from),
            config: config.map(PathBuf::from),
        }
    }

    #[test]
    fn katai_folders_place_data_and_settings_by_home_config_and_system() {
        let sys = || Some(system("/sys/data", "/sys/prefs"));
        let rows = [
            (
                "system folders only",
                overrides(None, None),
                sys(),
                Expected::Folders("/sys/data/katai", "/sys/prefs/katai/config.yaml"),
            ),
            (
                "home only",
                overrides(Some("/h"), None),
                sys(),
                Expected::Folders("/h/data", "/h/config.yaml"),
            ),
            (
                "config only",
                overrides(None, Some("/c/k.yaml")),
                sys(),
                Expected::Folders("/sys/data/katai", "/c/k.yaml"),
            ),
            (
                "home and config",
                overrides(Some("/h"), Some("/c/k.yaml")),
                sys(),
                Expected::Folders("/h/data", "/c/k.yaml"),
            ),
            (
                "home only without system folders",
                overrides(Some("/h"), None),
                None,
                Expected::Folders("/h/data", "/h/config.yaml"),
            ),
            (
                "home and config without system folders",
                overrides(Some("/h"), Some("/c/k.yaml")),
                None,
                Expected::Folders("/h/data", "/c/k.yaml"),
            ),
            (
                "config only without system folders",
                overrides(None, Some("/c/k.yaml")),
                None,
                Expected::NoHomeFolder,
            ),
            (
                "neither without system folders",
                overrides(None, None),
                None,
                Expected::NoHomeFolder,
            ),
            (
                "the system's two folders one",
                overrides(None, None),
                Some(system("/sys/x", "/sys/x")),
                Expected::SettingsInsideData,
            ),
            (
                "config inside the home's data",
                overrides(Some("/h"), Some("/h/data/k.yaml")),
                sys(),
                Expected::SettingsInsideData,
            ),
        ];
        for (name, o, s, expected) in rows {
            check(name, katai_folders(&o, s.as_ref()), &expected);
        }
    }

    #[test]
    fn combine_prefers_each_option_over_its_variable_and_home_over_katai_config() {
        let rows = [
            (
                "options only",
                given(Some("/oh"), Some("/oc")),
                given(None, None),
                given(Some("/oh"), Some("/oc")),
            ),
            (
                "variables only",
                given(None, None),
                given(Some("/vh"), Some("/vc")),
                given(Some("/vh"), Some("/vc")),
            ),
            (
                "--home with KATAI_HOME",
                given(Some("/oh"), None),
                given(Some("/vh"), None),
                given(Some("/oh"), None),
            ),
            (
                "--config with KATAI_CONFIG",
                given(None, Some("/oc")),
                given(None, Some("/vc")),
                given(None, Some("/oc")),
            ),
            // The user's shell exports KATAI_CONFIG, and a build from a
            // clone must not read that file.
            (
                "--home with KATAI_CONFIG",
                given(Some("/oh"), None),
                given(None, Some("/vc")),
                given(Some("/oh"), None),
            ),
            (
                "--config with KATAI_HOME",
                given(None, Some("/oc")),
                given(Some("/vh"), None),
                given(Some("/vh"), Some("/oc")),
            ),
            (
                "KATAI_HOME with KATAI_CONFIG",
                given(None, None),
                given(Some("/vh"), Some("/vc")),
                given(Some("/vh"), Some("/vc")),
            ),
            (
                "an empty variable",
                given(None, None),
                given(Some(""), Some("")),
                given(None, None),
            ),
        ];
        for (name, options, variables, expected) in rows {
            assert_eq!(combine(options, variables), expected, "{name}");
        }
    }
}
