//! The tests of the commands of `katai check`. Each runs on a scratch repository of
//! the real `git`, against a real server.

use super::*;
use crate::adapter::CodingAgent;
use crate::branch_points::{BranchPoint, OtherWorkItem, WorkItemInclusion};
use crate::checks::{CheckTrigger, FOLLOW_UP_READ, PLAN_FOLLOW_UP_READ, parse_check_task_header};
use crate::client::tests::{make_unit_at_step, serve_on};
use crate::client::{RequestError, request_status_correction};
use crate::event::{
    BriefStatus, CheckFindingCounts, ReviewChange, StatusCorrection, StepInvoked, WorkItem,
    WorkItemActivityRecorded, WorkItemReviewChange, WorkItemStatus,
};
use crate::event_store::messages::join_all_tasks;
use crate::event_store::tests::started;
use crate::files::{
    KataiPaths, MainWorktreePath, PathOverrides, RawPathOverrides, artifacts_folder, katai_paths,
    path_overrides_from_options_and_variables, resolve_folder,
};
use crate::git_queries::find_commit;
use crate::git_queries::tests::commit_all;
use crate::programs::GitQueryError;
use crate::reader_worktrees::ReaderWorktreeError;
use crate::repository_location::tests::{fail_git, make_repository, run_git, write_file};
use crate::server::StatusCorrectionRequest;
use crate::server::tests::{BIND_ANY_PORT, Serving, a_home};
use crate::session::CallingSession;
use crate::settings::SubagentRole;
use crate::stage_calls::tests::{a_time, append_changed_step, files_below, log_lines};
use crate::steps::render_text;
use askama::Template;
use jiff::SignedDuration;
use reqwest::StatusCode;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// The folder of the standards that the calls name. Nothing is there, because no command
/// opens it.
const STANDARDS_FOLDER: &str = "/skills/katai-standards";

/// The task of each check that only the tests have, which tells the reader what to check.
/// The header and the part on the answer, which katai adds to each task, are not in it.
#[derive(Template)]
#[template(path = "test/tasks/check.md")]
struct CheckTemplate<'a> {
    work_item: &'a Slug,
    input: &'a str,
    worktree: &'a str,
    commit: &'a str,
    how_to_open: &'a str,
    instruction_files: &'a [String],
    local_note: &'a str,
}

/// Returns the task for `c`, whose reader opens a file as `how_to_open` says.
fn format_check_task(c: &CheckTaskContext, how_to_open: &str) -> String {
    let local_note = c.local_note.map_or_else(
        || "there is none".to_owned(),
        |p| format!("`{}`", p.display()),
    );
    render_text(&CheckTemplate {
        work_item: c.work_item,
        input: &c.input.display().to_string(),
        worktree: &c.worktree.display().to_string(),
        commit: c.commit.as_str(),
        how_to_open,
        instruction_files: c.instruction_files,
        local_note: &local_note,
    })
}

/// Returns the check `name` of a change, which `trigger` makes run.
const fn change_check(name: &'static str, trigger: CheckTrigger) -> CheckDefinition {
    CheckDefinition {
        name,
        target: CheckTarget::Change,
        trigger,
        subagent: "a-code-reader",
        role: SubagentRole::Judge,
        task: |c| format_check_task(c, "Open each file below that folder."),
    }
}

/// Returns the check `name` of a plan, which `trigger` makes run.
const fn plan_check(name: &'static str, trigger: CheckTrigger) -> CheckDefinition {
    CheckDefinition {
        name,
        target: CheckTarget::Plan,
        trigger,
        subagent: "a-plan-reader",
        role: SubagentRole::Judge,
        task: |c| format_check_task(c, "Open each file with `git show <commit>:<path>`."),
    }
}

/// The checks of the tests: an initial one of the plan, two initial ones of the change, and
/// two of the change with the other triggers that no check of katai has. `reconcile` stands
/// for the check that compares a change with its plan. The two follow-up reads, whose
/// readers get only what changed since an earlier reader, are those of katai.
pub(crate) const CHECKS_OF_TESTS: &[CheckDefinition] = &[
    plan_check("plan-read", CheckTrigger::Once),
    change_check("code-read", CheckTrigger::Once),
    change_check("tests-read", CheckTrigger::Once),
    change_check(
        "reconcile",
        CheckTrigger::AfterFindingsClosed {
            checks: &["code-read", "tests-read"],
        },
    ),
    change_check(
        "explanation-read",
        CheckTrigger::WhenFileWritten {
            file_suffix: "-review.md",
        },
    ),
    FOLLOW_UP_READ,
    PLAN_FOLLOW_UP_READ,
];

/// A repository with unit 1, which has the work items `a`, `b` and `c`, and the server of
/// a home that is reached through a link. git lists the path of a worktree without the
/// link, so a command that compared the two as they are would not find its worktrees.
///
/// The commits, the oldest first, each with the branches at it in parentheses:
///
/// ```text
/// first (main) - base (origin/main) - k1 - k2 (origin/feed-b)
///                     \- o1 (origin/feed-other) - o2 - o3 (feed-other)
///                                                   \- a1 - a2 (feed-a)
/// ```
///
/// The branch of `b` is on `origin` alone, and the branch below `a` went on after `a`
/// left it.
///
/// The commits `k1`, `a1` and `a2` change the same line of `a/b.rs`. A rebase, a merge
/// or a cherry-pick that brings `k1` and the commits of `a` together therefore stops at
/// a conflict.
pub(crate) struct Scene {
    pub(crate) paths: KataiPaths,
    pub(crate) unit: WorkUnitKey,
    pub(crate) git: Git,
    /// The main worktree, whose branch `main` has none of the files.
    pub(crate) main: PathBuf,
    /// The worktree of the work item `a`. The branch of `b` is checked out nowhere.
    pub(crate) worktree: PathBuf,
    /// The commit of `origin/main`.
    pub(crate) base: CommitId,
    serving: Serving,
    /// How many calls of `prepare` there were. Each one is a minute after the one
    /// before, so that no two tasks of one check are of the same time.
    prepare_calls: AtomicI64,
    // The temporary folders are kept only for their drop, which removes them.
    _home: TempDir,
    _folder: TempDir,
}

/// The plan of the work item `a`. It names `a/b.rs` only as the end of two longer
/// paths, and `d/new.rs`, which is not there yet.
const PLAN_OF_A: &str = "Branch: feed-a\nBase: feed-other\nNeeds: none\n\
    PR title: a title\n\n# Design\n\n`c/a/b.rs` calls the new `d/new.rs` and not `e-a/b.rs`.\n";
const PLAN_OF_B: &str = "Branch: feed-b\nBase: main\nNeeds: none\nPR title: a title\n\n# Design\n";

/// Writes `text` to the file `path` below `folder` and commits it.
pub(crate) fn commit_file(git: &Git, folder: &Path, path: &str, text: &str) -> CommitId {
    write_file(folder, path, text);
    commit_all(git, folder)
}

/// Makes the repository of a scene in `folder`, and returns its main worktree, the
/// worktree of the work item `a` and the commit of `origin/main`.
fn make_scene_repository(git: &Git, folder: &Path) -> (PathBuf, PathBuf, CommitId) {
    let (main, worktree) = (folder.join("feed"), folder.join("feed-a"));
    make_repository(git, &main);
    // git for Windows otherwise writes other line ends into a worktree than the ones
    // that were committed, and the tests compare the texts of files.
    run_git(git, &main, &["config", "core.autocrlf", "false"]);
    run_git(git, &main, &["branch", "-M", "main"]);
    run_git(git, &main, &["init", "-q", "--bare", "../origin.git"]);
    run_git(git, &main, &["remote", "add", "origin", "../origin.git"]);
    // git reads a relative path of a remote from the folder of the worktree, and
    // both worktrees lie in one folder.
    let add = ["worktree", "add", "-q", "-b", "base", "../feed-a"];
    run_git(git, &main, &add);

    for path in [
        "AGENTS.md",
        "README.md",
        "a/AGENTS.md",
        "a/b.rs",
        "c/README.md",
        "c/a/b.rs",
        "d/AGENTS.md",
    ] {
        write_file(&worktree, path, "zero\n");
    }
    let base = commit_all(git, &worktree);
    run_git(git, &worktree, &["push", "-q", "origin", "base:main"]);

    run_git(git, &worktree, &["switch", "-q", "-c", "feed-b"]);
    commit_file(git, &worktree, "a/b.rs", "three\n");
    commit_file(git, &worktree, "k.rs", "k\n");
    run_git(git, &worktree, &["push", "-q", "origin", "feed-b"]);

    let switch = ["switch", "-q", "-c", "feed-other", "base"];
    run_git(git, &worktree, &switch);
    run_git(git, &worktree, &["branch", "-q", "-D", "feed-b"]);
    commit_file(git, &worktree, "other-1.rs", "o\n");
    run_git(git, &worktree, &["push", "-q", "origin", "feed-other"]);
    commit_file(git, &worktree, "other-2.rs", "o\n");

    run_git(git, &worktree, &["branch", "-q", "feed-a"]);
    commit_file(git, &worktree, "other-3.rs", "o\n");

    run_git(git, &worktree, &["switch", "-q", "feed-a"]);
    commit_file(git, &worktree, "a/b.rs", "one\n");
    write_file(&worktree, "d/new.rs", "new\n");
    commit_file(git, &worktree, "a/b.rs", "two\n");
    (main, worktree, base)
}

/// Makes a link to `folder` at `link` and returns the path of the link.
#[cfg(unix)]
fn link_folder(folder: &Path, link: PathBuf) -> PathBuf {
    std::os::unix::fs::symlink(folder, &link).unwrap();
    link
}

/// Returns `folder` itself, because Windows lets only some accounts make a link.
#[cfg(not(unix))]
fn link_folder(folder: &Path, _link: PathBuf) -> PathBuf {
    folder.to_path_buf()
}

/// Returns the paths of katai for the home `home`, reached through a link in `folder`
/// where a test may make one.
fn link_home(home: &Path, folder: &Path) -> KataiPaths {
    let overrides: PathOverrides = path_overrides_from_options_and_variables(RawPathOverrides {
        home: Some(link_folder(home, folder.join("home"))),
        owner_settings_file: None,
    })
    .unwrap();
    katai_paths(&overrides, None).unwrap()
}

