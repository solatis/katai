//! The checks that readers make of a plan or of a change: what a check is, the
//! list of those that katai has, and the files of a task in the folder `checks/`
//! of the unit. A reader is a subagent that reads and changes no file of the
//! repository (ADR-39).

use std::collections::BTreeSet;
use std::iter;
use std::path::{Path, PathBuf};

use askama::Template;
use jiff::Timestamp;

use crate::branch_points::{BranchPoint, OtherWorkItem, WorkItemInclusion};
use crate::check_answers::{
    CheckAnswerFile, FindingStatus, NO_FINDINGS_LINE, NOTES_HEADING, parse_answer_file,
};
use crate::commit_id::CommitId;
use crate::event::CheckFindingCounts;
use crate::files::{
    FileError, collect_file_paths, make_folder, parent_folder, read_file, write_atomic,
};
use crate::plan_header::PlanHeaderField;
use crate::programs::escape_control_characters;
use crate::repository_state::BranchName;
use crate::settings::SubagentRole;
use crate::slug::Slug;
use crate::steps::format::{WORK_UNIT_OPTION, join_parts};
use crate::steps::render_text;
use crate::typed_key::TextSerializable as _;
use crate::word_enum::WordEnum as _;

/// The kind of thing that a check reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckTarget {
    Plan,
    Change,
}

/// The rule that says when a check has to run (ADR-18). katai starts no reader. When a
/// session calls `katai check prepare`, the command finds the checks that have to run.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the checks of the plan stage and of the build will have the triggers that no check has yet"
    )
)]
#[derive(Clone, Copy, Debug)]
pub enum CheckTrigger {
    /// Once per work item. The readers of such a check are the initial readers.
    Once,
    /// Once the findings of `checks` are closed, and again when the text of the plan is no
    /// longer the one that it read.
    AfterFindingsClosed { checks: &'static [&'static str] },
    /// Once, when the artifact `<work-item><file_suffix>` is written.
    WhenFileWritten { file_suffix: &'static str },
    /// When something changed since the last reading. Such a check is a follow-up read. Its
    /// reader gets what changed, and not the whole plan or the whole change.
    WhenChangesUnread,
}

/// The values that the task of a check is filled with.
pub struct CheckTaskContext<'a> {
    pub work_item: &'a Slug,
    /// The saved text that the reader reads first.
    pub input: &'a Path,
    /// Where the reader opens the code. For a change it is the reader worktree, which
    /// katai makes for its readers and in which nobody works. For a plan it is the
    /// main worktree, whose files the reader reads at `commit`.
    pub worktree: &'a Path,
    pub commit: &'a CommitId,
    /// The files that tell an agent how to work in the repository, by their path
    /// in it, in the order in which the reader opens them. A reader of a change
    /// opens them below `worktree`, and one of a plan reads them at `commit`.
    pub instruction_files: &'a [String],
    /// The owner's local note, which no commit holds, or `None` where there is
    /// none.
    pub local_note: Option<&'a Path>,
    /// The folder of the standards in the calling agent, as `find_standards_folder` returns
    /// it.
    pub standards_folder: &'a str,
    /// Whether the work item was rebased onto a changed one since its last reader read it.
    /// It is false for a plan.
    pub was_rebased_onto_changed_work_item: bool,
}

/// A check that a reader makes. It is no part of the definition of a stage, because
/// the call of `katai check prepare` names no stage.
pub struct CheckDefinition {
    /// The name in `--check`, in the names of the files and in the events. It has
    /// the form of a `Slug`.
    pub name: &'static str,
    pub target: CheckTarget,
    pub trigger: CheckTrigger,
    /// The name by which a coding agent knows the subagent.
    pub subagent: &'static str,
    /// The role, whose setting gives the model and the effort.
    pub role: SubagentRole,
    /// Returns the task without its header and without the part on the answer.
    pub task: fn(&CheckTaskContext) -> String,
}

impl CheckDefinition {
    /// Says whether the reader gets what changed since an earlier reading, and not the
    /// whole plan or the whole change.
    pub fn is_follow_up_read(&self) -> bool {
        matches!(self.trigger, CheckTrigger::WhenChangesUnread)
    }

