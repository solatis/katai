//! The linter, `katai lint`. It reads the files that a call names and reports each place
//! that breaks a rule which a program can check. It needs no unit and no server, so it also
//! runs outside a stage and in CI, and it keeps no record of what it found (ADR-18).

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::commit_id::CommitId;
use crate::files::{
    FileError, canonicalize_parent, is_plan_path, parent_folder, read_file, resolve_folder,
};
use crate::git_queries::{
    ChangedFile, ChangedLines, DiffTarget, find_commit, find_merge_base, list_changed_files,
    list_working_tree_entries, read_changed_lines,
};
use crate::lint::comments::{CommentDiagnostic, check_comments, holds_step_number};
use crate::lint::document::{
    ExistingLinkTargets, LinkTarget, check_document, collect_anchor_ids, collect_link_targets,
    is_markdown,
};
use crate::lint::folder_index::{FolderIndexDiagnostic, check_folder_index, find_index_table};
use crate::lint::markdown::Table;
use crate::lint::plan::check_plan;
use crate::lint::source_scanner::{CommentSyntax, find_comment_syntax};
use crate::programs::{Git, GitQueryError, escape_control_characters};
use crate::repository_location::{
    NotARepository, RepositoryLocationError, read_repository_location,
};

mod comments;
mod document;
mod folder_index;
pub mod markdown;
mod plan;
pub mod source_scanner;
#[cfg(test)]
mod tests;

/// A rule that the linter checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LintRule {
    /// A line above the first heading of a plan, as `Base: master`, is missing or wrong.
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
    /// A row of a folder's index names a path that is not there.
    DanglingIndexRow,
    /// A file, or a subfolder with an index of its own, has no row.
    MissingIndexRow,
    /// A comment with a numbered list of the steps of a function's body has a gap in it.
    InvalidCommentStepList,
    /// The number of a step at a line has no words, names two steps, comes twice or out of
    /// order, or belongs to no list.
    InvalidCommentStepReference,
    /// No comment in the body has the number of a step.
    UnreferencedCommentStep,
}

impl LintRule {
    /// Returns the rule of the standards that a diagnostic of this kind is about, as the file
    /// of `skills/katai-standards/` and the title in it. The form of a plan is no rule of the
    /// standards, so its rules have none.
    pub fn citation(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::InvalidPlanHeader | Self::InvalidPlanTables | Self::EmptyPlanTableCell => None,
            Self::DeadLink | Self::BrokenAnchor => {
                Some(("knowledge.md", "Knowledge is found from the root"))
            }
            Self::WrongRecordNumber => Some((
                "knowledge.md",
                "An instruction is complete without its record",
            )),
            Self::DanglingIndexRow | Self::MissingIndexRow => Some((
                "knowledge.md",
                "An index leads to files, and a README holds the rules",
            )),
            Self::InvalidCommentStepList
            | Self::InvalidCommentStepReference
            | Self::UnreferencedCommentStep => Some((
                "comments.md",
                "The top of a body says what no single line shows",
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

impl LintDiagnostic {
    fn new(file: &Path, line: usize, rule: LintRule, message: String) -> Self {
        Self {
            file: file.to_path_buf(),
            line,
            rule,
            message,
        }
    }
}

/// What a call of the linter names.
pub enum LintInput {
    /// Files and folders, which are relative to the folder of the call or absolute.
    Paths(Vec<PathBuf>),
    /// A revision, such as a branch. The files on the disk are compared with the commit at
    /// which the present branch left it, so what others changed there since does not count. A
    /// link from a document that did not change is not checked, also where the change took away
    /// the file or the heading to which it leads.
    DiffBase(String),
}

/// What the linter found.
#[derive(Debug, Default)]
pub struct LintReport {
    /// In the order of the files and of their lines.
    pub diagnostics: Vec<LintDiagnostic>,
    /// The files that were not checked although they can hold a fault, so that nobody takes
    /// them for clean: source code in a language that the linter does not know, and a plan, a
    /// document or source code that is no UTF-8.
    pub unchecked_files: Vec<PathBuf>,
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
    /// Outside every repository the call names a folder, or asks for what changed. Only git
    /// can say which files those are.
    NotARepository(NotARepository),
    /// The revision that a change is compared with names no commit.
    UnknownBase {
        base: String,
    },
    /// The revision that a change is compared with shares no commit with the present one.
    NoMergeBase {
        base: String,
    },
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
            Self::UnknownBase { base } => write!(
                f,
                "`{}` names no commit of this repository",
                escape_control_characters(base)
            ),
            Self::NoMergeBase { base } => write!(
                f,
                "the present commit and `{}` have no commit in common",
                escape_control_characters(base)
            ),
        }
    }
}

impl Error for LintError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(e) => Some(e),
            Self::File(e) => Some(e),
            Self::MissingPath { .. } | Self::UnknownBase { .. } | Self::NoMergeBase { .. } => None,
            Self::RepositoryLocation(e) => Some(e),
            Self::NotARepository(e) => Some(e),
        }
    }
}

