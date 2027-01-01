//! The test of the comparison of what lies below a work item at two times, on scratch
//! repositories that the real `git` makes.

use std::fs;
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::sample::Index;
use tempfile::TempDir;

use super::*;
use crate::git_queries::tests::commit_all;
use crate::repository_location::tests::{make_repository, run_git};
use crate::typed_key::TextSerializable as _;

/// How many repositories the test makes. Each takes about a hundred runs of git, so they
/// are fewer than proptest's default.
const CASES_IN_REPOSITORIES: u32 = 24;

/// How many commits the lower work item gets at most: three at the start, and one from each
/// of the four operations.
const MOST_COMMITS: usize = 7;

/// What a commit of the lower work item changes.
#[derive(Clone, Copy, Debug)]
enum Edit {
    /// A line with a text that no other line has.
    Line,
    /// A line whose old text is that of each other commit with this edit. The new text is
    /// too, until one of them is rewritten.
    RepeatedLine,
    /// A binary file.
    Image,
    /// The path of a file, and a line in it.
    Rename,
}

/// A commit of the lower work item in the model.
#[derive(Clone, Debug)]
struct LowerCommit {
    edit: Edit,
    /// Says which line or file is edited. No two commits have the same place.
    place: usize,
    /// Is 0 until the commit is rewritten. A rewritten commit has a version that no other
    /// commit has.
    version: usize,
}

impl LowerCommit {
    /// Names the text of the changed lines of the commit. Two repeated lines of one version
    /// have the same text at two places, and so one name.
    fn name_changed_lines(&self) -> String {
        let (edit, version) = (self.edit, self.version);
        match edit {
            Edit::RepeatedLine => format!("{edit:?} {version}"),
            _ => format!("{edit:?} {} {version}", self.place),
        }
    }
}

/// What happens after a reader read the upper work item at the start. After each change of
/// the lower one the upper one is rebased onto it.
#[derive(Clone, Debug)]
enum Operation {
    /// The lower work item is rebased onto the base branch.
    Rebase,
    /// Other work is merged into the base branch.
    BaseWork,
    Add(Edit),
    Drop(Index),
    Rewrite(Index),
}

/// The drawn start of a repository and what happens to it.
#[derive(Clone, Debug)]
struct History {
    first_edits: Vec<Edit>,
    operations: Vec<Operation>,
    /// Whether the base work changes the lines directly below those of the lower work item.
    is_base_work_adjacent: bool,
}

fn drawn_history() -> impl Strategy<Value = History> {
    let edit = || {
        prop::sample::select(vec![
            Edit::Line,
            Edit::RepeatedLine,
            Edit::Image,
            Edit::Rename,
        ])
    };
    let other_work = || prop_oneof![Just(Operation::Rebase), Just(Operation::BaseWork)];
    let any_operation = prop_oneof![
        2 => other_work(),
        1 => edit().prop_map(Operation::Add),
        1 => any::<Index>().prop_map(Operation::Drop),
        1 => any::<Index>().prop_map(Operation::Rewrite),
    ];
    // Half of the histories leave the lower work item as it is, and only other work comes
    // below it. They find a wrong "changed". In most histories of the other half the lower
    // work item does change, and "changed" is right there. Two operations are the fewest
    // that put other work below it, which are the work itself and the rebase onto it.
    let operations = prop_oneof![
        prop::collection::vec(any_operation, 1..=4),
        prop::collection::vec(other_work(), 2..=4),
    ];
    (
        prop::collection::vec(edit(), 1..=3),
        operations,
        any::<bool>(),
    )
        .prop_map(|(first_edits, operations, is_base_work_adjacent)| History {
            first_edits,
            operations,
            is_base_work_adjacent,
        })
}

/// Returns the index of the line that a commit with the place `place` edits. The lines of
/// two places are 12 lines apart.
fn line_of_place(place: usize) -> usize {
    12 * place + 6
}

/// A repository in which the branch `up` lies on the branch `low`, and `low` on `main`. The
/// work item `a` has `up`, and `b` has `low`.
struct StackRepository {
    git: Git,
    folder: PathBuf,
    /// The folder with the plans.
    unit_folder: PathBuf,
}

