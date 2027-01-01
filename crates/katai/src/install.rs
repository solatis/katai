//! Installs katai into coding agents and takes it back. `install.json` in the
//! data folder records what an install wrote, so that a later run changes only
//! what is katai's (ADR-12).

use std::collections::BTreeSet;
use std::collections::btree_map::{BTreeMap, Entry};
use std::error::Error;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::adapter::{AgentFolders, CodingAgent};
use crate::agent_files::{build_agent_files, find_standards_folder, hash_agent_files};
use crate::agent_settings::{
    AgentSettingsParseError, RequiredAgentSetting, WrittenAgentSetting, add_setting, has_setting,
    revert_setting,
};
use crate::client::{ClientError, REQUEST_TIMEOUT, discover_server};
use crate::event::Sha256Hex;
use crate::files::{
    DiskEntry, FileError, KataiPaths, LockedFile, ResolvedPath, canonicalize_parent,
    install_manifest_path, lock_for_edit, make_folder, parent_folder, read_disk_entry, read_file,
    remove_file_and_empty_folders, resolve_folder, write_atomic,
};
use crate::log::KATAI_VERSION;
use crate::programs::escape_control_characters;
use crate::repository_location::read_repository_around;
use crate::settings::{SettingsFileError, lock_settings_file, read_settings_file};
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// A file that katai wrote.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstalledFile {
    /// The hash of what katai wrote. A file with another hash counts as changed by
    /// the owner, unless it already has the bytes that an install would write.
    sha256: Sha256Hex,
    /// The agents that read the file, for an uninstall of one agent. Two agents
    /// read one file where an owner linked their skills folders, and the file
    /// goes with the last of them.
    agents: BTreeSet<CodingAgent>,
}

/// What katai wrote into one settings file.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstalledSettings {
    agent: CodingAgent,
    written: Vec<WrittenAgentSetting>,
}

/// What katai wrote into the agents, as `install.json` keeps it. A later install
/// or uninstall reads it to change only what katai wrote.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallManifest {
    /// Each file that katai wrote, by its absolute path without links. A file
    /// that is not here is the owner's.
    files: BTreeMap<String, InstalledFile>,
    /// What katai wrote into each settings file, by the file's absolute path, in
    /// which only the last name can be a link. An agent has several files here
    /// where the owner moved its folder with a variable. A setting that is not here
    /// is the owner's.
    settings: BTreeMap<String, InstalledSettings>,
}

/// Returns each file of `installed` that the agent `a` reads, by its path.
fn select_files_of_agent(
    installed: &BTreeMap<String, InstalledFile>,
    a: CodingAgent,
) -> impl Iterator<Item = (&String, &InstalledFile)> {
    installed.iter().filter(move |(_, f)| f.agents.contains(&a))
}

/// Returns the files of `files` by their resolved paths. Each comes with its
/// path in the manifest and then its resolved one. Two files with one resolved path
/// become one, with the agents of both.
fn merge_by_resolved_path(
    files: Vec<(String, String, InstalledFile)>,
) -> BTreeMap<String, InstalledFile> {
    // A file whose path in the manifest is still right comes first, because its hash
    // is that of the file that is there.
    let (unchanged, moved): (Vec<_>, Vec<_>) = files
        .into_iter()
        .partition(|(manifest_path, resolved_path, _)| manifest_path == resolved_path);
    let mut merged: BTreeMap<String, InstalledFile> = BTreeMap::new();
    for (_, path, f) in unchanged.into_iter().chain(moved) {
        match merged.entry(path) {
            Entry::Vacant(e) => {
                e.insert(f);
            }
            // The first hash counts, also of two moved files. Where it is not that of
            // the file that is there, the install finds a conflict and does not
            // overwrite the file.
            Entry::Occupied(mut e) => e.get_mut().agents.extend(f.agents),
        }
    }
    merged
}

/// Returns the settings files of `settings` by their resolved paths, without
/// those that are gone. Two files with one resolved path become one, with the
/// settings of both.
fn resolve_settings_paths(
    settings: BTreeMap<String, InstalledSettings>,
) -> BTreeMap<String, InstalledSettings> {
    let mut resolved: BTreeMap<String, InstalledSettings> = BTreeMap::new();
    for (path, s) in settings {
        // A file that is gone has no setting of katai any more. An uninstall that
        // took its lock would make a folder again that the owner deleted. After an
        // error the file stays here, and its read then fails with that error.
        if !Path::new(&path).try_exists().unwrap_or(true) {
            continue;
        }
        let path = canonicalize_parent(Path::new(&path)).unwrap_or(path);
        match resolved.entry(path) {
            Entry::Vacant(e) => {
                e.insert(s);
            }
            // A setting that both have is one setting of the file, so the owner is
            // asked about it once.
            Entry::Occupied(mut e) => {
                let written = &mut e.get_mut().written;
                for w in s.written {
                    if !written.contains(&w) {
                        written.push(w);
                    }
                }
            }
        }
    }
    resolved
}