    /// Says whether the reader holds the change against the plan. A copy of the plan is
    /// then saved with the task, by which a later call sees that the plan changed.
    pub fn compares_change_with_plan(&self) -> bool {
        // A check of a change with this trigger runs again when the plan changes, and only
        // for a comparison with the plan does that matter.
        self.target == CheckTarget::Change
            && matches!(self.trigger, CheckTrigger::AfterFindingsClosed { .. })
    }
}

/// The task of a follow-up read.
#[derive(Template)]
#[template(path = "shared/tasks/follow-up-read.md")]
struct FollowUpReadTemplate<'a> {
    /// What the reader reads, as "plan" or "change".
    subject: &'a str,
    work_item: &'a Slug,
    input: &'a str,
    worktree: &'a str,
    commit: &'a str,
    instruction_files: &'a [String],
    local_note: &'a str,
    standards_folder: &'a str,
}

/// What the task of a follow-up read adds after a rebase onto a changed work item.
#[derive(Template)]
#[template(path = "shared/tasks/follow-up-read-rebased.md")]
struct FollowUpReadRebasedTemplate;

/// Returns what a task says of `local_note`, the owner's note on the repository, which is
/// `None` where there is none.
pub fn format_local_note(local_note: Option<&Path>) -> String {
    local_note.map_or_else(
        || "there is none".to_owned(),
        |path| format!("`{}`", path.display()),
    )
}

/// Returns the task of a follow-up read with the values of `c`. `subject` says what is read,
/// "plan" or "change".
fn format_follow_up_read(subject: &str, c: &CheckTaskContext) -> String {
    let local_note = format_local_note(c.local_note);
    let task = render_text(&FollowUpReadTemplate {
        subject,
        work_item: c.work_item,
        input: &c.input.display().to_string(),
        worktree: &c.worktree.display().to_string(),
        commit: c.commit.as_str(),
        instruction_files: c.instruction_files,
        local_note: &local_note,
        standards_folder: c.standards_folder,
    });
    if c.was_rebased_onto_changed_work_item {
        format!("{task}\n\n{}", render_text(&FollowUpReadRebasedTemplate))
    } else {
        task
    }
}

/// The follow-up read of a change: the commits that no reader has read, and after a rebase
/// onto a changed work item all commits.
pub const FOLLOW_UP_READ: CheckDefinition = CheckDefinition {
    name: "follow-up-read",
    target: CheckTarget::Change,
    trigger: CheckTrigger::WhenChangesUnread,
    subagent: "katai-auditor",
    role: SubagentRole::Judge,
    task: |c| format_follow_up_read("change", c),
};

/// The follow-up read of a plan: what changed since its initial readers read it. It is a
/// check of its own, because a check has one target.
pub const PLAN_FOLLOW_UP_READ: CheckDefinition = CheckDefinition {
    name: "plan-follow-up-read",
    target: CheckTarget::Plan,
    trigger: CheckTrigger::WhenChangesUnread,
    subagent: "katai-auditor",
    role: SubagentRole::Judge,
    task: |c| format_follow_up_read("plan", c),
};

/// The checks that katai has. A follow-up read has to run only after an initial reader, so
/// neither of them runs by itself as long as no check here has the trigger `Once`.
pub const CHECKS: &[CheckDefinition] = &[FOLLOW_UP_READ, PLAN_FOLLOW_UP_READ];

/// The keys of the lines of a task's header, in their order.
const UNIT_KEY: &str = "Unit: ";
const WORK_ITEM_KEY: &str = "Work item: ";
const CHECK_KEY: &str = "Check: ";
const COMMIT_KEY: &str = "Commit: ";
const PREPARED_AT_KEY: &str = "Prepared at: ";
const BRANCH_POINT_KEY: &str = "Branch point: ";
const BRANCH_BELOW_KEY: &str = "Branch below: ";
const OTHER_WORK_ITEMS_KEY: &str = "Other work items: ";

