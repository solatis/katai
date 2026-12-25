//! The tests of the workflow.

use super::*;

#[test]
fn stages_are_listed_by_name_in_workflow_order() {
    assert_eq!(
        WorkflowStage::words(),
        ["setup", "seed", "plan", "build", "retrospective", "merge"]
    );
}
