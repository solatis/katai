//! The tests of the commands of `katai work-item` that work on git. Each runs on a scratch
//! repository of the real `git`, against a real server.

use super::*;
use crate::check_command::tests::{
    CHECKS_OF_TESTS, Scene, SceneRow, commit_file, make_stacked_branches, run_rows,
};
use crate::checks::CheckTarget;
use crate::commit_id::CommitId;
use crate::event::WorkItemStatus;
use crate::files::{plan_path, resolve_folder};
use crate::read_model::WorkItemReview;
use crate::repository_location::tests::{fail_git, run_git, write_file};
use crate::repository_state::{ChecksState, PullRequestState};
use crate::stage_calls::tests::{a_time, log_lines};
use crate::typed_key::TextSerializable as _;
use jiff::SignedDuration;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The words that an entry has only where katai does not know for sure where the commits of
/// the work item start.
const GUESS: &str = "is a guess";

/// Returns the entry of the work item `slug` in the list `text`, with one line for each of
/// its lines and without their indent.
fn find_entry(text: &str, slug: &str) -> String {
    let first = format!("{slug}:");
    let entry = text
        .split("\n\n")
        .find(|e| e.starts_with(&first))
        .unwrap_or_else(|| panic!("no entry of {slug} in {text}"));
    entry
        .lines()
        .map(|line| line.trim_start().to_owned() + "\n")
        .collect()
}

/// Checks that `text` has each of `expected`.
pub(super) fn expect_in(text: &str, expected: &[&str]) {
    for e in expected {
        assert!(text.contains(e), "`{e}` is not in:\n{text}");
    }
}

/// Checks that `text` has none of `unexpected`.
fn expect_not_in(text: &str, unexpected: &[&str]) {
    for e in unexpected {
        assert!(!text.contains(e), "`{e}` is in:\n{text}");
    }
}

/// Returns the words of each command of git that `entry` prints on a line of its own.
fn find_commands(entry: &str) -> Vec<Vec<String>> {
    entry
        .lines()
        .filter(|line| line.starts_with("git "))
        .map(|line| shlex::split(line).unwrap())
        .collect()
}

/// Checks that `folder`, a word of a printed command, is the folder `expected`.
fn expect_folder(folder: &str, expected: &Path) {
    // git prints a path with its links resolved, and with forward slashes on Windows.
    let [folder, expected] = [Path::new(folder), expected].map(|p| resolve_folder(p).unwrap());
    assert_eq!(folder, expected);
}

impl Scene {
    /// Runs `katai work-item list` at the time `now`, as a session that does not hold the
    /// unit, and checks that the log of the unit stays as it is.
    fn list_at(&self, now: Timestamp) -> String {
        let read_log = || log_lines(self.paths.data_folder(), &self.unit);
        let before = read_log();
        let i = self.input_of("s2");
        let text = list_work_items(&i, CHECKS_OF_TESTS, self.unit.number, now).unwrap();
        assert_eq!(read_log(), before);
        text
    }

    fn list(&self) -> String {
        self.list_at(Timestamp::now())
    }

    /// Returns what the list says of the work item `slug`.
    fn read_entry(&self, slug: &str) -> String {
        find_entry(&self.list(), slug)
    }

    /// Writes the plans of `a` with the branch `low`, and of `b` with the branch `up` on top
    /// of it, and approves both. `b` needs `a`. The branches do not exist yet.
    pub(super) fn plan_stack(&self) {
        self.write_plan_with_needs("a", "low", "main", "none");
        self.write_plan_with_needs("b", "up", "low", "a");
        self.set_status("a", WorkItemStatus::Approved);
        self.set_status("b", WorkItemStatus::Approved);
    }

    /// Does what `plan_stack` does, makes both branches as `make_stacked_branches` has them,
    /// and returns the commits of `a`.
    pub(super) fn start_stack(&self) -> [CommitId; 2] {
        self.plan_stack();
        make_stacked_branches(self)
    }

    /// Runs `command`, which an entry printed, and checks that it runs in `folder`.
    fn run_printed(&self, command: &[String], folder: &Path) {
        let words: Vec<&str> = command.iter().map(String::as_str).collect();
        assert_eq!(words[..2], ["git", "-C"]);
        expect_folder(words[2], folder);
        // The command names its folder, so it may start in any other.
        run_git(&self.git, &self.main, &words[1..]);
    }