impl InstallManifest {
    /// Returns the manifest with the path of each file as it resolves now, and
    /// without the settings files that are gone. A file that the manifest had by
    /// two paths has one entry afterwards, with what both had.
    fn with_resolved_paths(self) -> Self {
        // The owner can move or link a folder after an install, and the path in the
        // manifest then leads to its file through a link. The files that the agent
        // gets have resolved paths. Without this step one file would have two paths.
        // The file at the resolved path would look like one of the owner's and stop
        // the run, and a run with `force` could write it and then remove it by the
        // path in the manifest.
        let resolved = self
            .files
            .into_iter()
            .map(|(path, f)| {
                // A path that does not resolve stays as it is. Where it goes through
                // a link to nothing, its file counts as missing, and an uninstall
                // still takes it out of the manifest.
                let resolved_path =
                    canonicalize_parent(Path::new(&path)).unwrap_or_else(|_| path.clone());
                (path, resolved_path, f)
            })
            .collect();
        Self {
            files: merge_by_resolved_path(resolved),
            settings: resolve_settings_paths(self.settings),
        }
    }

    /// Says whether the files of the agent `a` differ from those with the hashes
    /// `current`, which are sorted. An agent without a file has none that differ.
    fn has_outdated_files(&self, a: CodingAgent, current: &[Sha256Hex]) -> bool {
        // The paths are not compared. A variable such as `CLAUDE_CONFIG_DIR` moves
        // the agent's folder, and a command in a session may not see the variable.
        // The paths would then differ although the files are the same.
        let mut installed: Vec<_> = select_files_of_agent(&self.files, a)
            .map(|(_, f)| f.sha256.clone())
            .collect();
        installed.sort();
        !installed.is_empty() && installed != current
    }

    /// Adds the file at `path`, which katai wrote with the hash `sha256` and the
    /// agent `a` reads. A file that is here already gets the new hash and keeps its
    /// other agents.
    fn add_file(&mut self, path: &str, sha256: &Sha256Hex, a: CodingAgent) {
        let f = self
            .files
            .entry(path.to_owned())
            .or_insert_with(|| InstalledFile {
                sha256: sha256.clone(),
                agents: BTreeSet::new(),
            });
        f.sha256 = sha256.clone();
        f.agents.insert(a);
    }

    /// Says whether an agent other than `a` reads the file at `path`.
    fn has_other_agent(&self, path: &str, a: CodingAgent) -> bool {
        self.files
            .get(path)
            .is_some_and(|f| f.agents.iter().any(|other| *other != a))
    }

    /// Takes the agent `a` off the file at `path`. A file without an agent
    /// leaves the manifest.
    fn release_file(&mut self, path: &str, a: CodingAgent) {
        let f = self
            .files
            .get_mut(path)
            .expect("a run releases only a file that the manifest has");
        f.agents.remove(&a);
        if f.agents.is_empty() {
            self.files.remove(path);
        }
    }
}

/// Why an install stopped. Each text is one line.
#[derive(Debug)]
pub enum InstallError {
    File(FileError),
    /// `install.json` at `path` does not read as a manifest.
    InvalidManifest {
        path: PathBuf,
        source: serde_json::Error,
    },
    /// The settings file of an agent cannot be read or locked. A write of it that
    /// fails is a `File`.
    SettingsFile(SettingsFileError),
    /// The settings file of an agent at `path` does not read, so katai cannot
    /// change it.
    InvalidAgentSettings {
        path: PathBuf,
        source: AgentSettingsParseError,
    },
    /// The owner's answer on the settings cannot be read. The command asks before
    /// the first change.
    UnreadableAnswer(io::Error),
    /// The files that stood in the way of an install or an uninstall, because
    /// katai did not write them or the owner changed them. They are listed for each
    /// agent. The command ends with this error where an `InstallReport` has
    /// conflicts and the run did not fail. After a failure it prints the conflicts
    /// as a warning.
    Conflicts(BTreeMap<CodingAgent, Vec<String>>),
}

