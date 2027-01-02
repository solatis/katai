//! The test of the rebases that the list prints, on scratch repositories that the real `git`
//! makes. What the list says in each state of a work item is tested through its command, in
//! `src/work_item_command/tests.rs`.

use super::*;
use crate::branch_points::{find_work_items_merged_into_unit_base, read_plan_headers};
use crate::checks::{
    CheckTaskContext, CheckTaskHeader, FOLLOW_UP_READ, StackSnapshot, compose_check_task,
    next_check_task_paths, write_check_task,
};
use crate::files::{checks_folder, plan_path};
use crate::git_queries::{WorkUnitBaseBranch, find_commit, list_worktrees};
use crate::merge_order::compute_merge_order;
use crate::repository_location::tests::{make_repository, run_git, write_file};
use crate::stage_settings::LayeredSettings;
use crate::typed_key::TextSerializable as _;
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeSet;
use std::fs;
use tempfile::TempDir;

/// How many histories the test draws. Each takes some hundred runs of git, so they are fewer
/// than proptest's default.
const CASES_IN_REPOSITORIES: u32 = 8;

/// The work items of the unit.
const WORK_ITEMS: [&str; 3] = ["a", "b", "c"];

/// A commit of a work item in the model.
#[derive(Clone, Debug)]
struct OwnCommit {
    /// The subject of the commit, which no other work item has. It is also the name of the
    /// file that the commit adds.
    subject: String,
    /// The text of that file. A rewrite can change it.
    text: String,
}

/// What happens to the unit. A number is that of a work item, by its place in `WORK_ITEMS`.
#[derive(Clone, Debug)]
enum Operation {
    Commit(usize),
    /// Replaces a commit, and with it those after it, by one with the same subject.
    /// `changes_lines` says whether the new one also has other lines.
    Rewrite {
        work_item: usize,
        commit: Index,
        changes_lines: bool,
    },
    /// Other work is merged into the unit's base and fetched.
    BaseWork,
    /// Two neighbours change places, and the plans say so.
    SwapOrder(Index),
    /// The session runs what the list prints for each work item up to this one.
    Rebase(usize),
    /// The session rebases and pushes the work item, and gives its pull request the base
    /// branch that the plan names.
    Push(usize),
    /// A reader gets the work item to read.
    Read(usize),
    /// The lowest work item is pushed and merged.
    Merge {
        is_squash: bool,
    },
    /// git loses its record of the branch.
    LoseReflog(usize),
}

fn drawn_operation() -> impl Strategy<Value = Operation> {
    let work_item = || 0..WORK_ITEMS.len();
    let rewrite = (work_item(), any::<Index>(), any::<bool>());
    prop_oneof![
        3 => work_item().prop_map(Operation::Commit),
        3 => rewrite.prop_map(|(work_item, commit, changes_lines)| Operation::Rewrite {
            work_item,
            commit,
            changes_lines,
        }),
        1 => Just(Operation::BaseWork),
        2 => any::<Index>().prop_map(Operation::SwapOrder),
        2 => work_item().prop_map(Operation::Rebase),
        2 => work_item().prop_map(Operation::Push),
        1 => work_item().prop_map(Operation::Read),
        2 => any::<bool>().prop_map(|is_squash| Operation::Merge { is_squash }),
        1 => work_item().prop_map(Operation::LoseReflog),
    ]
}

/// The drawn start of a unit and what happens to it.
#[derive(Clone, Debug)]
struct History {
    /// How many commits each work item has at the start, and whether it was started on the
    /// one below. The others were started from the unit's base, beside that one.
    starts: [(usize, bool); 3],
    operations: Vec<Operation>,
}

fn drawn_stack_history() -> impl Strategy<Value = History> {
    (
        prop::array::uniform3((0..3_usize, any::<bool>())),
        prop::collection::vec(drawn_operation(), 1..10),
    )
        .prop_map(|(starts, operations)| History { starts, operations })
}

fn slug_of(work_item: usize) -> Slug {
    Slug::parse(WORK_ITEMS[work_item]).unwrap()
}

fn name_branch(work_item: usize) -> String {
    format!("item-{}", WORK_ITEMS[work_item])
}