    /// Returns the files that the commits of `branch` after `below` change.
    fn list_own_files(&self, below: &str, branch: &str) -> Vec<String> {
        let range = format!("{below}..{branch}");
        let arguments = ["log", "--reverse", "--format=", "--name-only", &range];
        let text = self.git.read_text(&self.main, &arguments).unwrap();
        text.lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Runs the rebase that the entry of `slug` prints for `branch`, which is checked out in
    /// `worktree`. Checks that the branch then lies on the head of `below` with only the
    /// commits that change `files`, and that the list says so.
    fn follow_rebase(
        &self,
        slug: &str,
        worktree: &Path,
        below: &str,
        branch: &str,
        files: &[&str],
    ) {
        let entry = self.read_entry(slug);
        let head = self.head_of(below);
        expect_in(&entry, &[&format!("which is not the head of `{below}`.")]);
        let [command] = &find_commands(&entry)[..] else {
            panic!("there is not one command in:\n{entry}");
        };
        self.run_printed(command, worktree);
        let merge_base = ["merge-base", below, branch];
        let found = self.git.read_text(&self.main, &merge_base).unwrap();
        assert_eq!(found.trim_end(), head.as_str());
        assert_eq!(self.list_own_files(below, branch), files);
        let on_head = format!("on {}, the head below it.", head.abbreviated());
        expect_in(&self.read_entry(slug), &[&on_head]);
    }

    /// Makes a worktree for the branch `low`, which the scene has checked out nowhere.
    pub(super) fn add_worktree_of_low(&self) -> PathBuf {
        run_git(
            &self.git,
            &self.main,
            &["worktree", "add", "-q", "../low", "low"],
        );
        self.main.with_file_name("low")
    }

    /// Puts `b` below `a` in the merge order. Its branch does not move.
    pub(super) fn swap_order(&self) {
        self.write_plan_with_needs("b", "up", "main", "none");
        self.write_plan_with_needs("a", "low", "up", "none");
    }

    /// Changes the last commit of `low`, as the repair of a finding does.
    fn rewrite_low(&self) {
        self.git_in_worktree(&["switch", "-q", "low"]);
        write_file(&self.worktree, "low-2.rs", "fn lower() {}\n");
        self.git_in_worktree(&["commit", "-q", "-a", "--amend", "-m", "low"]);
        self.git_in_worktree(&["switch", "-q", "up"]);
    }

    /// Puts the two commits of `low` on a new commit of `main`, and then removes git's record
    /// of where each branch was.
    pub(super) fn rebase_low_and_lose_record(&self) {
        self.push_to_main("other.rs", "low");
        self.git_in_worktree(&["rebase", "-q", "origin/main"]);
        self.git_in_worktree(&["switch", "-q", "up"]);
        self.git_in_worktree(&["reflog", "expire", "--expire=all", "--all"]);
    }
}

/// The rows on a work item without a branch, and on its plan.
const PLAN_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "no work item was started",
        run: |s| {
            s.plan_stack();
            let text = s.list();
            // The merge order is `a`, `b`, and a work item without a plan goes last.
            let order: Vec<&str> = text
                .split("\n\n")
                .skip(1)
                .map(|entry| entry.split(':').next().unwrap())
                .collect();
            assert_eq!(order, ["a", "b", "c"]);
            let lower = find_entry(&text, "a");
            expect_in(
                &lower,
                &["into main", "`low` does not exist yet.", "Not read yet"],
            );
            expect_not_in(&lower, &["To run", "pull request", "review"]);
            expect_in(
                &find_entry(&text, "b"),
                &[
                    "needs a,",
                    "into low",
                    "`up` does not exist yet. `a` has no branch yet.",
                ],
            );
            expect_in(&find_entry(&text, "c"), &["no plan"]);
        },
    },
    SceneRow {
        name: "one work item was started, and another one needs it",
        run: |s| {
            s.plan_stack();
            s.git_in_worktree(&["switch", "-q", "-c", "low", "origin/main"]);
            let head = commit_file(&s.git, &s.worktree, "low.rs", "fn low() {}\n");
            expect_in(&s.read_entry("b"), &["`a` has 1 commit and was not read."]);
            s.read_change();
            let text = s.list();
            let was_read = format!("`a` has 1 commit and was read at {}.", head.abbreviated());
            expect_in(&find_entry(&text, "b"), &[&was_read]);
            let below = format!(
                "`low` has 1 commit on {}, the head below it.",
                s.base.abbreviated()
            );
            expect_in(
                &find_entry(&text, "a"),
                &[
                    &below,
                    "Read at the head, no finding open.",
                    "Its pull request is not known: ",
                ],
            );
            expect_not_in(&text, &["To run", GUESS]);

            commit_file(&s.git, &s.worktree, "low.rs", "fn lower() {}\n");
            let at = format!("Read at {}, no finding open.", head.abbreviated());
            let new = "To run: follow-up-read, because no reader has read 1 commit";
            expect_in(&s.read_entry("a"), &[&at, new]);
        },
    },
    SceneRow {
        name: "the plan is not approved",
        run: |s| {
            expect_in(
                &s.read_entry("a"),
                &[
                    "Plan not approved, no finding open.",
                    "To run: plan-read, because ",
                ],
            );
            s.expect_to_run(CheckTarget::Plan, &["plan-read"]);
            s.answer(&["plan-read"], "1. One.\n2. Two.\n");
            let entry = s.read_entry("a");
            // The state of the plan goes before everything else.
            let second = entry.lines().nth(1).unwrap();
            assert_eq!(second, "Plan not approved, 2 of 2 findings open.");
            s.close("plan-read", "1, 2: ticket");
            expect_in(&s.read_entry("a"), &["Plan not approved, nothing to run."]);
        },
    },
    SceneRow {
        name: "two plans name one base, and a need is merged later",
        run: |s| {
            s.write_plan_with_needs("a", "low", "main", "b");
            s.write_plan_with_needs("b", "up", "main", "none");
            let text = s.list();
            let [_, shared, need] = text.lines().take(3).collect::<Vec<_>>()[..] else {
                panic!("there are fewer lines in {text}");
            };
            expect_in(
                shared,
                &["The plans have to be mended: ", "`a`, `b`", "`main`"],
            );
            expect_in(need, &["The plans have to be mended: ", "`a` needs `b`"]);
        },
    },
    SceneRow {
        name: "a plan does not say what its work item needs",
        run: |s| {
            let plan = plan_path(&s.unit_folder(), "b");
            fs::write(&plan, "Branch: up\nBase: main\nPR title: a title\n").unwrap();
            let i = s.input_of("s2");
            let e = list_work_items(&i, CHECKS_OF_TESTS, 1, Timestamp::now()).unwrap_err();
            expect_in(&e.to_string(), &["b-plan.md", "Needs"]);
        },
    },
];