impl StackRepository {
    /// Makes the repository with the files that the edits change, on `main` alone.
    fn make(folder: &Path) -> Self {
        let r = Self {
            git: Git::find().unwrap(),
            folder: folder.join("feed"),
            unit_folder: folder.join("unit"),
        };
        make_repository(&r.git, &r.folder);
        // git for Windows otherwise writes other line ends than the ones that the test
        // wrote.
        r.run(&["config", "core.autocrlf", "false"]);
        r.run(&["branch", "-M", "main"]);

        let number_lines = |name: &str| {
            let lines = (0..line_of_place(MOST_COMMITS)).map(|n| format!("{name}, line {n}"));
            lines.collect::<Vec<_>>().join("\n") + "\n"
        };
        r.write("lines", number_lines("lines"));
        r.write("twins", number_lines("twins"));
        for place in 0..MOST_COMMITS {
            // The lines between them differ. In a run of equal lines git can name any of
            // them as the one that was taken out, and not the same one after a rebase.
            r.replace_line("twins", line_of_place(place), "the same line");
        }
        for place in 0..MOST_COMMITS {
            r.write(&format!("image-{place}"), [0, u8::try_from(place).unwrap()]);
            let name = format!("old-{place}");
            r.write(&name, number_lines(&name));
        }
        commit_all(&r.git, &r.folder);

        for (slug, branch, base) in [("a", "up", "low"), ("b", "low", "main")] {
            let plan = plan_path(&r.unit_folder, slug);
            fs::create_dir_all(plan.parent().unwrap()).unwrap();
            let text = format!("Branch: {branch}\nBase: {base}\nNeeds: none\nPR title: a title\n");
            fs::write(plan, text).unwrap();
        }
        r
    }

    fn run(&self, arguments: &[&str]) {
        run_git(&self.git, &self.folder, arguments);
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.folder.join(path), bytes).unwrap();
    }

    fn replace_line(&self, path: &str, index: usize, line: &str) {
        let text = fs::read_to_string(self.folder.join(path)).unwrap();
        let mut lines: Vec<&str> = text.lines().collect();
        lines[index] = line;
        self.write(path, lines.join("\n") + "\n");
    }

    fn commit_of(&self, branch: &str) -> CommitId {
        find_commit(&self.git, &self.folder, branch)
            .unwrap()
            .unwrap()
    }

    /// Commits the other work with the number `number` on `main`. Below each line that a
    /// commit of the lower work item can edit it changes one. To each file that such a
    /// commit can rename it adds a line at the top.
    fn commit_base_work(&self, number: usize, is_adjacent: bool) {
        self.run(&["switch", "-q", "main"]);
        let distance = if is_adjacent { 1 } else { 6 };
        for place in 0..MOST_COMMITS {
            let index = line_of_place(place) + distance;
            for path in ["lines", "twins"] {
                self.replace_line(path, index, &format!("base work {number}"));
            }
            let path = format!("old-{place}");
            let text = fs::read_to_string(self.folder.join(&path)).unwrap();
            self.write(&path, format!("base work {number}\n{text}"));
        }
        commit_all(&self.git, &self.folder);
    }

    fn commit_edit(&self, c: &LowerCommit) {
        let (place, version) = (c.place, c.version);
        let index = line_of_place(place);
        match c.edit {
            Edit::Line => self.replace_line("lines", index, &format!("edit {place}, {version}")),
            Edit::RepeatedLine => self.replace_line("twins", index, &format!("edit {version}")),
            Edit::Image => {
                // git takes a file with a zero byte for a binary one. The 1 makes the file
                // differ from the one at the start, which has only the first two bytes.
                let bytes = [0, place, version, 1].map(|n| u8::try_from(n).unwrap());
                self.write(&format!("image-{place}"), bytes);
            }
            Edit::Rename => {
                let (old, new) = (format!("old-{place}"), format!("new-{place}"));
                self.run(&["mv", &old, &new]);
                // The base work moves the line, so it is found by its text.
                let text = fs::read_to_string(self.folder.join(&new)).unwrap();
                let line = format!("{old}, line {index}\n");
                self.write(&new, text.replace(&line, &format!("edit {version}\n")));
            }
        }
        commit_all(&self.git, &self.folder);
    }

    /// Puts `low` with `commits` onto `base`, and `up` onto `low`. The commits are made
    /// again and not rebased by git, because a rebase stops with a conflict where the base
    /// work is next to an edit.
    fn rebuild_branches(&self, base: &CommitId, commits: &[LowerCommit]) {
        self.run(&["switch", "-q", "--detach", base.as_str()]);
        for c in commits {
            self.commit_edit(c);
        }
        self.run(&["branch", "-f", "low", "HEAD"]);
        self.write("up", "up\n");
        commit_all(&self.git, &self.folder);
        self.run(&["branch", "-f", "up", "HEAD"]);
    }

    /// Returns the stack as it is now.
    fn read_stack(&self) -> WorkItemStack {
        let slugs = ["a", "b"].map(|slug| Slug::parse(slug).unwrap());
        WorkItemStack {
            plan_headers: read_plan_headers(&self.unit_folder, &slugs).unwrap(),
            work_items: slugs
                .map(|slug| WorkItem {
                    slug,
                    ticket: None,
                    status: None,
                })
                .into(),
            merged_into_unit_base: BTreeSet::new(),
            unit_base_branch: WorkUnitBaseBranch {
                name: BranchName::try_from("main".to_owned()).unwrap(),
                reference: "refs/heads/main".to_owned(),
                commit: self.commit_of("main"),
            },
        }
    }

    /// Returns what of the other work item is in the branch of `a` now, as the task of a
    /// reader of `a` would say it.
    fn list_below_upper(&self, s: &WorkItemStack) -> Vec<OtherWorkItem> {
        let (git, folder) = (&self.git, &self.folder);
        let upper = Slug::parse("a").unwrap();
        let head = self.commit_of("up");
        let (point, _) = find_branch_point(git, folder, s, &upper, &head)
            .unwrap()
            .unwrap();
        list_other_work_items(git, folder, s, &upper, &point.commit).unwrap()
    }
}

