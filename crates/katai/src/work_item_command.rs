//! What the commands `katai work-item list` and `katai work-item start` do between the
//! command line and their output.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use askama::Template;
use jiff::Timestamp;

use crate::branch_points::{
    WorkItemStack, find_work_items_merged_into_unit_base, read_plan_headers,
};
use crate::checks::CheckDefinition;
use crate::client::request_work_item_list;
use crate::code_host::PullRequestReadError;
use crate::command_context::{
    CommandContext, CommandInput, find_work_unit_base_branch, load_command_context,
};
use crate::event::{WorkItem, WorkItemStatus};
use crate::files::{WorkUnitKey, canonical_or_given, repository_folder_name, worktrees_folder};
use crate::git_queries::{
    Worktree, compose_fetch_arguments, find_commit, find_local_branch_commit,
    find_origin_branch_commit, list_worktrees, local_branch_reference,
};
use crate::merge_order::{compute_merge_order, find_unknown_needs};
use crate::plan_header::PlanHeader;
use crate::programs::{Gh, Git, ProgramExecutionError, escape_control_characters};
use crate::pull_request_lookup::{CiSettings, read_pull_request_from_host};
use crate::repository_state::{BranchName, PullRequest};
use crate::server::WorkUnitRequestQuery;
use crate::slug::Slug;
use crate::word_enum::WordEnum as _;
use crate::work_item_report::{
    WorkItemReport, WorkItemReportError, WorkItemReportInput, format_git_command,
    format_work_item_report, is_before_approval, read_work_item_report,
};

#[cfg(test)]
mod tests;

