//! The tests of the linter, on real files in scratch repositories.

use proptest::prelude::*;
use proptest::sample::Index;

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

const GOOD_SOURCE: &str = "\
fn read_feed() {
    // 1. We open the feed.
    // 2. We read it under the lock, because another reader can change it.

    // 1. open the feed
    open();
    // 403 says that the feed is closed.
    close();

    // 2. read under the lock
    read();
}
";

/// The other faults are those of `a_damaged_list_of_steps_is_found`.
const SOURCE_FAULTS: &[Fault] = &[Fault {
    name: "a number that the list does not have",
    good: "// 2. read under",
    bad: "// 3. read under",
    expected: &[
        (3, LintRule::UnreferencedCommentStep),
        (10, LintRule::InvalidCommentStepReference),
    ],
}];

/// Sources that break no rule, each with a quirk of its language that looks like a comment or
/// like the start of a string. Where the scanner misreads it, a number is lost or is one too
/// many.
const QUIRKY_SOURCES: &[(&str, &str)] = &[
    (
        "src/string.go",
        "func a() {\n\t// 1. We open.\n\t// 2. We read.\n\n\t// 1. open\n\ta(\"\\\"// 7. b\")\n\tb(`\n\t// 8. c\n\t`)\n\t// 2. read\n\tc()\n}\n",
    ),
    (
        "src/raw_string.rs",
        "fn a() {\n    // 1. We open.\n    // 2. We read.\n\n    // 1. open\n    a(r#\"\"\n    // 7. b\n    \"#);\n    // 2. read\n    c();\n}\n",
    ),
    (
        "src/lifetime.rs",
        "fn a() {\n    // 1. We open.\n    // 2. We read.\n\n    // 1. open\n    a::<'static>('\"', '\\'');\n    // 2. read\n    c();\n}\n",
    ),
    (
        "src/heredoc.sh",
        "# 1. We open.\n# 2. We read.\n\n# 1. open\ncat <<'EOF'\n# 7. it's\nEOF\necho $# a#b\n# 2. read\nc\n",
    ),
    (
        "src/function.py",
        "def a():\n    # 1. We open.\n    # 2. We read.\n\n    # 1. open\n    a()\n\n    # 1. The list of a function.\n    # 2. It is above it.\n    def b():\n        pass\n\n    # 2. read\n    c()\n",
    ),
    (
        "src/preprocessor.c",
        "void a(void) {\n    // 1. We open.\n    // 2. We read.\n\n    // 1. open\n    a();\n#ifdef B\n    b();\n#endif\n    // 2. read\n    c();\n}\n",
    ),
    (
        "src/members.hpp",
        "class A\n{\npublic:\n    // 1. The list of a member.\n    // 2. It is above it.\n    void a();\n};\n",
    ),
];

