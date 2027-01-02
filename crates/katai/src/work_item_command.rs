//! What the commands `katai work-item list` and `katai work-item start` do between the
//! command line and their output. The module `push` has the third one, `katai work-item push`,
//! which uses several functions of this file.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use askama::Template;
use jiff::Timestamp;

use crate::branch_points::{
    WorkItemStack, find_branch_point, find_branch_reference, find_branch_tip,
};
use crate::checks::{
    CheckDefinition, find_instruction_files, find_paths_named_in, format_local_note,
};
use crate::code_host::PullRequestReadError;
use crate::command_context::{
    CommandContext, CommandInput, check_session_holds_unit, load_command_context,
    read_work_item_stack, read_work_items_and_plans, report_activity,
};
use crate::commit_id::CommitId;
use crate::event::{WorkItem, WorkItemActivity, WorkItemStatus, is_plan_approved};
use crate::files::{
    WorkUnitKey, acquire_lock, artifacts_folder, canonical_or_given, local_note_path, plan_path,
    repository_folder_name, worktrees_folder,
};
use crate::git_queries::{
    Worktree, compose_fetch_arguments, find_commit, find_local_branch_commit,
    find_origin_branch_commit, is_ancestor, list_files_at_commit, list_worktrees,
    local_branch_reference, origin_branch_reference, select_worktree_of_branch, shorten_reference,
};
use crate::merge_order::{MergeOrder, compute_merge_order, find_unknown_needs};
use crate::plan_header::{PlanHeader, PlanReadError, read_plan_text};
use crate::programs::{Gh, Git, GitQueryError, ProgramExecutionError, escape_control_characters};
use crate::pull_request_lookup::{CiSettings, find_gh_and_read_pull_request};
use crate::repository_state::{BranchName, PullRequest};
use crate::slug::Slug;
use crate::stage_calls::UnknownWorkItem;
use crate::steps::render_text;
use crate::word_enum::WordEnum as _;
use crate::work_item_report::{
    BranchStatus, WorkItemReport, WorkItemReportError, WorkItemReportInput, format_git_command,
    format_work_item_report, read_work_item_report,
};

pub mod push;
#[cfg(test)]
mod tests;

/// Returns the stack of the unit as `read_work_item_stack` does, and the merge order of its
/// work items.
fn read_stack_and_merge_order(
    cx: &CommandContext,
    work_items: Vec<WorkItem>,
    plan_headers: BTreeMap<Slug, PlanHeader>,
    pull_requests: &BTreeMap<Slug, PullRequest>,
) -> Result<(WorkItemStack, MergeOrder), Box<dyn Error>> {
    let s = read_work_item_stack(cx, work_items, plan_headers, pull_requests)?;
    let merge_order = compute_merge_order(
        &s.work_items,
        &s.plan_headers,
        &s.merged_into_unit_base,
        &s.unit_base_branch.name,
    );
    Ok((s, merge_order))
}

/// Reads what the reports on all work items of the unit `work_unit_number` need.
/// `data_folder` is the folder in which katai keeps its files, and `definitions` are the
/// checks that it has. `read_pull_request` gets a branch and the time at which the unit
/// started, and reads the pull request of the branch that was opened since. A test passes a
/// function of its own. Fails where the server cannot give the work items, where a plan cannot
/// be read, and where the unit has no base branch.
fn read_report_input(
    cx: &CommandContext,
    data_folder: &Path,
    definitions: &'static [CheckDefinition],
    work_unit_number: u32,
    read_pull_request: impl Fn(
        &BranchName,
        Timestamp,
    ) -> Result<Option<PullRequest>, PullRequestReadError>,
) -> Result<WorkItemReportInput, Box<dyn Error>> {
    // We read what the unit has in common, each thing once.
    //
    // 1. We ask the server for the work items, because only the log has their statuses and
    //    their reviews. The plans lie on this machine, so we read them from the disk.
    // 2. We read the pull request of each work item from the host. Where that fails we keep
    //    the reason for its entry, because everything else can be said without the host.
    // 3. We find what is merged into the unit's base, and compute the merge order. This comes
    //    after the pull requests, because they say what is merged before the status does.

    // 1. read the work items and the plans
    let main_worktree = &cx.repository.main_worktree;
    let (unit, plan_headers) = read_work_items_and_plans(cx, work_unit_number)?;

    // 2. read the pull requests
    let (mut pull_requests, mut unreadable_pull_requests) = (BTreeMap::new(), BTreeMap::new());
    for (slug, header) in &plan_headers {
        match read_pull_request(&header.branch, unit.work_unit_started_at) {
            Ok(Some(p)) => {
                pull_requests.insert(slug.clone(), p);
            }
            Ok(None) => {}
            Err(e) => {
                unreadable_pull_requests.insert(slug.clone(), e);
            }
        }
    }

    // 3. find what is merged, and the order
    let (stack, merge_order) =
        read_stack_and_merge_order(cx, unit.work_items, plan_headers, &pull_requests)?;
    let key = WorkUnitKey {
        repository_folder_name: repository_folder_name(main_worktree),
        number: work_unit_number,
    };
    Ok(WorkItemReportInput {
        main_worktree: main_worktree.as_path().to_path_buf(),
        stack,
        merge_order,
        pull_requests,
        unreadable_pull_requests,
        reviews: unit.reviews,
        ci: CiSettings::from_settings(&cx.settings),
        worktrees: list_worktrees(&cx.git, main_worktree.as_path())?,
        worktrees_folder: canonical_or_given(&worktrees_folder(data_folder, &key)),
        work_unit_folder: unit.work_unit_folder,
        definitions,
    })
}