/// Makes a scene. The review of `a` was shown to the owner, and that of `b` was not.
fn make_scene() -> Scene {
    // We make the repository, then the unit, then the server, and write the plans last.
    // No command of these tests makes a unit, so the unit's events are written through
    // an event store of the test.

    let git = Git::find().unwrap();
    let folder = TempDir::new().unwrap();
    let (main, worktree, base) = make_scene_repository(&git, folder.path());
    // katai reads the settings file from the main worktree, whether it is committed
    // or not. It gives the base branch of the unit, because the scratch repository has
    // no default branch of `origin`.
    write_file(&main, ".katai/config.yaml", "base_branch: main\n");

    let (home, _) = a_home(BIND_ANY_PORT);
    let paths = link_home(home.path(), folder.path());
    let main_worktree = MainWorktreePath::from_resolved(resolve_folder(&main).unwrap());
    let unit = WorkUnitKey {
        repository_folder_name: repository_folder_name(&main_worktree),
        number: 1,
    };
    let rt = Runtime::new().unwrap();
    // The store tells this receiver of a task that panicked. No test here looks at it,
    // and it has a name so that it lives as long as the store.
    let (store, _panic_notices) = started(&rt, paths.data_folder());
    // `c` has no plan, except in the row of a test that writes one.
    let work_items = ["a", "b", "c"]
        .map(|slug| WorkItem {
            slug: Slug::parse(slug).unwrap(),
            ticket: None,
            status: None,
        })
        .into();
    // The session `s1` holds the unit from here on, and the calls of the tests name it.
    let made = make_unit_at_step(&store, &main_worktree, &unit, "s1", a_time(), work_items);
    rt.block_on(made);
    // katai corrects the status of a work item only where the brief of its unit has a
    // status, and `make_unit_at_step` gives it none. So the step is recorded once more.
    rt.block_on(append_changed_step(&store, &unit, |s| StepInvoked {
        brief_status: Some(BriefStatus::Planned),
        review_change: Some(WorkItemReviewChange {
            work_item: Slug::parse("a").unwrap(),
            change: ReviewChange::Shown,
        }),
        ..s
    }));
    // The store closes before the server starts, because the server reads every log at
    // its start and is then the only one that writes them.
    rt.block_on(join_all_tasks(store.close()));

    let (serving, _) = serve_on(&paths);
    let scene = Scene {
        paths,
        unit,
        git,
        main,
        worktree,
        base,
        serving,
        prepare_calls: AtomicI64::new(0),
        _home: home,
        _folder: folder,
    };
    for (work_item, text) in [("a", PLAN_OF_A), ("b", PLAN_OF_B)] {
        let plan = plan_path(&scene.unit_folder(), work_item);
        fs::create_dir_all(plan.parent().unwrap()).unwrap();
        fs::write(plan, text).unwrap();
    }
    scene
}

impl Scene {
    pub(crate) fn unit_folder(&self) -> PathBuf {
        work_unit_folder(self.paths.data_folder(), &self.unit)
    }

    /// Returns the path of the file `name` in the folder of the checks.
    fn check_file(&self, name: &str) -> PathBuf {
        checks_folder(&self.unit_folder()).join(name)
    }

    fn read_check_file(&self, name: &str) -> String {
        fs::read_to_string(self.check_file(name)).unwrap()
    }

    /// Returns the input of a command that the session `session` of Claude Code runs.
    pub(crate) fn input_of(&self, session: &str) -> CommandInput<'_> {
        CommandInput {
            paths: &self.paths,
            folder: &self.worktree,
            caller: Some(CallingSession {
                agent: CodingAgent::ClaudeCode,
                id: session.to_owned(),
            }),
        }
    }

    /// Runs `katai check submit-answer` as the session `session`.
    fn submit_as(
        &self,
        session: &str,
        task: &Path,
        answer: &str,
    ) -> Result<SubmitAnswerOutput, CheckCommandError> {
        let i = self.input_of(session);
        submit_answer(&i, self.unit.number, task, answer.as_bytes())
    }

    /// Hands in `answer` for the task file `task` as the session that holds the unit.
    fn submit(&self, task: &str, answer: &str) {
        let output = self
            .submit_as("s1", &self.check_file(task), answer)
            .unwrap();
        assert_eq!(output.warning, None);
    }

    /// Runs `katai check prepare` for the checks that `selection` chooses, as the session
    /// `session`.
    fn prepare_selected(
        &self,
        session: &str,
        work_item: &str,
        selection: CheckSelection,
    ) -> Result<PrepareChecksOutput, CheckCommandError> {
        let i = self.input_of(session);
        let c = PrepareChecksCall {
            work_unit_number: self.unit.number,
            work_item: Slug::parse(work_item).unwrap(),
            selection,
        };
        let minutes = self.prepare_calls.fetch_add(1, Ordering::Relaxed);
        let now = a_time() + SignedDuration::from_mins(minutes);
        prepare_checks(&i, CHECKS_OF_TESTS, STANDARDS_FOLDER, &c, now)
    }

    /// Runs `katai check prepare` for the named checks, as the session `session`.
    pub(crate) fn prepare_as(
        &self,
        session: &str,
        work_item: &str,
        checks: &[&str],
    ) -> Result<PrepareChecksOutput, CheckCommandError> {
        let selection = CheckSelection::Named {
            checks: checks.iter().map(|&name| name.to_owned()).collect(),
            target: None,
        };
        self.prepare_selected(session, work_item, selection)
    }

    /// Runs `katai check prepare` for `a` as the session that holds the unit, and
    /// returns its text and its warnings.
    fn prepare(&self, checks: &[&str]) -> (String, Vec<String>) {
        let output = self.prepare_as("s1", "a", checks).unwrap();
        (output.text, output.warnings)
    }

    /// Returns the activities in the log of the unit.
    fn activities(&self) -> Vec<WorkItemActivity> {
        log_lines(self.paths.data_folder(), &self.unit)
            .iter()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|e| e["kind"] == "work_item_activity_recorded")
            .map(|e| {
                let recorded: WorkItemActivityRecorded =
                    serde_json::from_value(e["data"].clone()).unwrap();
                recorded.activity
            })
            .collect()
    }

    /// Returns the paths of the reader worktrees that git lists. Only their folders have
    /// an `@` in the name, as `a@9e01d4a`.
    fn reader_worktrees(&self) -> Vec<PathBuf> {
        list_worktrees(&self.git, &self.main)
            .unwrap()
            .into_iter()
            .map(|w| w.path)
            .filter(|p| p.file_name().unwrap().to_str().unwrap().contains('@'))
            .collect()
    }

    /// Returns the head of the branch `branch`.
    pub(crate) fn head_of(&self, branch: &str) -> CommitId {
        find_commit(&self.git, &self.main, branch).unwrap().unwrap()
    }
}

/// Says whether `text` names the reader worktree `worktree`.
fn names_worktree(text: &str, worktree: &Path) -> bool {
    // git prints a path with forward slashes, also on Windows. The name of the folder is
    // the same in both forms, and no other folder of a test has it.
    text.contains(worktree.file_name().unwrap().to_str().unwrap())
}

/// Returns the list of a task that names the instruction files `paths` and no other. The
/// words around the list are those of the template `test/tasks/check.md`. With them, a
/// task with one more file before or after these does not contain the text.
fn instruction_file_list(paths: &[&str]) -> String {
    let lines: Vec<String> = paths.iter().map(|p| format!("- `{p}`")).collect();
    format!("repository:\n\n{}\n\nRead", lines.join("\n"))
}

/// Returns what the log has to say after an answer to the check `code-read`, whose
/// reader read at `commit`. The work item then has `open` findings, and none is closed.
fn answer_submitted(commit: &CommitId, open: u32) -> WorkItemActivity {
    WorkItemActivity::CheckAnswerSubmitted {
        commit: commit.clone(),
        check: Slug::parse("code-read").unwrap(),
        findings: CheckFindingCounts::from_open_and_closed(open, 0),
    }
}

/// Returns what the log has to say after a `katai check prepare` whose readers read at
/// `commit`. The work item then has `open` open findings and `closed` closed ones.
fn checks_prepared(commit: &CommitId, open: u32, closed: u32) -> WorkItemActivity {
    WorkItemActivity::ChecksPrepared {
        commit: commit.clone(),
        findings: CheckFindingCounts::from_open_and_closed(open, closed),
    }
}

/// Checks the first task of the plan of `a`, with the owner's note at `note`.
fn check_first_plan_task(scene: &Scene, note: &Path) {
    let task = scene.read_check_file("a-plan-read-task.md");
    // The reader reads at the commit of `origin/main`. Neither the local `main` nor
    // the main worktree has the instruction files.
    assert_eq!(parse_check_task_header(&task).unwrap().commit, scene.base);
    let input = scene.check_file("a-plan-read-input.md");
    for named in [
        input.display().to_string(),
        note.display().to_string(),
        // `c/a/b.rs` and `e-a/b.rs` name no file of `a/`, and `d/new.rs` names the
        // folder `d/`. The `README.md` of the root is for the users of a repository,
        // so it is no instruction file.
        instruction_file_list(&["AGENTS.md", "c/README.md", "d/AGENTS.md"]),
    ] {
        assert!(task.contains(&named), "{named} in {task}");
    }
}

/// Checks the first task of the change of `a`, whose head is `head`.
fn check_first_change_task(scene: &Scene, reader_worktree: &Path, head: &CommitId) {
    let task = scene.read_check_file("a-code-read-task.md");
    assert_eq!(parse_check_task_header(&task).unwrap().commit, *head);
    let input = scene.check_file("a-code-read-input.diff");
    for named in [
        input.display().to_string(),
        reader_worktree.display().to_string(),
        instruction_file_list(&["AGENTS.md", "a/AGENTS.md", "d/AGENTS.md"]),
    ] {
        assert!(task.contains(&named), "{named} in {task}");
    }

    // The diff has only the commits of the work item, although the branch below it
    // has one that `origin` lacks and one that came after the work item left it.
    let diff = scene.read_check_file("a-code-read-input.diff");
    let has = |path| diff.contains(path);
    assert!(has("d/new.rs") && has("a/b.rs") && !has("other-"), "{diff}");
}

/// Checks that each answer that katai does not take is refused with its own reason, and
/// that it changes no file of the unit. The task `a-code-read-2-task.md` waits for its
/// answer.
fn check_answers_are_refused(scene: &Scene) {
    let task = scene.check_file("a-code-read-2-task.md");
    // A whole task in another folder, as of a unit that somebody copied.
    let copy = scene.unit_folder().join("a-code-read-2-task.md");
    fs::copy(&task, &copy).unwrap();
    let input = scene.check_file("a-code-read-2-input.diff");
    let no_header = scene.check_file("a-note-task.md");
    fs::write(&no_header, "a note\n").unwrap();
    // Only the last line of its header is wrong.
    let damaged = scene.check_file("a-damaged-task.md");
    let text = fs::read_to_string(&task).unwrap();
    let text = text.replace("Other work items: ", "Other work items: x ");
    fs::write(&damaged, text).unwrap();

    let before = files_below(&scene.unit_folder());
    let is_no_task = |e: &CheckCommandError| matches!(e, CheckCommandError::NotATask { .. });
    // The last path has the name of a task, and no file is there.
    let missing = scene.check_file("b-task.md");
    for path in [&copy, &input, &no_header, &damaged, &missing] {
        let e = scene.submit_as("s1", path, "no findings\n").unwrap_err();
        assert!(is_no_task(&e), "{}: {e:?}", path.display());
    }
    let e = scene.submit_as("s1", &task, "").unwrap_err();
    let is_missing = matches!(
        &e,
        CheckCommandError::InvalidAnswer(CheckAnswerParseError::MissingFindings)
    );
    assert!(is_missing, "{e:?}");
    assert!(e.to_string().ends_with(&format_answer_form()), "{e}");
    let e = scene.submit_as("s2", &task, "no findings\n").unwrap_err();
    assert!(
        matches!(&e, CheckCommandError::SubmissionRefused(_)),
        "{e:?}"
    );
    assert_eq!(files_below(&scene.unit_folder()), before);

    for left in [no_header, damaged, copy] {
        fs::remove_file(left).unwrap();
    }
}