/// A repository with a branch for each work item, and the model of what it has to hold. The
/// main worktree has the branch checked out that the test works on.
struct UnitRepository {
    git: Git,
    folder: PathBuf,
    /// The folder of the unit, with the plans and the tasks of the readers.
    work_unit_folder: PathBuf,
    /// The own commits of each work item, the oldest first.
    commits: [Vec<OwnCommit>; 3],
    /// The work items that are not merged, the lowest first.
    order: Vec<usize>,
    pull_requests: BTreeMap<Slug, PullRequest>,
    /// Grows with each text and each time that the test needs.
    counter: i64,
}

impl UnitRepository {
    fn make(folder: &Path, starts: &[(usize, bool); 3]) -> Self {
        let mut r = Self {
            git: Git::find().unwrap(),
            folder: folder.join("feed"),
            work_unit_folder: folder.join("unit"),
            commits: Default::default(),
            order: vec![0, 1, 2],
            pull_requests: BTreeMap::new(),
            counter: 0,
        };
        make_repository(&r.git, &r.folder);
        r.run(&["config", "core.autocrlf", "false"]);
        r.move_unit_base("HEAD");
        for (work_item, (count, is_on_below)) in starts.iter().enumerate() {
            let start = if *is_on_below {
                r.base_reference(work_item)
            } else {
                "origin/main".to_owned()
            };
            r.run(&["branch", "--no-track", &name_branch(work_item), &start]);
            for _ in 0..*count {
                r.add_commit(work_item);
            }
        }
        r
    }

    fn run(&self, arguments: &[&str]) {
        run_git(&self.git, &self.folder, arguments);
    }

    fn commit_of(&self, name: &str) -> CommitId {
        find_commit(&self.git, &self.folder, name).unwrap().unwrap()
    }

    fn next_number(&mut self) -> i64 {
        self.counter += 1;
        self.counter
    }

    /// Returns a time that is after each one that it returned before.
    fn next_time(&mut self) -> Timestamp {
        Timestamp::from_second(self.next_number()).unwrap()
    }

    /// Moves `origin/main` to the commit `to`, as a fetch does.
    fn move_unit_base(&self, to: &str) {
        let to = self.commit_of(to);
        let arguments = ["update-ref", "-m", "fetch", "refs/remotes/origin/main"];
        self.run(&[&arguments[..], &[to.as_str()]].concat());
    }

    /// Returns the branch that lies directly below the work item in the merge order, or `None`
    /// for the lowest one and for one that is merged.
    fn find_branch_below(&self, work_item: usize) -> Option<String> {
        let place = self.order.iter().position(|w| *w == work_item)?;
        Some(name_branch(self.order[place.checked_sub(1)?]))
    }

    /// Returns the branch that the work item has to lie on, as git names it.
    fn base_reference(&self, work_item: usize) -> String {
        self.find_branch_below(work_item)
            .unwrap_or_else(|| "origin/main".to_owned())
    }

    fn commit_file(&self, c: &OwnCommit) {
        write_file(&self.folder, &c.subject, &c.text);
        self.run(&["add", "--all"]);
        // The body gives a commit with the same lines another id.
        let body = format!("version {}", self.counter);
        let commit = ["commit", "-q", "--allow-empty", "-m", &c.subject, "-m"];
        self.run(&[&commit[..], &[&body]].concat());
    }

    fn add_commit(&mut self, work_item: usize) {
        let number = self.next_number();
        let commit = OwnCommit {
            subject: format!("{}-{number}", WORK_ITEMS[work_item]),
            text: format!("text {number}\n"),
        };
        self.run(&["switch", "-q", &name_branch(work_item)]);
        self.commit_file(&commit);
        self.commits[work_item].push(commit);
    }

    fn rewrite_commit(&mut self, work_item: usize, commit: Index, changes_lines: bool) {
        let count = self.commits[work_item].len();
        if count == 0 {
            return;
        }
        let index = commit.index(count);
        let number = self.next_number();
        if changes_lines {
            self.commits[work_item][index].text = format!("text {number}\n");
        }
        let branch = name_branch(work_item);
        let start = format!("{branch}~{}", count - index);
        self.run(&["switch", "-q", "--detach", &start]);
        for c in &self.commits[work_item][index..] {
            self.commit_file(c);
        }
        self.run(&["switch", "-q", "-C", &branch]);
    }