/// Does what `read_report_input` does, and reads the pull requests from the host of the
/// repository.
fn read_report_input_from_host(
    cx: &CommandContext,
    data_folder: &Path,
    definitions: &'static [CheckDefinition],
    work_unit_number: u32,
) -> Result<WorkItemReportInput, Box<dyn Error>> {
    let read_pull_request = |branch: &BranchName, started_at| {
        find_gh_and_read_pull_request(
            Gh::find,
            cx.repository.main_worktree.as_path(),
            cx.repository.remote_repository.as_ref(),
            branch,
            started_at,
        )
    };
    read_report_input(
        cx,
        data_folder,
        definitions,
        work_unit_number,
        read_pull_request,
    )
}

/// Selects the worktrees of work items that left the unit. Only the names of their folders
/// tell them apart, because no event and no plan names these work items any more.
fn select_worktrees_without_work_item(i: &WorkItemReportInput) -> Vec<&Worktree> {
    let is_left = |t: &&Worktree| {
        let name = t.path.file_name().unwrap_or_default().to_string_lossy();
        t.path.parent() == Some(&i.worktrees_folder)
            // A reader worktree has an `@` in its name. `katai check prepare` removes it.
            && !name.contains('@')
            && i.stack.work_items.iter().all(|w| w.slug.as_str() != name)
            // A session can build a work item in the worktree of an earlier one (ADR-41).
            && i.stack
                .plan_headers
                .values()
                .all(|h| t.branch.as_ref() != Some(&h.branch))
    };
    i.worktrees.iter().filter(is_left).collect()
}

/// Returns what the list says of `t`, a worktree of a work item that left the unit.
fn format_worktree_without_work_item(main_worktree: &Path, t: &Worktree) -> Vec<String> {
    let path = t.path.display().to_string();
    // git deletes a branch only after the worktree that has it checked out is gone.
    let remove = format_git_command(main_worktree, &["worktree", "remove", &path]);
    let delete = t
        .branch
        .as_ref()
        .map(|b| format_git_command(main_worktree, &["branch", "-D", &b.to_string()]));
    let end = if delete.is_some() {
        ", and then its branch with the commits on it"
    } else {
        ""
    };
    let first = format!("The work item of the worktree {path} left the unit. To remove it{end}:");
    [first, remove]
        .into_iter()
        .chain(delete)
        .map(|line| escape_control_characters(&line))
        .collect()
}

/// Reads where each work item of `input` stands and returns the list, in merge order. Below it
/// stand the worktrees of work items that left the unit. `now` is the present time. Fails where
/// git or a file of one work item cannot be read.
fn read_and_format_list(
    git: &Git,
    input: &WorkItemReportInput,
    now: Timestamp,
) -> Result<String, WorkItemReportError> {
    let reports = input
        .stack
        .work_items
        .iter()
        .map(|w| Ok((&w.slug, read_work_item_report(git, input, w)?)))
        .collect::<Result<BTreeMap<&Slug, WorkItemReport>, WorkItemReportError>>()?;

    // katai cannot see an agent, so whoever reads the list has to know that it says nothing
    // of one.
    let first = "Merge order, first to last. An agent at work does not show here.".to_owned();
    let errors = input.merge_order.errors.iter().map(|e| {
        let text = escape_control_characters(&e.to_string());
        format!("The plans have to be mended: {text}.")
    });
    let entries = input.merge_order.work_items.iter().flat_map(|slug| {
        let report = &reports[slug];
        let needs = report.planned.iter().flat_map(|p| &p.needs);
        // A need that is no work item of the unit has no report, and is one of the errors.
        let needed: Vec<&WorkItemReport> = needs.filter_map(|need| reports.get(need)).collect();
        // An empty line stands before each entry.
        std::iter::once(String::new()).chain(format_work_item_report(input, report, &needed, now))
    });
    let left = select_worktrees_without_work_item(input);
    let left = left.into_iter().flat_map(|t| {
        let lines = format_worktree_without_work_item(&input.main_worktree, t);
        std::iter::once(String::new()).chain(lines)
    });
    Ok(std::iter::once(first)
        .chain(errors)
        .chain(entries)
        .chain(left)
        .map(|line| line + "\n")
        .collect())
}

