//! The tests of the errors of the collection, on real files in a temporary
//! folder. The tests of the running logs hold what a collection gives and
//! what the append makes of it.

// Each row needs a right or a name that Windows does not have, so the test
// and all that it uses are there on Unix alone.
#![cfg(unix)]

use super::*;
use crate::state::tests::without_permissions;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use tempfile::TempDir;

/// The case that a collection fails with, with the path that it names.
#[derive(Debug, PartialEq)]
enum ArtifactErrorKind {
    Unreadable(PathBuf),
    PathNotUtf8(PathBuf),
    InvalidPath(PathBuf),
}

/// Collects the artifacts of the unit whose folder is `work_unit_folder`,
/// which has no version yet, and returns the error.
fn collection_error(work_unit_folder: &Path) -> ArtifactErrorKind {
    let at = "2026-12-08T10:41:07Z".parse().unwrap();
    match collect_artifact_versions(work_unit_folder, &ArtifactManifest::new(), at) {
        Err(ArtifactError::Folders(FoldersError::Unreadable { path, .. })) => {
            ArtifactErrorKind::Unreadable(path)
        }
        Err(ArtifactError::Folders(FoldersError::PathNotUtf8 { path })) => {
            ArtifactErrorKind::PathNotUtf8(path)
        }
        Err(ArtifactError::InvalidPath { path, .. }) => ArtifactErrorKind::InvalidPath(path),
        got => panic!("got {got:?}"),
    }
}

#[test]
fn an_artifact_that_cannot_be_kept_fails_with_its_path_on_disk() {
    // The rows are examples, because each is one named cause of its own
    // error. Each has a unit's folder of its own with one artifact.
    let artifact = |name: OsString| {
        let tmp = TempDir::new().unwrap();
        let path = artifacts_folder(tmp.path()).join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"text").unwrap();
        (tmp, path)
    };

    let (unit, path) = artifact("checks/a:b.md".into());
    assert_eq!(
        collection_error(unit.path()),
        ArtifactErrorKind::InvalidPath(path)
    );

    // A user whom the rights do not stop, such as root, skips this row.
    let (unit, path) = artifact("brief.md".into());
    without_permissions(&path, || {
        assert_eq!(
            collection_error(unit.path()),
            ArtifactErrorKind::Unreadable(path.clone())
        );
    });

    // macOS refuses to make a file whose name is not UTF-8.
    if cfg!(target_os = "linux") {
        let (unit, path) = artifact(OsString::from_vec(b"a\xff.md".to_vec()));
        assert_eq!(
            collection_error(unit.path()),
            ArtifactErrorKind::PathNotUtf8(path)
        );
    }
}