/// Returns the agents of `conflicts` with their files, as
/// `claude-code: /a/b, /a/c; codex: /d/e`.
fn format_conflicts(conflicts: &BTreeMap<CodingAgent, Vec<String>>) -> String {
    let agents: Vec<_> = conflicts
        .iter()
        .map(|(a, paths)| format!("{}: {}", a.word(), paths.join(", ")))
        .collect();
    agents.join("; ")
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::File(e) => e.to_string(),
            Self::InvalidManifest { path, source } => format!(
                "the record of the installed files {} cannot be read: {source}",
                path.display()
            ),
            Self::SettingsFile(e) => e.to_string(),
            Self::InvalidAgentSettings { path, source } => {
                format!("{}: {source}", path.display())
            }
            Self::UnreadableAnswer(e) => {
                format!("the answer cannot be read, so nothing was changed: {e}")
            }
            Self::Conflicts(conflicts) => format!(
                "katai did not write these files, or they were changed since, so it left their agents as they were: {}. Move the files away, or give --force, which does not replace a folder or a link",
                format_conflicts(conflicts)
            ),
        };
        // The name of a folder can hold a line feed, and the error is one line.
        f.write_str(&escape_control_characters(&text))
    }
}

impl Error for InstallError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::File(e) => Some(e),
            Self::InvalidManifest { source, .. } => Some(source),
            Self::SettingsFile(e) => Some(e),
            Self::InvalidAgentSettings { source, .. } => Some(source),
            Self::UnreadableAnswer(e) => Some(e),
            Self::Conflicts(_) => None,
        }
    }
}

/// Reads `bytes`, the content of the manifest at `path`. A missing file, which
/// is `None`, reads as an empty manifest. Fails with `InvalidManifest`.
fn parse_install_manifest(
    path: &Path,
    bytes: Option<&[u8]>,
) -> Result<InstallManifest, InstallError> {
    bytes.map_or_else(
        || Ok(InstallManifest::default()),
        |b| {
            serde_json::from_slice(b).map_err(|source| InstallError::InvalidManifest {
                path: path.to_path_buf(),
                source,
            })
        },
    )
}

/// What an install does at one path for one agent.
#[derive(Debug, PartialEq)]
enum FileChange {
    Write(Vec<u8>),
    /// The agent gives the file up. The file goes with its last agent.
    Release,
}

/// Decides which files to write and which to release, so that the agent `a` has
/// the files `wanted` and no other file that `installed` names for it. `on_disk`
/// has an entry for each of these paths. Returns the change of each path that
/// needs one, or every path that is in conflict. With `force` only a path whose
/// entry is `Other` is in conflict.
fn decide_file_changes(
    a: CodingAgent,
    wanted: BTreeMap<String, Vec<u8>>,
    installed: &BTreeMap<String, InstalledFile>,
    on_disk: &BTreeMap<String, DiskEntry>,
    force: bool,
) -> Result<BTreeMap<String, FileChange>, Vec<String>> {
    // We ask the same questions of each path that the agent gets or has, and the
    // first case that applies decides.
    //
    // A file that already has the wanted bytes comes before the case that looks at
    // `force`. It would otherwise be a conflict where the manifest has another hash
    // for it. A file is the owner's where the manifest does not have it or has
    // another hash for it, and only `force` changes it (ADR-12).

    // Each path has the bytes that the agent gets there, or `None` where the
    // agent has the file and gets it no more.
    let mut targets: BTreeMap<String, Option<Vec<u8>>> = wanted
        .into_iter()
        .map(|(path, bytes)| (path, Some(bytes)))
        .collect();
    for (path, _) in select_files_of_agent(installed, a) {
        targets.entry(path.clone()).or_insert(None);
    }

    let mut changes = BTreeMap::new();
    let mut conflicts = Vec::new();
    for (path, target) in targets {
        let installed_hash = installed.get(&path).map(|f| &f.sha256);
        match &on_disk[&path] {
            // `force` changes nothing here. A write cannot replace a folder, and it
            // would replace a link and leave its target.
            DiskEntry::Other => conflicts.push(path),
            // The manifest can have another hash after a run that wrote the file and
            // could not write the manifest.
            DiskEntry::File(bytes)
                if installed_hash.is_some() && target.as_ref() == Some(bytes) => {}
            DiskEntry::File(bytes) if !force && installed_hash != Some(&Sha256Hex::of(bytes)) => {
                conflicts.push(path);
            }
            // A missing file that the agent gets no more still needs its
            // `Release`, which takes the agent out of the manifest.
            DiskEntry::Missing | DiskEntry::File(_) => {
                changes.insert(path, target.map_or(FileChange::Release, FileChange::Write));
            }
        }
    }
    if conflicts.is_empty() {
        Ok(changes)
    } else {
        Err(conflicts)
    }
}

/// Whether a run installs or uninstalls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InstallOperation {
    Install,
    Uninstall,
}

/// What a run changes in the files of one agent.
#[derive(Debug)]
struct PreparedFiles {
    /// The hash of each file that the agent gets, by the file's path, also of a
    /// file that needs no change.
    wanted_hashes: BTreeMap<String, Sha256Hex>,
    changes: BTreeMap<String, FileChange>,
}

