//! The tests of the reads of commits and diffs, on scratch repositories that
//! the real `git` makes.

use super::*;
use crate::repository_location::tests::{make_repository, run_git};
use proptest::prelude::*;
use std::fs;
use std::sync::atomic::{AtomicI64, Ordering};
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

/// The author time that `commit_all` gives to its next commit, in seconds.
static NEXT_AUTHOR_TIME: AtomicI64 = AtomicI64::new(1_700_000_000);

/// Commits every file of `repository` and returns the commit. Each commit has a time of its
/// own. Where two commits have the same author and the same time, katai takes one for an edited
/// form of the other.
pub(crate) fn commit_all(git: &Git, repository: &Path) -> CommitId {
    run_git(git, repository, &["add", "--all"]);
    let time = NEXT_AUTHOR_TIME.fetch_add(1, Ordering::Relaxed);
    let date = format!("--date={time} +0000");
    let arguments = ["commit", "-q", "--allow-empty", &date, "-m", "files"];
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

        let target = DiffTarget::Commit(to.clone());
        let changed = list_changed_files(&git, &repository, &from, &target).unwrap();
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

/// Returns the text of a file of 120 lines, in which each line of `edited` has the same new
/// text. All other lines differ from each other and from those of every other `name`, except
/// that two lines of `twins` are equal.
fn numbered_lines(name: &str, edited: &[u32]) -> String {
    (1..=120)
        .map(|n| {
            if edited.contains(&n) {
                "the same edit\n".to_owned()
            } else if name == "twins" && [10, 99].contains(&n) {
                // The edit of either line takes out and adds the same text.
                "the same line\n".to_owned()
            } else {
                format!("{name}, line {n}\n")
            }
        })
        .collect()
}

#[test]
fn a_commit_keeps_its_partner_through_a_rebase() {
    // An example test: each commit is a case that a comparison of two commits can get wrong.
    // git's `--cherry-pick` fails on the first one, because it also compares the lines
    // around an edit.
    let git = Git::find().unwrap();
    let tmp = TempDir::new().unwrap();
    let repository = tmp.path().join("feed");
    make_repository(&git, &repository);
    let run = |arguments: &[&str]| run_git(&git, &repository, arguments);
    let write = |path: &str, bytes: &[u8]| fs::write(repository.join(path), bytes).unwrap();
    let commit = || commit_all(&git, &repository);
    write("twins", numbered_lines("twins", &[]).as_bytes());
    write("old-name", numbered_lines("moved", &[]).as_bytes());
    write("image", &[0, 1, 2]);
    write("latin", b"caf\xe9\n");
    let start = commit();

    run(&["switch", "-q", "-c", "feed"]);
    write("twins", numbered_lines("twins", &[10]).as_bytes());
    commit();
    write("twins", numbered_lines("twins", &[10, 99]).as_bytes());
    let second_twin = commit();
    write("image", &[0, 1, 3]);
    commit();
    run(&["mv", "old-name", "new-name"]);
    write("new-name", numbered_lines("moved", &[60]).as_bytes());
    commit();
    // Two new images with the same bytes differ only in their paths.
    write("one.png", &[0, 7]);
    commit();
    write("two.png", &[0, 7]);
    commit();
    write("latin", b"caf\xe8\n");
    let head = commit();
    // An empty commit changes no line, so nobody has to read it.
    commit();

    // The other work is two lines away from the first edit, and it makes the renamed file
    // longer.
    run(&["switch", "-q", "-c", "other", start.as_str()]);
    let near = numbered_lines("twins", &[]).replace("twins, line 12\n", "near\n");
    write("twins", near.as_bytes());
    let longer = format!("{}{}", "new\n".repeat(10), numbered_lines("moved", &[]));
    write("old-name", longer.as_bytes());
    let other = commit();
    run(&["switch", "-q", "feed"]);
    run(&["rebase", "-q", "other"]);
    let rebased = find_commit(&git, &repository, "feed").unwrap().unwrap();

    let list = |to: &CommitId, without: &CommitId| {
        list_commit_patches(&git, &repository, to, &[without]).unwrap()
    };
    let (old, new) = (list(&head, &start), list(&rebased, &other));
    assert_eq!((old.len(), new.len()), (7, 7));
    assert_eq!(old.last().map(|c| &c.commit), Some(&head));
    assert!(old.iter().zip(&new).all(|(o, n)| o.commit != n.commit));
    assert_eq!(select_unmatched_commits(&new, &old), []);
    assert_eq!(select_unmatched_commits(&old, &new), []);

    // Each commit is the partner of one other, so the second of two commits with the same
    // edit stays alone. A commit with the same id goes first as a partner.
    let twins = &old[..2];
    assert_eq!(select_unmatched_commits(twins, &new[..1]), [second_twin]);
    assert_eq!(
        select_unmatched_commits(twins, &old[1..2]),
        [old[0].commit.clone()]
    );

    // Other bytes of the same image, another letter that is no UTF-8, and a space at the end
    // of the last line of a commit.
    for (i, path, bytes) in [
        (2, "image", &[0, 1, 4][..]),
        (6, "latin", b"caf\xea\n"),
        (6, "latin", b"caf\xe8 \n"),
    ] {
        run(&["switch", "-q", "--detach", start.as_str()]);
        write(path, bytes);
        let changed = list(&commit(), &start);
        assert_eq!(select_unmatched_commits(&changed, &old[i..=i]).len(), 1);
    }
}
