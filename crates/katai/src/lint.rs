//! The linter, `katai lint`. It reads the files that a call names and reports each place
//! that breaks a rule which a program can check. It needs no unit and no server, so it also
//! runs outside a stage and in CI, and it keeps no record of what it found (ADR-18).

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::files::{FileError, canonicalize_parent, is_plan_path, read_file, resolve_folder};
use crate::git_queries::list_working_tree_files;
use crate::lint::plan::check_plan;
use crate::programs::{Git, GitQueryError, escape_control_characters};
use crate::repository_location::{
    NotARepository, RepositoryLocationError, read_repository_location,
};

mod markdown;
mod plan;
#[cfg(test)]
mod tests;

/// A rule that the linter checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LintRule {
    InvalidPlanHeader,
    /// A table of a plan is missing, in the wrong place, without a row or with other columns.
    InvalidPlanTables,
    EmptyPlanTableCell,
}

/// A place that breaks a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintDiagnostic {
    /// The full path, with the links in its folder followed.
    pub file: PathBuf,
    /// From 1. A diagnostic on something that is missing names the line where it belongs.
    pub line: usize,
    pub rule: LintRule,
    pub message: String,
}

/// What the linter found.
#[derive(Debug, Default)]
pub struct LintReport {
    /// In the order of the files and of their lines.
    pub diagnostics: Vec<LintDiagnostic>,
}

/// Why the linter could not do its work.
#[derive(Debug)]
pub enum LintError {
    Git(GitQueryError),
    File(FileError),
    /// Nothing is at a path that the call names.
    MissingPath {
        path: PathBuf,
    },
    /// The search for the worktree around a folder failed.
    RepositoryLocation(RepositoryLocationError),
    /// The call names a folder outside every repository, so git cannot say which of its
    /// files count.
    NotARepository(NotARepository),
}

impl fmt::Display for LintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(e) => e.fmt(f),
            Self::File(e) => e.fmt(f),
            Self::MissingPath { path } => write!(
                f,
                "there is no file and no folder at {}",
                escape_control_characters(&path.display().to_string())
            ),
            Self::RepositoryLocation(e) => e.fmt(f),
            Self::NotARepository(e) => e.fmt(f),
        }
    }
}

impl Error for LintError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::File(e) => Some(e),
            Self::MissingPath { .. } => None,
            Self::RepositoryLocation(e) => Some(e),
            Self::NotARepository(e) => Some(e),
        }
    }
}

/// Lists the files that `path` stands for: itself where it is a file, and for a folder the
/// files in it and below it that git tracks or would add. A named file counts also where git
/// ignores it.
fn list_named_files(git: &Git, path: &Path) -> Result<Vec<PathBuf>, LintError> {
    if path.is_file() {
        let file = canonicalize_parent(path).map_err(LintError::File)?;
        return Ok(vec![PathBuf::from(file)]);
    }
    if !path.is_dir() {
        return Err(LintError::MissingPath {
            path: path.to_path_buf(),
        });
    }
    let resolved = resolve_folder(path).map_err(LintError::File)?;
    let folder = Path::new(resolved.as_str());
    if read_repository_location(git, folder)
        .map_err(LintError::RepositoryLocation)?
        .is_none()
    {
        return Err(LintError::NotARepository(NotARepository {
            folder: folder.to_path_buf(),
        }));
    }
    let files = list_working_tree_files(git, folder).map_err(LintError::Git)?;
    Ok(files.iter().map(|file| folder.join(file)).collect())
}

/// Checks the files at `paths`, which are relative to `folder` or absolute. Outside a
/// repository a path to a file works, as to a plan in the folder of a unit, and a path to a
/// folder is an error.
pub fn lint(git: &Git, folder: &Path, paths: &[PathBuf]) -> Result<LintReport, LintError> {
    // Two paths can name one file, as `doc` and `doc/a.md` do, and each file is checked once.
    let mut files = BTreeSet::new();
    for path in paths {
        files.extend(list_named_files(git, &folder.join(path))?);
    }
    let mut diagnostics = Vec::new();
    for file in files.iter().filter(|file| is_plan_path(file)) {
        // A file can be removed after it was listed.
        let Some(bytes) = read_file(file).map_err(LintError::File)? else {
            continue;
        };
        if let Ok(text) = String::from_utf8(bytes) {
            diagnostics.extend(check_plan(file, &text));
        }
    }
    diagnostics.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    Ok(LintReport { diagnostics })
}