/// Names the changed lines of `commits`, in an order that does not depend on theirs. katai
/// pairs the commits of two times by their lines alone, so the order of these says nothing.
fn name_all_changed_lines(commits: &[LowerCommit]) -> Vec<String> {
    let mut names: Vec<_> = commits
        .iter()
        .map(LowerCommit::name_changed_lines)
        .collect();
    names.sort();
    names
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_IN_REPOSITORIES))]

    #[test]
    fn a_work_item_changes_with_its_own_lines(history in drawn_history()) {
        // `commits` is the model of the lower work item, and each operation changes the
        // model and then the repository. What katai reads from the repository has to agree
        // with the model.
        let tmp = TempDir::new().unwrap();
        let r = StackRepository::make(tmp.path());
        let mut commits: Vec<LowerCommit> = history
            .first_edits
            .iter()
            .enumerate()
            .map(|(place, edit)| LowerCommit { edit: *edit, place, version: 0 })
            .collect();
        let mut base = r.commit_of("main");
        r.rebuild_branches(&base, &commits);
        let old = r.list_below_upper(&r.read_stack());
        let lines_at_reading = name_all_changed_lines(&commits);

        for (i, operation) in history.operations.iter().enumerate() {
            match operation {
                Operation::BaseWork => {
                    r.commit_base_work(i, history.is_base_work_adjacent);
                    // The branches stay where they are until the next rebase.
                    continue;
                }
                Operation::Rebase => base = r.commit_of("main"),
                Operation::Add(edit) => commits.push(LowerCommit {
                    edit: *edit,
                    place: history.first_edits.len() + i,
                    version: 0,
                }),
                // An earlier operation can have dropped every commit.
                Operation::Drop(_) | Operation::Rewrite(_) if commits.is_empty() => continue,
                Operation::Drop(index) => {
                    commits.remove(index.index(commits.len()));
                }
                Operation::Rewrite(index) => index.get_mut(&mut commits).version = i + 1,
            }
            r.rebuild_branches(&base, &commits);

            let s = r.read_stack();
            let new = r.list_below_upper(&s);
            // Each state is compared with the start, because that is what the reader of the
            // upper work item read.
            let changed = find_changed_work_items(&r.git, &r.folder, &s, &old, &new).unwrap();
            let above = list_work_items_above(&s.plan_headers, &Slug::parse("a").unwrap());
            // A commit that was added and dropped again leaves the lines as they were read.
            prop_assert_eq!(
                has_changed_below(&old, &new, &above, &changed),
                name_all_changed_lines(&commits) != lines_at_reading
            );
        }
    }
}