#[test]
fn a_reader_gets_what_it_reads_for_as_long_as_it_reads() {
    // One work item goes through its readings, and each call depends on what the
    // ones before it left.
    let scene = make_scene();
    let note = local_note_path(
        scene.paths.data_folder(),
        &scene.unit.repository_folder_name,
    );
    fs::write(&note, "a note\n").unwrap();
    let first_head = scene.head_of("feed-a");

    // Two calls that broke off each left a reader worktree without a task. The next
    // call uses the one at the head and removes the older one.
    let worktrees = worktrees_folder(scene.paths.data_folder(), &scene.unit);
    let a = Slug::parse("a").unwrap();
    let [older, first] = [&scene.head_of("feed-a~1"), &first_head].map(|commit| {
        make_reader_worktree(&scene.git, &scene.main, &worktrees, &a, commit).unwrap()
    });

    // The first call names a check of the plan and one of the change.
    let (text, warnings) = scene.prepare(&["plan-read", "code-read"]);
    assert_eq!(warnings, Vec::<String>::new());
    assert!(!older.exists());
    for (subagent, task) in [
        ("a-plan-reader", "a-plan-read-task.md"),
        ("a-code-reader", "a-code-read-task.md"),
    ] {
        let task = scene.check_file(task).display().to_string();
        assert!(text.contains(subagent), "{subagent} in {text}");
        assert!(text.contains(&task), "{task} in {text}");
    }
    assert_eq!(
        scene.activities(),
        [
            checks_prepared(&scene.base, 0, 0),
            checks_prepared(&first_head, 0, 0)
        ]
    );

    check_first_plan_task(&scene, &note);
    check_first_change_task(&scene, &first, &first_head);

    // The saved text stays as it was when the plan changes.
    let plan = plan_path(&scene.unit_folder(), "a");
    fs::write(&plan, format!("{PLAN_OF_A}One more line.\n")).unwrap();
    assert_eq!(scene.read_check_file("a-plan-read-input.md"), PLAN_OF_A);

    // A second call at the same commit refuses a reader worktree that lacks a file, as
    // after a call that was killed. Once somebody removed the folder, it makes the same
    // one again.
    fs::remove_file(first.join("a/b.rs")).unwrap();
    let e = scene.prepare_as("s1", "a", &["code-read"]).unwrap_err();
    assert!(
        matches!(
            downcast_other(&e),
            Some(ReaderWorktreeError::UncommittedChanges { worktree, files })
                if *worktree == first && files == &["a/b.rs"]
        ),
        "{e:?}"
    );
    fs::remove_dir_all(&first).unwrap();
    scene.prepare(&["code-read"]);
    let task = scene.read_check_file("a-code-read-2-task.md");
    assert!(task.contains(&first.display().to_string()), "{task}");
    assert_eq!(scene.reader_worktrees(), std::slice::from_ref(&first));

    // The work goes on, and the reader worktree stays as it was.
    let second_head = commit_file(&scene.git, &scene.worktree, "a/b.rs", "four\n");
    let read = || fs::read_to_string(first.join("a/b.rs")).unwrap();
    assert_eq!(read(), "two\n");

    // The next head gets a reader worktree of its own. The first one stays while one
    // of its tasks waits for its answer.
    scene.submit("a-code-read-task.md", "1. One.\n2. Two.\n3. Three.\n");
    assert_eq!(
        scene.activities().last(),
        Some(&answer_submitted(&first_head, 3))
    );
    let answer_file = scene.check_file("a-code-read.md");
    let saved = "## Findings\n\n1. One.\n2. Two.\n3. Three.\n";
    assert_eq!(fs::read_to_string(&answer_file).unwrap(), saved);
    // A second answer goes below the closing lines, and its numbers go on.
    let closed = format!("{saved}\n## Closed\n\n1: ticket\n2: question\n3: done");
    fs::write(&answer_file, &closed).unwrap();
    scene.submit("a-code-read-task.md", "1. Four.\n");
    let saved = format!("{closed}\n\n## Findings\n\n4. Four.\n");
    assert_eq!(fs::read_to_string(&answer_file).unwrap(), saved);
    check_answers_are_refused(&scene);
    let (text, warnings) = scene.prepare(&["code-read"]);
    assert_eq!(warnings, Vec::<String>::new());
    assert_eq!(
        scene.activities().last(),
        Some(&checks_prepared(&second_head, 3, 1))
    );
    // A question waits for the owner, and `done` is no form that closes a finding. The
    // line `3: done` is the last one of `closed`.
    let line = closed.lines().count();
    let answer_file = answer_file.display();
    let open = format!("`{answer_file}`: 2, 3, 4\n");
    let unknown = format!("`{answer_file}:{line}`");
    for told in [open.as_str(), &unknown, "3: done"] {
        assert!(text.contains(told), "{told} in {text}");
    }
    assert_eq!(scene.reader_worktrees().len(), 2);
    assert!(scene.reader_worktrees().contains(&first));

    // With all its answers there, it stays only for a file that somebody left in it.
    scene.submit("a-code-read-2-task.md", "no findings\n");
    fs::write(first.join("left.txt"), "left\n").unwrap();
    let (_, warnings) = scene.prepare(&["code-read"]);
    let [warning] = warnings.as_slice() else {
        panic!("{warnings:?}");
    };
    assert!(names_worktree(warning, &first), "{warning}");
    assert!(scene.reader_worktrees().contains(&first));

    fs::remove_file(first.join("left.txt")).unwrap();
    let (_, warnings) = scene.prepare(&["code-read"]);
    assert_eq!(warnings, Vec::<String>::new());
    assert!(!first.exists());
    assert_eq!(scene.reader_worktrees().len(), 1);
    scene.serving.stop_cleanly();
}

/// Returns the error that `e` wraps as `Other`, where it is an `E`.
fn downcast_other<E: Error + 'static>(e: &CheckCommandError) -> Option<&E> {
    match e {
        CheckCommandError::Other(e) => e.downcast_ref(),
        _ => None,
    }
}

/// Says whether `e` is the server's refusal of a session that does not hold the unit.
fn is_refused_by_server(e: &CheckCommandError) -> bool {
    matches!(
        downcast_other(e),
        Some(ClientError::RequestFailed {
            error: RequestError::ErrorStatus { status, .. },
            ..
        }) if *status == StatusCode::CONFLICT
    )
}

/// A call that has to be refused.
struct RefusedCall {
    name: &'static str,
    /// Brings the repository into the state of the row.
    arrange: fn(&Scene),
    session: &'static str,
    check: &'static str,
    is_expected: fn(&CheckCommandError) -> bool,
}

/// Returns a call that names the check of a change, made by the session that holds the
/// unit.
fn refused_change(
    name: &'static str,
    arrange: fn(&Scene),
    is_expected: fn(&CheckCommandError) -> bool,
) -> RefusedCall {
    RefusedCall {
        name,
        arrange,
        session: "s1",
        check: "code-read",
        is_expected,
    }
}

/// Says whether `e` names `operation` and the changed files `files`.
fn is_stopped_at(e: &CheckCommandError, operation: OperationInProgress, files: &[&str]) -> bool {
    matches!(e, CheckCommandError::OperationInProgress { operation: o, files: f }
        if *o == operation && f == files)
}

/// Checks that the call of `row` is refused with its reason and leaves nothing.
fn check_call_is_refused(row: &RefusedCall) {
    let name = row.name;
    let scene = make_scene();
    (row.arrange)(&scene);
    // The call names a check of the plan too. Nothing of it may be left either, also
    // where only the change is at fault.
    let e = scene
        .prepare_as(row.session, "a", &["plan-read", row.check])
        .unwrap_err();
    assert!((row.is_expected)(&e), "{name}: {e:?}");
    assert!(!checks_folder(&scene.unit_folder()).exists(), "{name}");
    assert!(scene.reader_worktrees().is_empty(), "{name}");
    assert_eq!(scene.activities(), [], "{name}");
    scene.serving.stop_cleanly();
}

#[test]
fn half_a_change_is_not_prepared() {
    // A change is prepared only where all of it is committed, and where git can read it.
    // Most rows leave a repository that the next one could not go on from, such as one with a
    // stopped rebase, so each row has a scene of its own.
    let rows = [
        refused_change(
            "a changed file",
            |s| write_file(&s.worktree, "a/b.rs", "four\n"),
            |e| matches!(e, CheckCommandError::UncommittedChanges { files } if files == &["a/b.rs"]),
        ),
        refused_change(
            "a new file in a new folder",
            |s| write_file(&s.worktree, "e/new.rs", "new\n"),
            |e| matches!(e, CheckCommandError::UncommittedChanges { files } if files == &["e/new.rs"]),
        ),
        refused_change(
            "a base branch that is nowhere",
            |s| {
                run_git(&s.git, &s.main, &["branch", "-q", "-D", "feed-other"]);
                run_git(
                    &s.git,
                    &s.main,
                    &["branch", "-q", "-r", "-D", "origin/feed-other"],
                );
            },
            |e| matches!(e, CheckCommandError::MissingBranch { branch } if branch.to_text() == "feed-other"),
        ),
        refused_change(
            "a rebase",
            |s| fail_git(&s.git, &s.worktree, &["rebase", "origin/feed-b"]),
            |e| is_stopped_at(e, OperationInProgress::Rebase, &["a/b.rs"]),
        ),
        refused_change(
            "a rebase without a changed file",
            |s| {
                // The command `false` fails after the first commit, and nothing conflicts.
                let rebase = ["rebase", "--exec", "false", "feed-other"];
                fail_git(&s.git, &s.worktree, &rebase);
            },
            |e| is_stopped_at(e, OperationInProgress::Rebase, &[]),
        ),
        refused_change(
            "a merge",
            |s| fail_git(&s.git, &s.worktree, &["merge", "origin/feed-b~1"]),
            |e| is_stopped_at(e, OperationInProgress::Merge, &["a/b.rs"]),
        ),
        refused_change(
            "a cherry-pick",
            |s| fail_git(&s.git, &s.worktree, &["cherry-pick", "origin/feed-b~1"]),
            |e| is_stopped_at(e, OperationInProgress::CherryPick, &["a/b.rs"]),
        ),
        refused_change(
            "a cherry-pick of two commits without a changed file",
            |s| {
                let pick = ["cherry-pick", "origin/feed-b~2..origin/feed-b"];
                fail_git(&s.git, &s.worktree, &pick);
                // The commit ends the first pick, and the second one is left to do.
                commit_file(&s.git, &s.worktree, "a/b.rs", "both\n");
            },
            |e| is_stopped_at(e, OperationInProgress::CherryPick, &[]),
        ),
        refused_change(
            "a revert",
            |s| fail_git(&s.git, &s.worktree, &["revert", "--no-edit", "feed-a~1"]),
            |e| is_stopped_at(e, OperationInProgress::Revert, &["a/b.rs"]),
        ),
        refused_change(
            "a diff that git cannot read",
            |s| {
                // The diff starts where `feed-a` left `feed-other`, and no commit
                // of `feed-other` changes `a/b.rs`. So this is the text from which
                // the diff of the file starts.
                let blob = s
                    .git
                    .read_text(&s.main, &["rev-parse", "feed-other:a/b.rs"])
                    .unwrap();
                let (folder, file) = blob.split_at(2);
                fs::remove_file(s.main.join(".git/objects").join(folder).join(file)).unwrap();
            },
            |e| matches!(downcast_other(e), Some(GitQueryError::Git(_))),
        ),
        // This row and the next one are calls that are refused for another reason.
        RefusedCall {
            name: "an unknown check",
            arrange: |_| (),
            session: "s1",
            check: "no-such-read",
            is_expected: |e| {
                matches!(e, CheckCommandError::UnknownCheck { name, known }
                    if name == "no-such-read"
                        && known.iter().eq(CHECKS_OF_TESTS.iter().map(|d| &d.name)))
            },
        },
        RefusedCall {
            name: "a session that does not hold the unit",
            arrange: |_| (),
            session: "s2",
            check: "code-read",
            is_expected: |e| is_refused_by_server(e),
        },
    ];

    // The rows wait for git and the disk most of the time, so they run side by side.
    thread::scope(|threads| {
        for row in &rows {
            threads.spawn(|| check_call_is_refused(row));
        }
    });
}