    /// Writes the plan of each work item with the branch below it in the line `Base:`.
    fn write_plans(&self) {
        for (w, slug) in WORK_ITEMS.iter().enumerate() {
            let base = self.find_branch_below(w);
            let base = base.as_deref().unwrap_or("main");
            let text = format!(
                "Branch: {}\nBase: {base}\nNeeds: none\nPR title: a title\n",
                name_branch(w)
            );
            let path = plan_path(&self.work_unit_folder, slug);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn read_input(&self) -> WorkItemReportInput {
        self.write_plans();
        let unit_base_branch = WorkUnitBaseBranch {
            name: BranchName::parse("main").unwrap(),
            reference: "refs/remotes/origin/main".to_owned(),
            commit: self.commit_of("origin/main"),
        };
        let slugs: Vec<Slug> = (0..WORK_ITEMS.len()).map(slug_of).collect();
        let plan_headers = read_plan_headers(&self.work_unit_folder, &slugs).unwrap();
        // The pull request says what is merged, and the status comes later.
        let work_items: Vec<WorkItem> = slugs
            .iter()
            .map(|slug| WorkItem {
                slug: slug.clone(),
                ticket: None,
                status: Some(WorkItemStatus::Approved),
            })
            .collect();
        let merged_into_unit_base = find_work_items_merged_into_unit_base(
            &self.git,
            &self.folder,
            &work_items,
            &plan_headers,
            &self.pull_requests,
            &unit_base_branch,
        )
        .unwrap();
        let merge_order = compute_merge_order(
            &work_items,
            &plan_headers,
            &merged_into_unit_base,
            &unit_base_branch.name,
        );
        let review = WorkItemReview {
            is_shown: false,
            approval_withdrawn: false,
        };
        WorkItemReportInput {
            main_worktree: self.folder.clone(),
            stack: WorkItemStack {
                work_items,
                plan_headers,
                merged_into_unit_base,
                unit_base_branch,
            },
            merge_order,
            pull_requests: self.pull_requests.clone(),
            unreadable_pull_requests: BTreeMap::new(),
            reviews: slugs.into_iter().map(|slug| (slug, review)).collect(),
            ci: CiSettings::from_settings(&LayeredSettings::default()),
            worktrees: list_worktrees(&self.git, &self.folder).unwrap(),
            worktrees_folder: self.work_unit_folder.join("worktrees"),
            work_unit_folder: self.work_unit_folder.clone(),
            definitions: &[],
        }
    }

    /// Returns the ids and the subjects of the commits of `range`, the oldest first.
    fn list_subjects(&self, range: &str) -> Vec<(CommitId, String)> {
        let arguments = ["log", "--reverse", "--format=%H %s", range];
        let text = self.git.read_text(&self.folder, &arguments).unwrap();
        text.lines()
            .map(|line| {
                let (id, subject) = line.split_once(' ').unwrap();
                let id = CommitId::try_from(id.to_owned()).unwrap();
                (id, subject.to_owned())
            })
            .collect()
    }

    fn own_subjects(&self, work_item: usize) -> Vec<String> {
        let own = self.commits[work_item].iter();
        own.map(|c| c.subject.clone()).collect()
    }

    /// Runs the rebase that the entry of the work item prints, and holds the branch after it
    /// against the model. Where the entry prints none because its base is a guess, the right
    /// one runs, and the entry has to name each commit that a rebase from that base gets
    /// wrong.
    fn rebase(&self, work_item: usize) -> Result<(), TestCaseError> {
        let (branch, base) = (name_branch(work_item), self.base_reference(work_item));
        // The list prints a rebase only for a branch that a worktree has.
        self.run(&["switch", "-q", &branch]);
        let input = self.read_input();
        let w = &input.stack.work_items[work_item];
        let report = read_work_item_report(&self.git, &input, w).unwrap();
        let lines = format_work_item_report(&input, &report, &[], Timestamp::now());
        let entry = lines.join("\n");
        let commands: Vec<Vec<String>> = lines
            .iter()
            .filter(|line| line.trim_start().starts_with("git "))
            .map(|line| shlex::split(line).unwrap())
            .collect();

        let (start, commit_count) = match &report.planned.unwrap().branch_status {
            BranchStatus::NoRebaseNeeded {
                commit_count,
                branch_point,
                ..
            } => {
                prop_assert_eq!(&branch_point.commit, &self.commit_of(&base));
                prop_assert!(commands.is_empty(), "{}", entry);
                (branch_point.commit.clone(), *commit_count)
            }
            BranchStatus::NeedsRebase {
                commit_count,
                onto,
                branch_point,
                ..
            } => {
                prop_assert_eq!(onto, &base);
                let expected = usize::from(!branch_point.is_guess);
                prop_assert_eq!(commands.len(), expected, "{}", entry);
                (branch_point.commit.clone(), *commit_count)
            }
            status => return Err(TestCaseError::fail(format!("{branch} {status:?}"))),
        };
        let own = self.own_subjects(work_item);
        let moved = self.list_subjects(&format!("{}..{branch}", start.as_str()));
        prop_assert_eq!(usize::try_from(commit_count).unwrap(), moved.len());
        if !moved.iter().map(|(_, s)| s).eq(own.iter()) {
            self.check_wrong_commits_are_named(work_item, &moved, &entry)?;
        }
        if let [command] = &commands[..] {
            // The first word is `git`.
            let words: Vec<&str> = command[1..].iter().map(String::as_str).collect();
            self.run(&words);
        } else {
            let start = format!("{branch}~{}", own.len());
            self.run(&["rebase", "-q", "--onto", &base, &start]);
        }
        let after = self.list_subjects(&format!("{base}..{branch}"));
        let after: Vec<String> = after.into_iter().map(|(_, s)| s).collect();
        prop_assert_eq!(after, own, "{}", entry);
        prop_assert!(
            is_ancestor(
                &self.git,
                &self.folder,
                &self.commit_of(&base),
                &self.commit_of(&branch)
            )
            .unwrap()
        );
        Ok(())
    }

    /// Checks that `entry` calls its base a guess, and that it names what goes wrong where
    /// the commits `moved` count as those of the work item.
    fn check_wrong_commits_are_named(
        &self,
        work_item: usize,
        moved: &[(CommitId, String)],
        entry: &str,
    ) -> Result<(), TestCaseError> {
        prop_assert!(entry.contains(GUESS_TEXT), "{}", entry);
        let own = self.own_subjects(work_item);
        for (id, subject) in moved.iter().filter(|(_, s)| !own.contains(s)) {
            let owner = self
                .commits
                .iter()
                .flatten()
                .find(|c| c.subject == *subject);
            let file = format!("{}:{subject}", id.as_str());
            let text = self.git.read_text(&self.folder, &["show", &file]).unwrap();
            // A commit that its work item has with other lines by now cannot be told from one
            // that no work item has.
            if owner.is_some_and(|c| c.text == text) {
                let named = format!("{} of `", id.abbreviated());
                prop_assert!(entry.contains(&named), "{} is not in {}", subject, entry);
            }
        }
        let branch = name_branch(work_item);
        let all = self.list_subjects(&format!("{branch}~{}..{branch}", own.len()));
        for (id, subject) in all.iter().filter(|c| !moved.contains(c)) {
            let left_out = entry.lines().find(|line| line.contains("leave out"));
            prop_assert!(
                left_out.is_some_and(|line| line.contains(id.abbreviated())),
                "{} is not in {}",
                subject,
                entry
            );
        }
        Ok(())
    }

    /// Rebases the work items from the lowest up to `work_item`.
    fn rebase_up_to(&self, work_item: usize) -> Result<(), TestCaseError> {
        for lower in self.order.iter().take_while(|w| **w != work_item) {
            self.rebase(*lower)?;
        }
        self.rebase(work_item)
    }

    fn push(&mut self, work_item: usize) {
        let branch = name_branch(work_item);
        let head = self.commit_of(&branch);
        let reference = format!("refs/remotes/origin/{branch}");
        self.run(&["update-ref", "-m", "push", &reference, head.as_str()]);
        let base = self.find_branch_below(work_item);
        let pull_request = PullRequest {
            state: PullRequestState::Open,
            checks: ChecksState::Passed,
            base_branch: BranchName::parse(base.as_deref().unwrap_or("main")).unwrap(),
            merged_at: None,
            merge_commit: None,
        };
        self.pull_requests.insert(slug_of(work_item), pull_request);
    }

    /// Writes the task of a reader, as `katai check prepare` does.
    fn give_to_reader(&mut self, work_item: usize) {
        let prepared_at = self.next_time();
        let input = self.read_input();
        let (slug, head) = (slug_of(work_item), self.commit_of(&name_branch(work_item)));
        let found = find_branch_point(&self.git, &self.folder, &input.stack, &slug, &head);
        let (branch_point, branch_below) = found.unwrap().unwrap();
        let header = CheckTaskHeader {
            work_unit_number: 1,
            work_item: slug.clone(),
            check: Slug::parse(FOLLOW_UP_READ.name).unwrap(),
            commit: head.clone(),
            prepared_at,
            stack_snapshot: Some(StackSnapshot {
                branch_point,
                branch_below,
                other_work_items: Vec::new(),
            }),
        };
        let checks = checks_folder(&self.work_unit_folder);
        let paths = next_check_task_paths(&checks, &slug, &FOLLOW_UP_READ).unwrap();
        let context = CheckTaskContext {
            work_item: &slug,
            input: &paths.input,
            worktree: &self.folder,
            commit: &head,
            instruction_files: &[],
            local_note: None,
            standards_folder: "/skills/katai-standards",
            was_rebased_onto_changed_work_item: false,
        };
        let task = compose_check_task(&header, &FOLLOW_UP_READ, &context, &paths.task);
        write_check_task(&paths, "a diff\n", None, &task).unwrap();
    }

    fn merge_lowest(&mut self, is_squash: bool) -> Result<(), TestCaseError> {
        let Some(lowest) = self.order.first().copied() else {
            return Ok(());
        };
        // A host opens no pull request without a commit.
        if self.commits[lowest].is_empty() {
            return Ok(());
        }
        self.rebase(lowest)?;
        self.push(lowest);
        let branch = name_branch(lowest);
        if is_squash {
            self.run(&["switch", "-q", "--detach", "origin/main"]);
            self.run(&["merge", "-q", "--squash", &branch]);
            self.run(&["commit", "-q", "-m", "squash"]);
            self.move_unit_base("HEAD");
        } else {
            self.move_unit_base(&branch);
        }
        let merged_at = self.next_time();
        let merge_commit = self.commit_of("origin/main");
        let p = self.pull_requests.get_mut(&slug_of(lowest)).unwrap();
        p.state = PullRequestState::Merged;
        p.merged_at = Some(merged_at);
        p.merge_commit = Some(merge_commit);
        self.order.remove(0);
        Ok(())
    }

    fn apply(&mut self, operation: &Operation) -> Result<(), TestCaseError> {
        let is_open = |w: &usize| self.order.contains(w);
        match operation {
            Operation::Commit(w) if is_open(w) => self.add_commit(*w),
            Operation::Rewrite {
                work_item,
                commit,
                changes_lines,
            } if is_open(work_item) => self.rewrite_commit(*work_item, *commit, *changes_lines),
            Operation::BaseWork => {
                let number = self.next_number();
                self.run(&["switch", "-q", "--detach", "origin/main"]);
                self.commit_file(&OwnCommit {
                    subject: format!("base-{number}"),
                    text: "other work\n".to_owned(),
                });
                self.move_unit_base("HEAD");
            }
            Operation::SwapOrder(index) if self.order.len() > 1 => {
                let lower = index.index(self.order.len() - 1);
                self.order.swap(lower, lower + 1);
            }
            Operation::Rebase(w) if is_open(w) => self.rebase_up_to(*w)?,
            Operation::Push(w) if is_open(w) && !self.commits[*w].is_empty() => {
                self.rebase_up_to(*w)?;
                self.push(*w);
            }
            Operation::Read(w) if is_open(w) => self.give_to_reader(*w),
            Operation::Merge { is_squash } => self.merge_lowest(*is_squash)?,
            Operation::LoseReflog(w) => {
                let log = format!(".git/logs/refs/heads/{}", name_branch(*w));
                // An earlier operation can have removed it already.
                let _ = fs::remove_file(self.folder.join(log));
            }
            // A merged work item does not change any more.
            _ => {}
        }
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_IN_REPOSITORIES))]

    #[test]
    fn the_printed_rebase_keeps_exactly_the_own_commits(history in drawn_stack_history()) {
        let tmp = TempDir::new().unwrap();
        // The entry names the folder as git does, with its links resolved.
        let folder = dunce::canonicalize(tmp.path()).unwrap();
        let mut r = UnitRepository::make(&folder, &history.starts);
        for operation in &history.operations {
            r.apply(operation)?;
        }
        for work_item in r.order.clone() {
            r.rebase(work_item)?;
        }
        let merged: BTreeSet<Slug> = (0..WORK_ITEMS.len())
            .filter(|w| !r.order.contains(w))
            .map(slug_of)
            .collect();
        // One without a commit lies on the unit's base too, and it is not merged.
        prop_assert_eq!(r.read_input().stack.merged_into_unit_base, merged);
    }
}
