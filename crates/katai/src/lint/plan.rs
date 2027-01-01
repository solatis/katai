//! The check of a plan's form.

use std::path::Path;

use pulldown_cmark::HeadingLevel;

use crate::lint::markdown::{MarkdownBlock, Table, parse_markdown_blocks};
use crate::lint::{LintDiagnostic, LintRule};
use crate::plan_header::parse_plan_header;
use crate::settings::format_name_list;

/// The tables of a plan in their order, each as the heading above it and its columns. The
/// entry on the tables in `doc/stages.md` says the same for whoever writes a plan, and a test
/// compares the two.
pub(super) const PLAN_TABLES: [(&str, &[&str]); 2] = [
    (
        "New types, stored values and settings",
        &["Name", "Without it", "What is lost", "Smaller form"],
    ),
    (
        "Tests",
        &["Test", "The failure that it finds", "Who meets it"],
    ),
];

/// The paragraph that stands in place of a table that would have no row.
const NOTHING_TO_LIST: &str = "None.";

/// Checks the table `t` of a plan, which has to have `columns`. Returns the line, the rule and
/// the message of each diagnostic.
fn check_table(t: &Table, columns: &[&str]) -> Vec<(usize, LintRule, String)> {
    let mut found = Vec::new();
    if t.columns != columns {
        let message = format!(
            "the table has the columns {}, and a plan has {} here",
            format_name_list(&t.columns),
            format_name_list(columns)
        );
        found.push((t.line, LintRule::InvalidPlanTables, message));
    }
    if t.rows.is_empty() {
        let message = format!("the table has no row, and the line `{NOTHING_TO_LIST}` says so");
        found.push((t.line, LintRule::InvalidPlanTables, message));
    }
    for row in &t.rows {
        let empty = t
            .columns
            .iter()
            .zip(&row.cells)
            .filter(|(_, c)| c.text.is_empty());
        found.extend(empty.map(|(column, _)| {
            let message = format!("the cell of the column `{column}` is empty");
            (row.line, LintRule::EmptyPlanTableCell, message)
        }));
    }
    found
}

/// Checks the tables of the plan `text`. Returns the line, the rule and the message of each
/// diagnostic.
fn check_tables(text: &str) -> Vec<(usize, LintRule, String)> {
    let blocks = parse_markdown_blocks(text);
    let mut found = Vec::new();
    // The place of the lowest heading so far, and its text.
    let mut lowest: Option<(usize, &str)> = None;
    for (heading, columns) in PLAN_TABLES {
        let position = blocks.iter().enumerate().find_map(|(i, b)| match b {
            MarkdownBlock::Heading(h) if h.level == HeadingLevel::H2 && h.text == heading => {
                Some((i, h.line))
            }
            _ => None,
        });
        let Some((position, line)) = position else {
            let message = format!("the plan has no heading `## {heading}`");
            let last_line = text.lines().count().max(1);
            found.push((last_line, LintRule::InvalidPlanTables, message));
            continue;
        };
        match lowest {
            Some((p, above)) if position < p => {
                let message = format!("the heading `## {heading}` belongs below `## {above}`");
                found.push((line, LintRule::InvalidPlanTables, message));
            }
            _ => lowest = Some((position, heading)),
        }
        // The part goes on to the next heading of its own level or a higher one.
        let part = blocks[position + 1..]
            .iter()
            .take_while(|b| !matches!(b, MarkdownBlock::Heading(h) if h.level <= HeadingLevel::H2));
        let table = part.clone().find_map(|b| match b {
            MarkdownBlock::Table(t) => Some(t),
            _ => None,
        });
        let mut paragraphs = part.filter_map(|b| match b {
            MarkdownBlock::Paragraph(p) => Some(p),
            _ => None,
        });
        if let Some(t) = table {
            found.extend(check_table(t, columns));
        } else if !paragraphs.any(|p| p == NOTHING_TO_LIST) {
            let message = format!(
                "below `## {heading}` stands neither a table nor the line `{NOTHING_TO_LIST}`"
            );
            found.push((line, LintRule::InvalidPlanTables, message));
        }
    }
    found
}

/// Checks the header and the two tables of the plan `text`, which lies at `file`.
pub fn check_plan(file: &Path, text: &str) -> Vec<LintDiagnostic> {
    let header_errors = parse_plan_header(text).err().unwrap_or_default();
    let of_header = header_errors.iter().map(|e| {
        let line = e
            .line()
            .expect("only an error of the YAML library can lack a line, and a header is no YAML");
        (line, LintRule::InvalidPlanHeader, e.message())
    });
    of_header
        .chain(check_tables(text))
        .map(|(line, rule, message)| LintDiagnostic {
            file: file.to_path_buf(),
            line,
            rule,
            message,
        })
        .collect()
}