impl Scene {
    /// Returns the tasks of the work item `a`.
    fn tasks(&self) -> Vec<CheckTask> {
        let a = Slug::parse("a").unwrap();
        read_check_tasks(&checks_folder(&self.unit_folder()), &a).unwrap()
    }

    /// Runs `katai check prepare` for `a` without a name, and checks that it writes one
    /// task for each of `expected` and no other. The names stand in the order of
    /// `CHECKS_OF_TESTS`. It also checks that the call warns of nothing, and that it reports
    /// an event only where it writes a task. Returns what the command prints.
    pub(crate) fn expect_to_run(&self, target: CheckTarget, expected: &[&str]) -> String {
        let before = self.tasks();
        let (events, readers) = (self.activities().len(), self.reader_worktrees().len());
        let output = self
            .prepare_selected("s1", "a", CheckSelection::ByTrigger(target))
            .unwrap();
        assert_eq!(output.warnings, Vec::<String>::new());
        let is_new = |t: &&CheckTask| before.iter().all(|b| b.path != t.path);
        let tasks = self.tasks();
        let new: Vec<&CheckTask> = tasks.iter().filter(is_new).collect();
        let mut names: Vec<&str> = new.iter().map(|t| t.header.check.as_str()).collect();
        names.sort_by_key(|name| CHECKS_OF_TESTS.iter().position(|d| d.name == *name));
        assert_eq!(names, expected);
        for t in new {
            let path = t.path.display().to_string();
            assert!(output.text.contains(&path), "{path} in {}", output.text);
        }
        // Where nobody is about to read, there is nothing to report and no new folder to read
        // in. The call can remove an old one, so there can be fewer.
        let is_something = usize::from(!expected.is_empty());
        assert_eq!(self.activities().len(), events + is_something);
        if expected.is_empty() {
            assert!(self.reader_worktrees().len() <= readers);
        }
        output.text
    }

    /// Returns the newest task of the check `check` of `a`.
    fn newest_task(&self, check: &str) -> CheckTask {
        self.tasks()
            .into_iter()
            .filter(|t| t.header.check.as_str() == check)
            .max_by_key(|t| t.header.prepared_at)
            .unwrap()
    }

    /// Hands in `answer` for the newest task of each of `checks`.
    pub(crate) fn answer(&self, checks: &[&str], answer: &str) {
        for check in checks {
            let task = self.newest_task(check).path;
            self.submit(task.file_name().unwrap().to_str().unwrap(), answer);
        }
    }

    /// Writes `lines` below `## Closed` in the answer of the newest task of `check`.
    pub(crate) fn close(&self, check: &str, lines: &str) {
        let path = self.newest_task(check).answer_path();
        let saved = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{saved}\n## Closed\n\n{lines}\n")).unwrap();
    }

    /// Brings `a` to the state in which the two initial checks of its change and the
    /// reconcile have their answers, and nothing is open.
    pub(crate) fn read_change(&self) {
        self.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
        self.answer(&["code-read", "tests-read"], "no findings\n");
        self.expect_to_run(CheckTarget::Change, &["reconcile"]);
        self.answer(&["reconcile"], "no findings\n");
    }

    fn write_plan(&self, text: &str) {
        fs::write(plan_path(&self.unit_folder(), "a"), text).unwrap();
    }

    /// Writes `text` below the plan of `a`.
    fn add_to_plan(&self, text: &str) {
        let plan = fs::read_to_string(plan_path(&self.unit_folder(), "a")).unwrap();
        self.write_plan(&format!("{plan}{text}"));
    }

    /// Gives `work_item` the status `status`, as the owner does with `katai work-item
    /// set-status`.
    pub(crate) fn set_status(&self, work_item: &str, status: WorkItemStatus) {
        let cx = load_command_context(&self.input_of("s1")).unwrap();
        let r = StatusCorrectionRequest {
            main_worktree: cx.repository.main_worktree.clone(),
            work_unit_number: self.unit.number,
            working_folder: self.worktree.clone(),
            correction: StatusCorrection::WorkItem {
                work_item: Slug::parse(work_item).unwrap(),
                status,
            },
            reopens: false,
        };
        // No session asks for it.
        request_status_correction(&cx.server, &r, None).unwrap();
    }
}

/// Checks that `text` names `expected` as the checks without an answer, each with the
/// minutes since its task was written, and no other check.
fn expect_unanswered(text: &str, expected: &[(&str, u32)]) {
    // Only the age of a task holds the word.
    let lines: Vec<&str> = text.lines().filter(|l| l.contains("minute")).collect();
    assert_eq!(lines.len(), expected.len(), "{text}");
    for (line, (check, minutes)) in lines.iter().zip(expected) {
        let age = format!(" {minutes} ");
        assert!(line.contains(check) && line.contains(&age), "{line}");
    }
}

/// A sequence of calls and changes on a scene, with what has to hold after each.
pub(crate) struct SceneRow {
    pub(crate) name: &'static str,
    pub(crate) run: fn(&Scene),
}

/// The rows on the checks that read a work item once.
const INITIAL_CHECK_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "a named check has to read what the call asks for",
        run: |s| {
            let prepare = |check: &str| {
                let selection = CheckSelection::Named {
                    checks: vec![check.to_owned()],
                    target: Some(CheckTarget::Plan),
                };
                s.prepare_selected("s1", "a", selection)
            };
            let e = prepare("code-read").unwrap_err();
            let is_wrong_target = matches!(
                e,
                CheckCommandError::WrongTarget {
                    check: "code-read",
                    target: CheckTarget::Plan
                }
            );
            assert!(is_wrong_target, "{e:?}");
            assert!(s.tasks().is_empty());
            prepare("plan-read").unwrap();
            assert_eq!(s.tasks().len(), 1);
        },
    },
    SceneRow {
        name: "a check that was asked and not answered runs again only by its name",
        run: |s| {
            // Each call is a minute after the one before.
            let text = s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            expect_unanswered(&text, &[]);
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_unanswered(&text, &[("code-read", 1), ("tests-read", 1)]);
            s.prepare(&["code-read"]);
            assert_eq!(s.tasks().len(), 3);
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            // The tasks stand in the order of their file names, not of their age.
            let all = [("code-read", 1), ("code-read", 3), ("tests-read", 3)];
            expect_unanswered(&text, &all);
        },
    },
    SceneRow {
        name: "the task of a lost reader holds nothing back once another one answered",
        run: |s| {
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.answer(&["tests-read"], "no findings\n");
            s.prepare(&["code-read"]);
            s.answer(&["code-read"], "1. One.\n");
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_unanswered(&text, &[]);
            let open = s.newest_task("code-read").answer_path();
            let open = format!("`{}`: 1\n", open.display());
            assert!(text.contains(&open), "{open} in {text}");
            // A ticket takes the finding over, which closes it without a commit.
            s.close("code-read", "1: ticket");
            s.expect_to_run(CheckTarget::Change, &["reconcile"]);
        },
    },
    SceneRow {
        name: "uncommitted changes are no error where nobody is to read the change",
        run: |s| {
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            write_file(&s.worktree, "a/b.rs", "four\n");
            s.expect_to_run(CheckTarget::Change, &[]);
        },
    },
    SceneRow {
        name: "a call with nothing to run removes the reader worktree that nobody needs",
        run: |s| {
            s.read_change();
            assert_eq!(s.reader_worktrees().len(), 1);
            s.expect_to_run(CheckTarget::Change, &[]);
            assert_eq!(s.reader_worktrees().len(), 0);
        },
    },
    SceneRow {
        name: "the explanation is read once, after it is written",
        run: |s| {
            s.read_change();
            write_file(&artifacts_folder(&s.unit_folder()), "b-review.md", "b\n");
            s.expect_to_run(CheckTarget::Change, &[]);
            write_file(&artifacts_folder(&s.unit_folder()), "a-review.md", "a\n");
            s.expect_to_run(CheckTarget::Change, &["explanation-read"]);
            s.answer(&["explanation-read"], "no findings\n");
            s.expect_to_run(CheckTarget::Change, &[]);
        },
    },
];

/// The rows on the check that waits for the findings of the initial ones.
const LATER_CHECK_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "it waits for each finding, and a question to the owner holds nothing back",
        run: |s| {
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.answer(&["code-read"], "1. One.\n2. Two.\n");
            s.close("code-read", "1: ticket\n2: question");
            // The other check has no answer yet.
            s.expect_to_run(CheckTarget::Change, &[]);
            s.answer(&["tests-read"], "1. One.\n");
            s.expect_to_run(CheckTarget::Change, &[]);
            s.close("tests-read", "1: ticket");
            s.expect_to_run(CheckTarget::Change, &["reconcile"]);
            // The reader of the reconcile has not answered yet, so a changed plan asks for no
            // second one.
            s.write_plan(&format!("{PLAN_OF_A}One more line.\n"));
            s.expect_to_run(CheckTarget::Change, &[]);
        },
    },
    SceneRow {
        name: "it runs again when the plan changed, and not for another base branch",
        run: |s| {
            make_stack(s);
            s.read_change();
            s.write_plan_header("a", "up", "main");
            s.expect_to_run(CheckTarget::Change, &[]);
            s.add_to_plan("\n# Design\n");
            s.expect_to_run(CheckTarget::Change, &["reconcile"]);
            s.answer(&["reconcile"], "no findings\n");
            s.expect_to_run(CheckTarget::Change, &[]);
        },
    },
    SceneRow {
        name: "after the owner's review a changed plan makes no check run",
        run: |s| {
            s.read_change();
            s.write_plan(&format!("{PLAN_OF_A}One more line.\n"));
            s.set_status("a", WorkItemStatus::Reviewed);
            s.expect_to_run(CheckTarget::Change, &[]);
        },
    },
];

