//! The tests of what a command changed about a unit. They run on units that they
//! build as values, because no step of the stages in `steps/test_stage.rs` takes a
//! work item or a status away. The tests of the commands reach every other change.

use super::*;
use crate::event::tests::drawn_work_item_status;
use crate::slug::drawn_slug;
use crate::stage_calls::tests::key_of;
use crate::workflow::tests::{work_item, work_unit};
use proptest::prelude::*;

/// What a drawn command did to one work item. A status that changes to another
/// one is left out, because the tests of the commands reach it.
#[derive(Clone, Copy, Debug)]
enum WorkItemFate {
    Removed(Option<WorkItemStatus>),
    Added(Option<WorkItemStatus>),
    Kept(Option<WorkItemStatus>),
    LostStatus(WorkItemStatus),
}

fn drawn_fate() -> impl Strategy<Value = WorkItemFate> {
    let status = || prop::option::of(drawn_work_item_status());
    prop_oneof![
        status().prop_map(WorkItemFate::Removed),
        status().prop_map(WorkItemFate::Added),
        status().prop_map(WorkItemFate::Kept),
        drawn_work_item_status().prop_map(WorkItemFate::LostStatus),
    ]
}

proptest! {
    #[test]
    fn a_work_item_that_leaves_or_joins_the_unit_is_a_change(
        // The work items of a unit stand in its landing order, which need not be the
        // order of their slugs.
        fates in prop::collection::btree_map(drawn_slug(), drawn_fate(), 0..=6)
            .prop_map(|m| m.into_iter().collect::<Vec<_>>())
            .prop_shuffle(),
    ) {
        let unit_with = |status_of: fn(WorkItemFate) -> Option<Option<WorkItemStatus>>| {
            let work_items = fates
                .iter()
                .filter_map(|(slug, f)| Some((slug, status_of(*f)?)))
                .map(|(slug, status)| work_item(slug.clone(), status.as_slice()))
                .collect();
            // The unit has no run and no status of its brief or its lessons.
            work_unit(Vec::new(), &[], work_items, &[])
        };
        // Each function returns `None` where the unit has no such work item then.
        let before = unit_with(|f| match f {
            WorkItemFate::Removed(s) | WorkItemFate::Kept(s) => Some(s),
            WorkItemFate::LostStatus(s) => Some(Some(s)),
            WorkItemFate::Added(_) => None,
        });
        let after = unit_with(|f| match f {
            WorkItemFate::Added(s) | WorkItemFate::Kept(s) => Some(s),
            WorkItemFate::LostStatus(_) => Some(None),
            WorkItemFate::Removed(_) => None,
        });

        // The removed work items come first, and a removed one has no change of its
        // status.
        let removed = fates
            .iter()
            .filter(|(_, f)| matches!(f, WorkItemFate::Removed(_)))
            .map(|(slug, _)| WorkUnitChange::WorkItemRemoved { work_item: slug.clone() });
        let others = fates.iter().flat_map(|(slug, f)| {
            let work_item = slug.clone();
            let status = |old_value, new_value| WorkUnitChange::WorkItemStatus {
                work_item: slug.clone(),
                old_value,
                new_value,
            };
            match *f {
                WorkItemFate::Added(None) => vec![WorkUnitChange::WorkItemAdded { work_item }],
                WorkItemFate::Added(new) => {
                    vec![WorkUnitChange::WorkItemAdded { work_item }, status(None, new)]
                }
                WorkItemFate::LostStatus(old) => vec![status(Some(old), None)],
                WorkItemFate::Kept(_) | WorkItemFate::Removed(_) => Vec::new(),
            }
        });
        let expected: Vec<_> = removed.chain(others).collect();
        prop_assert_eq!(find_work_unit_changes(Some(&before), &after), expected);

        // Each line names the work item and says what happened to it. The lines are
        // checked for each drawn slug and not for its drawn fate, because a line
        // depends on its change alone.
        for (work_item, _) in &fates {
            let work_item = work_item.clone();
            let rows = [
                (WorkUnitChange::WorkItemRemoved { work_item: work_item.clone() }, "removed"),
                (WorkUnitChange::WorkItemAdded { work_item: work_item.clone() }, "added"),
                (
                    WorkUnitChange::WorkItemStatus {
                        work_item: work_item.clone(),
                        old_value: Some(WorkItemStatus::Draft),
                        new_value: None,
                    },
                    "has no status",
                ),
            ];
            for (change, words) in rows {
                let lines = format_work_unit_changes(&WorkUnitChanges {
                    work_unit: key_of("feed", 1),
                    changes: vec![change],
                });
                let expected = format!("work item {work_item} {words}");
                prop_assert!(lines[0].contains(&expected), "{:?} in {:?}", expected, lines);
            }
        }
    }
}