/// Reads the files on the disk that the agent `a` has or gets, and passes them to
/// `decide_file_changes`. The inner error has the paths in conflict. Fails where a
/// file cannot be read.
fn prepare_files(
    a: CodingAgent,
    wanted: BTreeMap<String, Vec<u8>>,
    installed: &BTreeMap<String, InstalledFile>,
    force: bool,
) -> Result<Result<PreparedFiles, Vec<String>>, FileError> {
    let wanted_hashes = wanted
        .iter()
        .map(|(path, bytes)| (path.clone(), Sha256Hex::of(bytes)))
        .collect();
    let on_disk = wanted
        .keys()
        .chain(select_files_of_agent(installed, a).map(|(path, _)| path))
        .map(|path| Ok((path.clone(), read_disk_entry(Path::new(path))?)))
        .collect::<Result<_, FileError>>()?;
    let changes = decide_file_changes(a, wanted, installed, &on_disk, force);
    Ok(changes.map(|changes| PreparedFiles {
        wanted_hashes,
        changes,
    }))
}

/// What a run does to one settings file of an agent.
#[derive(Debug)]
enum SettingsChange {
    /// katai needs these settings, and the file does not have them.
    Add(Vec<RequiredAgentSetting>),
    /// katai wrote these settings, and the file still has them.
    TakeBack(Vec<WrittenAgentSetting>),
}

/// A settings file of an agent, and what a run does to it.
#[derive(Debug)]
struct PreparedSettings {
    /// The path of the file in the form that the manifest has.
    file: String,
    change: SettingsChange,
}

/// Returns the settings of `settings` for which `is_selected` returns true.
/// `is_selected` gets the text of the settings file at `file` and one setting. Fails
/// with `SettingsFile` or with `InvalidAgentSettings`.
fn select_settings<T>(
    file: &Path,
    settings: Vec<T>,
    is_selected: impl Fn(&str, &T) -> Result<bool, AgentSettingsParseError>,
) -> Result<Vec<T>, InstallError> {
    // An uninstall that takes no setting back does not read the file, so a file
    // that does not parse does not stop it.
    if settings.is_empty() {
        return Ok(settings);
    }
    let text =
        read_settings_file(file, |t| Ok(t.to_owned())).map_err(InstallError::SettingsFile)?;
    let mut selected = Vec::new();
    for s in settings {
        let is_one =
            is_selected(&text, &s).map_err(|source| InstallError::InvalidAgentSettings {
                path: file.to_path_buf(),
                source,
            })?;
        if is_one {
            selected.push(s);
        }
    }
    Ok(selected)
}

/// Decides what an install adds to the settings file `file` of an agent, which
/// needs the settings `required`. Fails with `File` where the folder of the file
/// cannot be resolved, and as `select_settings` does.
fn prepare_added_settings(
    file: &Path,
    required: Vec<RequiredAgentSetting>,
) -> Result<PreparedSettings, InstallError> {
    let missing = select_settings(file, required, |text, r| {
        Ok(!has_setting(text, &r.setting)?)
    })?;
    Ok(PreparedSettings {
        file: canonicalize_parent(file).map_err(InstallError::File)?,
        change: SettingsChange::Add(missing),
    })
}

/// Decides what an uninstall takes back from each settings file of `settings` that
/// is one of the agent `a`. Fails as `select_settings` does.
fn prepare_reverted_settings(
    a: CodingAgent,
    settings: &BTreeMap<String, InstalledSettings>,
) -> Result<Vec<PreparedSettings>, InstallError> {
    settings
        .iter()
        .filter(|(_, s)| s.agent == a)
        .map(|(file, s)| {
            // What can be reverted is still there as katai wrote it.
            let written = select_settings(Path::new(file), s.written.clone(), |text, w| {
                Ok(revert_setting(text, w)?.is_some())
            })?;
            Ok(PreparedSettings {
                file: file.clone(),
                change: SettingsChange::TakeBack(written),
            })
        })
        .collect()
}

/// What a run did with a file on the disk.
#[derive(Debug, PartialEq)]
pub enum FileOutcome {
    Written,
    /// The file is gone, also where the owner had removed it before the run.
    Removed,
}

/// A file that a run changed on the disk.
#[derive(Debug, PartialEq)]
pub struct AppliedFileChange {
    pub agent: CodingAgent,
    pub path: String,
    pub outcome: FileOutcome,
}

/// What a run did with a setting of an agent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AgentSettingOutcome {
    Written,
    TakenBack,
}