/// What a test needs to know of the two work items that `make_stack` makes.
struct Stack {
    /// The two commits of `b`.
    lower: [CommitId; 2],
}

/// Makes the branch `low` and the branch `up` on top of it, and returns the commits of
/// `low`:
///
/// ```text
/// base (origin/main) - l1 - l2 (low) - u1 (up)
/// ```
///
/// The worktree then has `up` checked out.
pub(crate) fn make_stacked_branches(s: &Scene) -> [CommitId; 2] {
    s.git_in_worktree(&["switch", "-q", "-c", "low", "origin/main"]);
    let lower = ["low-1.rs", "low-2.rs"]
        .map(|path| commit_file(&s.git, &s.worktree, path, "fn low() {}\n"));
    s.git_in_worktree(&["switch", "-q", "-c", "up"]);
    commit_file(&s.git, &s.worktree, "up.rs", "fn up() {}\n");
    lower
}

/// Makes the work item `b` with the branch `low` of `make_stacked_branches`, and the work
/// item `a` with the branch `up` on top of it.
fn make_stack(s: &Scene) -> Stack {
    let lower = make_stacked_branches(s);
    s.write_plan_header("b", "low", "main");
    s.write_plan_header("a", "up", "low");
    Stack { lower }
}

impl Scene {
    pub(crate) fn git_in_worktree(&self, arguments: &[&str]) {
        run_git(&self.git, &self.worktree, arguments);
    }

    /// Writes a plan of `work_item` that has only the header, with `needs` in the line
    /// `Needs:`.
    pub(crate) fn write_plan_with_needs(
        &self,
        work_item: &str,
        branch: &str,
        base: &str,
        needs: &str,
    ) {
        let text = format!("Branch: {branch}\nBase: {base}\nNeeds: {needs}\nPR title: a title\n");
        fs::write(plan_path(&self.unit_folder(), work_item), text).unwrap();
    }

    /// Writes a plan of `work_item`, which needs nothing, that has only the header.
    fn write_plan_header(&self, work_item: &str, branch: &str, base: &str) {
        self.write_plan_with_needs(work_item, branch, base, "none");
    }

    /// Commits other work on `main` and pushes it. The worktree has the branch `branch`
    /// checked out afterwards.
    pub(crate) fn push_to_main(&self, path: &str, branch: &str) -> CommitId {
        self.git_in_worktree(&["switch", "-q", "--detach", "origin/main"]);
        let commit = commit_file(&self.git, &self.worktree, path, "other\n");
        self.git_in_worktree(&["push", "-q", "origin", "HEAD:main"]);
        self.git_in_worktree(&["switch", "-q", branch]);
        commit
    }

    /// Merges the branch `low` into `main` by squash and pushes it. The worktree has `up`
    /// checked out afterwards.
    pub(crate) fn merge_low_by_squash(&self) {
        self.git_in_worktree(&["switch", "-q", "--detach", "origin/main"]);
        self.git_in_worktree(&["merge", "-q", "--squash", "low"]);
        commit_all(&self.git, &self.worktree);
        self.git_in_worktree(&["push", "-q", "origin", "HEAD:main"]);
        self.git_in_worktree(&["switch", "-q", "up"]);
    }

    /// Prepares a check of the change of `work_item`, and returns what its task says that
    /// the change lies on, and the diff.
    fn read_stack(&self, work_item: &str) -> (StackSnapshot, String) {
        self.prepare_as("s1", work_item, &["code-read"]).unwrap();
        let slug = Slug::parse(work_item).unwrap();
        let task = read_check_tasks(&checks_folder(&self.unit_folder()), &slug)
            .unwrap()
            .into_iter()
            .max_by_key(|t| t.header.prepared_at)
            .unwrap();
        let input = task
            .path
            .to_str()
            .unwrap()
            .replace("-task.md", "-input.diff");
        let diff = fs::read_to_string(input).unwrap();
        (task.header.stack_snapshot.unwrap(), diff)
    }
}

/// Returns what a task says of a change that left `below` at `point`, where the only other
/// work item is `b`.
fn lies_on(point: &CommitId, below: &str, b: WorkItemInclusion) -> StackSnapshot {
    StackSnapshot {
        branch_point: BranchPoint {
            commit: point.clone(),
            is_guess: false,
        },
        branch_below: BranchName::parse(below).unwrap(),
        other_work_items: vec![OtherWorkItem {
            work_item: Slug::parse("b").unwrap(),
            inclusion: b,
        }],
    }
}

/// Returns what the task of a change of `a` says of the work items below it where all
/// commits of `b`, the last of which is `tip`, are in the branch of `a` and none of `c`.
fn lies_on_b_beside_c(s: &Scene, tip: &CommitId) -> StackSnapshot {
    let (from, to) = (s.base.clone(), tip.clone());
    let mut snapshot = lies_on(tip, "low", WorkItemInclusion::InBranch { from, to });
    snapshot.other_work_items.push(OtherWorkItem {
        work_item: Slug::parse("c").unwrap(),
        inclusion: WorkItemInclusion::NotInBranch,
    });
    snapshot
}

/// The rows on what a task says that its change lies on.
const STACK_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the branch below was rewritten",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["switch", "-q", "low"]);
            // After two rewrites the commit on which `up` lies is not the previous one of
            // `low`, but an older one in the reflog.
            s.git_in_worktree(&["commit", "-q", "--amend", "-m", "once more"]);
            s.git_in_worktree(&["commit", "-q", "--amend", "-m", "and again"]);
            s.git_in_worktree(&["switch", "-q", "up"]);
            let (from, to) = (s.base.clone(), tip.clone());
            let (snapshot, diff) = s.read_stack("a");
            let b = WorkItemInclusion::InBranch { from, to };
            assert_eq!(snapshot, lies_on(&tip, "low", b));
            assert!(diff.contains("up.rs") && !diff.contains("low-"), "{diff}");
        },
    },
    SceneRow {
        name: "the branch below was merged by squash",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.merge_low_by_squash();
            s.set_status("b", WorkItemStatus::Merged);
            let (snapshot, _) = s.read_stack("a");
            let b = WorkItemInclusion::MergedIntoUnitBase;
            assert_eq!(snapshot, lies_on(&tip, "low", b));
        },
    },
    SceneRow {
        name: "the work item was started from a later base than the one below",
        run: |s| {
            make_stack(s);
            let later = s.push_to_main("other.rs", "up");
            s.git_in_worktree(&["switch", "-q", "-C", "up", "origin/main"]);
            commit_file(&s.git, &s.worktree, "up.rs", "fn up() {}\n");
            let (snapshot, _) = s.read_stack("a");
            let b = WorkItemInclusion::NotInBranch;
            assert_eq!(snapshot, lies_on(&later, "main", b));
        },
    },
    SceneRow {
        name: "another work item of the unit has no branch yet",
        run: |s| {
            make_stack(s);
            s.write_plan_header("b", "nowhere", "main");
            s.write_plan_header("a", "up", "main");
            let (snapshot, _) = s.read_stack("a");
            let expected = StackSnapshot {
                other_work_items: Vec::new(),
                ..lies_on(&s.base, "main", WorkItemInclusion::NotInBranch)
            };
            assert_eq!(snapshot, expected);
        },
    },
    SceneRow {
        name: "the merge order was just changed and the branches have not moved",
        run: |s| {
            make_stack(s);
            s.write_plan_header("a", "up", "main");
            s.write_plan_header("b", "low", "up");
            let (snapshot, diff) = s.read_stack("b");
            assert_eq!(snapshot.branch_point.commit, s.base);
            assert!(diff.contains("low-1.rs") && diff.contains("low-2.rs"));
        },
    },
    SceneRow {
        name: "git has no record of the earlier commits of the branch below",
        run: |s| {
            let [older, _] = make_stack(s).lower;
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["commit", "-q", "--amend", "-m", "once more"]);
            s.git_in_worktree(&["switch", "-q", "up"]);
            s.git_in_worktree(&["reflog", "expire", "--expire=now", "refs/heads/low"]);
            let (snapshot, _) = s.read_stack("a");
            let expected = BranchPoint {
                commit: older,
                is_guess: true,
            };
            assert_eq!(snapshot.branch_point, expected);
        },
    },
    SceneRow {
        name: "two work items lie on a third one that has gone on since",
        run: |s| {
            // `b` is the third one, and nothing of `c` is in `a`.
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["switch", "-q", "-c", "side", "low"]);
            commit_file(&s.git, &s.worktree, "side.rs", "fn side() {}\n");
            s.git_in_worktree(&["switch", "-q", "low"]);
            commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            s.git_in_worktree(&["switch", "-q", "up"]);
            s.write_plan_header("c", "side", "low");
            assert_eq!(s.read_stack("a").0, lies_on_b_beside_c(s, &tip));
        },
    },
    SceneRow {
        name: "a work item that lay above was moved beside this one",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["switch", "-q", "-c", "side"]);
            commit_file(&s.git, &s.worktree, "side.rs", "fn side() {}\n");
            let rebase = ["rebase", "-q", "--onto", "origin/main", "up"];
            s.git_in_worktree(&rebase);
            s.git_in_worktree(&["switch", "-q", "up"]);
            s.write_plan_header("c", "side", "main");
            // The reflog of `side` has the head of `up`.
            let (snapshot, diff) = s.read_stack("a");
            assert_eq!(snapshot, lies_on_b_beside_c(s, &tip));
            assert!(diff.contains("up.rs"), "{diff}");
            // The lines put `side` below `up`, which has not moved yet.
            s.write_plan_header("a", "up", "side");
            let (snapshot, diff) = s.read_stack("a");
            assert_eq!(snapshot.branch_point.commit, tip);
            assert!(diff.contains("up.rs"), "{diff}");
        },
    },
    SceneRow {
        name: "the branch below was merged by fast-forward and its status does not say so yet",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["push", "-q", "origin", "low:main"]);
            // Only a reviewed work item whose head is on the base counts as merged without
            // the status, because one that has no commit yet has its head there too.
            s.set_status("b", WorkItemStatus::Reviewed);
            let (snapshot, _) = s.read_stack("a");
            let b = WorkItemInclusion::MergedIntoUnitBase;
            // `main` and `low` are at the same commit, and the unit's base goes first.
            assert_eq!(snapshot, lies_on(&tip, "main", b));
        },
    },
    SceneRow {
        name: "somebody added a commit to the branch on the host",
        run: |s| {
            make_stack(s);
            s.git_in_worktree(&["switch", "-q", "--detach", "up"]);
            commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            s.git_in_worktree(&["push", "-q", "origin", "HEAD:refs/heads/up"]);
            s.git_in_worktree(&["switch", "-q", "up"]);
            let (_, diff) = s.read_stack("a");
            assert!(diff.contains("host.rs"), "{diff}");
        },
    },
];

