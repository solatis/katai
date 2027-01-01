//! The linter, `katai lint`. It reads the files that a call names and reports each place
//! that breaks a rule which a program can check. It needs no unit and no server, so it also
//! runs outside a stage and in CI, and it keeps no record of what it found (ADR-18).

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::files::{
    FileError, canonicalize_parent, is_plan_path, parent_folder, read_file, resolve_folder,
};
use crate::git_queries::list_working_tree_files;
use crate::lint::document::{
    ExistingLinkTargets, LinkTarget, check_document, collect_anchor_ids, collect_link_targets,
    is_markdown,
};
use crate::lint::plan::check_plan;
use crate::programs::{Git, GitQueryError, escape_control_characters};
use crate::repository_location::{
    NotARepository, RepositoryLocationError, read_repository_location,
};

mod document;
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
    /// A link of a document leads to no file and no folder.
    DeadLink,
    /// The part of a link behind `#` leads to no heading and no HTML anchor.
    BrokenAnchor,
    /// The text of a link to a decision record has another number than the record.
    WrongRecordNumber,
}

impl LintRule {
    /// Returns the rule of the standards that a diagnostic of this kind is about, as the file
    /// of `skills/katai-standards/` and the title in it. The form of a plan is no rule of the
    /// standards, so its rules have none.
    pub fn standard(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::InvalidPlanHeader | Self::InvalidPlanTables | Self::EmptyPlanTableCell => None,
            Self::DeadLink | Self::BrokenAnchor => {
                Some(("knowledge.md", "Knowledge is found from the root"))
            }
            Self::WrongRecordNumber => Some((
                "knowledge.md",
                "An instruction is complete without its record",
            )),
        }
    }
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

/// The kind of a file, by which the linter picks its rules.
enum FileKind {
    Plan,
    Document,
    /// A file that the linter has no rule for.
    Other,
}

/// Tells the kind of the file at `path` by its name and its folder.
fn classify_file(path: &Path) -> FileKind {
    if is_plan_path(path) {
        FileKind::Plan
    } else if is_markdown(path) {
        FileKind::Document
    } else {
        FileKind::Other
    }
}

/// A worktree with its files. Each path is a full one.
struct RepositoryFiles {
    root: PathBuf,
    /// The files that git tracks or would add.
    files: BTreeSet<PathBuf>,
    /// The folders that hold one of the files, at any depth, and the root.
    folders: BTreeSet<PathBuf>,
}

impl RepositoryFiles {
    /// Returns whether a file or a folder is at `path`. Git decides, and not the disk, so an
    /// ignored file does not count, and neither does a name that differs in case from the
    /// one that the file has. Such a link is dead for everybody but the author.
    fn has(&self, path: &Path) -> bool {
        self.files.contains(path) || self.folders.contains(path)
    }
}

/// The repositories that a run of the linter has met. Each is listed once, because git needs
/// several runs for it.
struct KnownRepositories<'a> {
    git: &'a Git,
    repositories: Vec<RepositoryFiles>,
}

impl KnownRepositories<'_> {
    /// Returns the repository around `folder`, a full path, or `None` where there is none.
    fn find_around(&mut self, folder: &Path) -> Result<Option<&RepositoryFiles>, LintError> {
        // A folder of a known repository needs no run of git. A repository inside another
        // one is in no list of the outer one.
        let position = self
            .repositories
            .iter()
            .position(|r| r.folders.contains(folder));
        if let Some(i) = position {
            return Ok(Some(&self.repositories[i]));
        }
        let location =
            read_repository_location(self.git, folder).map_err(LintError::RepositoryLocation)?;
        let Some(location) = location else {
            return Ok(None);
        };
        let root = PathBuf::from(location.worktree.as_str());
        // A folder without a file that counts, such as an ignored one, is in no list.
        if let Some(i) = self.repositories.iter().position(|r| r.root == root) {
            return Ok(Some(&self.repositories[i]));
        }
        let files: BTreeSet<PathBuf> = list_working_tree_files(self.git, &root)
            .map_err(LintError::Git)?
            .iter()
            .map(|file| root.join(file))
            .collect();
        let folders = files
            .iter()
            .flat_map(|file| file.ancestors().skip(1))
            .filter(|folder| folder.starts_with(&root))
            .map(Path::to_path_buf)
            .chain([root.clone()])
            .collect();
        self.repositories.push(RepositoryFiles {
            root,
            files,
            folders,
        });
        Ok(self.repositories.last())
    }
}

