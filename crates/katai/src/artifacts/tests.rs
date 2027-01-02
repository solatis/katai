//! The tests of the errors of the collection, on real files in a temporary
//! folder. `src/event_store/tests.rs` tests which files a collection
//! returns and which copies the append writes.

// Each row needs a right or a name that Windows does not have, so the test
// and all that it uses are there on Unix alone.
#![cfg(unix)]

use super::*;
use crate::files::FileOperation;
use crate::read_model::tests::without_permissions;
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
        Err(ArtifactError::File(FileError::Io {
            doing: FileOperation::Read,
            path,
            ..
        })) => ArtifactErrorKind::Unreadable(path),
        Err(ArtifactError::File(FileError::PathNotUtf8 { path })) => {
            ArtifactErrorKind::PathNotUtf8(path)
        }
        Err(ArtifactError::InvalidPath { path, .. }) => ArtifactErrorKind::InvalidPath(path),
        got => panic!("got {got:?}"),
    }
}

#[test]
fn an_artifact_that_cannot_be_kept_fails_with_its_path_on_disk() {
    // The test draws nothing, because each row is one named cause of an
    // error. A row holds its name, the path of the one artifact of its unit,
    // whether the artifact loses its permissions, and the expected case.
    type Row = (
        &'static str,
        OsString,
        bool,
        fn(PathBuf) -> ArtifactErrorKind,
    );
    let mut rows: Vec<Row> = vec![
        (
            "a colon in the name",
            "checks/a:b.md".into(),
            false,
            ArtifactErrorKind::InvalidPath,
        ),
        // A user whom the permissions do not stop, such as root, skips this
        // row.
        (
            "no right to read the file",
            "brief.md".into(),
            true,
            ArtifactErrorKind::Unreadable,
        ),
    ];
    // macOS refuses to make a file whose name is not UTF-8.
    if cfg!(target_os = "linux") {
        rows.push((
            "a name that is not UTF-8",
            OsString::from_vec(b"a\xff.md".to_vec()),
            false,
            ArtifactErrorKind::PathNotUtf8,
        ));
    }

    for (name, artifact, loses_permissions, expected) in rows {
        let unit = TempDir::new().unwrap();
        let path = artifacts_folder(unit.path()).join(artifact);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"text").unwrap();
        let check = || {
            assert_eq!(
                collection_error(unit.path()),
                expected(path.clone()),
                "{name}"
            );
        };
        if loses_permissions {
            without_permissions(&path, check);
        } else {
            check();
        }
    }
}