/// The rows on a branch that has to move.
const REBASE_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the branch below has a new commit",
        run: |s| {
            let [_, tip] = s.start_stack();
            s.git_in_worktree(&["switch", "-q", "low"]);
            commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            s.git_in_worktree(&["switch", "-q", "up"]);
            let entry = s.read_entry("b");
            expect_in(
                &entry,
                &[&format!("`up` has 1 commit on {}", tip.abbreviated())],
            );
            expect_not_in(&entry, &[GUESS]);
            s.follow_rebase("b", &s.worktree, "low", "up", &["up.rs"]);
        },
    },
    SceneRow {
        name: "the branch below was rewritten",
        run: |s| {
            s.start_stack();
            s.rewrite_low();
            expect_not_in(&s.read_entry("b"), &[GUESS]);
            s.follow_rebase("b", &s.worktree, "low", "up", &["up.rs"]);
        },
    },
    SceneRow {
        name: "the branch below was rewritten, and git lost its record",
        run: |s| {
            let lower = s.start_stack();
            s.rebase_low_and_lose_record();
            let [first, second] = lower
                .each_ref()
                .map(|c| format!("{} of `a`", c.abbreviated()));
            let entry = s.read_entry("b");
            expect_in(
                &entry,
                &[
                    GUESS,
                    &format!("carry along commits that another work item has: {first}, {second}."),
                    "move exactly those of this work item onto `low`.",
                ],
            );
            assert_eq!(find_commands(&entry), Vec::<Vec<String>>::new());
        },
    },
    SceneRow {
        name: "the branch below was rewritten, and a commit of the work item is a merge",
        run: |s| {
            s.start_stack();
            let own = s.head_of("up");
            s.git_in_worktree(&["switch", "-q", "-c", "side", "up~1"]);
            let side = commit_file(&s.git, &s.worktree, "side.rs", "fn side() {}\n");
            s.git_in_worktree(&["switch", "-q", "up"]);
            s.git_in_worktree(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
            let merge = s.head_of("up");
            s.rewrite_low();
            let entry = s.read_entry("b");
            let merges = format!("These commits are merges: {}.", merge.abbreviated());
            expect_in(&entry, &[&merges, own.abbreviated(), side.abbreviated()]);
            expect_not_in(&entry, &[GUESS]);
            assert_eq!(find_commands(&entry), Vec::<Vec<String>>::new());
        },
    },
    SceneRow {
        name: "the branch below a work item without a commit was rewritten",
        run: |s| {
            let [_, tip] = s.start_stack();
            s.git_in_worktree(&["reset", "-q", "--hard", "low"]);
            s.rewrite_low();
            expect_in(
                &s.read_entry("b"),
                &[&format!("`up` has no commit on {}", tip.abbreviated())],
            );
            s.follow_rebase("b", &s.worktree, "low", "up", &[]);
        },
    },
    SceneRow {
        name: "the work item was cut from the unit's base, and does not need the one below it",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["switch", "-q", "-C", "up", "origin/main"]);
            commit_file(&s.git, &s.worktree, "up.rs", "fn up() {}\n");
            s.write_plan_with_needs("b", "up", "low", "none");
            // git names a commit that came as a patch in another way than one that was typed.
            let show = ["format-patch", "-1", "--stdout", "origin/feed-b"];
            let patch = s.git.read_text(&s.main, &show).unwrap();
            let file = s.main.with_file_name("the.patch");
            fs::write(&file, patch + "\n").unwrap();
            s.git_in_worktree(&["am", "-q", file.to_str().unwrap()]);
            expect_not_in(&s.read_entry("b"), &[GUESS]);
            s.follow_rebase("b", &s.worktree, "low", "up", &["up.rs", "k.rs"]);
        },
    },
    SceneRow {
        name: "somebody added a commit to the branch on the host",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["switch", "-q", "--detach", "low"]);
            commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            s.git_in_worktree(&["push", "-q", "origin", "HEAD:refs/heads/low"]);
            s.push_to_main("other.rs", "up");
            let worktree = s.add_worktree_of_low();
            let entry = s.read_entry("a");
            expect_in(&entry, &["`low` has 3 commits", "`origin/low` has"]);
            let [take] = &find_commands(&entry)[..] else {
                panic!("there is not one command in:\n{entry}");
            };
            s.run_printed(take, &worktree);
            let files = ["low-1.rs", "low-2.rs", "host.rs"];
            s.follow_rebase("a", &worktree, "origin/main", "low", &files);
        },
    },
    SceneRow {
        name: "the order changed after a reader was asked",
        run: |s| {
            s.start_stack();
            for work_item in ["a", "b"] {
                s.prepare_as("s1", work_item, &["code-read"]).unwrap();
            }
            s.swap_order();
            expect_not_in(&s.read_entry("b"), &[GUESS]);
            s.follow_rebase("b", &s.worktree, "origin/main", "up", &["up.rs"]);
            // No worktree has the branch of the one that was passed.
            let entry = s.read_entry("a");
            expect_in(
                &entry,
                &[
                    "No worktree has the branch checked out.",
                    "`katai work-item start`",
                ],
            );
            assert_eq!(find_commands(&entry), Vec::<Vec<String>>::new());
            let worktree = s.add_worktree_of_low();
            s.follow_rebase("a", &worktree, "up", "low", &["low-1.rs", "low-2.rs"]);
        },
    },
    SceneRow {
        name: "the order changed, and nothing says where the branch lay",
        run: |s| {
            let [first, second] = s.start_stack();
            s.swap_order();
            let (first, second) = (first.abbreviated(), second.abbreviated());
            expect_in(
                &s.read_entry("b"),
                &[
                    GUESS,
                    "leave out commits that the unit's base lacks",
                    first,
                    second,
                ],
            );
        },
    },
    SceneRow {
        name: "the order changed, and the branch lay on a commit that changes nothing",
        run: |s| {
            s.plan_stack();
            s.git_in_worktree(&["switch", "-q", "-c", "low", "origin/main"]);
            s.git_in_worktree(&["commit", "-q", "--allow-empty", "-m", "empty"]);
            let empty = s.head_of("low");
            let first = commit_file(&s.git, &s.worktree, "low-1.rs", "fn low() {}\n");
            s.git_in_worktree(&["switch", "-q", "-c", "up"]);
            commit_file(&s.git, &s.worktree, "up.rs", "fn up() {}\n");
            s.swap_order();
            let left_out = format!(
                "has them: {}, {}.",
                empty.abbreviated(),
                first.abbreviated()
            );
            expect_in(&s.read_entry("b"), &[GUESS, &left_out]);
        },
    },
    SceneRow {
        name: "the branch below once lay on an own commit, and git lost the record of this one",
        run: |s| {
            s.plan_stack();
            s.git_in_worktree(&["switch", "-q", "-c", "low", "origin/main"]);
            let first = commit_file(&s.git, &s.worktree, "low-1.rs", "fn low() {}\n");
            s.git_in_worktree(&["branch", "-q", "up"]);
            commit_file(&s.git, &s.worktree, "low-2.rs", "fn low() {}\n");
            s.git_in_worktree(&["switch", "-q", "up"]);
            s.git_in_worktree(&["reset", "-q", "--hard", "origin/main"]);
            s.swap_order();
            s.git_in_worktree(&["reflog", "expire", "--expire=all", "refs/heads/low"]);
            let left_out = format!("has them: {}.", first.abbreviated());
            expect_in(&s.read_entry("a"), &[GUESS, &left_out]);
        },
    },
    SceneRow {
        name: "the work item below was merged by squash",
        run: |s| {
            s.start_stack();
            s.merge_low_by_squash();
            s.set_status("a", WorkItemStatus::Merged);
            expect_in(&s.read_entry("a"), &["Merged into the unit's base."]);
            s.follow_rebase("b", &s.worktree, "origin/main", "up", &["up.rs"]);
        },
    },
];

/// Checks what the list says while the git command `operation`, which stopped at a conflict,
/// is open in the worktree of `a`, and takes it back by the printed command.
fn expect_open_operation(s: &Scene, operation: &str, argument: &str) {
    s.write_plan_with_needs("a", "feed-a", "main", "none");
    fail_git(&s.git, &s.worktree, &[operation, argument]);
    let entry = s.read_entry("a");
    expect_in(&entry, &[&format!("A {operation} is open there.")]);
    let commands = find_commands(&entry);
    let ends: Vec<&[String]> = commands.iter().map(|c| &c[3..]).collect();
    assert_eq!(ends, [[operation, "--continue"], [operation, "--abort"]]);
    s.run_printed(&commands[1], &s.worktree);
    let entry = s.read_entry("a");
    expect_in(&entry, &["nothing is uncommitted"]);
    expect_not_in(&entry, &["is open there"]);
}