/// What stands after a branch point that can be too old, because git had no record of the
/// earlier commits of one of the branches (`BranchPoint::is_guess`).
const GUESS_MARK: &str = " (a guess)";
/// What the line of the other work items says where there are none.
const NO_OTHER_WORK_ITEMS: &str = "none";
/// What the line says of a work item after its slug. After the first text stands the range of
/// its commits, as `git log` takes it: the commit before them, two dots and the last one.
const IN_BRANCH: &str = "in branch ";
const MERGED_INTO_UNIT_BASE: &str = "merged into the unit's base";
const NOT_IN_BRANCH: &str = "not in branch";

/// What a change lay on when the task of its reader was prepared. A later call compares
/// with it, because git can have lost it by then. A branch below can be rewritten or
/// removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackSnapshot {
    pub branch_point: BranchPoint,
    /// The branch that the work item lay on. The line `Base:` of the plan can name another
    /// one, after the order in which the work items are merged was changed and before the
    /// branches are rebased.
    pub branch_below: BranchName,
    pub other_work_items: Vec<OtherWorkItem>,
}

/// Returns what the header of a task says of `o`, as `page-cursor in branch
/// 9e01d4a..4cc2f10` with the full ids.
fn format_other_work_item(o: &OtherWorkItem) -> String {
    let inclusion = match &o.inclusion {
        WorkItemInclusion::InBranch { from, to } => {
            format!("{IN_BRANCH}{}..{}", from.as_str(), to.as_str())
        }
        WorkItemInclusion::MergedIntoUnitBase => MERGED_INTO_UNIT_BASE.to_owned(),
        WorkItemInclusion::NotInBranch => NOT_IN_BRANCH.to_owned(),
    };
    format!("{} {inclusion}", o.work_item)
}

/// Reads what `format_other_work_item` wrote.
fn parse_other_work_item(text: &str) -> Option<OtherWorkItem> {
    let (slug, inclusion) = text.split_once(' ')?;
    let inclusion = match inclusion {
        MERGED_INTO_UNIT_BASE => WorkItemInclusion::MergedIntoUnitBase,
        NOT_IN_BRANCH => WorkItemInclusion::NotInBranch,
        in_branch => {
            let (from, to) = in_branch.strip_prefix(IN_BRANCH)?.split_once("..")?;
            WorkItemInclusion::InBranch {
                from: from.to_owned().try_into().ok()?,
                to: to.to_owned().try_into().ok()?,
            }
        }
    };
    Some(OtherWorkItem {
        work_item: slug.to_owned().try_into().ok()?,
        inclusion,
    })
}

impl StackSnapshot {
    /// Returns the three lines of the snapshot as the header of a task holds them.
    fn to_text(&self) -> String {
        let guess_mark = if self.branch_point.is_guess {
            GUESS_MARK
        } else {
            ""
        };
        let others: Vec<String> = self
            .other_work_items
            .iter()
            .map(format_other_work_item)
            .collect();
        let others = if others.is_empty() {
            NO_OTHER_WORK_ITEMS.to_owned()
        } else {
            others.join(", ")
        };
        format!(
            "{BRANCH_POINT_KEY}{}{guess_mark}\n{BRANCH_BELOW_KEY}{}\n{OTHER_WORK_ITEMS_KEY}{others}",
            self.branch_point.commit.as_str(),
            self.branch_below.to_text()
        )
    }
}

/// Reads the snapshot from `lines`, which start at its first line.
fn parse_stack_snapshot<'a>(mut lines: impl Iterator<Item = &'a str>) -> Option<StackSnapshot> {
    let point = lines.next()?.strip_prefix(BRANCH_POINT_KEY)?;
    let commit = point.strip_suffix(GUESS_MARK);
    let branch_point = BranchPoint {
        is_guess: commit.is_some(),
        commit: commit.unwrap_or(point).to_owned().try_into().ok()?,
    };
    let branch_below = BranchName::parse(lines.next()?.strip_prefix(BRANCH_BELOW_KEY)?)?;
    let others = lines.next()?.strip_prefix(OTHER_WORK_ITEMS_KEY)?;
    let other_work_items = if others == NO_OTHER_WORK_ITEMS {
        Vec::new()
    } else {
        others
            .split(", ")
            .map(parse_other_work_item)
            .collect::<Option<_>>()?
    };
    Some(StackSnapshot {
        branch_point,
        branch_below,
        other_work_items,
    })
}

