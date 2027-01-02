//! The order in which the work items of a unit are merged, and what is wrong with it. The
//! line `Base:` of each plan gives the order, because it names the branch that the work item
//! is merged into. The line `Needs:` names the work items that have to be merged before it,
//! and the order is checked against it (ADR-40).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::event::WorkItem;
use crate::plan_header::PlanHeader;
use crate::repository_state::BranchName;
use crate::settings::format_name_list;
use crate::slug::Slug;

#[cfg(test)]
mod tests;

/// Something in the lines `Base:` and `Needs:` of a unit that cannot be merged as it is
/// written. Each is one line for the session, which mends the plans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeOrderError {
    /// Several plans name one branch as their base.
    SharedBase {
        base: BranchName,
        work_items: Vec<Slug>,
    },
    /// The base is neither the unit's base nor the branch of a work item that is still to
    /// be merged.
    UnknownBase { work_item: Slug, base: BranchName },
    /// The bases of these work items lead into a cycle. Each of them is in the cycle or
    /// above it.
    Cycle { work_items: Vec<Slug> },
    /// The work item is not merged after `need`, which it needs.
    MisorderedNeed { work_item: Slug, need: Slug },
    /// The unit has no work item `need`.
    UnknownNeed { work_item: Slug, need: Slug },
}

/// Lists `slugs` for a message, as `` `feed-parser`, `feed-store` ``.
fn format_slugs(slugs: &[Slug]) -> String {
    let texts: Vec<&str> = slugs.iter().map(Slug::as_str).collect();
    format_name_list(&texts)
}

impl fmt::Display for MergeOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SharedBase { base, work_items } => write!(
                f,
                "the plans of {} name the same base `{base}`, and only one work item can lie on a branch",
                format_slugs(work_items)
            ),
            Self::UnknownBase { work_item, base } => write!(
                f,
                "the base `{base}` of `{work_item}` is neither the unit's base nor the branch of a work item that is still to be merged"
            ),
            Self::Cycle { work_items } => write!(
                f,
                "the bases of {} lead into a cycle and never to the unit's base",
                format_slugs(work_items)
            ),
            Self::MisorderedNeed { work_item, need } => {
                write!(
                    f,
                    "`{work_item}` needs `{need}`, which is not merged before it"
                )
            }
            Self::UnknownNeed { work_item, need } => write!(
                f,
                "`{work_item}` needs `{need}`, which is no work item of the unit"
            ),
        }
    }
}

/// The work items of a unit from the first to merge to the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeOrder {
    /// Each work item of the unit once, also where there are errors.
    pub work_items: Vec<Slug>,
    pub errors: Vec<MergeOrderError>,
}

/// Returns the needs of the plan `h` that are no work item of the unit.
pub fn find_unknown_needs(h: &PlanHeader, work_items: &[WorkItem]) -> Vec<Slug> {
    let is_unknown = |need: &&Slug| !work_items.iter().any(|w| w.slug == **need);
    h.needs.iter().filter(is_unknown).cloned().collect()
}

/// Moves the work items whose base is the branch `base`, and all those above them, from
/// `unplaced` to the end of `order`, the lower ones first. Adds an error for each branch
/// that several of them name as their base.
fn place_work_items_above(
    base: &BranchName,
    unplaced: &mut BTreeMap<&Slug, &PlanHeader>,
    order: &mut MergeOrder,
) {
    let mut branches = VecDeque::from([base]);
    while let Some(branch) = branches.pop_front() {
        let on_branch: Vec<(&Slug, &PlanHeader)> = unplaced
            .iter()
            .filter(|(_, h)| h.base_branch == *branch)
            .map(|(&slug, &h)| (slug, h))
            .collect();
        let slugs: Vec<Slug> = on_branch.iter().map(|&(slug, _)| slug.clone()).collect();
        for (slug, header) in on_branch {
            unplaced.remove(slug);
            branches.push_back(&header.branch);
        }
        order.work_items.extend(slugs.iter().cloned());
        if slugs.len() > 1 {
            order.errors.push(MergeOrderError::SharedBase {
                base: branch.clone(),
                work_items: slugs,
            });
        }
    }
}