/// Reads what the reports on all work items of the unit `work_unit_number` need.
/// `data_folder` is the folder in which katai keeps its files, and `definitions` are the
/// checks that it has. `read_pull_request` reads the pull request of a branch that was opened
/// after the unit started, and a test passes its own. Fails where the server cannot give the
/// work items, where a plan cannot be read, and where the unit has no base branch.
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
    let q = WorkUnitRequestQuery {
        main_worktree: main_worktree.clone(),
        work_unit_number,
    };
    let unit = request_work_item_list(&cx.server, &q)?;
    let slugs = unit.work_items.iter().map(|w| &w.slug);
    let plan_headers = read_plan_headers(&unit.work_unit_folder, slugs)?;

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
    let unit_base_branch = find_work_unit_base_branch(cx)?;
    let merged_into_unit_base = find_work_items_merged_into_unit_base(
        &cx.git,
        main_worktree.as_path(),
        &unit.work_items,
        &plan_headers,
        &pull_requests,
        &unit_base_branch,
    )?;
    let merge_order = compute_merge_order(
        &unit.work_items,
        &plan_headers,
        &merged_into_unit_base,
        &unit_base_branch.name,
    );
    let key = WorkUnitKey {
        repository_folder_name: repository_folder_name(main_worktree),
        number: work_unit_number,
    };
    Ok(WorkItemReportInput {
        main_worktree: main_worktree.as_path().to_path_buf(),
        stack: WorkItemStack {
            work_items: unit.work_items,
            plan_headers,
            merged_into_unit_base,
            unit_base_branch,
        },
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

/// Selects the worktrees of work items that left the unit. Their folders are all that is left
/// of these work items, because no event and no plan names them any more.
fn select_worktrees_without_work_item(i: &WorkItemReportInput) -> Vec<&Worktree> {
    let is_left = |t: &&Worktree| {
        let name = t.path.file_name().unwrap_or_default().to_string_lossy();
        t.path.parent() == Some(&i.worktrees_folder)
            // The worktree of a reader has an `@` in its name. `katai check prepare` removes it.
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
    let read_pull_request = |branch: &BranchName, started_at| {
        read_pull_request_from_host(
            Gh::find,
            cx.repository.main_worktree.as_path(),
            cx.repository.remote_repository.as_ref(),
            branch,
            started_at,
        )
    };
    let data_folder = i.paths.data_folder();
    let input = read_report_input(
        &cx,
        data_folder,
        definitions,
        work_unit_number,
        read_pull_request,
    )?;
    Ok(read_and_format_list(&cx.git, &input, now)?)
}

/// Why `katai work-item start` makes nothing. Each case has what its line names.
#[derive(Debug, PartialEq, Eq)]
pub enum StartWorkItemRefusal {
    /// `status` is `None` where nobody has given the work item one yet.
    PlanNotApproved {
        work_item: Slug,
        status: Option<WorkItemStatus>,
    },
    /// The line `Needs:` of the plan names `need`, which is no work item of the unit.
    UnknownNeed { work_item: Slug, need: Slug },
    /// The new branch would start from that of `work_item`, which does not exist. It is the
    /// work item that the new one needs, or the one whose branch `--from-branch` names.
    /// `branch` is `None` where it has no plan, which would name its branch.
    MissingStartPoint {
        work_item: Slug,
        branch: Option<BranchName>,
    },
    /// `--from-branch` names `branch`, which is neither the unit's base nor the branch of
    /// another work item of the unit.
    StartPointOutsideUnit { branch: BranchName },
    /// The branch is checked out at `path`, which is no worktree of the unit.
    CheckedOutElsewhere { branch: BranchName, path: PathBuf },
    /// The worktree of the work item has `found` checked out, or no branch where that is
    /// `None`.
    FolderHoldsAnotherBranch {
        folder: PathBuf,
        found: Option<BranchName>,
    },
    /// At the path of the worktree lies something else.
    NotAWorktree { folder: PathBuf },
    /// git does not take the name in the line `Branch:` of the plan. `reason` is what it said.
    InvalidBranchName { reason: String },
}

impl fmt::Display for StartWorkItemRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::PlanNotApproved { work_item, status } => {
                let status = status.map_or_else(
                    || "it has no status yet".to_owned(),
                    |s| format!("its status is `{}`", s.word()),
                );
                format!("the plan of `{work_item}` is not approved: {status}")
            }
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
                "{} is there and is no worktree, so git cannot make one",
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
#[expect(dead_code, reason = "Temporary: `katai work-item start` will call it")]
fn find_start_refusal(
    i: &WorkItemReportInput,
    w: &WorkItem,
    h: &PlanHeader,
    folder_exists: bool,
) -> Option<StartWorkItemRefusal> {
    if is_before_approval(w.status) {
        return Some(StartWorkItemRefusal::PlanNotApproved {
            work_item: w.slug.clone(),
            status: w.status,
        });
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
    let mut worktrees = i.worktrees.iter();
    if let Some(t) = worktrees.find(|t| t.branch.as_ref() == Some(&h.branch)) {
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
#[expect(dead_code, reason = "Temporary: `katai work-item start` will read it")]
enum StartPoint {
    /// At the unit's base branch, which the command fetches first.
    UnitBase,
    /// At the branch of another work item, which git knows by this full name.
    WorkItemBranch { reference: String },
}

/// Chooses where the new branch of the work item `slug` with the plan `h` starts.
/// `from_branch` is the branch that the caller names. `references` has the full name of the
/// branch of each work item whose branch exists.
#[expect(dead_code, reason = "Temporary: `katai work-item start` will call it")]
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
            let owner = others.find(|(_, h)| h.branch == *branch);
            let (owner, _) = owner.ok_or_else(|| StartWorkItemRefusal::StartPointOutsideUnit {
                branch: branch.clone(),
            })?;
            Some(owner)
        }
        // The last need in merge order lies on the others, unless nobody has put them on each
        // other yet. The code of a need that is merged is on the unit's base, also while its
        // branch is still there.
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

/// Why `katai work-item start` failed.
#[derive(Debug)]
pub enum WorkItemCommandError {
    /// Nothing was made.
    Refused(StartWorkItemRefusal),
    /// git could not fetch the unit's base branch `base`.
    FetchFailed {
        base: BranchName,
        source: Box<ProgramExecutionError>,
    },
    /// What a function that the command called returned, such as the error of a plan that
    /// cannot be read.
    Other(Box<dyn Error>),
}

impl fmt::Display for WorkItemCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(r) => r.fmt(f),
            Self::FetchFailed { base, source } => {
                write!(f, "git did not fetch `{base}`: {}", source.reason())
            }
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl Error for WorkItemCommandError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Refused(_) => None,
            Self::FetchFailed { source, .. } => Some(&**source),
            Self::Other(e) => Some(&**e),
        }
    }
}

/// Wraps `e`, which a function that the command called returned.
fn wrap_other(e: impl Into<Box<dyn Error>>) -> WorkItemCommandError {
    WorkItemCommandError::Other(e.into())
}

/// Fails with `InvalidBranchName` where git does not take the name `branch`.
#[expect(dead_code, reason = "Temporary: `katai work-item start` will call it")]
fn check_branch_name(
    git: &Git,
    main_worktree: &Path,
    branch: &BranchName,
) -> Result<(), WorkItemCommandError> {
    let arguments = ["check-ref-format", "--branch", &branch.to_string()];
    match git.run(main_worktree, &arguments) {
        Ok(_) => Ok(()),
        Err(e @ ProgramExecutionError::UnsuccessfulExit { .. }) => {
            let reason = e.reason();
            Err(WorkItemCommandError::Refused(
                StartWorkItemRefusal::InvalidBranchName { reason },
            ))
        }
        Err(e) => Err(wrap_other(e)),
    }
}

/// The exit status by which `git ls-remote --exit-code` says that the remote has no such branch.
const NO_SUCH_REMOTE_BRANCH: i32 = 2;

/// Fetches `base`, the base branch of a unit, from `origin`. Where the repository has no
/// `origin`, or `origin` no such branch, there is nothing to fetch. `report_wait` gets the
/// line on the wait before git starts.
#[expect(dead_code, reason = "Temporary: `katai work-item start` will call it")]
fn fetch_unit_base(
    git: &Git,
    main_worktree: &Path,
    base: &BranchName,
    report_wait: impl Fn(&str),
) -> Result<(), WorkItemCommandError> {
    let remotes = git
        .read_text(main_worktree, &["remote"])
        .map_err(wrap_other)?;
    if !remotes.lines().any(|name| name == "origin") {
        return Ok(());
    }
    let find_commit_of_origin =
        || find_origin_branch_commit(git, main_worktree, base).map_err(wrap_other);
    let before = find_commit_of_origin()?;
    report_wait(&format!(
        "git fetches `{base}` from `origin`. It may need the owner's key, such as the touch of a security key."
    ));
    let arguments = compose_fetch_arguments(base);
    let Err(source) = git.run(main_worktree, &arguments.each_ref().map(String::as_str)) else {
        return Ok(());
    };
    // Of two fetches at the same moment git lets one move the branch, and the other one fails.
    // Work items that are started side by side do this whenever somebody pushed to the base.
    if find_commit_of_origin()? != before {
        return Ok(());
    }
    // git gives the same exit status for a branch that is missing and for a remote that does
    // not answer. Only this command tells the two apart.
    let ask = [
        "ls-remote",
        "--exit-code",
        "origin",
        &local_branch_reference(base),
    ];
    match git.run(main_worktree, &ask) {
        Err(ProgramExecutionError::UnsuccessfulExit { status, .. })
            if status.code() == Some(NO_SUCH_REMOTE_BRANCH) =>
        {
            Ok(())
        }
        _ => Err(WorkItemCommandError::FetchFailed {
            base: base.clone(),
            source: Box::new(source),
        }),
    }
}

/// Makes a worktree at `path` that has `branch` checked out. Where `start` is given, git first
/// cuts the branch there, and the caller knows that the branch does not exist. A failure
/// leaves neither a worktree nor a new branch.
#[expect(dead_code, reason = "Temporary: `katai work-item start` will call it")]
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
#[expect(dead_code, reason = "Temporary: `katai work-item start` will print it")]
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