/// The lines at the top of a task file. `katai check submit-answer` knows by them what
/// the answer belongs to, and a later `katai check prepare` what the reader was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckTaskHeader {
    pub work_unit_number: u32,
    pub work_item: Slug,
    pub check: Slug,
    /// What the reader reads: the head of the branch, or for a plan the commit of
    /// the unit's base branch.
    pub commit: CommitId,
    /// When katai wrote the task. It gives the age of a task without an answer, and the
    /// order of two tasks. The time of the file does not count, because a copy of the
    /// folder changes it.
    pub prepared_at: Timestamp,
    /// What the change lay on, or `None` for a plan, which lies on nothing.
    pub stack_snapshot: Option<StackSnapshot>,
}

impl CheckTaskHeader {
    /// Returns the header as the task file holds it.
    fn to_text(&self) -> String {
        let lines = format!(
            "{UNIT_KEY}{}\n{WORK_ITEM_KEY}{}\n{CHECK_KEY}{}\n{COMMIT_KEY}{}\n{PREPARED_AT_KEY}{}",
            self.work_unit_number,
            self.work_item,
            self.check,
            self.commit.as_str(),
            self.prepared_at
        );
        match &self.stack_snapshot {
            Some(snapshot) => format!("{lines}\n{}", snapshot.to_text()),
            None => lines,
        }
    }
}

/// Reads the header of a task file, or `None` where a line is missing or wrong.
pub fn parse_check_task_header(text: &str) -> Option<CheckTaskHeader> {
    // Only katai writes a task, so nobody needs to know which line is wrong.
    let mut lines = text.lines();
    let mut next_value = |key: &str| Some(lines.next()?.strip_prefix(key)?.to_owned());
    let mut header = CheckTaskHeader {
        work_unit_number: next_value(UNIT_KEY)?.parse().ok()?,
        work_item: next_value(WORK_ITEM_KEY)?.try_into().ok()?,
        check: next_value(CHECK_KEY)?.try_into().ok()?,
        commit: next_value(COMMIT_KEY)?.try_into().ok()?,
        prepared_at: next_value(PREPARED_AT_KEY)?.parse().ok()?,
        stack_snapshot: None,
    };
    // An empty line ends the header, so the one of a plan has no more lines here. The name
    // of the check says what was read, so a header of a change that lost its last three lines
    // is not taken for one of a plan.
    let mut rest = lines.take_while(|line| !line.is_empty()).peekable();
    if rest.peek().is_some() {
        header.stack_snapshot = Some(parse_stack_snapshot(rest)?);
    }
    Some(header)
}

/// The end of the name of every task file.
const TASK_SUFFIX: &str = "-task.md";
/// The end of the name of an input in Markdown: the copy of a plan that a check of the plan
/// reads, or what a follow-up read gets.
const TEXT_INPUT_SUFFIX: &str = "-input.md";
/// The end of the name of the copy of a plan that a check of a change saves.
const SAVED_PLAN_SUFFIX: &str = "-input-plan.md";

/// The files of one task of a check, which have one stem:
/// `page-cursor-code-audit-task.md`, `page-cursor-code-audit-input.diff` and
/// `page-cursor-code-audit.md`. The input ends in `.md` where it is a plan or what a
/// follow-up read gets. From the second task of the check on, the stem ends in `-2`, `-3`
/// and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckTaskPaths {
    /// What the reader is told to do.
    pub task: PathBuf,
    /// The text that the reader reads first: a copy of the plan, the diff, or what changed
    /// since an earlier reading.
    pub input: PathBuf,
    /// The copy of the plan, as `page-cursor-reconcile-input-plan.md`. It is written only
    /// for a check that `compares_change_with_plan`.
    pub plan: PathBuf,
    /// Where the answer goes. The file is not there before the first answer, and a
    /// second answer to the task is added below the first one.
    pub answer: PathBuf,
}