/// Computes the merge order from the lines `Base:` of the plans. `work_items` has the order of
/// the events of the unit. `merged_into_unit_base` are the work items whose code is on the
/// unit's base, as `find_work_items_merged_into_unit_base` returns them.
pub fn compute_merge_order(
    work_items: &[WorkItem],
    plan_headers: &BTreeMap<Slug, PlanHeader>,
    merged_into_unit_base: &BTreeSet<Slug>,
    unit_base_branch: &BranchName,
) -> MergeOrder {
    // We follow the bases upwards from the unit's base, and report what does not fit. A
    // session can end between two edits of the lines `Base:`, and the next one has to see
    // what is left to mend. So every work item gets a place, also where the lines are wrong.
    //
    // 1. We put the work items that are merged into the unit's base first, in the order of
    //    `work_items`. We do not follow their lines, which can name a branch that is gone.
    // 2. We start at the unit's base and take the work items that name it, then those that
    //    name their branches, and so on. Where several name one branch we take all of them,
    //    by name, and report it.
    // 3. We do the same from each base that no work item has as its branch, and report the
    //    work item that names it. Those above it can be right, so we report them only where
    //    several name one branch. Each one that is left then has a base that is left too, so
    //    their bases lead into a cycle. We append them by name and report them.
    // 4. We append the work items without a plan. Nothing says yet what they lie on, and
    //    that is no mistake before the plan is written.
    // 5. We report each need that is unknown or is not merged before its work item, which
    //    only the finished order shows. A need without a plan comes last and is reported
    //    too. A work item that is merged waits for nothing.

    // 1. put the merged ones first
    let (merged, open): (Vec<&WorkItem>, Vec<&WorkItem>) = work_items
        .iter()
        .partition(|w| merged_into_unit_base.contains(&w.slug));
    let mut order = MergeOrder {
        work_items: merged.iter().map(|w| w.slug.clone()).collect(),
        errors: Vec::new(),
    };

    // 2. follow the bases
    let planned: BTreeMap<&Slug, &PlanHeader> = open
        .iter()
        .filter_map(|w| Some((&w.slug, plan_headers.get(&w.slug)?)))
        .collect();
    let mut unplaced = planned.clone();
    place_work_items_above(unit_base_branch, &mut unplaced, &mut order);

    // 3. do the same from each other base
    let on_unknown_base: Vec<(&Slug, &BranchName)> = unplaced
        .iter()
        .filter(|(_, h)| unplaced.values().all(|other| other.branch != h.base_branch))
        .map(|(&slug, h)| (slug, &h.base_branch))
        .collect();
    for (slug, base) in on_unknown_base {
        order.errors.push(MergeOrderError::UnknownBase {
            work_item: slug.clone(),
            base: base.clone(),
        });
        place_work_items_above(base, &mut unplaced, &mut order);
    }
    if !unplaced.is_empty() {
        let in_or_above_cycle: Vec<Slug> = unplaced.into_keys().cloned().collect();
        order.work_items.extend(in_or_above_cycle.iter().cloned());
        order.errors.push(MergeOrderError::Cycle {
            work_items: in_or_above_cycle,
        });
    }

    // 4. append those without a plan
    let without_plan = open.iter().filter(|w| !planned.contains_key(&w.slug));
    order
        .work_items
        .extend(without_plan.map(|w| w.slug.clone()));

    // 5. check the needs
    for (place, work_item) in order.work_items.iter().enumerate() {
        let Some(header) = planned.get(work_item) else {
            continue;
        };
        let unknown = find_unknown_needs(header, work_items);
        for need in &header.needs {
            let (work_item, need) = (work_item.clone(), need.clone());
            if unknown.contains(&need) {
                order
                    .errors
                    .push(MergeOrderError::UnknownNeed { work_item, need });
            } else if !order.work_items[..place].contains(&need) {
                order
                    .errors
                    .push(MergeOrderError::MisorderedNeed { work_item, need });
            }
        }
    }
    order
}