/// Runs `katai work-item list` and returns what it prints: where each work item of the unit
/// `work_unit_number` stands. It gives facts and no advice, because the session plans the
/// work (ADR-41). It changes nothing and writes no event, so a session that does not hold the
/// unit can run it. `definitions` are the checks that katai has, and `now` is the present
/// time. Fails as `read_report_input` and `read_and_format_list` do.
pub fn list_work_items(
    i: &CommandInput,
    definitions: &'static [CheckDefinition],
    work_unit_number: u32,
    now: Timestamp,
) -> Result<String, Box<dyn Error>> {
    let cx = load_command_context(i)?;
    let data_folder = i.paths.data_folder();
    let input = read_report_input_from_host(&cx, data_folder, definitions, work_unit_number)?;
    Ok(read_and_format_list(&cx.git, &input, now)?)
}

/// Returns the work item `slug` of the unit `work_unit_number` with the header of its plan.
/// Fails where the unit has no such work item, and where that one has no plan.
fn find_work_item_and_plan(
    i: &WorkItemReportInput,
    work_unit_number: u32,
    slug: &Slug,
) -> Result<(WorkItem, PlanHeader), Box<dyn Error>> {
    let w = i.stack.work_items.iter().find(|w| w.slug == *slug);
    let w = w.ok_or_else(|| UnknownWorkItem {
        work_unit_number,
        work_item: slug.clone(),
    })?;
    let header = i.stack.plan_headers.get(slug);
    let header = header.ok_or_else(|| PlanReadError::MissingFile {
        file: plan_path(&i.work_unit_folder, slug.as_str()),
    })?;
    Ok((w.clone(), header.clone()))
}

/// The plan of `work_item` is not approved. `status` is `None` where nobody has given the
/// work item one yet.
#[derive(Debug, PartialEq, Eq)]
pub struct PlanNotApproved {
    pub work_item: Slug,
    pub status: Option<WorkItemStatus>,
}

impl fmt::Display for PlanNotApproved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = self.status.map_or_else(
            || "it has no status yet".to_owned(),
            |s| format!("its status is `{}`", s.word()),
        );
        write!(
            f,
            "the plan of `{}` is not approved: {status}",
            self.work_item
        )
    }
}

/// Fails where the plan of `w` is not approved.
fn check_plan_approved(w: &WorkItem) -> Result<(), PlanNotApproved> {
    if is_plan_approved(w.status) {
        return Ok(());
    }
    Err(PlanNotApproved {
        work_item: w.slug.clone(),
        status: w.status,
    })
}

/// Why `katai work-item start` makes nothing. The fields of a case are what its message names.
#[derive(Debug, PartialEq, Eq)]
pub enum StartWorkItemRefusal {
    PlanNotApproved(PlanNotApproved),
    /// The line `Needs:` of the plan names `need`, which is no work item of the unit.
    UnknownNeed {
        work_item: Slug,
        need: Slug,
    },
    /// The new branch would start from the branch of `work_item`, and that branch does not
    /// exist. `work_item` is the one that the new work item needs, or the one whose branch
    /// `--from-branch` names. `branch` is `None` where `work_item` has no plan, which would
    /// name its branch.
    MissingStartPoint {
        work_item: Slug,
        branch: Option<BranchName>,
    },
    /// `--from-branch` names `branch`, which is neither the unit's base nor the branch of
    /// another work item of the unit.
    StartPointOutsideUnit {
        branch: BranchName,
    },
    /// The branch is checked out at `path`, which is no worktree of the unit.
    CheckedOutElsewhere {
        branch: BranchName,
        path: PathBuf,
    },
    /// The worktree of the work item has `found` checked out, or no branch where that is
    /// `None`.
    FolderHoldsAnotherBranch {
        folder: PathBuf,
        found: Option<BranchName>,
    },
    /// At the path of the worktree lies something else.
    NotAWorktree {
        folder: PathBuf,
    },
    /// git does not take the name in the line `Branch:` of the plan. `reason` is what it said.
    InvalidBranchName {
        reason: String,
    },
}

impl fmt::Display for StartWorkItemRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::PlanNotApproved(e) => e.to_string(),
            Self::UnknownNeed { work_item, need } => format!(
                "the plan of `{work_item}` needs `{need}`, which is no work item of the unit"
            ),
            Self::MissingStartPoint {
                work_item,
                branch: Some(branch),
            } => format!(
                "the new branch would start from `{branch}`, and `{work_item}` has not made that branch yet. Start `{work_item}` first, or name another branch with `--from-branch`"
            ),
            Self::MissingStartPoint {
                work_item,
                branch: None,
            } => format!(
                "the new branch would start from the branch of `{work_item}`, which has no plan yet. Name another branch with `--from-branch`"
            ),
            Self::StartPointOutsideUnit { branch } => format!(
                "no work item can start from `{branch}`, which is neither the base branch of the unit nor the branch of another of its work items"
            ),
            Self::CheckedOutElsewhere { branch, path } => format!(
                "the branch `{branch}` is checked out in {}, which is no worktree of the unit",
                path.display()
            ),
            Self::FolderHoldsAnotherBranch { folder, found } => {
                let found = found
                    .as_ref()
                    .map_or_else(|| "no branch".to_owned(), |b| format!("the branch `{b}`"));
                format!(
                    "the worktree of the work item, {}, has {found} checked out",
                    folder.display()
                )
            }
            Self::NotAWorktree { folder } => format!(
                "{} is there and is no worktree, and katai makes none in its place",
                folder.display()
            ),
            Self::InvalidBranchName { reason } => {
                format!("git refuses the name of the branch: {reason}")
            }
        };
        f.write_str(&escape_control_characters(&text))
    }
}