/// Gives the file `path` of the worktree a time `hours` ago.
fn set_age(s: &Scene, path: &str, hours: u64) {
    let time = SystemTime::now() - Duration::from_hours(hours);
    let file = fs::File::options()
        .write(true)
        .open(s.worktree.join(path))
        .unwrap();
    file.set_modified(time).unwrap();
}

/// The rows on what the entry says of a worktree: what it holds that no commit does, and a
/// branch that the session moved back in it.
const WORKTREE_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "files are uncommitted",
        run: |s| {
            write_file(&s.worktree, "a/b.rs", "four\n");
            for (hours, age) in [(3, "3 hours"), (73, "3 days")] {
                set_age(s, "a/b.rs", hours);
                let line = format!("1 file is uncommitted, and the last change was {age} ago.");
                expect_in(&s.read_entry("a"), &[&line]);
            }
            // A deleted file has no time of its own.
            fs::remove_file(s.worktree.join("c/a/b.rs")).unwrap();
            expect_in(
                &s.read_entry("a"),
                &["2 files are uncommitted, and the last change was less than a minute ago."],
            );
        },
    },
    SceneRow {
        name: "the session took back a commit that it had pushed",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["push", "-q", "origin", "low"]);
            s.git_in_worktree(&["reset", "-q", "--hard", "low~1"]);
            let entry = s.read_entry("a");
            expect_in(&entry, &["`low` has 1 commit on "]);
            expect_not_in(&entry, &["It lacks commits", GUESS]);
            assert_eq!(find_commands(&entry), Vec::<Vec<String>>::new());
        },
    },
    SceneRow {
        name: "a rebase is open",
        run: |s| {
            expect_open_operation(s, "rebase", "origin/feed-b");
        },
    },
    SceneRow {
        name: "a merge is open",
        run: |s| {
            expect_open_operation(s, "merge", "origin/feed-b~1");
        },
    },
    SceneRow {
        name: "a cherry-pick is open",
        run: |s| {
            expect_open_operation(s, "cherry-pick", "origin/feed-b~1");
        },
    },
    SceneRow {
        name: "a work item left the unit, and its worktree is still there",
        run: |s| {
            s.start_stack();
            // The folder of `left-1` was given to the branch of `a` later.
            for (folder, arguments) in [
                ("left-1", &["low"][..]),
                ("left-2", &["-b", "gone", "low"]),
                ("left-3", &["--detach", "low"]),
            ] {
                let path = worktrees_folder(s.paths.data_folder(), &s.unit).join(folder);
                let path = path.to_str().unwrap();
                let (options, start) = arguments.split_at(arguments.len() - 1);
                let add = [&["worktree", "add", "-q"], options, &[path], start].concat();
                run_git(&s.git, &s.main, &add);
            }
            let text = s.list();
            let left: Vec<&str> = text
                .split("\n\n")
                .filter(|part| part.contains("left the unit"))
                .collect();
            let [on_branch, on_none] = left[..] else {
                panic!("there are not two worktrees in {text}");
            };
            let commands = find_commands(on_branch);
            assert_eq!(commands[0][3..5], ["worktree", "remove"]);
            assert!(commands[0][5].ends_with("left-2"));
            assert_eq!(commands[1][3..], ["branch", "-D", "gone"]);
            let commands = [commands, find_commands(on_none)].concat();
            assert_eq!(commands.len(), 3);
            for command in commands {
                s.run_printed(&command, &s.main);
            }
            expect_not_in(&s.list(), &["left the unit"]);
        },
    },
];

/// The rows on the checks and the owner's review of a change.
const CHECK_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "readers did not answer, and a finding waits for the owner",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.answer(&["code-read"], "1. One.\n2. Two.\n3. Three.\n");
            s.close("code-read", "1: ticket\n2: question");
            let text = s.list_at(a_time() + SignedDuration::from_mins(5));
            expect_in(
                &find_entry(&text, "a"),
                &[
                    "2 of 3 findings open.",
                    "No answer yet: tests-read, prepared 5 minutes ago.",
                ],
            );
            // The worktrees of readers have an `@` in their name.
            expect_not_in(&text, &["@"]);
        },
    },
    SceneRow {
        name: "a review was shown, and then it is done",
        run: |s| {
            s.start_stack();
            let text = s.list();
            expect_in(&find_entry(&text, "a"), &["\nShown for review.\n"]);
            expect_in(&find_entry(&text, "b"), &["\nNot shown for review.\n"]);
            s.set_status("a", WorkItemStatus::Reviewed);
            expect_in(&s.read_entry("a"), &["\nReview done.\n"]);
        },
    },
];

#[test]
fn each_state_has_its_entry() {
    run_rows(&[PLAN_ROWS, REBASE_ROWS, WORKTREE_ROWS, CHECK_ROWS]);
}

/// Returns an open pull request into `base` with the checks `checks`.
pub(super) fn open_pull_request(base: &str, checks: ChecksState) -> PullRequest {
    PullRequest {
        state: PullRequestState::Open,
        checks,
        base_branch: BranchName::try_from(base.to_owned()).unwrap(),
        merged_at: None,
        merge_commit: None,
    }
}

/// Returns a pull request that was merged into `base` as `commit`, `minutes` after the unit
/// started.
pub(super) fn merged_pull_request(base: &str, commit: &CommitId, minutes: i64) -> PullRequest {
    PullRequest {
        state: PullRequestState::Merged,
        merged_at: Some(a_time() + SignedDuration::from_mins(minutes)),
        merge_commit: Some(commit.clone()),
        ..open_pull_request(base, ChecksState::Passed)
    }
}

impl Scene {
    /// Returns the list where the host has `pull_requests`, each with its branch. The
    /// approval of the work items in `withdrawn` was withdrawn.
    fn list_with(&self, pull_requests: &[(&str, PullRequest)], withdrawn: &[&str]) -> String {
        let cx = load_command_context(&self.input_of("s2")).unwrap();
        let read = |branch: &BranchName, _| {
            let found = pull_requests
                .iter()
                .find(|(name, _)| *name == branch.to_text());
            Ok(found.map(|(_, p)| p.clone()))
        };
        let (data_folder, number) = (self.paths.data_folder(), self.unit.number);
        let mut input = read_report_input(&cx, data_folder, CHECKS_OF_TESTS, number, read).unwrap();
        for slug in withdrawn {
            let review: &mut WorkItemReview =
                input.reviews.get_mut(&Slug::parse(slug).unwrap()).unwrap();
            review.approval_withdrawn = true;
        }
        read_and_format_list(&cx.git, &input, Timestamp::now()).unwrap()
    }

