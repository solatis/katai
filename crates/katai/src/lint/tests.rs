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

/// A document that breaks no rule, in a repository with the files of `LINKED_FILES`.
const GOOD_DOCUMENT: &str = "\
# Guide

[Notes](my%20notes.md), [a line](../src/main.rs#L1) and [a folder](/src).
<a name=\"words\"></a> The [words](#words), the [second](#tests-1) heading,
the record [0021](adr/0021-links.md), `[code](gone.md)` and
the [web](https://example.com/gone).

## Tests

## Tests
";

const LINKED_FILES: &[&str] = &["doc/my notes.md", "doc/adr/0021-links.md", "src/main.rs"];

/// A file that git ignores.
const IGNORED_FILE: &str = "doc/ignored.md";

const DOCUMENT_FAULTS: &[Fault] = &[
    Fault {
        name: "a link to a file that is not there",
        good: "my%20notes.md",
        bad: "my%20note.md",
        expected: &[(3, LintRule::DeadLink)],
    },
    Fault {
        name: "a link in another case than the file",
        good: "my%20notes.md",
        bad: "My%20notes.md",
        expected: &[(3, LintRule::DeadLink)],
    },
    Fault {
        name: "a link to an ignored file",
        good: "my%20notes.md",
        bad: "ignored.md",
        expected: &[(3, LintRule::DeadLink)],
    },
    Fault {
        name: "a link to a heading that is not there",
        good: "#tests-1",
        bad: "#tests-2",
        expected: &[(4, LintRule::BrokenAnchor)],
    },
    Fault {
        name: "another number than that of the record",
        good: "[0021]",
        bad: "[0012]",
        expected: &[(5, LintRule::WrongRecordNumber)],
    },
];

/// The index of a folder with the files of `INDEXED_FILES`, in a repository whose instruction
/// files have the name `HINTS.md`.
const GOOD_INDEX: &str = "\
# feed/

| File         | What          | When to open      |
| ------------ | ------------- | ----------------- |
| `log.rs`     | The log       | Writing a line    |
| `log/`       | The last line | Reading the line  |
| `read.rs`    | The reader    | Reading a feed    |
| `data/a.csv` | A feed        | Testing the input |
";

/// The files of the folder with their texts. `log/` needs a row, because `latest.rs` is no
/// test, and `read/` needs none. `data/` has no index, so its file needs a row.
const INDEXED_FILES: &[(&str, &str)] = &[
    ("HINTS.md", ""),
    ("feed/log.rs", ""),
    (
        "feed/log/HINTS.md",
        "| File | What | When to open |\n| - | - | - |\n| `latest.rs` | a | b |\n",
    ),
    ("feed/log/latest.rs", ""),
    ("feed/read.rs", ""),
    (
        "feed/read/HINTS.md",
        "| File | What | When to open |\n| - | - | - |\n| `tests.rs` | a | b |\n",
    ),
    ("feed/read/tests.rs", ""),
    ("feed/data/a.csv", ""),
    ("feed/ignored.md", ""),
];

const INDEX_FAULTS: &[Fault] = &[
    Fault {
        name: "a row for another file than the one that is there",
        good: "`data/a.csv`",
        bad: "`data/b.csv`",
        expected: &[
            (8, LintRule::DanglingIndexRow),
            (8, LintRule::MissingIndexRow),
        ],
    },
    Fault {
        name: "no row for a folder with an index",
        good: "| `log/`       | The last line | Reading the line  |\n",
        bad: "",
        expected: &[(7, LintRule::MissingIndexRow)],
    },
    Fault {
        name: "a row for an ignored file",
        good: "| `log.rs` ",
        bad: "| `ignored.md` | a | b |\n| `log.rs` ",
        expected: &[(5, LintRule::DanglingIndexRow)],
    },
    Fault {
        name: "a table with other columns, which is no index",
        good: "When to open",
        bad: "Owner",
        expected: &[],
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

/// Writes `text` into the file `path` of `repository`, and makes the folders above it.
fn write_file(repository: &Path, path: &str, text: &str) {
    let path = repository.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn each_fault_is_reported_at_its_line() {
    let git = Git::find().unwrap();
    let tmp = TempDir::new().unwrap();
    let repository = tmp.path().join("feed");
    make_repository(&git, &repository);
    for file in LINKED_FILES.iter().chain([&IGNORED_FILE]) {
        write_file(&repository, file, "");
    }
    for (file, text) in INDEXED_FILES {
        write_file(&repository, file, text);
    }
    write_file(&repository, ".gitignore", "ignored.md\n");

    let inputs = [
        ("artifacts/feed-plan.md", GOOD_PLAN, PLAN_FAULTS),
        ("doc/guide.md", GOOD_DOCUMENT, DOCUMENT_FAULTS),
        ("feed/HINTS.md", GOOD_INDEX, INDEX_FAULTS),
    ];
    for (file, good_text, faults) in inputs {
        let lint_text = |text: &str| {
            write_file(&repository, file, text);
            let report = lint(&git, &repository, &[PathBuf::from(".")]).unwrap();
            lines_and_rules(&report, Path::new(file))
        };
        assert_eq!(lint_text(good_text), [], "{file}");
        for fault in faults {
            assert!(good_text.contains(fault.good), "{}", fault.name);
            let text = good_text.replacen(fault.good, fault.bad, 1);
            assert_eq!(lint_text(&text), fault.expected, "{}", fault.name);
        }
        // The next kind is checked beside a good file of this one.
        write_file(&repository, file, good_text);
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