/// Returns the line and the rule of each of `diagnostics`, and checks that each is on `file`.
fn lines_and_rules(diagnostics: &[LintDiagnostic], file: &Path) -> Vec<(usize, LintRule)> {
    diagnostics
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
    for (file, text) in INDEXED_FILES.iter().chain(QUIRKY_SOURCES) {
        write_file(&repository, file, text);
    }
    write_file(&repository, ".gitignore", "ignored.md\n");

    let inputs = [
        ("artifacts/feed-plan.md", GOOD_PLAN, PLAN_FAULTS),
        ("doc/guide.md", GOOD_DOCUMENT, DOCUMENT_FAULTS),
        ("feed/HINTS.md", GOOD_INDEX, INDEX_FAULTS),
        ("src/feed.rs", GOOD_SOURCE, SOURCE_FAULTS),
    ];
    for (file, good_text, faults) in inputs {
        let lint_text = |text: &str| {
            write_file(&repository, file, text);
            let report = lint(&git, &repository, &[PathBuf::from(".")]).unwrap();
            lines_and_rules(&report.diagnostics, Path::new(file))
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

/// An ending of each group of languages, with the marker of its line comment.
const LANGUAGES: &[(&str, &str)] = &[
    ("rs", "//"),
    ("go", "//"),
    ("cpp", "//"),
    ("java", "//"),
    ("cs", "//"),
    ("ts", "//"),
    ("py", "#"),
    ("sh", "#"),
    ("toml", "#"),
    ("hs", "--"),
    ("sql", "--"),
    ("lua", "--"),
    ("clj", ";;"),
    ("erl", "%"),
];

/// A damage to a body whose list and references are right. An index picks the step.
#[derive(Clone, Debug)]
enum Damage {
    None,
    ItemTaken(Index),
    WordsLost(Index),
    TwoInOne(Index),
    Dropped(Index),
    AllDropped,
    Doubled(Index),
    Swapped(Index),
    /// The reference gets the number of the step beside it.
    Renumbered(Index),
}

fn drawn_damage() -> impl Strategy<Value = Damage> {
    prop_oneof![
        Just(Damage::None),
        any::<Index>().prop_map(Damage::ItemTaken),
        any::<Index>().prop_map(Damage::WordsLost),
        any::<Index>().prop_map(Damage::TwoInOne),
        any::<Index>().prop_map(Damage::Dropped),
        Just(Damage::AllDropped),
        any::<Index>().prop_map(Damage::Doubled),
        any::<Index>().prop_map(Damage::Swapped),
        any::<Index>().prop_map(Damage::Renumbered),
    ]
}

/// A line of the code of a step, before its indent.
#[derive(Clone, Copy, Debug)]
enum CodeLine {
    Plain,
    /// Its string holds the marker of a comment with a number.
    WithString,
    /// It is in a nested body.
    Nested,
}

fn drawn_code() -> impl Strategy<Value = Vec<CodeLine>> {
    let line = proptest::sample::select(&[CodeLine::Plain, CodeLine::WithString, CodeLine::Nested]);
    // A nested line needs a line above it that opens its body.
    proptest::collection::vec(line, 0..=3).prop_map(|mut lines| {
        lines.insert(0, CodeLine::Plain);
        lines
    })
}

/// A place in a drawn body at which a diagnostic is expected.
#[derive(Clone, Copy)]
enum Place {
    /// An item of the list, from 0 in the list as it is written.
    Item(usize),
    /// A reference, from 0 among those that are written.
    Reference(usize),
}

/// Applies `damage` to the numbers of a list and to the start of each of its references, and
/// returns the diagnostics that it has to give.
fn damage_steps(
    damage: &Damage,
    items: &mut Vec<usize>,
    references: &mut Vec<String>,
) -> Vec<(Place, LintRule)> {
    use LintRule::{InvalidCommentStepList, InvalidCommentStepReference, UnreferencedCommentStep};
    let steps = items.len();
    match damage {
        Damage::None => vec![],
        // Without its first or last item a list has no gap.
        Damage::ItemTaken(i) => {
            let at = 1 + i.index(steps - 2);
            items.remove(at);
            vec![(Place::Item(at), InvalidCommentStepList)]
        }
        Damage::WordsLost(i) => {
            let at = i.index(steps);
            references[at] = format!("{}.", at + 1);
            vec![(Place::Reference(at), InvalidCommentStepReference)]
        }
        Damage::TwoInOne(i) => {
            let at = i.index(steps - 1);
            references[at] = format!("{}. and {}. start", at + 1, at + 2);
            references.remove(at + 1);
            vec![(Place::Reference(at), InvalidCommentStepReference)]
        }
        Damage::Dropped(i) => {
            let at = i.index(steps);
            references.remove(at);
            vec![(Place::Item(at), UnreferencedCommentStep)]
        }
        Damage::AllDropped => {
            references.clear();
            vec![(Place::Item(0), UnreferencedCommentStep)]
        }
        Damage::Doubled(i) => {
            let at = i.index(steps);
            references.insert(at, references[at].clone());
            vec![(Place::Reference(at + 1), InvalidCommentStepReference)]
        }
        Damage::Swapped(i) => {
            let at = i.index(steps - 1);
            references.swap(at, at + 1);
            vec![(Place::Reference(at + 1), InvalidCommentStepReference)]
        }
        Damage::Renumbered(i) => {
            let at = i.index(steps);
            let (beside, second) = if at + 1 < steps {
                (at + 1, at + 1)
            } else {
                (at - 1, at)
            };
            references[at] = references[beside].clone();
            vec![
                (Place::Item(at), UnreferencedCommentStep),
                (Place::Reference(second), InvalidCommentStepReference),
            ]
        }
    }
}

proptest! {
    /// It runs on texts alone, because each case would need a repository otherwise.
    #[test]
    fn a_damaged_list_of_steps_is_found(
        (ending, marker) in proptest::sample::select(LANGUAGES),
        steps in 3usize..7,
        code in proptest::collection::vec(drawn_code(), 8),
        has_note in any::<bool>(),
        damage in drawn_damage(),
    ) {
        let mut items: Vec<usize> = (1..=steps).collect();
        let mut references: Vec<String> = items.iter().map(|n| format!("{n}. start")).collect();
        let damages = damage_steps(&damage, &mut items, &mut references);

        let mut lines = vec!["begin".to_owned()];
        let mut item_lines = Vec::new();
        let mut reference_lines = Vec::new();
        for number in &items {
            lines.push(format!("    {marker} {number}. We do it,"));
            item_lines.push(lines.len());
            lines.push(format!("    {marker}    because it has to be done."));
        }
        lines.push(String::new());
        for (reference, code) in references.iter().zip(&code) {
            lines.push(format!("    {marker} {reference}"));
            reference_lines.push(lines.len());
            lines.extend(code.iter().map(|line| match line {
                CodeLine::Plain => "    work".to_owned(),
                CodeLine::WithString => format!("    work \"{marker} 9. no comment\""),
                CodeLine::Nested => "        work".to_owned(),
            }));
        }
        if has_note {
            // It stands below code and its first number does not come back, so it is no list.
            lines.push("    work".to_owned());
            lines.push(format!("    {marker} 1. One reason."));
            lines.push(format!("    {marker} 2. Another reason."));
        }
        lines.push("    work".to_owned());
        lines.push("end".to_owned());

        let mut expected: Vec<(usize, LintRule)> = damages
            .into_iter()
            .map(|(place, rule)| match place {
                Place::Item(i) => (item_lines[i], rule),
                Place::Reference(i) => (reference_lines[i], rule),
            })
            .collect();
        expected.sort_by_key(|(line, _)| *line);
        let file = PathBuf::from(format!("feed.{ending}"));
        let syntax = find_comment_syntax(&file).unwrap();
        let mut diagnostics = check_comments(&file, syntax, &lines.join("\n"));
        diagnostics.sort_by_key(|d| d.line);
        prop_assert_eq!(lines_and_rules(&diagnostics, &file), expected, "{}", lines.join("\n"));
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