/// The kind of a file, by which the linter picks its rules.
enum FileKind {
    Plan,
    Document,
    /// Source code, with how its language writes comments.
    Source(&'static CommentSyntax),
    /// Every file that is none of the others. It can be source code in a language that the
    /// linter does not know.
    UnknownSource,
    /// A file that has no steps, such as an image, a licence or a lock file.
    Other,
}

/// The endings of text files that are no source code. A page or a style sheet has comments,
/// but no body whose steps a comment could list.
const DATA_ENDINGS: &[&str] = &[
    "lock", "json", "jsonl", "txt", "csv", "tsv", "html", "css", "svg", "xml", "ini", "cfg",
    "conf", "log", "patch", "diff", "snap", "sum", "pem",
];

/// The names of text files without an ending that are no source code.
const DATA_NAMES: &[&str] = &[
    "LICENSE",
    "LICENCE",
    "COPYING",
    "NOTICE",
    "AUTHORS",
    "CODEOWNERS",
    "VERSION",
    ".gitignore",
    ".gitattributes",
    ".gitmodules",
    ".gitkeep",
    ".dockerignore",
    ".editorconfig",
];

/// Says whether a file of an unknown kind has no steps, by its name and its bytes.
fn is_data(path: &Path, bytes: &[u8]) -> bool {
    let is_listed = match path.extension() {
        Some(ending) => DATA_ENDINGS.contains(&&*ending.to_string_lossy().to_lowercase()),
        None => path
            .file_name()
            .is_some_and(|name| DATA_NAMES.contains(&&*name.to_string_lossy())),
    };
    // Source code has no zero byte, and nearly every image, archive and program has one.
    is_listed || bytes.contains(&0)
}

/// Tells the kind of the file at `path`, which holds `bytes`.
fn classify_file(path: &Path, bytes: &[u8]) -> FileKind {
    if is_plan_path(path) {
        FileKind::Plan
    } else if is_markdown(path) {
        FileKind::Document
    } else if let Some(s) = find_comment_syntax(path) {
        FileKind::Source(s)
    } else if is_data(path, bytes) {
        FileKind::Other
    } else {
        FileKind::UnknownSource
    }
}

/// A worktree with its files. Each path is a full one.
struct RepositoryFiles {
    root: PathBuf,
    /// The files that git tracks or would add.
    files: BTreeSet<PathBuf>,
    /// The root, and each folder that holds one of `files` or of `other_folders`, at any depth.
    folders: BTreeSet<PathBuf>,
    /// The submodules, the links to a folder and the repositories inside this one. git does
    /// not say what is in them, so their files are not checked.
    other_folders: BTreeSet<PathBuf>,
}

impl RepositoryFiles {
    /// Returns whether a file or a folder is at `path`. Git decides, and not the disk, so an
    /// ignored file does not count, and neither does a name that differs in case from the
    /// one that the file has. A link to such a path is dead for everybody but the author.
    fn has(&self, path: &Path) -> bool {
        [&self.files, &self.folders, &self.other_folders]
            .iter()
            .any(|paths| paths.contains(path))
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
    /// Lists its files and keeps them where the run has not met it yet.
    fn load_around(&mut self, folder: &Path) -> Result<Option<&RepositoryFiles>, LintError> {
        // A folder of a known repository needs no run of git. A repository inside another one
        // is not among the `folders` of the outer one.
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
        let (files, other_folders): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) =
            list_working_tree_entries(self.git, &root)
                .map_err(LintError::Git)?
                .iter()
                .map(|entry| root.join(entry))
                .partition(|entry| entry.is_file());
        let folders = files
            .iter()
            .chain(&other_folders)
            .flat_map(|entry| entry.ancestors().skip(1))
            .filter(|folder| folder.starts_with(&root))
            .map(Path::to_path_buf)
            .chain([root.clone()])
            .collect();
        self.repositories.push(RepositoryFiles {
            root,
            files,
            folders,
            other_folders,
        });
        Ok(self.repositories.last())
    }
}

/// Lists the files that `path` stands for: itself where it is a file, and for a folder the
/// files in it and below it that git tracks or would add. A named file counts also where git
/// ignores it. Adds the repository of the files to `known`, except for a named plan.
fn list_named_files(
    known: &mut KnownRepositories<'_>,
    path: &Path,
) -> Result<Vec<PathBuf>, LintError> {
    if path.is_file() {
        let file = PathBuf::from(canonicalize_parent(path).map_err(LintError::File)?);
        // The check of a plan reads nothing but the plan. Its folder lies below the home
        // folder, which can be a repository itself, and to list that one can take more than a
        // minute.
        if !is_plan_path(&file) {
            known.load_around(parent_folder(&file))?;
        }
        return Ok(vec![file]);
    }
    if !path.is_dir() {
        return Err(LintError::MissingPath {
            path: path.to_path_buf(),
        });
    }
    let resolved = resolve_folder(path).map_err(LintError::File)?;
    let folder = Path::new(resolved.as_str());
    let Some(repository) = known.load_around(folder)? else {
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
/// where the document at `file` lies in no repository. Reads each Markdown file among them to
/// which a link with an anchor leads.
fn read_existing_link_targets(
    file: &Path,
    targets: &[LinkTarget],
    repository: Option<&RepositoryFiles>,
) -> Result<ExistingLinkTargets, LintError> {
    let mut existing = ExistingLinkTargets::default();
    for t in targets {
        // A link to a heading of the document itself is good also where git ignores it.
        let is_there = t.path == file
            || repository.map_or_else(|| t.path.exists(), |repository| repository.has(&t.path));
        if !is_there {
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

/// What changed in a repository since a commit. Each path is a full one. Below, a change is
/// answerable for a diagnostic that it can have caused, and for every one on a plan, a document
/// or an index that it touched.
struct Change {
    root: PathBuf,
    since: CommitId,
    /// Each changed file that is on the disk, with the path that it had at the commit, or
    /// `None` where the change added it.
    files: BTreeMap<PathBuf, Option<PathBuf>>,
    /// Each path at which the change added a file or took one away. A renamed file has two.
    moved_paths: BTreeSet<PathBuf>,
}

/// Reads what changed in the worktree around `folder` since its branch left `base`.
fn read_change(
    known: &mut KnownRepositories<'_>,
    folder: &Path,
    base: &str,
) -> Result<Change, LintError> {
    let git = known.git;
    let Some(repository) = known.load_around(folder)? else {
        return Err(LintError::NotARepository(NotARepository {
            folder: folder.to_path_buf(),
        }));
    };
    let root = &repository.root;
    let find = |revision: &str| {
        find_commit(git, root, revision)
            .map_err(LintError::Git)?
            .ok_or_else(|| LintError::UnknownBase {
                base: revision.to_owned(),
            })
    };
    let since = find_merge_base(git, root, &find(base)?, &find("HEAD")?)
        .map_err(LintError::Git)?
        .ok_or_else(|| LintError::NoMergeBase {
            base: base.to_owned(),
        })?;

    let mut files = BTreeMap::new();
    let mut moved_paths = BTreeSet::new();
    let changed = list_changed_files(git, root, &since, &DiffTarget::WorkingTree);
    for file in changed.map_err(LintError::Git)? {
        match file {
            ChangedFile::Added { path } => {
                moved_paths.insert(root.join(&path));
                files.insert(root.join(path), None);
            }
            ChangedFile::Deleted { path } => {
                moved_paths.insert(root.join(path));
            }
            ChangedFile::Modified { path } => {
                files.insert(root.join(&path), Some(root.join(path)));
            }
            ChangedFile::Renamed { old_path, path } => {
                moved_paths.extend([root.join(&old_path), root.join(&path)]);
                files.insert(root.join(path), Some(root.join(old_path)));
            }
        }
    }
    // A submodule, or a link to a folder, can have changed too, and it is no file to read. One
    // that came or went stays in `moved_paths`, because an index can have a row for it.
    files.retain(|file, _| repository.files.contains(file));
    Ok(Change {
        root: root.clone(),
        since,
        files,
        moved_paths,
    })
}

/// Returns the diagnostics on the comments of one file that the change `c` of this file is
/// answerable for. `s` is how the language of the file writes comments.
fn select_changed_comment_diagnostics(
    all: Vec<CommentDiagnostic>,
    s: &CommentSyntax,
    c: &ChangedLines,
) -> Vec<LintDiagnostic> {
    all.into_iter()
        .filter(|d| {
            let has_changed_line = d
                .lines
                .iter()
                .any(|line| c.added.iter().any(|range| range.contains(line)));
            // A number that the change took out leaves no line behind. The end of the scope
            // counts, because the last step can go right before the closing brace.
            let lost_number = c.removed.iter().any(|(at, text)| {
                (d.scope.start..=d.scope.end).contains(at) && holds_step_number(s, text)
            });
            has_changed_line || lost_number
        })
        .map(|d| d.diagnostic)
        .collect()
}

/// Returns the diagnostics on the index of `folder` that the change `c` is answerable for.
/// `instruction_files` are the names that an index has in this repository.
fn select_changed_folder_index_diagnostics(
    all: Vec<FolderIndexDiagnostic>,
    folder: &Path,
    instruction_files: &BTreeSet<String>,
    c: &Change,
) -> Vec<LintDiagnostic> {
    // The folders below `folder` in which an instruction file changed. Such a subfolder can
    // have gained its index by that, and then needs one row in place of a row for each of its
    // files. Or it lost its index, and then each of its files needs a row.
    let reindexed: Vec<&Path> = c
        .files
        .keys()
        .chain(&c.moved_paths)
        .filter(|file| {
            file.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| instruction_files.contains(name))
        })
        .map(|file| parent_folder(file))
        .filter(|f| *f != folder && f.starts_with(folder))
        .collect();
    all.into_iter()
        .filter(|d| {
            let path = folder.join(&d.path);
            // An index that changed is checked whole.
            c.files.contains_key(&d.diagnostic.file)
                // A folder comes to need a row, or loses it, by the files in it.
                || c.moved_paths.iter().any(|moved| moved.starts_with(&path))
                || reindexed.iter().any(|f| path.starts_with(f))
        })
        .map(|d| d.diagnostic)
        .collect()
}

/// Returns the path of `path` from `folder`, a folder above it, with forward slashes.
fn path_from(folder: &Path, path: &Path) -> String {
    let below = path
        .strip_prefix(folder)
        .expect("each caller passes a path below the folder");
    let names: Vec<_> = below.iter().map(|name| name.to_string_lossy()).collect();
    names.join("/")
}

/// Checks the comments in the source text of `file`. Where `change` has the file at an older
/// commit too, only what the change is answerable for is returned.
fn check_source(
    git: &Git,
    file: &Path,
    s: &CommentSyntax,
    text: &str,
    change: Option<&Change>,
) -> Result<Vec<LintDiagnostic>, LintError> {
    let all = check_comments(file, s, text);
    let earlier = change.and_then(|c| Some((c, c.files.get(file)?.as_ref()?)));
    // Without a diagnostic there is nothing to leave out, and git need not run.
    let Some((c, old_file)) = earlier.filter(|_| !all.is_empty()) else {
        return Ok(all.into_iter().map(|d| d.diagnostic).collect());
    };
    let [old_path, path] = [old_file, file].map(|f| path_from(&c.root, f));
    let lines =
        read_changed_lines(git, &c.root, &c.since, &old_path, &path).map_err(LintError::Git)?;
    Ok(select_changed_comment_diagnostics(all, s, &lines))
}

/// Checks the file at `file` by the rules of its kind. A plan and a document are checked
/// whole also where only a part of them changed, because a removed heading breaks a link on
/// another line. Returns `None` for a file that belongs to the `unchecked_files` of the
/// report.
fn check_file(
    known: &mut KnownRepositories<'_>,
    file: &Path,
    change: Option<&Change>,
) -> Result<Option<Vec<LintDiagnostic>>, LintError> {
    // The file can be gone since it was listed.
    let Some(bytes) = read_file(file).map_err(LintError::File)? else {
        return Ok(Some(Vec::new()));
    };
    let kind = classify_file(file, &bytes);
    if matches!(kind, FileKind::Other) {
        return Ok(Some(Vec::new()));
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(None);
    };
    let diagnostics = match kind {
        FileKind::Plan => check_plan(file, &text),
        FileKind::Document => {
            let repository = known.load_around(parent_folder(file))?;
            let root = repository.map(|r| r.root.as_path());
            let targets = collect_link_targets(file, &text, root);
            let existing = read_existing_link_targets(file, &targets, repository)?;
            check_document(file, &targets, &existing)
        }
        FileKind::Source(s) => check_source(known.git, file, s, &text, change)?,
        FileKind::UnknownSource => return Ok(None),
        FileKind::Other => unreachable!("a file of another kind returns before its text is read"),
    };
    Ok(Some(diagnostics))
}

/// The names of the documentation folder, below the root of a repository.
const DOCUMENTATION_FOLDERS: [&str; 2] = ["doc", "docs"];

/// Returns the names that an instruction file has in `repository`, such as `AGENTS.md`: those
/// of the Markdown files of its root but `README.md`, which is for people. Another document
/// of the root is among them too, such as `CHANGELOG.md`. It is taken for no index, because
/// it has no table of one. But a file of that name in a folder needs no row, so one that is
/// missing in the index there is not reported.
fn list_instruction_file_names(repository: &RepositoryFiles) -> BTreeSet<String> {
    let of_root = repository
        .files
        .iter()
        .filter(|file| file.parent() == Some(&repository.root) && is_markdown(file));
    of_root
        .filter_map(|file| file.file_name()?.to_str())
        .filter(|name| *name != "README.md")
        .map(str::to_owned)
        .collect()
}

/// Reads the indexes of `repository`. Returns for each folder that has one the file of the
/// index and its table. Where a folder has two, the first by name counts. The root and the
/// documentation folder are left out, because their instruction files are no indexes.
fn read_folder_indexes(
    repository: &RepositoryFiles,
    instruction_files: &BTreeSet<String>,
) -> Result<BTreeMap<PathBuf, (PathBuf, Table)>, LintError> {
    let documentation = DOCUMENTATION_FOLDERS.map(|name| repository.root.join(name));
    let mut indexes = BTreeMap::new();
    for folder in &repository.folders {
        if *folder == repository.root || documentation.contains(folder) {
            continue;
        }
        for name in instruction_files {
            let file = folder.join(name);
            if repository.files.contains(&file)
                && let Some(text) = read_file_text(&file)?
                && let Some(table) = find_index_table(&text)
            {
                indexes.insert(folder.clone(), (file, table));
                break;
            }
        }
    }
    Ok(indexes)
}

/// Checks each index of `repository` that stands in a folder above one of `files`. That is not
/// only the nearest one. A first index in a subfolder asks for a row in the next index above.
/// Where there is a `change`, only what it is answerable for is returned.
fn check_folder_indexes(
    repository: &RepositoryFiles,
    files: &BTreeSet<PathBuf>,
    change: Option<&Change>,
) -> Result<Vec<LintDiagnostic>, LintError> {
    let instruction_files = list_instruction_file_names(repository);
    let indexes = read_folder_indexes(repository, &instruction_files)?;
    let mut diagnostics = Vec::new();
    for (folder, (index, table)) in &indexes {
        if !files.iter().any(|file| file.starts_with(folder)) {
            continue;
        }
        let is_below = |path: &&PathBuf| path.starts_with(folder) && *path != folder;
        let below: Vec<String> = repository
            .files
            .iter()
            .filter(is_below)
            .map(|file| path_from(folder, file))
            .collect();
        let indexed_folders = indexes
            .keys()
            .filter(is_below)
            .map(|f| path_from(folder, f))
            .collect();
        let all = check_folder_index(
            index,
            table,
            &below,
            &indexed_folders,
            &instruction_files,
            |path| repository.has(&folder.join(path)),
        );
        diagnostics.extend(match change {
            Some(c) => select_changed_folder_index_diagnostics(all, folder, &instruction_files, c),
            None => all.into_iter().map(|d| d.diagnostic).collect(),
        });
    }
    Ok(diagnostics)
}

/// Checks what `input` names, as seen from `folder`. Outside a repository a path to a file
/// works, as to a plan in the folder of a unit. A path to a folder and a base are errors there.
pub fn lint(git: &Git, folder: &Path, input: &LintInput) -> Result<LintReport, LintError> {
    // We collect the files and check each by its kind, and then the indexes above them.
    //
    // 1. We collect the files. Two paths can name one file, as `doc` and `doc/a.md` do, and
    //    each file is checked once. For a base these are the files that changed. A file that
    //    the change took away is among them, because its row in an index has to go.
    // 2. We check each file that is there by its kind. Of a source file that changed, the
    //    whole text is checked and then what the change did not cause is left out, because the
    //    number of a step is wrong only beside the other numbers of its list.
    // 3. We check each index that covers one of the files, also where the index itself was not
    //    named or did not change. A file without a row is a fault of the index, and whoever
    //    adds the file has to see it.
    // 4. We sort by file and line, so that two calls print the same.

    // 1. collect the files
    let mut known = KnownRepositories {
        git,
        repositories: Vec::new(),
    };
    let mut files = BTreeSet::new();
    let change = match input {
        LintInput::Paths(paths) => {
            for path in paths {
                files.extend(list_named_files(&mut known, &folder.join(path))?);
            }
            None
        }
        LintInput::DiffBase(base) => {
            let change = read_change(&mut known, folder, base)?;
            files.extend(change.files.keys().chain(&change.moved_paths).cloned());
            Some(change)
        }
    };
    let change = change.as_ref();

    // 2. check each file
    let mut diagnostics = Vec::new();
    let mut unchecked_files = Vec::new();
    for file in &files {
        // The change took it away, or it is no file to read.
        if change.is_some_and(|c| !c.files.contains_key(file)) {
            continue;
        }
        match check_file(&mut known, file, change)? {
            Some(found) => diagnostics.extend(found),
            None => unchecked_files.push(file.clone()),
        }
    }

    // 3. check the indexes
    // By now each repository with one of the files is known. A plan that the call names
    // brings in none.
    for repository in &known.repositories {
        diagnostics.extend(check_folder_indexes(repository, &files, change)?);
    }

    // 4. sort
    diagnostics.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    Ok(LintReport {
        diagnostics,
        unchecked_files,
    })
}