    /// Returns what the list says of `a` where its pull request has the checks `checks`.
    fn read_entry_with_checks(&self, checks: ChecksState) -> String {
        let text = self.list_with(&[("low", open_pull_request("main", checks))], &[]);
        find_entry(&text, "a")
    }

    /// Writes the settings of the repository, with `line` among them.
    pub(super) fn set_setting(&self, line: &str) {
        write_file(
            &self.main,
            ".katai/config.yaml",
            &format!("base_branch: main\n{line}\n"),
        );
    }
}

/// The rows on an open or a closed pull request.
const OPEN_PULL_REQUEST_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the checks of a pushed head",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["push", "-q", "origin", "low"]);
            for (checks, text) in [
                (ChecksState::Pending, "Pushed, CI runs."),
                (ChecksState::Failed, "Pushed, CI failed."),
                (ChecksState::Passed, "Pushed, CI passed."),
                (ChecksState::None, "Pushed, the host shows no check."),
            ] {
                expect_in(&s.read_entry_with_checks(checks), &[text]);
            }
        },
    },
    SceneRow {
        name: "who checks a pull request",
        run: |s| {
            s.start_stack();
            for (settings, text) in [
                ("ci_provider: github", "CI passed."),
                (
                    "ci_provider: local",
                    "CI is `local`, and katai does not know its result.",
                ),
                (
                    "ci_provider: skill\nci_skill: a-skill",
                    "CI is `skill`, and katai does not know its result.",
                ),
                (
                    "ci_provider: none\nci_skill: a-skill",
                    "CI is `skill`, and katai does not know its result.",
                ),
                ("ci_provider: none", "the repository has no CI."),
            ] {
                s.set_setting(settings);
                expect_in(&s.read_entry_with_checks(ChecksState::Passed), &[text]);
            }
        },
    },
    SceneRow {
        name: "the head is not pushed, or the pull request is missing or closed",
        run: |s| {
            s.start_stack();
            expect_in(
                &s.read_entry_with_checks(ChecksState::Passed),
                &["The newest commits are not pushed, CI passed."],
            );
            expect_in(
                &find_entry(&s.list_with(&[], &[]), "a"),
                &["It has no pull request yet."],
            );
            let closed = PullRequest {
                state: PullRequestState::Closed,
                ..open_pull_request("main", ChecksState::Passed)
            };
            let text = s.list_with(&[("low", closed)], &[]);
            expect_in(&find_entry(&text, "a"), &["Its pull request is closed."]);
        },
    },
    SceneRow {
        name: "the approval was withdrawn",
        run: |s| {
            s.start_stack();
            s.set_status("b", WorkItemStatus::Reviewed);
            s.set_status("b", WorkItemStatus::Approved);
            expect_in(
                &s.read_entry("b"),
                &["Approval withdrawn, and not shown for review again."],
            );
            // The review of `a` was shown before the server started, and nothing can show it
            // once more in a test, so this withdrawal is not in the log.
            let text = s.list_with(&[], &["a"]);
            expect_in(
                &find_entry(&text, "a"),
                &["Approval withdrawn, and shown for review again."],
            );
        },
    },
    SceneRow {
        name: "the order changed, and the pull request still has its old base",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["push", "-q", "origin", "low", "up"]);
            s.swap_order();
            let pull_requests = [
                ("low", open_pull_request("main", ChecksState::Passed)),
                ("up", open_pull_request("low", ChecksState::Passed)),
            ];
            let text = s.list_with(&pull_requests, &[]);
            let entry = find_entry(&text, "b");
            expect_not_in(&entry, &[GUESS]);
            s.run_printed(&find_commands(&entry)[0], &s.worktree);
            assert_eq!(s.list_own_files("origin/main", "up"), ["up.rs"]);
        },
    },
];

/// The rows on a pull request that was merged.
const MERGED_PULL_REQUEST_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "it was merged before its status says so",
        run: |s| {
            s.start_stack();
            s.merge_low_by_squash();
            s.set_status("a", WorkItemStatus::Reviewed);
            let merged = merged_pull_request("main", &s.head_of("origin/main"), 1);
            let text = s.list_with(&[("low", merged)], &[]);
            let entry = find_entry(&text, "a");
            expect_in(&entry, &["Merged into the unit's base."]);
            expect_not_in(&entry, &["review", "Read at", "pull request"]);
            // The one above now lies on the unit's base.
            expect_in(
                &find_entry(&text, "b"),
                &["which is not the head of `origin/main`."],
            );
        },
    },
    SceneRow {
        name: "nobody fetched its merge",
        run: |s| {
            s.start_stack();
            let old = s.head_of("origin/main");
            s.merge_low_by_squash();
            let merged = merged_pull_request("main", &s.head_of("origin/main"), 1);
            // The clone looks as if the merge had been made elsewhere.
            let reference = "refs/remotes/origin/main";
            s.git_in_worktree(&["update-ref", reference, old.as_str()]);
            let pull_requests = [("low", merged)];
            // git also answers for a commit that the clone does not have at all.
            let missing = CommitId::try_from("1".repeat(40)).unwrap();
            let unknown = [("low", merged_pull_request("main", &missing, 1))];
            let entry = find_entry(&s.list_with(&unknown, &[]), "b");
            expect_in(&entry, &["this clone does not have that merge yet"]);
            let entry = find_entry(&s.list_with(&pull_requests, &[]), "b");
            expect_in(&entry, &["this clone does not have that merge yet"]);
            expect_not_in(&entry, &["rebase"]);
            s.run_printed(&find_commands(&entry)[0], &s.main);
            let entry = find_entry(&s.list_with(&pull_requests, &[]), "b");
            expect_in(&entry, &["which is not the head of `origin/main`."]);
        },
    },
    SceneRow {
        name: "it was merged into the branch of another work item",
        run: |s| {
            s.start_stack();
            let head = s.head_of("up");
            let list = |low: PullRequest| {
                let up = merged_pull_request("low", &head, 5);
                s.list_with(&[("low", low), ("up", up)], &[])
            };
            let read_entry = |low: PullRequest| find_entry(&list(low), "b");
            let not_on_base = "merged into `low`, and its code is not on the unit's base.";
            let text = list(open_pull_request("main", ChecksState::Passed));
            expect_in(&find_entry(&text, "b"), &[not_on_base]);
            // No fetch of the unit's base would bring that merge.
            expect_not_in(&find_entry(&text, "a"), &["does not have that merge"]);
            // The time says whether the merge of the other one brought this one along.
            let base = s.head_of("origin/main");
            let earlier = merged_pull_request("main", &base, 4);
            expect_in(&read_entry(earlier), &[not_on_base]);
            let later = merged_pull_request("main", &base, 6);
            expect_in(&read_entry(later), &["Merged into the unit's base."]);
        },
    },
];

