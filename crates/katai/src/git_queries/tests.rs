//! The tests of the reads of commits and diffs, on scratch repositories that
//! the real `git` makes.

use super::*;
use crate::repository_location::tests::{make_repository, run_git};
use proptest::prelude::*;
use std::fs;
use tempfile::TempDir;

/// How many repositories the test makes. Each takes about ten runs of git, so
/// they are fewer than proptest's default.
const CASES_IN_REPOSITORIES: u32 = 24;

/// What happens to one file between two commits.
#[derive(Clone, Copy, Debug)]
enum FileAction {
    Keep,
    Edit,
    Delete,
    Rename,
    Add,
}

/// Draws the action on each file, and whether its path has a letter beyond
/// ASCII.
fn drawn_file_actions() -> impl Strategy<Value = Vec<(FileAction, bool)>> {
    let action = prop::sample::select(vec![
        FileAction::Keep,
        FileAction::Edit,
        FileAction::Delete,
        FileAction::Rename,
        FileAction::Add,
    ]);
    prop::collection::vec((action, any::<bool>()), 0..6)
}

/// Commits every file of `repository` and returns the commit.
pub(crate) fn commit_all(git: &Git, repository: &Path) -> CommitId {
    run_git(git, repository, &["add", "--all"]);
    let arguments = ["commit", "-q", "--allow-empty", "-m", "files"];
    run_git(git, repository, &arguments);
    find_commit(git, repository, "HEAD").unwrap().unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_IN_REPOSITORIES))]

    #[test]
    fn the_changed_files_are_the_actions_that_were_taken(actions in drawn_file_actions()) {
        // We commit the files, take the drawn action on each and commit again. While we
        // do so, we note the change that git has to report and the paths that are then
        // there, and hold the three reads of the two commits against these notes.

        let git = Git::find().unwrap();
        let tmp = TempDir::new().unwrap();
        let repository = tmp.path().join("feed");
        make_repository(&git, &repository);
        let write = |path: &str, text: &str| {
            let path = repository.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };

        let files: Vec<(FileAction, String, String)> = actions
            .into_iter()
            .enumerate()
            .map(|(i, (action, has_accent))| {
                let name = if has_accent { "caf\u{e9}" } else { "feed" };
                // No two files share a line, so git pairs each renamed file
                // with the right one, and a deleted one with no added one.
                let text = [1, 2, 3, 4].map(|line| format!("file {i}, line {line}\n")).concat();
                (action, format!("src/{name}-{i}.txt"), text)
            })
            .collect();

        for (action, path, text) in &files {
            if !matches!(action, FileAction::Add) {
                write(path, text);
            }
        }
        let from = commit_all(&git, &repository);

        let mut expected = Vec::new();
        // The paths of the files at the second commit.
        let mut left = Vec::new();
        for (action, path, text) in &files {
            let path = path.clone();
            match action {
                FileAction::Keep => left.push(path),
                FileAction::Edit => {
                    write(&path, &format!("{text}one more line\n"));
                    left.push(path.clone());
                    expected.push(ChangedFile::Modified { path });
                }
                FileAction::Delete => {
                    fs::remove_file(repository.join(&path)).unwrap();
                    expected.push(ChangedFile::Deleted { path });
                }
                FileAction::Rename => {
                    let renamed = format!("renamed/{path}");
                    write(&renamed, text);
                    fs::remove_file(repository.join(&path)).unwrap();
                    left.push(renamed.clone());
                    expected.push(ChangedFile::Renamed { old_path: path, path: renamed });
                }
                FileAction::Add => {
                    write(&path, text);
                    left.push(path.clone());
                    expected.push(ChangedFile::Added { path });
                }
            }
        }
        let to = commit_all(&git, &repository);

        let changed = list_changed_files(&git, &repository, &from, &to).unwrap();
        prop_assert_eq!(changed.len(), expected.len(), "{:?}", changed);
        let diff = read_diff(&git, &repository, &from, &to).unwrap();
        for file in &expected {
            prop_assert!(changed.contains(file), "{:?} is not in {:?}", file, changed);
            let paths = match file {
                ChangedFile::Added { path }
                | ChangedFile::Deleted { path }
                | ChangedFile::Modified { path } => vec![path],
                ChangedFile::Renamed { old_path, path } => vec![old_path, path],
            };
            for path in paths {
                prop_assert!(diff.contains(path.as_str()), "{} is not in {}", path, diff);
            }
        }
        let mut at_commit = list_files_at_commit(&git, &repository, &to).unwrap();
        at_commit.sort();
        left.sort();
        prop_assert_eq!(at_commit, left);
    }
}