/// Returns the files of the next task of `d` for `work_item` in the folder
/// `checks`. The caller holds the lock of the work item, so that no other call for
/// that work item gets the same ones.
pub fn next_check_task_paths(
    checks: &Path,
    work_item: &Slug,
    d: &CheckDefinition,
) -> Result<CheckTaskPaths, FileError> {
    let mut names = Vec::new();
    collect_file_paths(checks, "", &mut names)?;
    let input_suffix = match d.target {
        CheckTarget::Change if !d.is_follow_up_read() => "-input.diff",
        CheckTarget::Change | CheckTarget::Plan => TEXT_INPUT_SUFFIX,
    };
    let first_stem = format!("{work_item}-{}", d.name);
    let later_stems = (2_u32..).map(|n| format!("{first_stem}-{n}"));
    let [task, input, plan, answer] = iter::once(first_stem.clone())
        .chain(later_stems)
        .map(|stem| {
            [
                format!("{stem}{TASK_SUFFIX}"),
                format!("{stem}{input_suffix}"),
                format!("{stem}{SAVED_PLAN_SUFFIX}"),
                format!("{stem}.md"),
            ]
        })
        // Any of the four files makes a stem taken, because a call that broke
        // off can leave the input alone.
        .find(|files| !files.iter().any(|f| names.contains(f)))
        .expect("a folder holds fewer files than there are numbers");
    Ok(CheckTaskPaths {
        task: checks.join(task),
        input: checks.join(input),
        plan: checks.join(plan),
        answer: checks.join(answer),
    })
}

/// The form of an answer.
#[derive(Template)]
#[template(path = "shared/tasks/answer-form.md")]
struct AnswerFormTemplate {
    no_findings: &'static str,
    notes_heading: &'static str,
}

/// Returns the text that tells a reader which form its answer has. The task has it,
/// and so does the refusal of an answer of another form.
pub fn format_answer_form() -> String {
    render_text(&AnswerFormTemplate {
        no_findings: NO_FINDINGS_LINE,
        notes_heading: NOTES_HEADING,
    })
}

/// The last part of each task, which says how the reader hands in its answer.
#[derive(Template)]
#[template(path = "shared/tasks/answer.md")]
struct AnswerTemplate<'a> {
    form: &'a str,
    command: &'a str,
    no_findings: &'static str,
}

/// Returns the shell command that takes the answer to the task file `task`, as
/// `katai check submit-answer --work-unit 41 /data/page-cursor-code-audit-task.md`.
fn format_submit_answer_command(work_unit_number: u32, task: &Path) -> String {
    let path = task.display().to_string();
    let quoted = shlex::try_quote(&path).expect("the path of a file holds no NUL byte");
    format!("katai check submit-answer --{WORK_UNIT_OPTION} {work_unit_number} {quoted}")
}

/// Returns the whole text of a task of `d`: the header, the text of the check,
/// and the part on the answer with the full command for the task file `task`.
pub fn compose_check_task(
    header: &CheckTaskHeader,
    d: &CheckDefinition,
    c: &CheckTaskContext,
    task: &Path,
) -> String {
    join_parts([
        header.to_text(),
        (d.task)(c),
        render_text(&AnswerTemplate {
            form: &format_answer_form(),
            command: &format_submit_answer_command(header.work_unit_number, task),
            no_findings: NO_FINDINGS_LINE,
        }),
    ])
}

/// Writes the text `input`, the plan `plan` where the check saves it, and the text
/// `task` to the paths of `f`, and makes their folder where it is missing.
pub fn write_check_task(
    f: &CheckTaskPaths,
    input: &str,
    plan: Option<&str>,
    task: &str,
) -> Result<(), FileError> {
    make_folder(parent_folder(&f.task))?;
    // The task comes last. A task without its input would send a reader to a file
    // that is not there, and an input without a task is never read.
    write_atomic(&f.input, input.as_bytes())?;
    if let Some(plan) = plan {
        write_atomic(&f.plan, plan.as_bytes())?;
    }
    write_atomic(&f.task, task.as_bytes())
}

/// Returns the path of another file of the task whose task file is `task`. Its name is that
/// of the task file with `suffix` in the place of `-task.md`. Returns `None` where the name
/// of `task` is not that of a task.
fn sibling_path_of_task(task: &Path, suffix: &str) -> Option<PathBuf> {
    let stem = task.file_name()?.to_str()?.strip_suffix(TASK_SUFFIX)?;
    Some(task.with_file_name(format!("{stem}{suffix}")))
}