/// A setting that a run wrote into an agent's settings file, or took back.
#[derive(Debug, PartialEq)]
pub struct AppliedAgentSettingChange {
    pub agent: CodingAgent,
    /// What the setting is for, in words for the owner.
    pub reason: String,
    pub outcome: AgentSettingOutcome,
}

/// What one run did.
#[derive(Debug)]
pub struct InstallReport {
    /// The files that were changed, also where the run then failed.
    pub file_changes: Vec<AppliedFileChange>,
    /// The settings that were changed, also where the run then failed.
    pub setting_changes: Vec<AppliedAgentSettingChange>,
    /// The agents that the run left as they were, each with its files in conflict.
    pub conflicts: BTreeMap<CodingAgent, Vec<String>>,
    /// How the run ended, with the error at which it stopped. A conflict is no
    /// error here.
    pub result: Result<(), InstallError>,
}

/// The owner's answer to the one yes-or-no question on all settings that need
/// consent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Consent {
    /// The owner said yes, or katai had nothing to ask.
    Given,
    Refused,
    /// Nobody could answer, because standard input is no terminal.
    NotAsked,
}

impl Consent {
    /// Says whether a run changes a setting after this answer. A setting that needs
    /// no consent is changed after every answer.
    fn allows(self, needs_consent: bool) -> bool {
        self == Self::Given || !needs_consent
    }
}

impl SettingsChange {
    /// Returns the change with only the settings that a run may change after the
    /// answer `c`.
    fn allowed_by(self, c: Consent) -> Self {
        match self {
            Self::Add(mut missing) => {
                missing.retain(|r| c.allows(r.needs_consent));
                Self::Add(missing)
            }
            Self::TakeBack(mut written) => {
                written.retain(|w| c.allows(w.needs_consent));
                Self::TakeBack(written)
            }
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Add(missing) => missing.is_empty(),
            Self::TakeBack(written) => written.is_empty(),
        }
    }
}

/// Makes the changes `p` of the agent `a`, and updates `m` after each one. Adds
/// each file that it wrote or removed to `applied`. Fails with the error of the
/// first change that fails.
fn apply_file_changes(
    m: &mut InstallManifest,
    applied: &mut Vec<AppliedFileChange>,
    a: CodingAgent,
    p: PreparedFiles,
) -> Result<(), FileError> {
    for (path, change) in p.changes {
        let target = Path::new(&path);
        let outcome = match change {
            FileChange::Write(bytes) => {
                make_folder(parent_folder(target))?;
                write_atomic(target, &bytes)?;
                m.add_file(&path, &p.wanted_hashes[&path], a);
                FileOutcome::Written
            }
            // The manifest is asked here and not at the decision, because the
            // agents before this one changed it. An uninstall of two agents that
            // read one file removes it at the second.
            FileChange::Release if m.has_other_agent(&path, a) => {
                m.release_file(&path, a);
                continue;
            }
            FileChange::Release => {
                // The file leaves the manifest only once it is gone. After a
                // removal that failed, the next run would otherwise take it for
                // the owner's.
                remove_file_and_empty_folders(target)?;
                m.release_file(&path, a);
                FileOutcome::Removed
            }
        };
        applied.push(AppliedFileChange {
            agent: a,
            path,
            outcome,
        });
    }
    // A file that needed no write can still be new to this agent, as where the
    // owner linked its skills folder to that of an agent that has the files.
    for (path, sha256) in &p.wanted_hashes {
        m.add_file(path, sha256, a);
    }
    Ok(())
}

/// The text of a settings file after a run changed it.
struct ChangedSettingsText {
    text: String,
    /// What katai wrote into the text, in this run and before.
    written: Vec<WrittenAgentSetting>,
    /// What each setting that this run wrote or took back is for, in words for the
    /// owner.
    reasons: Vec<String>,
}