/// Returns why the work item `w` with the plan `h` must not start, or `None` where it may.
/// git has accepted the name of its branch. `folder_exists` says whether something lies at the
/// path of its worktree.
fn find_start_refusal(
    i: &WorkItemReportInput,
    w: &WorkItem,
    h: &PlanHeader,
    folder_exists: bool,
) -> Option<StartWorkItemRefusal> {
    if let Err(e) = check_plan_approved(w) {
        return Some(StartWorkItemRefusal::PlanNotApproved(e));
    }
    if let Some(need) = find_unknown_needs(h, &i.stack.work_items)
        .into_iter()
        .next()
    {
        return Some(StartWorkItemRefusal::UnknownNeed {
            work_item: w.slug.clone(),
            need,
        });
    }
    if let Some(t) = select_worktree_of_branch(&i.worktrees, &h.branch) {
        // The worktree of another work item of the unit is no refusal. The session can switch
        // the one of a finished work item to the next branch and keep its build folder.
        let is_of_unit = t.path.parent() == Some(&i.worktrees_folder);
        return (!is_of_unit).then(|| StartWorkItemRefusal::CheckedOutElsewhere {
            branch: h.branch.clone(),
            path: t.path.clone(),
        });
    }
    let folder = i.worktrees_folder.join(w.slug.as_str());
    if let Some(t) = i.worktrees.iter().find(|t| t.path == folder) {
        let found = t.branch.clone();
        return Some(StartWorkItemRefusal::FolderHoldsAnotherBranch { folder, found });
    }
    folder_exists.then_some(StartWorkItemRefusal::NotAWorktree { folder })
}

/// Where a new branch starts.
enum StartPoint {
    /// At the unit's base branch, which the command fetches first.
    UnitBase,
    /// At the branch of another work item, which git knows by this full name.
    WorkItemBranch { reference: String },
}

/// Chooses where the new branch of the work item `slug` with the plan `h` starts.
/// `from_branch` is the branch that the caller names. `references` has the full name of the
/// branch of each work item whose branch exists.
fn choose_start_point(
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
    from_branch: Option<&BranchName>,
    references: &BTreeMap<Slug, String>,
) -> Result<StartPoint, StartWorkItemRefusal> {
    let s = &i.stack;
    let lower = match from_branch {
        Some(branch) if *branch == s.unit_base_branch.name => None,
        Some(branch) => {
            let mut others = s.plan_headers.iter().filter(|(other, _)| *other != slug);
            let named = others.find(|(_, h)| h.branch == *branch);
            let (named, _) = named.ok_or_else(|| StartWorkItemRefusal::StartPointOutsideUnit {
                branch: branch.clone(),
            })?;
            Some(named)
        }
        // The last need in merge order lies on the others, unless nobody has put them on each
        // other yet. The task then names those whose commits the branch lacks. The code of a
        // need that is merged is on the unit's base, also while its branch is still there.
        None => i
            .merge_order
            .work_items
            .iter()
            .rev()
            .find(|other| h.needs.contains(other) && !s.merged_into_unit_base.contains(*other)),
    };
    let Some(lower) = lower else {
        return Ok(StartPoint::UnitBase);
    };
    match references.get(lower) {
        Some(reference) => Ok(StartPoint::WorkItemBranch {
            reference: reference.clone(),
        }),
        None => Err(StartWorkItemRefusal::MissingStartPoint {
            work_item: lower.clone(),
            branch: s.plan_headers.get(lower).map(|h| h.branch.clone()),
        }),
    }
}

/// Why a branch of `origin` was not fetched.
#[derive(Debug)]
pub enum BranchFetchError {
    /// `git fetch` failed for `branch`.
    Fetch {
        branch: BranchName,
        source: Box<ProgramExecutionError>,
    },
    /// git gave no answer to a question about the repository.
    Query(GitQueryError),
}

impl fmt::Display for BranchFetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fetch { branch, source } => {
                write!(f, "git did not fetch `{branch}`: {}", source.reason())
            }
            Self::Query(e) => e.fmt(f),
        }
    }
}

impl Error for BranchFetchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Fetch { source, .. } => Some(&**source),
            Self::Query(e) => Some(e),
        }
    }
}

/// The exit status by which `git ls-remote --exit-code` says that the remote has no such branch.
const NO_SUCH_REMOTE_BRANCH: i32 = 2;

/// The last sentence of each line that is printed before a wait for git.
const OWNER_KEY_TEXT: &str = "It may need the owner's key, such as the touch of a security key.";