#[test]
fn each_state_of_a_pull_request_has_its_entry() {
    run_rows(&[OPEN_PULL_REQUEST_ROWS, MERGED_PULL_REQUEST_ROWS]);
}

impl Scene {
    /// Returns the path of the worktree that `katai work-item start` makes for `slug`.
    fn started_worktree(&self, slug: &str) -> PathBuf {
        canonical_or_given(&worktrees_folder(self.paths.data_folder(), &self.unit)).join(slug)
    }

    /// Runs `katai work-item start` for `slug` as the session `session`, with `from_branch`
    /// as the value of `--from-branch`.
    fn start_as(
        &self,
        session: &str,
        slug: &str,
        from_branch: Option<&str>,
        report_wait: impl Fn(&str),
    ) -> Result<StartWorkItemOutput, StartWorkItemError> {
        let c = StartWorkItemCall {
            work_unit_number: self.unit.number,
            work_item: Slug::parse(slug).unwrap(),
            from_branch: from_branch.map(|b| BranchName::parse(b).unwrap()),
        };
        start_work_item(
            &self.input_of(session),
            CHECKS_OF_TESTS,
            "/skills/katai-standards",
            &c,
            Timestamp::now(),
            report_wait,
        )
    }

    /// Starts `slug` as the session that holds the unit, checks that there is no warning, and
    /// returns the task.
    fn start_from(&self, slug: &str, from_branch: Option<&str>) -> String {
        let output = self.start_as("s1", slug, from_branch, |_| ()).unwrap();
        assert_eq!(output.warnings, Vec::<String>::new());
        output.task
    }

    fn start(&self, slug: &str) -> String {
        self.start_from(slug, None)
    }

    /// Writes the plan of `c` with the branch `third` on top of `up`, and approves it.
    fn plan_third(&self, needs: &str) {
        self.write_plan_with_needs("c", "third", "up", needs);
        self.set_status("c", WorkItemStatus::Approved);
    }

    /// Returns what `katai work-item start` must leave as it is where it makes nothing: the
    /// local branches with their heads, the worktrees with theirs, the folders beside them,
    /// and the log of the unit.
    fn read_all_that_start_makes(&self) -> (String, Vec<Worktree>, Vec<PathBuf>, Vec<String>) {
        let list = ["for-each-ref", "refs/heads"];
        let branches = self.git.read_text(&self.main, &list).unwrap();
        let folder = worktrees_folder(self.paths.data_folder(), &self.unit);
        let mut folders: Vec<PathBuf> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
        let worktrees = list_worktrees(&self.git, &self.main).unwrap();
        let log = log_lines(self.paths.data_folder(), &self.unit);
        (branches, worktrees, folders, log)
    }

    /// Starts `slug` as `session`, checks that the call fails and makes nothing, and returns
    /// its error.
    fn fail_start(
        &self,
        session: &str,
        slug: &str,
        from_branch: Option<&str>,
    ) -> StartWorkItemError {
        let before = self.read_all_that_start_makes();
        let e = self
            .start_as(session, slug, from_branch, |_| ())
            .unwrap_err();
        assert_eq!(self.read_all_that_start_makes(), before);
        e
    }

    /// Checks that a start of `slug` is refused for `expected`.
    fn expect_refusal(
        &self,
        slug: &str,
        from_branch: Option<&str>,
        expected: &StartWorkItemRefusal,
    ) {
        match self.fail_start("s1", slug, from_branch) {
            StartWorkItemError::Refused(r) => assert_eq!(r, *expected),
            e => panic!("{e:?}"),
        }
    }

    /// Removes the repository that `origin` names, so that each fetch fails.
    fn remove_origin(&self) {
        fs::remove_dir_all(self.main.with_file_name("origin.git")).unwrap();
    }
}