/// Checks the line of `text` that counts the changed lines. The first number of `expected`
/// is how many of them are newer than the initial readers, and the second one is how many
/// there are. Where `expected` is `None`, `text` must have no such line.
fn expect_line_counts(text: &str, expected: Option<[usize; 2]>) {
    let line = text.lines().find(|l| l.contains("changed lines"));
    let counts = line.map(|l| l.split(' ').filter_map(|w| w.parse().ok()).collect());
    assert_eq!(counts, expected.map(Vec::from), "{text}");
}

/// The rows on how much of a change is newer than what its initial readers read.
const LINE_COUNT_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the lines of the repairs are newer, also after a rebase",
        run: |s| {
            make_stack(s);
            let commit = |path: &str, text: &str| commit_file(&s.git, &s.worktree, path, text);
            commit("up.rs", "one\ntwo\nthree\n");
            commit("gone.rs", "gone\n");
            // git takes it for a binary file, whose lines do not count.
            commit("image", "\0\n\n\n");
            let text = s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            expect_line_counts(&text, None);
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_line_counts(&text, Some([0, 4]));

            // One line is changed twice and counts once. A line that is gone does not count.
            commit("up.rs", "one\n2\nthree\nfour\n");
            commit("up.rs", "one\nTWO\nthree\nfour\n");
            fs::remove_file(s.worktree.join("gone.rs")).unwrap();
            commit("image", "\0\n");
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_line_counts(&text, Some([2, 4]));

            // Other work on the base is no part of the change, and each commit has another
            // id after the rebase.
            s.push_to_main("other.rs", "up");
            s.git_in_worktree(&["rebase", "-q", "--onto", "origin/main", "low"]);
            s.write_plan_header("a", "up", "main");
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_line_counts(&text, Some([2, 4]));
        },
    },
    SceneRow {
        name: "the count starts at the initial reader that read first",
        run: |s| {
            make_stack(s);
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            commit_file(&s.git, &s.worktree, "more.rs", "one\ntwo\n");
            // Only one of the two has read the new lines.
            s.prepare(&["code-read"]);
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_line_counts(&text, Some([2, 3]));
            s.prepare(&["tests-read"]);
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            expect_line_counts(&text, Some([0, 3]));
            let text = s.expect_to_run(CheckTarget::Plan, &["plan-read"]);
            expect_line_counts(&text, None);
        },
    },
];

/// Returns the text of what changed that the reader with the task file `task` gets. The task
/// is one of a follow-up read.
fn read_input_of(task: &Path) -> String {
    let input = task.to_str().unwrap().replace("-task.md", "-input.md");
    fs::read_to_string(input).unwrap()
}

impl Scene {
    /// Commits `text` as the file `path` on the branch that the worktree has checked out.
    fn commit(&self, path: &str, text: &str) -> CommitId {
        commit_file(&self.git, &self.worktree, path, text)
    }

    /// Prepares the follow-up read `check` of `a` by its name, and returns what its reader
    /// gets.
    fn read_follow_up_input(&self, check: &str) -> String {
        self.prepare(&[check]);
        let task = self.newest_task(check).path;
        // The reader opens the rule files at once, and does not search the disk for them.
        let text = fs::read_to_string(&task).unwrap();
        for file in ["code.md", "tests.md"] {
            let path = format!("`{STANDARDS_FOLDER}/{file}`");
            assert!(text.contains(&path), "{path} in {text}");
        }
        read_input_of(&task)
    }

    /// Checks that the follow-up read `check` of `a` is refused, because the reader of
    /// `last_check` has read everything, or because nobody has read anything.
    fn expect_nothing_to_follow_up(&self, check: &str, last_check: Option<&str>) {
        let e = self.prepare_as("s1", "a", &[check]).unwrap_err();
        let CheckCommandError::NothingToFollowUp { last_check: found } = e else {
            panic!("{e:?}");
        };
        assert_eq!(found.as_ref().map(Slug::as_str), last_check);
    }
}

/// A source file for the search of a definition that a changed line names. The reader has to
/// get `definition` whole and nothing of `next`.
struct DefinitionSample {
    path: &'static str,
    definition: &'static str,
    /// The definition after it, where the first one has to end. It also names the first one,
    /// and a line that only names a definition has to count as none.
    next: &'static str,
    /// A line that names the definition.
    call: &'static str,
}

/// Each sample has something that the search could stop at: in Rust modifiers, two
/// definition words, a `where` and an empty line, in Python parameters on lines of their
/// own, in Go a receiver before the name, in JavaScript a `*` before it, and in Clojure the
/// parentheses around the definition and a name with `-` and `?`.
const DEFINITION_SAMPLES: [DefinitionSample; 5] = [
    DefinitionSample {
        path: "page.rs",
        definition: "pub(crate) const fn page_size<T>(t: T) -> usize\nwhere\n    T: Copy,\n{\n    let n = 1;\n\n    n\n}",
        next: "fn after_rust() {\n    page_size(1);\n}",
        call: "page_size(2)",
    },
    DefinitionSample {
        path: "page.py",
        definition: "async def next_page(\n    page,\n):\n    n = page\n\n    return n",
        next: "def after_python():\n    next_page(1)",
        call: "next_page(2)",
    },
    DefinitionSample {
        path: "page.go",
        definition: "func (p *Page) Fetch() int {\n\treturn 1\n}",
        next: "func AfterGo() {\n\tp.Fetch()\n}",
        call: "p.Fetch()",
    },
    DefinitionSample {
        path: "page.js",
        definition: "export async function* loadPages() {\n  yield 1;\n}",
        next: "function afterJs() {\n  loadPages();\n}",
        call: "loadPages()",
    },
    DefinitionSample {
        path: "page.clj",
        definition: "(deftest valid-page?-test\n  (is true))",
        next: "(defn after-clojure []\n  (valid-page?-test))",
        call: "(valid-page?-test)",
    },
];

/// The rows on the text that the reader of a follow-up read gets. Each row prepares the
/// read by its name.
const FOLLOW_UP_INPUT_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the reader of repairs gets what they took out and each definition that they name",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["switch", "-q", "low"]);
            for folder in ["first", "fourth", "second"] {
                s.commit(&format!("{folder}/many.rs"), "fn many() {}\n");
            }
            s.rebase("up", tip.as_str(), "low");
            s.commit("third/many.rs", "fn many() {}\n");
            for sample in &DEFINITION_SAMPLES {
                let text = format!("{}\n\n{}\n", sample.definition, sample.next);
                s.commit(sample.path, &text);
            }
            s.commit("gone.rs", "fn gone() {\n    0;\n}\n");
            s.expect_nothing_to_follow_up("follow-up-read", None);
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            // The finding stays open in this row. A call by name does not wait for it. Here it
            // is refused only because nothing is new, and after the next commits it is not.
            // The two initial tasks are of the same time, and the first one counts.
            s.answer(&["code-read"], "1. One.\n");
            s.expect_nothing_to_follow_up("follow-up-read", Some("code-read"));

            fs::remove_file(s.worktree.join("gone.rs")).unwrap();
            let calls = DEFINITION_SAMPLES.map(|sample| sample.call).join("\n");
            s.commit("calls", &format!("{calls}\nnot_there(1)\nmany()\n"));
            let review = "# The review\n\n## How it works\n\nIt pages.\n\n```sh\n# a comment\n```\n\n## Not acted on\n\nA rest.\n";
            write_file(&artifacts_folder(&s.unit_folder()), "a-review.md", review);

            let input = s.read_follow_up_input("follow-up-read");
            assert!(input.contains("-fn gone() {\n-    0;\n-}\n"), "{input}");
            for sample in &DEFINITION_SAMPLES {
                // The block ends with the last line of the definition.
                let block = format!("\n{}\n```", sample.definition);
                assert!(input.contains(&block), "{} in {input}", sample.path);
                assert!(!input.contains(sample.next), "{} in {input}", sample.path);
            }
            assert!(input.contains("`not_there`"), "{input}");
            // katai shows three definitions of one name at most, and `many` has four. The one
            // in a file that the work item changes is among them, although its path comes last.
            assert_eq!(input.matches("/many.rs:1-1`").count(), 3, "{input}");
            assert!(input.contains("`third/many.rs:1-1`"), "{input}");
            // The reader learns that there are more, and not that there is none.
            let names_many = |l: &str| l.contains("`many`") && !l.contains("`not_there`");
            assert!(input.lines().any(names_many), "{input}");
            assert!(
                input.contains("It pages.\n\n```sh\n# a comment\n```"),
                "{input}"
            );
            assert!(!input.contains("A rest."), "{input}");
            // The initial readers read these commits.
            assert!(!input.contains("+fn up()"), "{input}");
        },
    },
    SceneRow {
        name: "the repair of a follow-up read is not read again, and the same edit elsewhere is",
        run: |s| {
            make_stack(s);
            s.commit("more.rs", "one\ntwo\nthree\nfour\n");
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.commit("more.rs", "one\nTWO\nthree\nfour\n");
            let first = s.read_follow_up_input("follow-up-read");
            // The reader can be lost, so another one gets the same commit.
            assert_eq!(s.read_follow_up_input("follow-up-read"), first);
            assert!(first.contains("+TWO\n"), "{first}");
            s.answer(&["follow-up-read"], "1. One.\n");

            let repair = s.commit("more.rs", "one\nTWO\nthree\nfour\nfive\n");
            let closing_line = format!("1: fixed {}", repair.abbreviated());
            s.close("follow-up-read", &closing_line);
            s.expect_nothing_to_follow_up("follow-up-read", Some("follow-up-read"));
            // After the rebase the line names a commit that is not in the branch any more. That
            // `up` was taken off `low`, which is not merged, makes nothing new to read.
            s.push_to_main("other.rs", "up");
            s.git_in_worktree(&["rebase", "-q", "--onto", "origin/main", "low"]);
            s.write_plan_header("a", "up", "main");
            s.expect_nothing_to_follow_up("follow-up-read", Some("follow-up-read"));

            s.commit("more.rs", "one\nfive\nTWO\nthree\nfour\nfive\n");
            let input = s.read_follow_up_input("follow-up-read");
            assert_eq!(input.matches("### Commit").count(), 1, "{input}");
            assert!(input.contains(" one\n+five\n TWO\n"), "{input}");

            // The reader read a commit that adds the line `five`. The repair of its finding adds
            // the same line at another place.
            s.answer(&["follow-up-read"], "1. One.\n");
            let repair = s.commit("more.rs", "one\nfive\nTWO\nfive\nthree\nfour\nfive\n");
            let closing_line = format!("1: fixed {}", repair.abbreviated());
            s.close("follow-up-read", &closing_line);
            s.expect_nothing_to_follow_up("follow-up-read", Some("follow-up-read"));

            // The task of the lost reader has no answer and holds no later read back.
            s.answer(&["code-read", "tests-read"], "no findings\n");
            s.commit("more.rs", "one\n");
            s.expect_to_run(CheckTarget::Change, &["reconcile", "follow-up-read"]);
        },
    },
    SceneRow {
        name: "the reader of a repaired plan gets the changed lines and the sketch that they name",
        run: |s| {
            let sketches = "```rust\nfn next_page() {}\n```\n\n```rust\nfn first_page() {}\n```\n";
            let plan = |sentence: &str| format!("{PLAN_OF_A}\n{sentence}\n\n{sketches}");
            s.write_plan(&plan("`next_page` counts from 0."));
            let check = "plan-follow-up-read";
            s.expect_nothing_to_follow_up(check, None);
            // An initial reader counts from the moment that it has its task, because it reads
            // the whole plan.
            s.prepare(&["plan-read"]);
            s.expect_nothing_to_follow_up(check, Some("plan-read"));

            s.write_plan(&plan("`next_page` counts from 1."));
            let input = s.read_follow_up_input(check);
            let changed = "-`next_page` counts from 0.\n+`next_page` counts from 1.\n";
            assert!(input.contains(changed), "{input}");
            assert!(input.contains("\nfn next_page() {}\n"), "{input}");
            assert!(!input.contains("\nfn first_page() {}\n"), "{input}");

            // Without the text that was read, the whole plan counts as changed.
            let saved = s.newest_task("plan-read").path;
            let saved = saved.to_str().unwrap().replace("-task.md", "-input.md");
            fs::remove_file(saved).unwrap();
            let input = s.read_follow_up_input(check);
            assert!(input.contains("+fn first_page() {}\n"), "{input}");
        },
    },
];