/// Fetches `branch` from `origin`, and returns whether `origin` has it. Where the repository
/// has no `origin`, or `origin` no such branch, there is nothing to fetch. git can then still
/// have the commit of an earlier fetch. Before git starts, `report_wait` gets a line which says
/// that git fetches and may need the owner's key.
fn fetch_branch(
    git: &Git,
    main_worktree: &Path,
    branch: &BranchName,
    report_wait: impl Fn(&str),
) -> Result<bool, BranchFetchError> {
    let remotes = git
        .read_text(main_worktree, &["remote"])
        .map_err(BranchFetchError::Query)?;
    if !remotes.lines().any(|name| name == "origin") {
        return Ok(false);
    }
    let find_commit_of_origin =
        || find_origin_branch_commit(git, main_worktree, branch).map_err(BranchFetchError::Query);
    let before = find_commit_of_origin()?;
    report_wait(&format!(
        "git fetches `{branch}` from `origin`. {OWNER_KEY_TEXT}"
    ));
    let arguments = compose_fetch_arguments(branch);
    let Err(source) = git.run(main_worktree, &arguments.each_ref().map(String::as_str)) else {
        return Ok(true);
    };
    // Of two fetches at the same moment git lets one move the branch, and the other one fails.
    // Work items that are started side by side do this whenever somebody pushed to the base.
    if find_commit_of_origin()? != before {
        return Ok(true);
    }
    // git gives the same exit status for a branch that is missing and for a remote that does
    // not answer. Only this command tells the two apart. On the remote the branch has the full
    // name that a local one has here. Whatever else this command says, the failed fetch is
    // what the caller has to hear of.
    let ask = [
        "ls-remote",
        "--exit-code",
        "origin",
        &local_branch_reference(branch),
    ];
    match git.run(main_worktree, &ask) {
        Err(ProgramExecutionError::UnsuccessfulExit { status, .. })
            if status.code() == Some(NO_SUCH_REMOTE_BRANCH) =>
        {
            Ok(false)
        }
        _ => Err(BranchFetchError::Fetch {
            branch: branch.clone(),
            source: Box::new(source),
        }),
    }
}

/// Why `katai work-item start` failed.
#[derive(Debug)]
pub enum StartWorkItemError {
    /// Nothing was made.
    Refused(StartWorkItemRefusal),
    /// The unit's base branch was not fetched, and the new branch has to start from it. A query
    /// of the local repository that fails around the fetch gives this case for every branch.
    Fetch(BranchFetchError),
    /// What a function that the command called returned, such as the error of a plan that
    /// cannot be read.
    Other(Box<dyn Error>),
}

impl fmt::Display for StartWorkItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(r) => r.fmt(f),
            Self::Fetch(e) => e.fmt(f),
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl Error for StartWorkItemError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Refused(_) => None,
            Self::Fetch(e) => Some(e),
            Self::Other(e) => Some(&**e),
        }
    }
}

/// Wraps `e`, which a function that the command called returned.
fn wrap_other(e: impl Into<Box<dyn Error>>) -> StartWorkItemError {
    StartWorkItemError::Other(e.into())
}

/// Fails with `InvalidBranchName` where git does not take the name `branch`.
fn check_branch_name(
    git: &Git,
    main_worktree: &Path,
    branch: &BranchName,
) -> Result<(), StartWorkItemError> {
    let arguments = ["check-ref-format", "--branch", &branch.to_string()];
    match git.run(main_worktree, &arguments) {
        Ok(_) => Ok(()),
        Err(e @ ProgramExecutionError::UnsuccessfulExit { .. }) => {
            let reason = e.reason();
            Err(StartWorkItemError::Refused(
                StartWorkItemRefusal::InvalidBranchName { reason },
            ))
        }
        Err(e) => Err(wrap_other(e)),
    }
}

/// Makes a worktree at `path` that has `branch` checked out. Where `start` is given, git first
/// cuts the branch there, and the caller knows that the branch does not exist. The caller also
/// knows that nothing is at `path`, and holds the lock that keeps other calls of katai from
/// making something there. After a failure it removes the worktree and the new branch again, as
/// far as git lets it.
fn make_worktree(
    git: &Git,
    main_worktree: &Path,
    path: &Path,
    branch: &BranchName,
    start: Option<&str>,
) -> Result<(), ProgramExecutionError> {
    let (path, name) = (path.display().to_string(), branch.to_string());
    // git refuses a path whose folder somebody removed by hand, because it still lists a
    // worktree there. With `--force` it makes the worktree, and it still refuses a folder that
    // is there and is not empty.
    let add = ["worktree", "add", "--quiet", "--force"];
    let arguments = match start {
        // Without `--no-track` a branch that is cut from `origin/main` has that one as its
        // upstream, and a plain `git push` then aims at the base.
        Some(start) => [&add[..], &["--no-track", "-b", &name, &path, start]].concat(),
        None => [&add[..], &[&path, &name]].concat(),
    };
    let Err(e) = git.run(main_worktree, &arguments) else {
        return Ok(());
    };
    // git removes a worktree that it could not fill, and keeps one after which the hook
    // `post-checkout` failed. Where there is none left this command fails, which is no error.
    let _ = git.run(main_worktree, &["worktree", "remove", "--force", &path]);
    // git makes the branch before the worktree, and leaves it behind where the worktree fails.
    // A branch that is not at its start was made by somebody else in between.
    if let Some(start) = start
        && let Ok(Some(commit)) = find_local_branch_commit(git, main_worktree, branch)
        && let Ok(Some(start)) = find_commit(git, main_worktree, start)
        && commit == start
    {
        // Where git keeps the branch, it is at its start, and the next call uses it as it is.
        let _ = git.run(main_worktree, &["branch", "--quiet", "-D", &name]);
    }
    Err(e)
}