/// The rows on what `katai work-item start` makes, and on its task.
const START_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "a first call makes the branch and the worktree, and a second one makes nothing",
        run: |s| {
            s.plan_stack();
            let task = s.start("a");
            let worktree = s.started_worktree("a");
            assert_eq!(s.head_of("low"), s.base);
            expect_in(
                &task,
                &[
                    "a-plan.md`",
                    "Below it: nothing.",
                    &format!("from `origin/main` at {}.", s.base.abbreviated()),
                    "AGENTS.md`, a rule of the repository",
                    "the owner's note on the repository: there is none",
                    "`/skills/katai-standards/SKILL.md`",
                    "\n  No commit yet.\n",
                ],
            );
            let started = WorkItemActivity::Started {
                commit: s.base.clone(),
            };
            assert_eq!(s.activities(), [started]);
            // A plain `git push` must not aim at the base.
            fail_git(&s.git, &s.main, &["config", "branch.low.merge"]);

            commit_file(&s.git, &worktree, "low-1.rs", "fn low() {}\n");
            commit_file(&s.git, &worktree, "low-2.rs", "fn low() {}\n");
            write_file(&worktree, "low-3.rs", "fn low() {}\n");
            let before = s.read_all_that_start_makes();
            let task = s.start("a");
            assert_eq!(s.read_all_that_start_makes(), before);
            expect_in(
                &task,
                &[
                    "`low` has 2 commits on",
                    "1 file is uncommitted, and the last change was",
                    "Is another agent at work there?",
                ],
            );
        },
    },
    SceneRow {
        name: "the branch starts at the needed work item, or where the caller says",
        run: |s| {
            s.plan_stack();
            s.plan_third("a");
            s.start("a");
            let low = commit_file(&s.git, &s.started_worktree("a"), "low.rs", "low\n");
            let task = s.start("b");
            assert_eq!(s.head_of("up"), low);
            let cut = format!("from `low` at {}.", low.abbreviated());
            expect_in(&task, &["Below it: the work item `a`.", &cut]);
            expect_not_in(&task, &["It needs"]);

            let up = commit_file(&s.git, &s.started_worktree("b"), "up.rs", "up\n");
            s.start_from("c", Some("up"));
            assert_eq!(s.head_of("third"), up);
        },
    },
    SceneRow {
        name: "the branch starts at the unit's base, and a needed work item is missing there",
        run: |s| {
            s.plan_stack();
            s.start("a");
            commit_file(&s.git, &s.started_worktree("a"), "low.rs", "low\n");
            let task = s.start_from("b", Some("main"));
            assert_eq!(s.head_of("up"), s.base);
            expect_in(&task, &["It needs `a`, and the branch lacks commits"]);
        },
    },
    SceneRow {
        name: "the branch starts at the unit's base, and a needed work item has no branch",
        run: |s| {
            s.plan_stack();
            let task = s.start_from("b", Some("main"));
            expect_in(&task, &["It needs `a`, which has no branch."]);
        },
    },
    SceneRow {
        name: "the order changed, and the branch still lies where it lay",
        run: |s| {
            s.plan_stack();
            s.start("a");
            let low = commit_file(&s.git, &s.started_worktree("a"), "low.rs", "low\n");
            s.start("b");
            commit_file(&s.git, &s.started_worktree("b"), "up.rs", "up\n");
            s.prepare_as("s1", "b", &["code-read"]).unwrap();
            s.swap_order();
            let task = s.start("b");
            let low = low.abbreviated();
            expect_in(
                &task,
                &[
                    &format!("Below it: the work item `a`. It was cut from `low` at {low}."),
                    &format!("`up` has 1 commit on {low}, which is not the head of `origin/main`."),
                ],
            );
        },
    },
    SceneRow {
        name: "of two needed work items that do not lie on each other, one is missing",
        run: |s| {
            s.plan_stack();
            s.write_plan_with_needs("b", "up", "low", "none");
            s.plan_third("a, b");
            for (slug, path) in [("a", "low.rs"), ("b", "up.rs")] {
                s.start(slug);
                commit_file(&s.git, &s.started_worktree(slug), path, "new\n");
            }
            let task = s.start("c");
            assert_eq!(s.head_of("third"), s.head_of("up"));
            expect_in(&task, &["It needs `a`, and the branch lacks commits"]);
            expect_not_in(&task, &["It needs `b`"]);
        },
    },
    SceneRow {
        name: "the needed work item was merged by squash, and nobody fetched",
        run: |s| {
            s.start_stack();
            s.merge_low_by_squash();
            s.set_status("a", WorkItemStatus::Merged);
            let merged = s.head_of("origin/main");
            let reference = "refs/remotes/origin/main";
            s.git_in_worktree(&["update-ref", reference, s.base.as_str()]);
            s.write_plan_with_needs("c", "third", "low", "a");
            s.set_status("c", WorkItemStatus::Approved);
            let task = s.start("c");
            // The branch of `a` is still there, and the new one does not start from it.
            assert_eq!(s.head_of("third"), merged);
            expect_not_in(&task, &["It needs"]);

            s.git_in_worktree(&["branch", "-q", "-D", "low"]);
            s.write_plan_with_needs("b", "fourth", "main", "a");
            s.start("b");
            assert_eq!(s.head_of("fourth"), merged);
        },
    },
    SceneRow {
        name: "the branch is checked out in the worktree of another work item",
        run: |s| {
            s.plan_stack();
            s.start("a");
            let worktree = s.started_worktree("a");
            run_git(&s.git, &worktree, &["switch", "-q", "-c", "up"]);
            let before = s.read_all_that_start_makes();
            let task = s.start("b");
            assert_eq!(s.read_all_that_start_makes(), before);
            let line = task.lines().find(|l| l.starts_with("- Worktree: "));
            expect_folder(line.unwrap().split('`').nth(1).unwrap(), &worktree);
        },
    },
    SceneRow {
        name: "a rebase is open, and the work item is reviewed",
        run: |s| {
            s.plan_stack();
            s.start("a");
            s.set_status("a", WorkItemStatus::Reviewed);
            let worktree = s.started_worktree("a");
            commit_file(&s.git, &worktree, "a/b.rs", "one\n");
            fail_git(&s.git, &worktree, &["rebase", "origin/feed-b"]);
            expect_in(&s.start("a"), &["A rebase is open there.", "--continue"]);
        },
    },
    SceneRow {
        name: "only `origin` has the branch, and then somebody removes the folder",
        run: |s| {
            s.set_status("b", WorkItemStatus::Approved);
            let pushed = s.head_of("origin/feed-b");
            expect_in(&s.start("b"), &["`feed-b` has 2 commits on"]);
            assert_eq!(s.head_of("refs/heads/feed-b"), pushed);
            fs::remove_dir_all(s.started_worktree("b")).unwrap();
            s.start("b");
            assert!(s.started_worktree("b").join("k.rs").exists());
            assert_eq!(s.activities().len(), 2);
        },
    },
    SceneRow {
        name: "`origin` does not have the unit's base",
        run: |s| {
            write_file(&s.main, ".katai/config.yaml", "base_branch: here\n");
            run_git(&s.git, &s.main, &["branch", "-q", "here"]);
            s.write_plan_with_needs("a", "low", "here", "none");
            s.set_status("a", WorkItemStatus::Approved);
            expect_in(&s.start("a"), &["It was cut from `here` at"]);
            assert_eq!(s.head_of("low"), s.head_of("here"));
        },
    },
    SceneRow {
        name: "the repository has no `origin`",
        run: |s| {
            s.plan_stack();
            run_git(&s.git, &s.main, &["remote", "remove", "origin"]);
            let report_wait = |line: &str| panic!("{line}");
            let output = s.start_as("s1", "a", None, report_wait).unwrap();
            assert_eq!(output.warnings, Vec::<String>::new());
            assert_eq!(s.head_of("low"), s.head_of("refs/heads/main"));
        },
    },
];

/// Writes the hook `name` of git, which runs the shell commands `script`, into the folder
/// `hooks` of `folder`.
pub(super) fn write_hook(folder: &Path, name: &str, script: &str) {
    let hook = format!("hooks/{name}");
    write_file(folder, &hook, &format!("#!/bin/sh\n{script}\n"));
    // On Windows a file has no such mode, and git runs every hook that is there.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(folder.join(hook), mode).unwrap();
    }
}