/// Returns the answer file of the task file `task`, or `None` where its name is
/// not that of a task.
fn answer_path_of_task(task: &Path) -> Option<PathBuf> {
    sibling_path_of_task(task, ".md")
}

/// A task of a check, read back from `checks/`.
#[derive(Clone)]
pub struct CheckTask {
    pub header: CheckTaskHeader,
    pub path: PathBuf,
    /// `None` where no answer came yet.
    pub answer: Option<CheckAnswerFile>,
}

impl CheckTask {
    /// Returns the path of the answer file, which is there once an answer came.
    pub fn answer_path(&self) -> PathBuf {
        answer_path_of_task(&self.path).expect("the path of a task has a task's name")
    }

    /// Returns the path of the copy of the plan that was saved with this task of the
    /// check `d`, or `None` where the check saves none.
    pub fn saved_plan_path(&self, d: &CheckDefinition) -> Option<PathBuf> {
        if d.target == CheckTarget::Plan && !d.is_follow_up_read() {
            // Its reader reads the whole plan, so the input is the copy. The input of a check
            // of a change is a diff, and the copy is a file of its own.
            sibling_path_of_task(&self.path, TEXT_INPUT_SUFFIX)
        } else if d.compares_change_with_plan() {
            sibling_path_of_task(&self.path, SAVED_PLAN_SUFFIX)
        } else {
            None
        }
    }
}

/// Returns the text of a plan without the line `Base:` of its header, for a comparison
/// of two plans.
pub fn strip_base_line(text: &str) -> String {
    let mut is_in_header = true;
    text.split_inclusive('\n')
        .filter(|line| {
            // The header stands above the first heading of the plan.
            is_in_header &= !line.starts_with('#');
            // The line names the branch that the pull request is merged into. It does not
            // say what is built, so a plan with another line counts as the same (ADR-18).
            let key = line.split_once(':').map(|(key, _)| key);
            !(is_in_header && key == Some(PlanHeaderField::Base.word()))
        })
        .collect()
}

/// Reads the task file `path` with its answer, or returns `None` where it is no
/// task.
pub fn read_check_task(path: PathBuf) -> Result<Option<CheckTask>, FileError> {
    let Some(answer_path) = answer_path_of_task(&path) else {
        return Ok(None);
    };
    // The path can come from the command line of a reader, which can name a file that
    // is not there. Such a path is as little a task as a file without a header.
    let task = read_file(&path)?.unwrap_or_default();
    let Some(header) = parse_check_task_header(&String::from_utf8_lossy(&task)) else {
        return Ok(None);
    };
    let answer =
        read_file(&answer_path)?.map(|bytes| parse_answer_file(&String::from_utf8_lossy(&bytes)));
    Ok(Some(CheckTask {
        header,
        path,
        answer,
    }))
}

/// Reads the tasks of `work_item` from the folder `checks`. They are sorted by their
/// paths as text, only so that each call lists them in the same order. A file whose
/// header does not read is passed over.
pub fn read_check_tasks(checks: &Path, work_item: &Slug) -> Result<Vec<CheckTask>, FileError> {
    let mut names = Vec::new();
    collect_file_paths(checks, "", &mut names)?;
    names.sort();
    let mut tasks = Vec::new();
    // A task lies directly in the folder.
    for name in names.iter().filter(|n| !n.contains('/')) {
        // The slug in the header decides, because the name of a file does not
        // show where the slug ends: `a-b-c-task.md` can be a task of `a` or of
        // `a-b`.
        tasks.extend(
            read_check_task(checks.join(name))?.filter(|t| t.header.work_item == *work_item),
        );
    }
    Ok(tasks)
}

/// Counts the findings of `tasks`.
pub fn count_findings(tasks: &[CheckTask]) -> CheckFindingCounts {
    let findings = tasks
        .iter()
        .filter_map(|t| t.answer.as_ref())
        .flat_map(|a| &a.findings);
    let (open, closed) = findings.fold((0, 0), |(open, closed), f| match f.status {
        // The work is not done before the owner's answer is applied, so a finding
        // that waits for them counts as open here (ADR-18).
        FindingStatus::Open | FindingStatus::AwaitingOwner => (open + 1, closed),
        FindingStatus::Closed { .. } => (open, closed + 1),
    });
    CheckFindingCounts::from_open_and_closed(open, closed)
}

