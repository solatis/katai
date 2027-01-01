//! The check of the index of a folder: the table in its instruction file that says which file
//! to open for which task (ADR-21). In this file a path is relative to the folder of the
//! index and has forward slashes, as `event/run.rs`.

use std::collections::BTreeSet;
use std::path::Path;

use crate::lint::markdown::{MarkdownBlock, Table, parse_markdown_blocks};
use crate::lint::{LintDiagnostic, LintRule};

/// The columns that make a table the index of a folder.
const INDEX_COLUMNS: [&str; 3] = ["File", "What", "When to open"];

/// Returns the first table with the columns of an index in the instruction file `text`, or
/// `None` where it has none. Such a file is no index. So a repository that documents its
/// folders in another way gets no diagnostic and needs no setting.
pub fn find_index_table(text: &str) -> Option<Table> {
    parse_markdown_blocks(text)
        .into_iter()
        .find_map(|b| match b {
            MarkdownBlock::Table(t) if t.columns == INDEX_COLUMNS => Some(t),
            _ => None,
        })
}

/// Lists the folders above `path`, the highest first, as `a` and `a/b` for `a/b/c.rs`.
fn folders_above(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(i, _)| &path[..i])
}

/// Says whether `folder` holds only the tests of a file beside it, as `log/` with `tests.rs`
/// beside `log.rs`. Its own index, which has one of the names `instruction_files`, does not
/// count.
fn holds_only_tests(folder: &str, files: &[String], instruction_files: &BTreeSet<String>) -> bool {
    let has_tested_file = files.iter().any(|file| {
        // In `log.d/a` the part behind the period is no ending.
        file.rsplit_once('.')
            .is_some_and(|(stem, ending)| stem == folder && !ending.contains('/'))
    });
    let mut below = files
        .iter()
        .filter_map(|file| file.strip_prefix(folder)?.strip_prefix('/'));
    has_tested_file
        && below.all(|file| {
            // The word has to stand alone, because `latest.rs` is no test.
            instruction_files.contains(file)
                || file
                    .split(['_', '-', '.', '/'])
                    .any(|word| matches!(word, "test" | "tests" | "spec"))
        })
}

/// Lists the paths that need a row in the index of a folder with the files `files`, at any
/// depth. A subfolder ends with a slash. The other parameters are those of
/// `check_folder_index`.
fn list_indexed_paths(
    files: &[String],
    indexed_folders: &BTreeSet<String>,
    instruction_files: &BTreeSet<String>,
) -> BTreeSet<String> {
    let needed = files.iter().filter_map(|file| {
        // The highest folder with an index stands for all that is below it, and its own index
        // lists the rest.
        match folders_above(file).find(|f| indexed_folders.contains(*f)) {
            Some(f) if holds_only_tests(f, files, instruction_files) => None,
            Some(f) => Some(format!("{f}/")),
            None => (!instruction_files.contains(file)).then(|| file.clone()),
        }
    });
    needed.collect()
}

/// A diagnostic on the index of a folder, with what decides whether a change is answerable
/// for it.
pub struct FolderIndexDiagnostic {
    pub diagnostic: LintDiagnostic,
    /// The file or the folder that it is about, from the folder of the index.
    pub path: String,
}

/// Compares the rows of `table`, the index in the file `index`, with `files`, the files below
/// its folder that git tracks or would add. `indexed_folders` are the folders below it that
/// have an index of their own, and `instruction_files` the names that an instruction file has
/// in this repository. `is_there` says whether a path from the folder leads to a file or to a
/// folder of the repository.
pub fn check_folder_index(
    index: &Path,
    table: &Table,
    files: &[String],
    indexed_folders: &BTreeSet<String>,
    instruction_files: &BTreeSet<String>,
    is_there: impl Fn(&str) -> bool,
) -> Vec<FolderIndexDiagnostic> {
    // We make the list of the paths that need a row and compare it with the rows.
    //
    // 1. We read the paths that the rows name.
    // 2. We list what needs a row. A subfolder with an index needs one for all that is below
    //    it, and none where it holds only the tests of a file beside it. Every other file needs
    //    one by its path, but the instruction files of the folder itself need none.
    // 3. We report each row that names nothing. A row for a folder that needs none, such as
    //    one of tests, is allowed.
    // 4. We report each path without a row, at the end of the table.

    let report = |path: &str, line: usize, rule: LintRule, message: String| {
        let diagnostic = LintDiagnostic::new(index, line, rule, message);
        let path = path.to_owned();
        FolderIndexDiagnostic { diagnostic, path }
    };

    // 1. read the rows
    let mut rows: Vec<(usize, &str)> = Vec::new();
    for row in &table.rows {
        let cell = row
            .cells
            .first()
            .expect("a row has a cell for each column, and an index has three columns");
        // A repository can write the name of a file as a link or as plain text.
        let plain = cell.code_spans.is_empty().then_some(&cell.text);
        let paths = cell.code_spans.iter().chain(plain);
        rows.extend(paths.map(|path| (row.line, path.trim_start_matches("./"))));
    }

    // 2. list what needs a row
    let needed = list_indexed_paths(files, indexed_folders, instruction_files);

    // 3. report the rows that name nothing
    let dangling = rows
        .iter()
        .filter(|(_, path)| !is_there(path))
        .map(|(line, path)| {
            let message = format!("the row names `{path}`, and nothing is there");
            report(path, *line, LintRule::DanglingIndexRow, message)
        });

    // 4. report the paths without a row
    // A row can name a folder without the slash at its end.
    let named: BTreeSet<&str> = rows.iter().map(|(_, p)| p.trim_end_matches('/')).collect();
    let end = table.rows.last().map_or(table.line, |row| row.line);
    let missing = needed
        .iter()
        .filter(|path| !named.contains(path.trim_end_matches('/')))
        .map(|path| {
            let message = format!("the index has no row for `{path}`");
            report(path, end, LintRule::MissingIndexRow, message)
        });
    dangling.chain(missing).collect()
}
