//! Installs katai into coding agents and takes it back. `install.json` in the
//! data folder records what an install wrote, so that a later run changes only
//! what is katai's (ADR-12).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::adapter::{AgentFolders, CodingAgent};
use crate::agent_files::build_agent_files;
use crate::event::Sha256Hex;
use crate::files::{
    DiskEntry, FileError, KataiPaths, LockedFile, install_manifest_path, lock_for_edit,
    read_disk_entry,
};

#[cfg(test)]
mod tests;

/// What katai wrote into the agents, as `install.json` keeps it. A later install
/// or uninstall reads it to change only what katai wrote.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallManifest {
    /// Each file that katai wrote, by its absolute path without links. A file
    /// that is not here is the owner's.
    files: BTreeMap<String, InstalledFile>,
}

/// A file that katai wrote.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstalledFile {
    /// The hash of what katai wrote. A file with another hash was changed by the
    /// owner.
    sha256: Sha256Hex,
    /// The agents that read the file, for an uninstall of one agent. Two agents
    /// read one file where an owner linked their skills folders, and the file
    /// goes with the last of them.
    agents: BTreeSet<CodingAgent>,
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
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(e) => write!(f, "{e}"),
            Self::InvalidManifest { path, source } => write!(
                f,
                "the record of the installed files {} cannot be read: {source}",
                path.display()
            ),
        }
    }
}

impl Error for InstallError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::File(e) => Some(e),
            Self::InvalidManifest { source, .. } => Some(source),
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

/// Returns each file of `recorded` that the agent `a` reads, by its path.
fn files_of_agent(
    recorded: &BTreeMap<String, InstalledFile>,
    a: CodingAgent,
) -> impl Iterator<Item = (&String, &InstalledFile)> {
    recorded.iter().filter(move |(_, f)| f.agents.contains(&a))
}

/// What an install does at one path for one agent.
#[derive(Debug, PartialEq)]
enum FileChange {
    Write(Vec<u8>),
    /// The agent gives the file up. The file goes with its last agent.
    Release,
}

/// Decides what gives the agent `a` the files `wanted` in place of those that
/// `recorded` has for it. `on_disk` has an entry for each path of the two.
/// Returns the change of each path that needs one, or every path that is in
/// conflict. With `force` only a path that holds no plain file is in conflict.
fn decide_file_changes(
    a: CodingAgent,
    wanted: BTreeMap<String, Vec<u8>>,
    recorded: &BTreeMap<String, InstalledFile>,
    on_disk: &BTreeMap<String, DiskEntry>,
    force: bool,
) -> Result<BTreeMap<String, FileChange>, Vec<String>> {
    // We ask the same questions of each path that the agent gets or has, and the
    // first case that applies decides.
    //
    // The case of no plain file comes before the one that looks at `force`,
    // because a write cannot replace a folder, and it would replace a link and
    // leave its target. A file is the owner's where nobody recorded it or where
    // it differs from its recorded hash, and only `force` changes it (ADR-12).

    // Each path has the bytes that the agent gets there, or `None` where the
    // agent has the file and gets it no more.
    let mut targets: BTreeMap<String, Option<Vec<u8>>> = wanted
        .into_iter()
        .map(|(path, bytes)| (path, Some(bytes)))
        .collect();
    for (path, _) in files_of_agent(recorded, a) {
        targets.entry(path.clone()).or_insert(None);
    }

    let mut changes = BTreeMap::new();
    let mut conflicts = Vec::new();
    for (path, target) in targets {
        let recorded_hash = recorded.get(&path).map(|f| &f.sha256);
        match &on_disk[&path] {
            DiskEntry::Other => conflicts.push(path),
            // A recorded file that already has the wanted bytes needs no write,
            // whatever its recorded hash is.
            DiskEntry::File(bytes) if recorded_hash.is_some() && target.as_ref() == Some(bytes) => {
            }
            DiskEntry::File(bytes) if !force && recorded_hash != Some(&Sha256Hex::of(bytes)) => {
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

/// Which of its two commands a run of the installer is.
#[derive(Clone, Copy, Debug)]
pub enum InstallOperation {
    Install,
    Uninstall,
}

/// What a run changes in one agent.
#[derive(Debug)]
struct PreparedAgent {
    /// The hash of each file that the agent gets, by the file's path, also of a
    /// file that needs no change.
    wanted_hashes: BTreeMap<String, Sha256Hex>,
    changes: BTreeMap<String, FileChange>,
}

/// Reads what is at each path that the agent `a` gets or has, and decides what
/// gives it the files `wanted`, as `decide_file_changes` does. Returns the paths
/// in conflict in the inner error. Fails where a file cannot be read.
fn prepare_agent(
    a: CodingAgent,
    wanted: BTreeMap<String, Vec<u8>>,
    recorded: &BTreeMap<String, InstalledFile>,
    force: bool,
) -> Result<Result<PreparedAgent, Vec<String>>, FileError> {
    let wanted_hashes = wanted
        .iter()
        .map(|(path, bytes)| (path.clone(), Sha256Hex::of(bytes)))
        .collect();
    let on_disk = wanted
        .keys()
        .chain(files_of_agent(recorded, a).map(|(path, _)| path))
        .map(|path| Ok((path.clone(), read_disk_entry(Path::new(path))?)))
        .collect::<Result<_, FileError>>()?;
    let changes = decide_file_changes(a, wanted, recorded, &on_disk, force);
    Ok(changes.map(|changes| PreparedAgent {
        wanted_hashes,
        changes,
    }))
}

/// An install or an uninstall that is decided and changed nothing yet. It holds
/// the lock of the manifest until it is applied or dropped.
#[derive(Debug)]
pub struct PreparedInstall {
    manifest_file: LockedFile,
    manifest: InstallManifest,
    /// The changes of each agent, or its files in conflict.
    agents: BTreeMap<CodingAgent, Result<PreparedAgent, Vec<String>>>,
}

/// Decides what an install or an uninstall changes in each agent of `folders`,
/// and changes nothing in them. Fails with `InstallError` where the manifest in
/// the data folder of `f` does not read, or a file cannot be read.
pub fn prepare_install(
    f: &KataiPaths,
    folders: &BTreeMap<CodingAgent, AgentFolders>,
    operation: InstallOperation,
    force: bool,
) -> Result<PreparedInstall, InstallError> {
    let manifest_path = install_manifest_path(f.data_folder());
    // The lock is taken before the read of the manifest and held until its
    // write, so that two installs at once do not lose each other's record
    // (ADR-25).
    let manifest_file = lock_for_edit(&manifest_path).map_err(InstallError::File)?;
    let manifest = parse_install_manifest(&manifest_path, manifest_file.bytes())?;
    let agents = folders
        .iter()
        .map(|(&a, agent_folders)| {
            let wanted = match operation {
                InstallOperation::Install => build_agent_files(a, agent_folders)?,
                // An uninstall is an install of nothing (ADR-12), so every
                // recorded file of the agent goes.
                InstallOperation::Uninstall => BTreeMap::new(),
            };
            Ok((a, prepare_agent(a, wanted, &manifest.files, force)?))
        })
        .collect::<Result<_, FileError>>()
        .map_err(InstallError::File)?;
    Ok(PreparedInstall {
        manifest_file,
        manifest,
        agents,
    })
}