/// The task of whoever builds a work item.
#[derive(Template)]
#[template(path = "build/tasks/build-work-item.md")]
struct BuildTaskTemplate<'a> {
    work_item: &'a Slug,
    work_unit_number: u32,
    worktree: &'a str,
    branch: &'a BranchName,
    plan: &'a str,
    /// What lies below the branch, as "nothing" or "the work item `feed-store`".
    below: &'a str,
    /// The branch on which the start of the branch lies, as `origin/main`.
    cut_from: &'a str,
    /// The start of the branch, abbreviated.
    cut_at: &'a str,
    /// The files that tell an agent how to work in the repository, by their path in it.
    instruction_files: &'a [String],
    local_note: &'a str,
    standards_folder: &'a str,
    /// The entry of the work item in the list, and what else is known of its state.
    state_lines: &'a [String],
    /// The folder of the unit's documents and checks.
    artifacts: &'a str,
}

/// Refuses a start of the work item `w` with the plan `h`, or returns where its branch starts.
/// Returns `None` where git has the branch already, also where only `origin` has it.
/// `from_branch` is the branch that the caller names, and it changes nothing in that case.
fn find_start_point(
    git: &Git,
    i: &WorkItemReportInput,
    w: &WorkItem,
    h: &PlanHeader,
    from_branch: Option<&BranchName>,
) -> Result<Option<StartPoint>, StartWorkItemError> {
    let folder = i.worktrees_folder.join(w.slug.as_str());
    if let Some(r) = find_start_refusal(i, w, h, folder.exists()) {
        return Err(StartWorkItemError::Refused(r));
    }
    let mut references = BTreeMap::new();
    for (slug, header) in &i.stack.plan_headers {
        let reference =
            find_branch_reference(git, &i.main_worktree, &header.branch).map_err(wrap_other)?;
        references.extend(reference.map(|reference| (slug.clone(), reference)));
    }
    if references.contains_key(&w.slug) {
        return Ok(None);
    }
    choose_start_point(i, &w.slug, h, from_branch, &references)
        .map(Some)
        .map_err(StartWorkItemError::Refused)
}

/// Makes the worktree of the work item `slug` with the plan `h`, and its branch too where
/// `start_point` says where that one starts. Makes nothing where a worktree has the branch.
/// Returns whether it made something.
fn make_branch_and_worktree(
    git: &Git,
    i: &WorkItemReportInput,
    slug: &Slug,
    h: &PlanHeader,
    start_point: Option<StartPoint>,
) -> Result<bool, StartWorkItemError> {
    let branch = &h.branch;
    if select_worktree_of_branch(&i.worktrees, branch).is_some() {
        return Ok(false);
    }
    let main_worktree = &i.main_worktree;
    let local = find_local_branch_commit(git, main_worktree, branch).map_err(wrap_other)?;
    let start = match start_point {
        Some(StartPoint::UnitBase) => Some(i.stack.unit_base_branch.reference.clone()),
        Some(StartPoint::WorkItemBranch { reference }) => Some(reference),
        // Only `origin` has the branch, as after work on another machine.
        None if local.is_none() => Some(origin_branch_reference(branch)),
        // Where the one of `origin` is ahead of the local branch, the entry of the work item in
        // the task says so, with the command that takes the newer commits.
        None => None,
    };
    let folder = i.worktrees_folder.join(slug.as_str());
    make_worktree(git, main_worktree, &folder, branch, start.as_deref()).map_err(wrap_other)?;
    Ok(true)
}

/// Returns a line for each work item that the plan `h` needs and whose newest commits are not
/// below `head`. What is merged into the unit's base counts as there.
fn format_missing_needs(
    git: &Git,
    i: &WorkItemReportInput,
    h: &PlanHeader,
    head: &CommitId,
) -> Result<Vec<String>, GitQueryError> {
    let (folder, s) = (&i.main_worktree, &i.stack);
    let mut lines = Vec::new();
    for need in &h.needs {
        if s.merged_into_unit_base.contains(need) {
            continue;
        }
        let tip = match s.plan_headers.get(need) {
            Some(header) => find_branch_tip(git, folder, &header.branch)?,
            None => None,
        };
        match tip {
            None => lines.push(format!("It needs `{need}`, which has no branch.")),
            Some(tip) if !is_ancestor(git, folder, &tip.commit, head)? => lines.push(format!(
                "It needs `{need}`, and the branch lacks commits of that work item."
            )),
            Some(_) => {}
        }
    }
    Ok(lines)
}