/// Makes the change `change`, which the answer `consent` allows, to the text of a
/// settings file, into which katai wrote `written_before` in earlier runs. The answer
/// also decides what stays in the manifest after an uninstall. Fails as
/// `add_setting` and `revert_setting` do.
fn change_agent_settings_text(
    text: &str,
    change: &SettingsChange,
    written_before: &[WrittenAgentSetting],
    consent: Consent,
) -> Result<ChangedSettingsText, AgentSettingsParseError> {
    let mut c = ChangedSettingsText {
        text: text.to_owned(),
        written: Vec::new(),
        reasons: Vec::new(),
    };
    for w in written_before {
        let stays_in_manifest = match change {
            // A setting stays while the text holds it, also where this install does
            // not need it, so that a later uninstall can take it back (ADR-12). One
            // that the owner took out leaves the manifest. Where the owner writes it
            // again later, it is theirs.
            SettingsChange::Add(_) => true,
            // A setting stays only where nobody could answer. The text then still
            // holds the settings that need a yes, and the next uninstall in a terminal
            // asks about them. After a yes they are gone, and after a no they are the
            // owner's.
            SettingsChange::TakeBack(_) => w.needs_consent && consent == Consent::NotAsked,
        };
        // Only a text that still holds what katai wrote can be reverted.
        if stays_in_manifest && revert_setting(text, w)?.is_some() {
            c.written.push(w.clone());
        }
    }
    match change {
        SettingsChange::Add(missing) => {
            for r in missing {
                // The text can have the setting since the owner was asked.
                if let Some((new_text, w)) = add_setting(&c.text, r)? {
                    c.text = new_text;
                    c.reasons.push(w.reason.clone());
                    c.written.push(w);
                }
            }
        }
        SettingsChange::TakeBack(written) => {
            for w in written {
                // The owner can have changed the setting since they were asked.
                if let Some(new_text) = revert_setting(&c.text, w)? {
                    c.text = new_text;
                    c.reasons.push(w.reason.clone());
                }
            }
        }
    }
    Ok(c)
}

/// Changes one settings file of the agent `a` and its entry in `m`, as far as the
/// answer `consent` allows it, and adds each setting that it wrote or took back to
/// `applied`. Fails with `SettingsFile`, with `File` or with `InvalidAgentSettings`,
/// and the entry then stays as it was.
fn edit_settings_file(
    m: &mut InstallManifest,
    applied: &mut Vec<AppliedAgentSettingChange>,
    a: CodingAgent,
    s: PreparedSettings,
    consent: Consent,
) -> Result<(), InstallError> {
    let written_before = m
        .settings
        .get(&s.file)
        .map_or(&[][..], |i| i.written.as_slice());
    let file = Path::new(&s.file);
    let change = s.change.allowed_by(consent);
    // Without this, a run that changes no setting would leave a lock file beside
    // the settings file. Where the manifest has a setting of the file, the run goes on
    // also without a change, because the owner may have taken the setting out, and it
    // then leaves the manifest.
    if written_before.is_empty() && change.is_empty() {
        return Ok(());
    }
    // The file is read again under its lock, because the owner or the agent may
    // have changed it while the question waited (ADR-25).
    let (locked, text) = lock_settings_file(file).map_err(InstallError::SettingsFile)?;
    let changed =
        change_agent_settings_text(&text, &change, written_before, consent).map_err(|source| {
            InstallError::InvalidAgentSettings {
                path: file.to_path_buf(),
                source,
            }
        })?;
    if changed.text != text {
        // A file that only katai filled goes with its settings. A link stays with an
        // empty file, because it would otherwise lead to nothing.
        let done = if changed.text.is_empty() && !file.is_symlink() {
            locked.remove()
        } else {
            locked.replace(changed.text.as_bytes())
        };
        done.map_err(InstallError::File)?;
    }
    if changed.written.is_empty() {
        m.settings.remove(&s.file);
    } else {
        let written = changed.written;
        m.settings
            .insert(s.file, InstalledSettings { agent: a, written });
    }
    let outcome = match change {
        SettingsChange::Add(_) => AgentSettingOutcome::Written,
        SettingsChange::TakeBack(_) => AgentSettingOutcome::TakenBack,
    };
    applied.extend(
        changed
            .reasons
            .into_iter()
            .map(|reason| AppliedAgentSettingChange {
                agent: a,
                reason,
                outcome,
            }),
    );
    Ok(())
}

/// What a run changes in one agent.
#[derive(Debug)]
struct PreparedAgent {
    files: PreparedFiles,
    settings: Vec<PreparedSettings>,
}

/// An install or an uninstall that is decided and changed nothing yet. Every
/// agent is read and decided before the first write, so a file that cannot be
/// read stops the run before it changes an agent. It holds the lock of the
/// manifest until it is applied or dropped.
#[derive(Debug)]
pub struct PreparedInstall {
    manifest_file: LockedFile,
    manifest: InstallManifest,
    /// The changes of each agent, or its files in conflict.
    agents: BTreeMap<CodingAgent, Result<PreparedAgent, Vec<String>>>,
}