/// Says whether the task `text` has the question on what lies below the work item now.
fn asks_about_rebase(text: &str) -> bool {
    let question = include_str!("../../../../stages/shared/tasks/follow-up-read-rebased.md");
    text.contains(question.trim())
}

/// Counts the commits in the input `text` of a follow-up read, and those of them that are
/// marked as read by nobody.
fn count_commits_to_read(text: &str) -> (usize, usize) {
    let commits: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("### Commit "))
        .collect();
    // The mark stands behind the id.
    let marked = commits.iter().filter(|c| c.contains(' ')).count();
    (commits.len(), marked)
}

impl Scene {
    /// Puts the commits of `branch` that `upstream` has not onto `onto`. The worktree has
    /// `up` checked out afterwards.
    fn rebase(&self, branch: &str, upstream: &str, onto: &str) {
        self.git_in_worktree(&["rebase", "-q", "--onto", onto, upstream, branch]);
        self.git_in_worktree(&["switch", "-q", "up"]);
    }

    /// Checks that the change of `a` was rebased onto something that its readers did not
    /// read it on, and that one follow-up read is enough. Returns what its reader gets.
    fn expect_read_after_rebase(&self) -> String {
        self.expect_to_run(CheckTarget::Change, &["follow-up-read"]);
        let task = self.newest_task("follow-up-read").path;
        let text = fs::read_to_string(&task).unwrap();
        // Only after a rebase does the reader get the question on what lies below.
        assert!(asks_about_rebase(&text), "{text}");
        self.answer(&["follow-up-read"], "no findings\n");
        self.expect_to_run(CheckTarget::Change, &[]);
        read_input_of(&task)
    }

    /// Checks that nothing is new for the readers of the change of `a`.
    fn expect_no_read_after_rebase(&self) {
        self.expect_to_run(CheckTarget::Change, &[]);
    }
}

/// The rows on the rebases after which something else lies below `a`.
const CHANGED_BELOW_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the work item below was rewritten",
        run: |s| {
            make_stack(s);
            s.read_change();
            s.git_in_worktree(&["switch", "-q", "low"]);
            let old_tip = s.head_of("low");
            write_file(&s.worktree, "low-2.rs", "fn lower() {}\n");
            s.git_in_worktree(&["commit", "-q", "-a", "--amend", "-m", "low"]);
            s.push_to_main("other.rs", "low");
            s.rebase("low", s.base.as_str(), "origin/main");
            // `a` still lies on the old commits, which its readers have read.
            s.expect_no_read_after_rebase();
            s.rebase("up", old_tip.as_str(), "low");
            let input = s.expect_read_after_rebase();
            assert!(input.contains("-fn low() {}\n+fn lower() {}\n"), "{input}");
            assert!(!input.contains("other.rs"), "{input}");
            // The commit of `a` has the same lines as before.
            assert!(input.contains("+fn up() {}\n"), "{input}");
            assert_eq!(count_commits_to_read(&input), (1, 0), "{input}");
        },
    },
    SceneRow {
        name: "the work item below returns percent, and this one still multiplies by 100",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["switch", "-q", "low"]);
            let share = s.commit("share.rs", "fn share() -> f64 {\n    0.25\n}\n");
            s.rebase("up", tip.as_str(), "low");
            s.commit(
                "print.rs",
                "fn percent() -> f64 {\n    share() * 100.0\n}\n",
            );
            s.read_change();
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.commit("share.rs", "fn share() -> f64 {\n    25.0\n}\n");
            s.rebase("up", share.as_str(), "low");
            let input = s.expect_read_after_rebase();
            // git calls both commits of the work item equal, so only what changed below
            // shows the reader that the second one is wrong now.
            let equal = input.lines().filter(|l| l.contains(" = ")).count();
            assert_eq!(equal, 2, "{input}");
            assert!(input.contains("-    0.25\n+    25.0\n"), "{input}");
            assert!(input.contains("+    share() * 100.0\n"), "{input}");
        },
    },
    SceneRow {
        name: "the work item was read beside another one and then put onto it",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.rebase("up", tip.as_str(), "origin/main");
            s.write_plan_header("a", "up", "main");
            s.read_change();
            s.rebase("up", "origin/main", "low");
            s.write_plan_header("a", "up", "low");
            s.expect_read_after_rebase();
        },
    },
    SceneRow {
        name: "the work item was put before the one below it",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.read_change();
            s.write_plan_header("a", "up", "main");
            s.write_plan_header("b", "low", "up");
            s.rebase("up", tip.as_str(), "origin/main");
            s.expect_read_after_rebase();
        },
    },
    SceneRow {
        name: "the work item above was put before this one",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            // `a` is the lower one here.
            s.write_plan_header("a", "low", "main");
            s.write_plan_header("b", "up", "low");
            s.read_change();
            s.rebase("up", tip.as_str(), "origin/main");
            s.rebase("low", "origin/main", "up");
            s.write_plan_header("a", "low", "up");
            s.write_plan_header("b", "up", "main");
            s.expect_read_after_rebase();
        },
    },
    SceneRow {
        name: "the two work items below changed places",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.git_in_worktree(&["branch", "-q", "middle", "up"]);
            s.git_in_worktree(&["switch", "-q", "-c", "top"]);
            s.commit("top.rs", "fn top() {}\n");
            s.write_plan_header("b", "low", "main");
            s.write_plan_header("c", "middle", "low");
            s.write_plan_header("a", "top", "middle");
            s.read_change();
            // `low`, `middle` and `top` lie on each other in this order, and afterwards
            // `middle`, `low` and `top`. `up` is no work item here. It stays at the old commit
            // of `middle`, from which the commit of `top` is taken.
            s.rebase("middle", tip.as_str(), "origin/main");
            s.rebase("low", "origin/main", "middle");
            s.rebase("top", "up", "low");
            s.write_plan_header("c", "middle", "main");
            s.write_plan_header("b", "low", "middle");
            s.write_plan_header("a", "top", "low");
            s.expect_read_after_rebase();
        },
    },
    SceneRow {
        name: "a work item that was built beside this one was merged",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.rebase("up", tip.as_str(), "origin/main");
            s.write_plan_header("a", "up", "main");
            s.read_change();
            s.merge_low_by_squash();
            s.set_status("b", WorkItemStatus::Merged);
            s.expect_no_read_after_rebase();
            s.git_in_worktree(&["rebase", "-q", "origin/main"]);
            let input = s.expect_read_after_rebase();
            assert!(input.contains("low-1.rs"), "{input}");
        },
    },
    SceneRow {
        name: "only one of the initial readers read again after the rebase",
        run: |s| {
            let [first, tip] = make_stack(s).lower;
            s.read_change();
            s.git_in_worktree(&["branch", "-f", "low", first.as_str()]);
            s.rebase("up", tip.as_str(), "low");
            s.prepare(&["code-read"]);
            s.answer(&["code-read"], "no findings\n");
            s.expect_read_after_rebase();
            // `tests-read` still has only its old task, so the initial readers count as older
            // than the follow-up read, also after one of them read once more.
            s.prepare(&["code-read"]);
            s.expect_nothing_to_follow_up("follow-up-read", Some("follow-up-read"));
        },
    },
    SceneRow {
        name: "git has removed the commits that were read",
        run: |s| {
            let [first, tip] = make_stack(s).lower;
            s.read_change();
            s.git_in_worktree(&["branch", "-f", "low", first.as_str()]);
            s.rebase("up", tip.as_str(), "low");
            for reader in s.reader_worktrees() {
                let remove = ["worktree", "remove", "--force", reader.to_str().unwrap()];
                s.git_in_worktree(&remove);
            }
            s.git_in_worktree(&["reflog", "expire", "--expire=now", "--all"]);
            s.git_in_worktree(&["gc", "-q", "--prune=now"]);
            let input = s.expect_read_after_rebase();
            // The input names the work item that git could not compare.
            assert!(input.contains("the work item `b`"), "{input}");
        },
    },
];

/// The rows on the rebases after which the same work lies below `a`.
const SAME_BELOW_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the whole stack follows other work on the base branch",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.read_change();
            s.push_to_main("other.rs", "up");
            s.rebase("low", s.base.as_str(), "origin/main");
            s.rebase("up", tip.as_str(), "low");
            s.expect_no_read_after_rebase();
        },
    },
    SceneRow {
        name: "the work item below was merged by squash",
        run: |s| {
            let [_, tip] = make_stack(s).lower;
            s.read_change();
            s.push_to_main("other.rs", "up");
            s.merge_low_by_squash();
            s.expect_no_read_after_rebase();
            s.rebase("up", tip.as_str(), "origin/main");
            // The status is written only after the rebase.
            s.expect_no_read_after_rebase();
            s.set_status("b", WorkItemStatus::Merged);
            s.write_plan_header("a", "up", "main");
            s.expect_no_read_after_rebase();
        },
    },
    SceneRow {
        name: "the work item below was merged by fast-forward",
        run: |s| {
            make_stack(s);
            s.read_change();
            s.git_in_worktree(&["push", "-q", "origin", "low:main"]);
            s.expect_no_read_after_rebase();
            s.push_to_main("other.rs", "up");
            s.git_in_worktree(&["rebase", "-q", "origin/main"]);
            s.expect_no_read_after_rebase();
            s.set_status("b", WorkItemStatus::Merged);
            s.write_plan_header("a", "up", "main");
            s.expect_no_read_after_rebase();
        },
    },
];