/// Returns what the task says of the state of the work item of `r`: its entry in the list, or
/// one line where nothing was done on the branch yet. Where files are uncommitted it adds a
/// question. `now` is the present time.
fn format_state(i: &WorkItemReportInput, r: &WorkItemReport, now: Timestamp) -> Vec<String> {
    let planned = r.planned.as_ref();
    let worktree = planned.and_then(|p| p.worktree.as_ref());
    let has_uncommitted = worktree.is_some_and(|t| t.uncommitted_file_count > 0);
    let has_operation = worktree.is_some_and(|t| t.operation_in_progress.is_some());
    let is_at_start = planned.is_some_and(|p| {
        matches!(
            p.branch_status,
            BranchStatus::NoRebaseNeeded {
                commit_count: 0,
                ..
            }
        )
    });
    if is_at_start && !has_uncommitted && !has_operation {
        return vec!["No commit yet.".to_owned()];
    }
    // The entry says something of the needed work items only where there is no branch.
    let mut lines = format_work_item_report(i, r, &[], now);
    if has_uncommitted {
        lines.push(
            "Is another agent at work there? katai cannot see one, so ask before you change a file."
                .to_owned(),
        );
    }
    lines
}

/// What the task of building a work item has that no report on it has.
struct BuildTaskContext<'a> {
    work_unit_number: u32,
    header: &'a PlanHeader,
    /// The worktree that has the branch checked out.
    worktree: &'a Worktree,
    local_note: Option<&'a Path>,
    /// The folder of the standards in the calling agent, as `find_standards_folder` returns
    /// it.
    standards_folder: &'a str,
    now: Timestamp,
}

/// Reads what the task of building the work item `w` says, and returns the task.
fn read_and_format_task(
    git: &Git,
    i: &WorkItemReportInput,
    w: &WorkItem,
    c: &BuildTaskContext,
) -> Result<String, Box<dyn Error>> {
    let (folder, s, head) = (&i.main_worktree, &i.stack, &c.worktree.head);
    let report = read_work_item_report(git, i, w)?;
    let branch = &c.header.branch;
    let (point, cut_from) = match report.planned.as_ref().map(|p| &p.branch_status) {
        // The entry of the work item stands in the same task, and names this commit as the
        // start. After a change of the merge order `find_branch_point` can give another one.
        Some(
            BranchStatus::NoRebaseNeeded {
                branch_point,
                branch_below,
                ..
            }
            | BranchStatus::NeedsRebase {
                branch_point,
                branch_below,
                ..
            },
        ) => (branch_point.clone(), branch_below.clone()),
        // The report names no start for a merged work item, and none where the unit's base was
        // not fetched since a merge.
        _ => find_branch_point(git, folder, s, &w.slug, head)?.ok_or_else(|| {
            WorkItemReportError::NoMergeBase {
                branch: branch.clone(),
            }
        })?,
    };
    let below = s.plan_headers.iter().find(|(_, h)| h.branch == cut_from);
    let below = below.map_or_else(
        || "nothing".to_owned(),
        |(slug, _)| format!("the work item `{slug}`"),
    );
    let cut_from = if cut_from == s.unit_base_branch.name {
        shorten_reference(&s.unit_base_branch.reference)
    } else {
        cut_from.to_string()
    };
    let plan = plan_path(&i.work_unit_folder, w.slug.as_str());
    let tracked = list_files_at_commit(git, folder, head)?;
    let named = find_paths_named_in(&read_plan_text(&plan)?, &tracked);
    let mut state_lines = format_state(i, &report, c.now);
    state_lines.extend(format_missing_needs(git, i, c.header, head)?);
    Ok(render_text(&BuildTaskTemplate {
        work_item: &w.slug,
        work_unit_number: c.work_unit_number,
        worktree: &c.worktree.path.display().to_string(),
        branch,
        plan: &plan.display().to_string(),
        below: &below,
        cut_from: &cut_from,
        cut_at: point.commit.abbreviated(),
        instruction_files: &find_instruction_files(&tracked, &named),
        local_note: &format_local_note(c.local_note),
        standards_folder: c.standards_folder,
        state_lines: &state_lines,
        artifacts: &artifacts_folder(&i.work_unit_folder).display().to_string(),
    }))
}

/// The call of `katai work-item start`.
pub struct StartWorkItemCall {
    pub work_unit_number: u32,
    pub work_item: Slug,
    /// Where a new branch starts, in place of the branch of the last needed work item.
    pub from_branch: Option<BranchName>,
}

/// What `katai work-item start` prints.
#[derive(Debug)]
pub struct StartWorkItemOutput {
    /// The task of whoever builds the work item.
    pub task: String,
    /// What went wrong although the task holds.
    pub warnings: Vec<String>,
}

