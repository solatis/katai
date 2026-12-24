//! The artifacts of a unit, which are the files that its stages write. This
//! module finds which of them changed since the unit's last step, and gives
//! the files that the event of the next step names for them. It writes
//! nothing. The append of the event writes the new copies before the
//! event's line (ADR-24).

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::event::{
    ArtifactManifest, ArtifactPath, ArtifactVersionId, FileRef, NotAFilePath, Sha256Hex,
};
use crate::folders::{FROM_THE_START, FoldersError, artifacts_folder, list_artifacts, read_from};
use crate::log::EventFile;

#[cfg(test)]
mod tests;

/// Why the artifacts of a unit cannot be collected.
#[derive(Debug)]
pub enum ArtifactError {
    /// A folder or a file of the artifacts cannot be read, or its name is
    /// not UTF-8.
    Folders(FoldersError),
    /// A log cannot hold the name of the artifact at `path`, as one with a
    /// colon.
    InvalidPath { path: PathBuf, source: NotAFilePath },
}

impl fmt::Display for ArtifactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folders(e) => e.fmt(f),
            Self::InvalidPath { path, source } => write!(
                f,
                "cannot keep a version of the file {}, so give it another name: {source}",
                path.display()
            ),
        }
    }
}

impl Error for ArtifactError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Folders(e) => Some(e),
            Self::InvalidPath { source, .. } => Some(source),
        }
    }
}

/// Decides which file the event at the time `at` names for the artifact at
/// `path`, whose content is `bytes`. That is the artifact's latest copy
/// `latest` where the copy was made from the same bytes, and else a new
/// copy. `latest` is `None` where the unit's last step did not name the
/// artifact.
fn choose_artifact_version(
    latest: Option<&FileRef>,
    path: &ArtifactPath,
    bytes: Vec<u8>,
    at: Timestamp,
) -> EventFile {
    match latest {
        // Only the latest copy counts. An artifact that went back to an
        // earlier text gets a new copy, so the listing of its copies shows
        // the return.
        // Whether the copy still lies on the disk is not checked, because
        // only a deletion by hand removes it.
        Some(copy) if copy.sha256 == Sha256Hex::of(&bytes) => EventFile::Existing(copy.clone()),
        _ => EventFile::New {
            path: path.version_path(ArtifactVersionId::at(at)),
            bytes,
        },
    }
}

/// Returns the files that an event of the time `at` names for the artifacts
/// of the unit whose folder is `work_unit_folder`. Each artifact gets one
/// file. It is a new copy where the artifact changed, and else the copy in
/// `latest`, which holds the artifacts as the unit's last step named them.
/// The caller
/// appends the event with these files, and the unit's state then holds them
/// as the latest. Fails with the path of an artifact that cannot be read or
/// whose name a log cannot hold.
pub fn collect_artifact_versions(
    work_unit_folder: &Path,
    latest: &ArtifactManifest,
    at: Timestamp,
) -> Result<Vec<EventFile>, ArtifactError> {
    let folder = artifacts_folder(work_unit_folder);
    let mut files = Vec::new();
    for listed in list_artifacts(work_unit_folder).map_err(ArtifactError::Folders)? {
        let disk_path = folder.join(&listed);
        let path = ArtifactPath::try_from(listed).map_err(|source| ArtifactError::InvalidPath {
            path: disk_path.clone(),
            source,
        })?;
        // The comparison with the latest copy, the new copy and the digest
        // that the append takes of it all come from these bytes, so an edit
        // during the call cannot make them disagree.
        // A session may be writing the artifact, and the copy then holds a
        // part of the text. The next step finds the whole text as a change.
        let Some(bytes) = read_from(&disk_path, FROM_THE_START).map_err(ArtifactError::Folders)?
        else {
            // The artifact was deleted after the listing, as a file that an
            // editor makes for a moment is. The event does not name it, so
            // the unit's state drops it, and an artifact that comes back
            // gets a new copy at the next step.
            continue;
        };
        files.push(choose_artifact_version(latest.get(&path), &path, bytes, at));
    }
    Ok(files)
}
