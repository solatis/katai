//! The tests of the linter, on real files in scratch repositories.

use super::*;
use crate::lint::plan::PLAN_TABLES;
use crate::repository_location::tests::make_repository;
use crate::settings::format_name_list;
use std::fs;
use tempfile::TempDir;

/// A plan that breaks no rule.
const GOOD_PLAN: &str = "\
Branch: feed-lint
Base: master
PR title: feat(feed): check the feed

# Outcome

The feed is checked.

## New types, stored values and settings

None.

## Tests

| Test | The failure that it finds | Who meets it |
| ---- | ------------------------- | ------------ |
| `a`  | `x` \\| `y` is lost       | the reader   |
";

/// A fault that is put into a good file, and the diagnostics that it has to give.
struct Fault {
    name: &'static str,
    /// The text of the good file that the fault replaces.
    good: &'static str,
    bad: &'static str,
    /// The line and the rule of each diagnostic.
    expected: &'static [(usize, LintRule)],
}

const PLAN_FAULTS: &[Fault] = &[
    Fault {
        name: "a header without the base",
        good: "Base: master\n",
        bad: "",
        expected: &[(4, LintRule::InvalidPlanHeader)],
    },
    Fault {
        name: "two wrong lines of a header",
        good: "Base: master\nPR title: feat(feed): check the feed\n",
        bad: "Base:\nTitle: feat(feed): check the feed\n",
        expected: &[
            (2, LintRule::InvalidPlanHeader),
            (3, LintRule::InvalidPlanHeader),
            (5, LintRule::InvalidPlanHeader),
        ],
    },
    Fault {
        name: "no heading of the first table",
        good: "## New types, stored values and settings\n\nNone.\n\n",
        bad: "",
        // The last line of the plan.
        expected: &[(13, LintRule::InvalidPlanTables)],
    },
    Fault {
        name: "a part without its table",
        good: "None.\n",
        bad: "Nothing.\n",
        expected: &[(9, LintRule::InvalidPlanTables)],
    },
    Fault {
        name: "the parts in another order, and a table with another column",
        good: "## New types, stored values and settings\n\nNone.\n\n## Tests\n\n| Test | The failure that it finds | Who meets it |\n",
        bad: "## Tests\n\nNone.\n\n## New types, stored values and settings\n\n| Name | Without it | What is lost |\n",
        expected: &[
            (9, LintRule::InvalidPlanTables),
            (15, LintRule::InvalidPlanTables),
        ],
    },
    Fault {
        name: "a table without a row",
        good: "| `a`  | `x` \\| `y` is lost       | the reader   |\n",
        bad: "",
        expected: &[(15, LintRule::InvalidPlanTables)],
    },
    Fault {
        name: "an empty cell",
        good: "| the reader   |",
        bad: "|              |",
        expected: &[(17, LintRule::EmptyPlanTableCell)],
    },
];

/// Returns the line and the rule of each diagnostic of `report`, and checks that each is on
/// `file`.
fn lines_and_rules(report: &LintReport, file: &Path) -> Vec<(usize, LintRule)> {
    report
        .diagnostics
        .iter()
        .map(|d| {
            assert!(d.file.ends_with(file), "{d:?}");
            (d.line, d.rule)
        })
        .collect()
}

#[test]
fn each_fault_is_reported_at_its_line() {
    let git = Git::find().unwrap();
    let tmp = TempDir::new().unwrap();
    let repository = tmp.path().join("feed");
    make_repository(&git, &repository);
    let plan = Path::new("artifacts").join("feed-plan.md");
    fs::create_dir(repository.join("artifacts")).unwrap();

    for (file, good_text, faults) in [(&plan, GOOD_PLAN, PLAN_FAULTS)] {
        let lint_text = |text: &str| {
            fs::write(repository.join(file), text).unwrap();
            let report = lint(&git, &repository, &[PathBuf::from(".")]).unwrap();
            lines_and_rules(&report, file)
        };
        assert_eq!(lint_text(good_text), [], "{}", file.display());
        for fault in faults {
            assert!(good_text.contains(fault.good), "{}", fault.name);
            let text = good_text.replacen(fault.good, fault.bad, 1);
            assert_eq!(lint_text(&text), fault.expected, "{}", fault.name);
        }
    }
}

#[test]
fn the_tables_of_a_plan_are_those_of_the_stages_document() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let document = fs::read_to_string(repository.join("doc/stages.md")).unwrap();
    // The document breaks a sentence over lines at any word.
    let words: Vec<&str> = document.split_whitespace().collect();
    let document = words.join(" ");
    for (heading, columns) in PLAN_TABLES {
        let (last, others) = columns.split_last().unwrap();
        let others = format_name_list(others);
        let form = format!("below `## {heading}` with the columns {others} and `{last}`:");
        assert!(document.contains(&form), "{form}");
    }
}