/// Returns the lines that name what is open in `tasks`: the count, each answer file
/// with the numbers of its open findings, and each line below `## Closed` that was to
/// close a finding and closes none.
pub fn format_open_findings(tasks: &[CheckTask]) -> Vec<String> {
    let counts = count_findings(tasks);
    // The line stands also where nothing is open, because silence would look like a
    // check that nobody made.
    let mut lines = vec![if counts.open() == 0 {
        "Open findings: none.".to_owned()
    } else {
        format!("Open findings: {} of {}.", counts.open(), counts.total())
    }];
    // These lines are sentences and no list entries. They stand below the whole list, so
    // that they do not cut it in two.
    let mut unknown = Vec::new();
    for t in tasks {
        let Some(answer) = &t.answer else { continue };
        let path = t.answer_path();
        let path = path.display();
        let open: Vec<String> = answer
            .findings
            .iter()
            .filter(|f| !matches!(f.status, FindingStatus::Closed { .. }))
            .map(|f| f.number.to_string())
            .collect();
        if !open.is_empty() {
            lines.push(format!("- `{path}`: {}", open.join(", ")));
        }
        unknown.extend(answer.unknown_closing_lines.iter().map(|u| {
            let text = escape_control_characters(&u.text);
            format!(
                "`{path}:{}` closes nothing, because katai does not know its form or one of its numbers: {text}",
                u.line
            )
        }));
    }
    lines.extend(unknown);
    lines
}

/// Returns each folder above the file `path`, as `a/` and `a/b/` for
/// `a/b/c.rs`. For a folder that ends in `/` it returns that folder too.
fn folders_in(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(i, _)| &path[..=i])
}

/// Returns the files among `tracked` that tell an agent how to work on `touched`. An
/// entry of `touched` is the path of a file, or that of a folder with a `/` at its end.
/// The files of the root come first, and then those of each folder on the way down.
pub fn find_instruction_files(tracked: &[String], touched: &[String]) -> Vec<String> {
    let tracked: BTreeSet<&str> = tracked.iter().map(String::as_str).collect();
    // A folder sorts before the folders below it, because its path is the start
    // of theirs.
    let folders: BTreeSet<&str> = touched.iter().flat_map(|p| folders_in(p)).collect();
    // Coding agents differ in which of the two names they read.
    let of_root = ["AGENTS.md", "CLAUDE.md"].map(str::to_owned);
    // The root's README is left out, because it is for the users of the
    // repository and not for who changes it.
    let of_folders = folders.into_iter().flat_map(|folder| {
        ["AGENTS.md", "CLAUDE.md", "README.md"].map(|name| format!("{folder}{name}"))
    });
    of_root
        .into_iter()
        .chain(of_folders)
        .filter(|path| tracked.contains(path.as_str()))
        .collect()
}

/// Returns the files of `tracked` whose path stands in the plan `text`, and the
/// folders of `tracked` whose path stands there with a `/` after it, each with
/// that `/`.
pub fn find_paths_named_in(text: &str, tracked: &[String]) -> Vec<String> {
    let files = tracked.iter().map(String::as_str);
    let folders = tracked.iter().flat_map(|p| folders_in(p));
    let paths: BTreeSet<&str> = files.chain(folders).collect();
    // `a/b.rs` is named neither by `c/a/b.rs` nor by `c-a/b.rs`, so a path counts
    // only where no longer path can end with it. A longer path may start with it, as
    // `a/b.rs.bak`, because that one lies in the same folder, and only the folders
    // decide which instruction files a reader gets.
    let is_path_start = |i: usize| {
        !text[..i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '/' | '.' | '-' | '_'))
    };
    paths
        .into_iter()
        .filter(|path| text.match_indices(path).any(|(i, _)| is_path_start(i)))
        .map(str::to_owned)
        .collect()
}