/// Runs `katai work-item start`: makes the branch and the worktree of a work item where they
/// are missing, and returns the task of building it. `definitions` are the checks that katai
/// has, `standards_folder` is what `find_standards_folder` returned for the calling agent, and
/// `now` is the present time. `report_wait` gets a line before git fetches, because the fetch
/// can wait for the owner.
pub fn start_work_item(
    i: &CommandInput,
    definitions: &'static [CheckDefinition],
    standards_folder: &str,
    c: &StartWorkItemCall,
    now: Timestamp,
    report_wait: impl Fn(&str),
) -> Result<StartWorkItemOutput, StartWorkItemError> {
    // We refuse everything that can be refused, then make what is missing, and then return the
    // task. So a refused call makes no branch and no worktree, and writes no event.
    //
    // 1. We ask the server whether the session holds the unit, and read the unit. The server
    //    would refuse the event of any other session, and by then the branch would be there.
    // 2. We refuse what must not start, and choose where a missing branch starts. This needs
    //    the pull requests of all work items, as the list does, because a needed work item can
    //    have reached the unit's base through the pull request of another one.
    // 3. We fetch the unit's base where the work item lies on it or its branch starts there.
    //    A new branch must not start from an old base, so a failure then ends the call. A
    //    branch that exists does not move here, and one that starts from another work item
    //    takes nothing from the base, so for these a failed fetch is a warning (ADR-42). A local
    //    query of git that fails ends the call for all of them.
    // 4. We take the lock of the work item, and look at git again. Another call can have made
    //    the branch and the worktree while this one fetched, and the fetched base can hold
    //    what was merged meanwhile. The work items, the plans and the pull requests stay those
    //    of item 1. The fetch comes before the lock, because it can wait for the owner, and
    //    `katai check prepare` takes the same lock.
    // 5. We make what is still missing, and report the start only after that, because git can
    //    still fail. From here on the worktree is there, so a failed report is a warning, and
    //    the session still gets its task.
    // 6. We return the task, with the needed work items whose commits the branch lacks. They
    //    are no refusal, because the session decides what it starts first.

    // 1. ask for the holder and read the unit
    let cx = load_command_context(i).map_err(wrap_other)?;
    check_session_holds_unit(&cx, c.work_unit_number).map_err(wrap_other)?;
    let data_folder = i.paths.data_folder();
    let input = read_report_input_from_host(&cx, data_folder, definitions, c.work_unit_number)
        .map_err(wrap_other)?;
    let (w, header) =
        find_work_item_and_plan(&input, c.work_unit_number, &c.work_item).map_err(wrap_other)?;

    // 2. refuse what must not start
    let (git, main_worktree) = (&cx.git, input.main_worktree.clone());
    let from_branch = c.from_branch.as_ref();
    check_branch_name(git, &main_worktree, &header.branch)?;
    let start_point = find_start_point(git, &input, &w, &header, from_branch)?;

    // 3. fetch the base
    let mut warnings = Vec::new();
    let base = &input.stack.unit_base_branch.name;
    let starts_at_base = matches!(start_point, Some(StartPoint::UnitBase));
    if header.base_branch == *base || starts_at_base {
        match fetch_branch(git, &main_worktree, base, report_wait) {
            // Where there was nothing to fetch, the base that this repository has is the newest.
            Ok(_) => {}
            Err(e @ BranchFetchError::Fetch { .. }) if !starts_at_base => {
                warnings.push(format!(
                    "{e}. The task describes the base as it was at the last fetch"
                ));
            }
            Err(e) => return Err(StartWorkItemError::Fetch(e)),
        }
    }

    // 4. take the lock and look again
    let unit = WorkUnitKey {
        repository_folder_name: repository_folder_name(&cx.repository.main_worktree),
        number: c.work_unit_number,
    };
    let worktrees = worktrees_folder(data_folder, &unit);
    let _lock = acquire_lock(&worktrees.join(w.slug.as_str())).map_err(wrap_other)?;
    let WorkItemStack {
        work_items,
        plan_headers,
        ..
    } = input.stack;
    let (stack, merge_order) =
        read_stack_and_merge_order(&cx, work_items, plan_headers, &input.pull_requests)
            .map_err(wrap_other)?;
    let mut input = WorkItemReportInput {
        stack,
        merge_order,
        worktrees: list_worktrees(git, &main_worktree).map_err(wrap_other)?,
        // The lock made the folder, and only now its links can be resolved.
        worktrees_folder: canonical_or_given(&worktrees),
        ..input
    };
    let start_point = find_start_point(git, &input, &w, &header, from_branch)?;

    // 5. make the branch and the worktree
    let is_made = make_branch_and_worktree(git, &input, &w.slug, &header, start_point)?;
    if is_made {
        input.worktrees = list_worktrees(git, &main_worktree).map_err(wrap_other)?;
    }
    // Somebody can remove it by hand in between.
    let worktree = select_worktree_of_branch(&input.worktrees, &header.branch)
        .ok_or_else(|| wrap_other(format!("the worktree of `{}` is gone", w.slug)))?;
    if is_made {
        let activity = WorkItemActivity::Started {
            commit: worktree.head.clone(),
        };
        let reported = report_activity(&cx, i.folder, c.work_unit_number, &w.slug, activity);
        warnings.extend(reported.err().map(|e| {
            format!("the worktree was made, and the log of the unit does not say so: {e}")
        }));
    }

    // 6. return the task
    let note = local_note_path(data_folder, &unit.repository_folder_name);
    let context = BuildTaskContext {
        work_unit_number: c.work_unit_number,
        header: &header,
        worktree,
        local_note: note.is_file().then_some(note.as_path()),
        standards_folder,
        now,
    };
    let task = read_and_format_task(git, &input, &w, &context).map_err(wrap_other)?;
    Ok(StartWorkItemOutput { task, warnings })
}