/// The rows on when a follow-up read has to run in a call that names no check.
const FOLLOW_UP_TRIGGER_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "repairs are read once the findings are closed, and repairs of a follow-up read are not",
        run: |s| {
            make_stack(s);
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.answer(&["code-read"], "1. One.\n2. Two.\n");
            s.commit("more.rs", "one\n");
            s.commit("more.rs", "one\ntwo\n");
            s.close("code-read", "1, 2: ticket");
            // The other initial reader has not answered.
            s.expect_to_run(CheckTarget::Change, &[]);
            s.answer(&["tests-read"], "1. One.\n");
            s.expect_to_run(CheckTarget::Change, &[]);
            s.close("tests-read", "1: ticket");
            s.expect_to_run(CheckTarget::Change, &["reconcile", "follow-up-read"]);
            let task = s.newest_task("follow-up-read").path;
            let text = fs::read_to_string(&task).unwrap();
            assert!(!asks_about_rebase(&text), "{text}");
            assert_eq!(count_commits_to_read(&read_input_of(&task)), (2, 0));

            // Its reader is still at work.
            s.expect_to_run(CheckTarget::Change, &[]);
            s.answer(&["reconcile"], "no findings\n");
            s.answer(&["follow-up-read"], "1. One.\n");
            let repair = s.commit("more.rs", "one\ntwo\nthree\n");
            let closing_line = format!("1: fixed {}", repair.abbreviated());
            s.close("follow-up-read", &closing_line);
            let text = s.expect_to_run(CheckTarget::Change, &[]);
            // No initial reader has read any of the three.
            expect_line_counts(&text, Some([3, 4]));
            s.commit("more.rs", "one\ntwo\nthree\nfour\n");
            s.expect_to_run(CheckTarget::Change, &["follow-up-read"]);
        },
    },
    SceneRow {
        name: "findings that are closed without a commit leave nothing to read",
        run: |s| {
            make_stack(s);
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.answer(&["code-read", "tests-read"], "1. One.\n");
            s.close("code-read", "1: declined: it is right");
            // The finding waits for the owner. It is open in the report, but no check waits
            // for it.
            s.close("tests-read", "1: question");
            s.expect_to_run(CheckTarget::Change, &["reconcile"]);
        },
    },
    SceneRow {
        name: "the initial readers that read again leave nothing to read",
        run: |s| {
            make_stack(s);
            s.read_change();
            s.commit("more.rs", "one\n");
            s.expect_to_run(CheckTarget::Change, &["follow-up-read"]);
            s.answer(&["follow-up-read"], "no findings\n");
            s.commit("more.rs", "one\ntwo\n");
            s.prepare(&["code-read", "tests-read"]);
            s.answer(&["code-read", "tests-read"], "no findings\n");
            s.expect_to_run(CheckTarget::Change, &[]);
        },
    },
    SceneRow {
        name: "a work item that nobody has read gets its initial readers after a rebase",
        run: |s| {
            let [first, tip] = make_stack(s).lower;
            s.git_in_worktree(&["branch", "-f", "low", first.as_str()]);
            s.rebase("up", tip.as_str(), "low");
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
        },
    },
    SceneRow {
        name: "a rebase waits for no finding, and one read covers the new commits too",
        run: |s| {
            let [first, tip] = make_stack(s).lower;
            s.expect_to_run(CheckTarget::Change, &["code-read", "tests-read"]);
            s.answer(&["code-read"], "1. One.\n");
            s.commit("more.rs", "one\n");
            s.git_in_worktree(&["branch", "-f", "low", first.as_str()]);
            s.rebase("up", tip.as_str(), "low");
            let input = s.expect_read_after_rebase();
            assert_eq!(count_commits_to_read(&input), (2, 1), "{input}");
        },
    },
    SceneRow {
        name: "after the owner's review only a rebase onto a changed work item counts",
        run: |s| {
            let [first, tip] = make_stack(s).lower;
            s.expect_to_run(CheckTarget::Plan, &["plan-read"]);
            s.answer(&["plan-read"], "no findings\n");
            s.read_change();
            s.commit("more.rs", "one\n");
            s.add_to_plan("\n# Design\n");
            s.set_status("a", WorkItemStatus::Reviewed);
            s.expect_to_run(CheckTarget::Plan, &[]);
            s.expect_to_run(CheckTarget::Change, &[]);
            s.git_in_worktree(&["branch", "-f", "low", first.as_str()]);
            s.rebase("up", tip.as_str(), "low");
            s.expect_read_after_rebase();
        },
    },
    SceneRow {
        name: "a plan is read once more after each round of its initial readers",
        run: |s| {
            let change_plan = |lines: &str| s.write_plan(&format!("{PLAN_OF_A}{lines}"));
            s.expect_to_run(CheckTarget::Plan, &["plan-read"]);
            s.answer(&["plan-read"], "1. One.\n");
            change_plan("One.\n");
            s.expect_to_run(CheckTarget::Plan, &[]);
            s.close("plan-read", "1: applied in the plan");
            s.expect_to_run(CheckTarget::Plan, &["plan-follow-up-read"]);
            s.expect_to_run(CheckTarget::Plan, &[]);
            s.answer(&["plan-follow-up-read"], "no findings\n");
            // An answer of the owner changes the plan after the round.
            change_plan("One.\nTwo.\n");
            s.expect_to_run(CheckTarget::Plan, &[]);

            s.prepare(&["plan-read"]);
            s.answer(&["plan-read"], "no findings\n");
            s.expect_to_run(CheckTarget::Plan, &[]);
            change_plan("One.\nTwo.\nThree.\n");
            s.expect_to_run(CheckTarget::Plan, &["plan-follow-up-read"]);
        },
    },
];

/// How many rows run side by side. Each has a server and runs git, and with all rows at once
/// a request of another test waited for its answer until it timed out. Nobody measured which
/// number is the best.
const ROWS_AT_ONCE: usize = 8;

/// Runs each row of `tables` on a scene of its own.
pub(crate) fn run_rows(tables: &[&[SceneRow]]) {
    let rows: Vec<&SceneRow> = tables.iter().copied().flatten().collect();
    // The rows wait for git and the disk most of the time, so some run side by side.
    for group in rows.chunks(ROWS_AT_ONCE) {
        thread::scope(|threads| {
            for row in group {
                let run = || {
                    let scene = make_scene();
                    (row.run)(&scene);
                    scene.serving.stop_cleanly();
                };
                // The name of the thread stands in the message of a failed row.
                thread::Builder::new()
                    .name(row.name.to_owned())
                    .spawn_scoped(threads, run)
                    .unwrap();
            }
        });
    }
}

#[test]
fn a_check_has_to_run_as_its_trigger_says() {
    run_rows(&[
        INITIAL_CHECK_ROWS,
        LATER_CHECK_ROWS,
        STACK_ROWS,
        LINE_COUNT_ROWS,
        FOLLOW_UP_INPUT_ROWS,
        CHANGED_BELOW_ROWS,
        SAME_BELOW_ROWS,
        FOLLOW_UP_TRIGGER_ROWS,
    ]);
}

/// How long a test watches that a waiting call writes nothing. A call without the
/// lock writes its files in a part of this time.
const WATCHED: Duration = Duration::from_secs(1);

#[test]
fn calls_for_one_file_wait_for_each_other() {
    // A `prepare` waits for the lock of its work item, and a `submit-answer` for that of
    // its answer file. In both halves two calls wait while the test holds the lock, and
    // a call for another work item or another task goes through.
    let scene = make_scene();
    let worktrees = worktrees_folder(scene.paths.data_folder(), &scene.unit);
    let prepare = |work_item| {
        scene
            .prepare_as("s1", work_item, &["code-read"])
            .map(|output| output.warnings)
            // The error cannot leave its thread.
            .map_err(|e| e.to_string())
    };
    let no_warnings = Ok(Vec::new());

    // The test holds the lock of the work item `a` itself, so a missing lock shows
    // without a race. Without the lock two calls would take the same names for their
    // tasks.
    let held = acquire_lock(&worktrees.join("a")).unwrap();
    thread::scope(|threads| {
        let waiting = [(); 2].map(|()| threads.spawn(|| prepare("a")));
        assert_eq!(prepare("b"), no_warnings);
        thread::sleep(WATCHED);
        assert!(scene.check_file("b-code-read-task.md").exists());
        // The input is the first file that a call writes.
        assert!(!scene.check_file("a-code-read-input.diff").exists());
        assert_eq!(scene.reader_worktrees().len(), 1);
        drop(held);
        for call in waiting {
            assert_eq!(call.join().unwrap(), no_warnings);
        }
    });

    // Both calls for `a` are at one commit, so they share a reader worktree. The other
    // one is that of `b`.
    let readers = scene.reader_worktrees();
    assert_eq!(readers.len(), 2);
    for name in ["a-code-read-task.md", "a-code-read-2-task.md"] {
        let task = scene.read_check_file(name);
        assert!(readers.iter().any(|p| names_worktree(&task, p)), "{task}");
    }

    // The same holds for two answers to one task and the lock of its answer file.
    let answer_file = scene.check_file("a-code-read.md");
    let held = acquire_lock(&answer_file).unwrap();
    thread::scope(|threads| {
        for answer in ["1. One.\n2. Two.\n", "1. Three.\n2. Four.\n"] {
            let scene = &scene;
            threads.spawn(move || scene.submit("a-code-read-task.md", answer));
        }
        // The answer to another task of `a` does not wait.
        scene.submit("a-code-read-2-task.md", "no findings\n");
        thread::sleep(WATCHED);
        assert!(!answer_file.exists());
        drop(held);
    });
    // Either answer can come first. The numbers of the second one go on from those of
    // the first, whatever numbers its reader gave.
    let saved = fs::read_to_string(&answer_file).unwrap();
    let blocks = |first: [&str; 2], second: [&str; 2]| {
        let [a, b] = first;
        let [c, d] = second;
        format!("## Findings\n\n1. {a}.\n2. {b}.\n\n## Findings\n\n3. {c}.\n4. {d}.\n")
    };
    let (one, other) = (["One", "Two"], ["Three", "Four"]);
    assert!(
        [blocks(one, other), blocks(other, one)].contains(&saved),
        "{saved}"
    );
    scene.serving.stop_cleanly();
}
