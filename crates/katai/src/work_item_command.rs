//! What the commands `katai work-item list` and `katai work-item start` do between the
//! command line and their output.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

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
use crate::files::{WorkUnitKey, canonical_or_given, repository_folder_name, worktrees_folder};
use crate::git_queries::{Worktree, list_worktrees};
use crate::merge_order::compute_merge_order;
use crate::programs::{Gh, Git, escape_control_characters};
use crate::pull_request_lookup::{CiSettings, read_pull_request_from_host};
use crate::repository_state::{BranchName, PullRequest};
use crate::server::WorkUnitRequestQuery;
use crate::slug::Slug;
use crate::work_item_report::{
    WorkItemReport, WorkItemReportError, WorkItemReportInput, format_git_command,
    format_work_item_report, read_work_item_report,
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