/// Decides what an install or an uninstall changes in each agent of `folders`,
/// and changes nothing in them. An install also lets an agent whose sandbox keeps
/// git folders read-only write the git folder `common_git_folder`, because a session
/// could not commit there otherwise. With `force` the changes
/// include files that katai did not write or that the owner changed. Without it such
/// a file is a conflict, and its agent gets no change. Fails with
/// `InvalidManifest` where the manifest in the data folder of `f` does not read.
/// Fails with `File` where the manifest cannot be locked, or a file or the folder
/// of one cannot be read. Fails with `SettingsFile` or `InvalidAgentSettings` where
/// the settings file of an agent does not read.
pub fn prepare_install(
    f: &KataiPaths,
    folders: &BTreeMap<CodingAgent, AgentFolders>,
    common_git_folder: Option<&ResolvedPath>,
    operation: InstallOperation,
    force: bool,
) -> Result<PreparedInstall, InstallError> {
    let manifest_path = install_manifest_path(f.data_folder());
    // The lock is taken before the read of the manifest and held until its
    // write, so that two installs at once do not lose each other's entries
    // (ADR-25).
    let manifest_file = lock_for_edit(&manifest_path).map_err(InstallError::File)?;
    let manifest =
        parse_install_manifest(&manifest_path, manifest_file.bytes())?.with_resolved_paths();
    // The lock of the manifest made the data folder where it was missing.
    let data_folder = resolve_folder(f.data_folder()).map_err(InstallError::File)?;
    let mut agents = BTreeMap::new();
    for (&a, agent_folders) in folders {
        let wanted = match operation {
            InstallOperation::Install => {
                build_agent_files(a, agent_folders).map_err(InstallError::File)?
            }
            // An uninstall is an install of nothing (ADR-12), so every file of
            // the agent goes that the manifest has.
            InstallOperation::Uninstall => BTreeMap::new(),
        };
        let prepared =
            prepare_files(a, wanted, &manifest.files, force).map_err(InstallError::File)?;
        let prepared = match prepared {
            // The settings of an agent in conflict stay as they are too, because its
            // run writes nothing (ADR-12).
            Err(paths) => Err(paths),
            Ok(files) => {
                let settings = match operation {
                    // A settings file in a folder that the agent used before keeps
                    // its settings until an uninstall (ADR-12).
                    InstallOperation::Install => {
                        let standards_folder =
                            find_standards_folder(a, agent_folders).map_err(InstallError::File)?;
                        vec![prepare_added_settings(
                            &a.settings_file(agent_folders),
                            a.required_settings(&data_folder, &standards_folder, common_git_folder),
                        )?]
                    }
                    InstallOperation::Uninstall => {
                        prepare_reverted_settings(a, &manifest.settings)?
                    }
                };
                Ok(PreparedAgent { files, settings })
            }
        };
        agents.insert(a, prepared);
    }
    Ok(PreparedInstall {
        manifest_file,
        manifest,
        agents,
    })
}

impl PreparedInstall {
    /// Returns the lines that the owner decides on, each with the settings file: for
    /// an install each setting that an agent misses, and for an uninstall each that
    /// katai wrote and that is still there. A setting that needs no consent has no
    /// line. The list is empty where there is nothing to ask.
    pub fn consent_lines(&self) -> Vec<String> {
        self.agents
            .values()
            // An agent in conflict has no line, because the run leaves it as it is.
            .flatten()
            .flat_map(|p| &p.settings)
            .flat_map(|s| {
                let reasons: Vec<_> = match &s.change {
                    SettingsChange::Add(missing) => missing
                        .iter()
                        .filter(|r| r.needs_consent)
                        .map(|r| &r.reason)
                        .collect(),
                    SettingsChange::TakeBack(written) => written
                        .iter()
                        .filter(|w| w.needs_consent)
                        .map(|w| &w.reason)
                        .collect(),
                };
                reasons.into_iter().map(|r| format!("{}: {r}", s.file))
            })
            // The name of a folder can hold a line feed, and a setting is one line.
            .map(|l| escape_control_characters(&l))
            .collect()
    }

    /// Makes the changes and writes the manifest. `consent` is the owner's answer on
    /// the lines of `consent_lines`. The report names the files of each agent in
    /// conflict, which stays as it was. Where a file or a setting cannot be changed,
    /// the report has the error beside the changes that were made before it, and the
    /// manifest has these too.
    pub fn apply(mut self, consent: Consent) -> InstallReport {
        // We make one change after the other and write the manifest once, because
        // its write gives back the lock that the run holds (ADR-25).
        //
        // 1. We put the agents in conflict aside, change the others and stop at the
        //    first change that fails. In an install the files of an agent come before
        //    its settings, because a setting alone is of no use. An uninstall has the
        //    same order, and where it stops between the two, the settings stay
        //    in the manifest for the next one.
        // 2. We write the manifest also after a failure. A file that is written
        //    and not in the manifest would be a conflict for the next install, and no
        //    uninstall would take back a setting that is not there.

        // 1. change each agent
        let mut conflicts = BTreeMap::new();
        let mut prepared_agents = Vec::new();
        for (a, prepared) in self.agents {
            match prepared {
                Ok(p) => prepared_agents.push((a, p)),
                Err(paths) => {
                    conflicts.insert(a, paths);
                }
            }
        }
        let mut file_changes = Vec::new();
        let mut setting_changes = Vec::new();
        let m = &mut self.manifest;
        let result = prepared_agents.into_iter().try_for_each(|(a, p)| {
            apply_file_changes(m, &mut file_changes, a, p.files).map_err(InstallError::File)?;
            p.settings
                .into_iter()
                .try_for_each(|s| edit_settings_file(m, &mut setting_changes, a, s, consent))
        });

        // 2. write the manifest
        let bytes = serde_json::to_vec_pretty(&self.manifest)
            .expect("the manifest of an install encodes as JSON");
        let manifest_written = self
            .manifest_file
            .replace(&bytes)
            .map_err(InstallError::File);
        // Where both failed, the owner gets the error of the change. It came first,
        // and the write of the manifest can fail for the same cause, as on a full
        // disk.
        InstallReport {
            file_changes,
            setting_changes,
            conflicts,
            result: result.and(manifest_written),
        }
    }
}