/// The rows on what happens while `katai work-item start` fetches, and on a fetch that fails.
const FETCH_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "another call makes both during the fetch",
        run: |s| {
            s.plan_stack();
            let other = |_: &str| {
                s.start("a");
            };
            let output = s.start_as("s1", "a", None, other).unwrap();
            expect_in(&output.task, &["No commit yet."]);
            assert_eq!(s.activities().len(), 1);
        },
    },
    SceneRow {
        name: "a folder appears at the path during the fetch",
        run: |s| {
            s.plan_stack();
            let folder = s.started_worktree("a");
            let other = |_: &str| write_file(&folder, "left.txt", "left\n");
            let e = s.start_as("s1", "a", None, other).unwrap_err();
            assert!(
                matches!(
                    e,
                    StartWorkItemError::Refused(StartWorkItemRefusal::NotAWorktree { .. })
                ),
                "{e:?}"
            );
            fail_git(&s.git, &s.main, &["rev-parse", "--verify", "low"]);
            assert_eq!(s.activities(), []);
        },
    },
    SceneRow {
        name: "the fetch fails",
        run: |s| {
            s.plan_stack();
            s.start("a");
            s.write_plan_with_needs("c", "third", "main", "none");
            s.set_status("c", WorkItemStatus::Approved);
            s.remove_origin();
            // The branch of `a` is there, and that of `c` is to start from it, so neither has
            // to start from the base.
            for (slug, from_branch) in [("a", None), ("c", Some("low"))] {
                let output = s.start_as("s1", slug, from_branch, |_| ()).unwrap();
                let [warning] = &output.warnings[..] else {
                    panic!("{:?}", output.warnings);
                };
                expect_in(warning, &["git did not fetch `main`: "]);
                expect_in(&output.task, &["No commit yet."]);
            }
            let e = s.fail_start("s1", "b", Some("main"));
            assert!(
                matches!(e, StartWorkItemError::Fetch(BranchFetchError::Fetch { .. })),
                "{e:?}"
            );
        },
    },
    SceneRow {
        // Without `origin` the fetch fails at once. The base that moves meanwhile looks as if
        // another fetch had been faster.
        name: "the fetch fails, and the base moved meanwhile",
        run: |s| {
            s.plan_stack();
            s.remove_origin();
            let moved = s.head_of("origin/feed-b");
            let other = |_: &str| {
                let reference = "refs/remotes/origin/main";
                run_git(&s.git, &s.main, &["update-ref", reference, moved.as_str()]);
            };
            let output = s.start_as("s1", "a", None, other).unwrap();
            assert_eq!(output.warnings, Vec::<String>::new());
            assert_eq!(s.head_of("low"), moved);
        },
    },
    SceneRow {
        name: "the hook that git runs after it made the worktree fails",
        run: |s| {
            s.plan_stack();
            write_hook(&s.main, "post-checkout", "exit 1");
            let folder = s.main.join("hooks");
            let folder = folder.to_str().unwrap();
            run_git(&s.git, &s.main, &["config", "core.hooksPath", folder]);
            let e = s.fail_start("s1", "a", None);
            assert!(matches!(e, StartWorkItemError::Other(_)), "{e:?}");
        },
    },
];

pub(super) fn slug(text: &str) -> Slug {
    Slug::parse(text).unwrap()
}

pub(super) fn branch(text: &str) -> BranchName {
    BranchName::parse(text).unwrap()
}

/// The rows on a start that is refused before git makes anything.
const REFUSAL_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the plan is not approved yet",
        run: |s| {
            let refusal = |status| {
                StartWorkItemRefusal::PlanNotApproved(PlanNotApproved {
                    work_item: slug("b"),
                    status,
                })
            };
            s.expect_refusal("b", None, &refusal(None));
            s.set_status("b", WorkItemStatus::Draft);
            s.expect_refusal("b", None, &refusal(Some(WorkItemStatus::Draft)));
        },
    },
    SceneRow {
        name: "the plan needs what the unit does not have",
        run: |s| {
            s.plan_stack();
            s.write_plan_with_needs("a", "low", "main", "other");
            let refusal = StartWorkItemRefusal::UnknownNeed {
                work_item: slug("a"),
                need: slug("other"),
            };
            s.expect_refusal("a", None, &refusal);
        },
    },
    SceneRow {
        name: "the work item to start from has no branch",
        run: |s| {
            s.plan_stack();
            let refusal = StartWorkItemRefusal::MissingStartPoint {
                work_item: slug("a"),
                branch: Some(branch("low")),
            };
            s.expect_refusal("b", None, &refusal);
            s.expect_refusal("b", Some("low"), &refusal);
            // `c` has no plan.
            s.write_plan_with_needs("b", "up", "low", "c");
            let refusal = StartWorkItemRefusal::MissingStartPoint {
                work_item: slug("c"),
                branch: None,
            };
            s.expect_refusal("b", None, &refusal);
        },
    },
    SceneRow {
        name: "the branch to start from is not of the unit",
        run: |s| {
            s.plan_stack();
            // The second one is the branch that the call would make.
            for from in ["feed-other", "low"] {
                let refusal = StartWorkItemRefusal::StartPointOutsideUnit {
                    branch: branch(from),
                };
                s.expect_refusal("a", Some(from), &refusal);
            }
        },
    },
    SceneRow {
        name: "the branch is checked out in the main worktree",
        run: |s| {
            s.plan_stack();
            run_git(&s.git, &s.main, &["switch", "-q", "-c", "low"]);
            let path = list_worktrees(&s.git, &s.main).unwrap().remove(0).path;
            let refusal = StartWorkItemRefusal::CheckedOutElsewhere {
                branch: branch("low"),
                path,
            };
            s.expect_refusal("a", None, &refusal);
        },
    },
    SceneRow {
        name: "the worktree of the work item has another branch or none",
        run: |s| {
            s.plan_stack();
            s.start("a");
            let folder = s.started_worktree("a");
            for (arguments, found) in [
                (["switch", "-q", "-c", "other"], Some(branch("other"))),
                (["switch", "-q", "--detach", "low"], None),
            ] {
                run_git(&s.git, &folder, &arguments);
                let refusal = StartWorkItemRefusal::FolderHoldsAnotherBranch {
                    folder: folder.clone(),
                    found,
                };
                s.expect_refusal("a", None, &refusal);
            }
        },
    },
    SceneRow {
        name: "a folder that is no worktree lies at the path",
        run: |s| {
            s.plan_stack();
            fs::create_dir_all(s.started_worktree("a")).unwrap();
            let folder = s.started_worktree("a");
            s.expect_refusal("a", None, &StartWorkItemRefusal::NotAWorktree { folder });
        },
    },
    SceneRow {
        name: "git refuses the name of the branch",
        run: |s| {
            s.plan_stack();
            s.write_plan_with_needs("a", "low..up", "main", "none");
            let e = s.fail_start("s1", "a", None);
            assert!(
                matches!(
                    e,
                    StartWorkItemError::Refused(StartWorkItemRefusal::InvalidBranchName { .. })
                ),
                "{e:?}"
            );
        },
    },
    SceneRow {
        name: "the session does not hold the unit, or the work item or its plan is missing",
        run: |s| {
            s.plan_stack();
            for (session, slug, reason) in [
                ("s2", "a", "s1"),
                ("s1", "d", "unit 1 has no work item `d`"),
                ("s1", "c", "c-plan.md"),
            ] {
                let e = s.fail_start(session, slug, None);
                assert!(matches!(e, StartWorkItemError::Other(_)), "{e:?}");
                expect_in(&e.to_string(), &[reason]);
            }
        },
    },
];

#[test]
fn a_work_item_starts_where_its_needs_are_or_makes_nothing() {
    run_rows(&[START_ROWS, FETCH_ROWS, REFUSAL_ROWS]);
}