/// Lists the files that `path` stands for: itself where it is a file, and for a folder the
/// files in it and below it that git tracks or would add. A named file counts also where git
/// ignores it.
fn list_named_files(
    known: &mut KnownRepositories<'_>,
    path: &Path,
) -> Result<Vec<PathBuf>, LintError> {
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
    let Some(repository) = known.find_around(folder)? else {
        return Err(LintError::NotARepository(NotARepository {
            folder: folder.to_path_buf(),
        }));
    };
    let below = repository.files.iter().filter(|f| f.starts_with(folder));
    Ok(below.cloned().collect())
}

/// Reads the text of `file`, or returns `None` where it is gone or is no UTF-8.
fn read_file_text(file: &Path) -> Result<Option<String>, LintError> {
    let bytes = read_file(file).map_err(LintError::File)?;
    Ok(bytes.and_then(|b| String::from_utf8(b).ok()))
}

/// Looks up which of `targets` are there: in the list of files of `repository`, or on the disk
/// where the document lies in no repository. Reads each Markdown file among them to which a
/// link with an anchor leads.
fn read_existing_link_targets(
    targets: &[LinkTarget],
    repository: Option<&RepositoryFiles>,
) -> Result<ExistingLinkTargets, LintError> {
    let mut existing = ExistingLinkTargets::default();
    for t in targets {
        if !repository.map_or_else(|| t.path.exists(), |r| r.has(&t.path)) {
            continue;
        }
        existing.paths.insert(t.path.clone());
        // A folder can have a name that ends in `.md` too.
        if t.anchor.is_some()
            && !existing.anchor_ids.contains_key(&t.path)
            && t.path.is_file()
            && let Some(text) = read_file_text(&t.path)?
        {
            let ids = collect_anchor_ids(&text);
            existing.anchor_ids.insert(t.path.clone(), ids);
        }
    }
    Ok(existing)
}

/// Checks the file at `file` by the rules of its kind.
fn check_file(
    known: &mut KnownRepositories<'_>,
    file: &Path,
) -> Result<Vec<LintDiagnostic>, LintError> {
    let Some(text) = read_file_text(file)? else {
        return Ok(Vec::new());
    };
    match classify_file(file) {
        FileKind::Plan => Ok(check_plan(file, &text)),
        FileKind::Document => {
            let repository = known.find_around(parent_folder(file))?;
            let root = repository.map(|r| r.root.as_path());
            let targets = collect_link_targets(file, &text, root);
            let existing = read_existing_link_targets(&targets, repository)?;
            Ok(check_document(file, &targets, &existing))
        }
        FileKind::Other => Ok(Vec::new()),
    }
}

/// Checks the files at `paths`, which are relative to `folder` or absolute. Outside a
/// repository a path to a file works, as to a plan in the folder of a unit, and a path to a
/// folder is an error.
pub fn lint(git: &Git, folder: &Path, paths: &[PathBuf]) -> Result<LintReport, LintError> {
    let mut known = KnownRepositories {
        git,
        repositories: Vec::new(),
    };
    // Two paths can name one file, as `doc` and `doc/a.md` do, and each file is checked once.
    let mut files = BTreeSet::new();
    for path in paths {
        files.extend(list_named_files(&mut known, &folder.join(path))?);
    }
    let mut diagnostics = Vec::new();
    for file in &files {
        diagnostics.extend(check_file(&mut known, file)?);
    }
    diagnostics.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    Ok(LintReport { diagnostics })
}