/// Returns the line that an install of the version `own` ends with: that
/// `katai serve` has to be started where no server runs, or started again where
/// the server has the lower version `running`. Returns none where a server of
/// this version or a newer one runs.
fn format_serve_hint(running: Option<&str>, own: &str) -> Option<String> {
    let Some(running) = running else {
        return Some("start the server with `katai serve`, which no other command does".to_owned());
    };
    let own = Version::parse(own).expect("katai's own version is a semantic version");
    // A server whose version does not parse counts as older, because an older
    // server may not serve a newer command (ADR-7).
    let is_older = Version::parse(running).ok().is_none_or(|r| r < own);
    is_older.then(|| {
        format!(
            "the running server has the older version {}: stop it and start `katai serve` again",
            escape_control_characters(running)
        )
    })
}

/// Looks for the server of the data folder of `f` and returns the line of
/// `format_serve_hint`.
pub fn find_serve_hint(f: &KataiPaths) -> Option<String> {
    let running = match discover_server(f, REQUEST_TIMEOUT) {
        Ok(s) => Some(s.response.version),
        // A server of another katai runs, and its version says whether it is
        // older. Where the error has no version, the program at the address may
        // be no katai, so it counts as every other error.
        Err(ClientError::UnsupportedApiVersion {
            server_katai_version,
            ..
        }) => server_katai_version,
        // The install is done, so an error here does not fail it. The owner is
        // told to start the server, and `katai serve` then names the cause.
        Err(_) => None,
    };
    format_serve_hint(running.as_deref(), KATAI_VERSION)
}

/// Returns a warning where the files that katai wrote into the agent `a` are not
/// those of this binary, or where the manifest does not read. Returns none for
/// an agent that katai is not installed in.
pub fn find_outdated_files_warning(f: &KataiPaths, a: CodingAgent) -> Option<String> {
    let path = install_manifest_path(f.data_folder());
    // This read takes no lock. An install replaces the manifest as a whole
    // (ADR-25), and nothing is written here from what was read.
    let manifest = read_file(&path)
        .map_err(InstallError::File)
        .and_then(|bytes| parse_install_manifest(&path, bytes.as_deref()));
    match manifest {
        Err(e) => Some(e.to_string()),
        Ok(m) => m.has_outdated_files(a, &hash_agent_files(a)).then(|| {
            format!(
                "{0} has the files of another katai: run `katai install {0}`",
                a.word()
            )
        }),
    }
}

/// Returns a warning where the agent `a` keeps git folders read-only and the
/// command cannot write that of the repository around `folder`.
pub fn find_git_folder_warning(a: CodingAgent, folder: &Path) -> Option<String> {
    if !a.keeps_git_folder_read_only() {
        return None;
    }
    // A folder of no repository gives no warning, and neither does an error of git.
    // The command meets that error itself where it reads the repository.
    let git_folder = read_repository_around(folder).ok()??.common_git_folder;
    // The settings of the agent do not say whether this session runs in the sandbox,
    // so we try a file that every repository has. The open changes nothing, and the
    // sandbox refuses it as it refuses a commit.
    let head = Path::new(git_folder.as_str()).join("HEAD");
    let error = OpenOptions::new().write(true).open(head).err()?;
    // A sandbox on macOS denies the permission, and one on Linux mounts the folder
    // read-only. Another error says nothing about a sandbox.
    matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    )
    .then(|| {
        format!(
            "this session cannot commit, because its sandbox keeps {} read-only: ask the owner to run `katai install {}` in this repository, which does not help in a sandbox that allows no writes at all",
            escape_control_characters(git_folder.as_str()),
            a.word()
        )
    })
}
