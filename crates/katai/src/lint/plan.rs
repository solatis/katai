//! The check of a plan's form.

use std::path::Path;

use crate::lint::{LintDiagnostic, LintRule};
use crate::plan_header::parse_plan_header;

/// Checks the header of the plan `text`, which lies at `file`.
pub fn check_plan(file: &Path, text: &str) -> Vec<LintDiagnostic> {
    let header_errors = parse_plan_header(text).err().unwrap_or_default();
    header_errors
        .iter()
        .map(|e| LintDiagnostic {
            file: file.to_path_buf(),
            line: e.line().expect(
                "only an error of the YAML library can lack a line, and a header is no YAML",
            ),
            rule: LintRule::InvalidPlanHeader,
            message: e.message(),
        })
        .collect()
}
