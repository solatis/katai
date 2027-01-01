//! The tests of the linter. Most run on real files in scratch repositories, one runs on drawn
//! texts, and three read files of this repository.

use proptest::prelude::*;
use proptest::sample::Index;

use super::*;
use crate::git_queries::tests::commit_all;
use crate::lint::plan::PLAN_TABLES;
use crate::repository_location::tests::{make_repository, run_git, write_file};
use crate::settings::format_name_list;
use std::fs;
use tempfile::TempDir;

/// A plan that breaks no rule.
const GOOD_PLAN: &str = "\
Branch: feed-lint
Base: master
Needs: none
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
        name: "two wrong lines of a header",
        good: "Base: master\nNeeds: none\nPR title: feat(feed): check the feed\n",
        bad: "Base:\nNeeds: none\nTitle: feat(feed): check the feed\n",
        expected: &[
            (2, LintRule::InvalidPlanHeader),
            (4, LintRule::InvalidPlanHeader),
            // The missing title belongs above the first heading.
            (6, LintRule::InvalidPlanHeader),
        ],
    },
    Fault {
        name: "no heading of the first table",
        good: "## New types, stored values and settings\n\nNone.\n\n",
        bad: "",
        // The last line of the plan.
        expected: &[(14, LintRule::InvalidPlanTables)],
    },
    Fault {
        name: "a part without its table",
        good: "None.\n",
        bad: "Nothing.\n",
        expected: &[(10, LintRule::InvalidPlanTables)],
    },
    Fault {
        name: "the parts in another order, and a table with another column",
        good: "## New types, stored values and settings\n\nNone.\n\n## Tests\n\n| Test | The failure that it finds | Who meets it |\n",
        bad: "## Tests\n\nNone.\n\n## New types, stored values and settings\n\n| Name | Without it | What is lost |\n",
        expected: &[
            (10, LintRule::InvalidPlanTables),
            (16, LintRule::InvalidPlanTables),
        ],
    },
    Fault {
        name: "a table without a row",
        good: "| `a`  | `x` \\| `y` is lost       | the reader   |\n",
        bad: "",
        expected: &[(16, LintRule::InvalidPlanTables)],
    },
    Fault {
        name: "an empty cell",
        good: "| the reader   |",
        bad: "|              |",
        expected: &[(18, LintRule::EmptyPlanTableCell)],
    },
];

/// A document that breaks no rule, in a repository with the files of `LINKED_FILES`.
const GOOD_DOCUMENT: &str = "\
# Guide

[Notes](my%20notes.md), [a line](../src/main.rs#L1) and [a folder](/src).
[A repository](/library) inside this one.
<A title=\"a name=x\" name=\"words\"></A> The [words](#words), the [second](#tests-1) heading,
the record [0021](adr/0021-links.md), `[code](gone.md)` and
the [web](https://example.com/gone).

## Tests

## Tests
";

/// Files beside the document, to most of which it links. `test-plan.md` ends as the name of a
/// plan does, and is a document, because it lies outside the folder of the plans.
const LINKED_FILES: &[&str] = &[
    "doc/my notes.md",
    "doc/adr/0021-links.md",
    "src/main.rs",
    "doc/test-plan.md",
];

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
        expected: &[(5, LintRule::BrokenAnchor)],
    },
    Fault {
        name: "another number than that of the record",
        good: "[0021]",
        bad: "[0012]",
        expected: &[(6, LintRule::WrongRecordNumber)],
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
/// test. `read/` needs none, because it holds only the tests of `read.rs`. `data/` has no
/// index, so its file needs a row. The instruction files of the root and of `doc/` are never
/// indexes, also with the table of one.
const INDEXED_FILES: &[(&str, &str)] = &[
    (
        "HINTS.md",
        "| File | What | When to open |\n| - | - | - |\n| `gone.rs` | a | b |\n",
    ),
    (
        "doc/HINTS.md",
        "| File | What | When to open |\n| - | - | - |\n| `gone.rs` | a | b |\n",
    ),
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
        // The last row of the table.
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
const SOURCE_FAULTS: &[Fault] = &[
    Fault {
        name: "a number that the list does not have",
        good: "// 2. read under",
        bad: "// 3. read under",
        expected: &[
            (3, LintRule::UnreferencedCommentStep),
            (10, LintRule::InvalidCommentStepReference),
        ],
    },
    Fault {
        name: "a number below the first of the list",
        good: "// 403 says",
        bad: "// 0. That says",
        expected: &[(7, LintRule::InvalidCommentStepReference)],
    },
];

/// Sources that break no rule, each with a quirk of its language. Most have something that
/// looks like a comment, like the start of a string or like the end of a body, and where the
/// linter misreads it, a number is lost or is one too many. In the others a numbered list
/// documents a function or a member, so no line comes back to its numbers.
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
    (
        "src/members.py",
        "class A(metaclass=B):\n    # 1. The list of a member.\n    # 2. It is above it.\n    a = 1\n",
    ),
    (
        "src/members.rs",
        "impl<T> A<T>\nwhere\n    T: B,\n{\n    // 1. The list of a member.\n    // 2. It is above it.\n    fn a() {}\n}\n",
    ),
    (
        "src/regex.js",
        "function a() {\n    // 1. We open.\n    // 2. We read.\n\n    // 1. open\n    a(b / 2, /[/`]\\/\"/g);\n    // 2. read\n    return /`/;\n}\n",
    ),
    (
        "src/escaped_quote.sh",
        "# 1. We open.\n# 2. We read.\n\n# 1. open\na $'\\''\n# 2. read\nb\n",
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
    make_repository(&git, &repository.join("library"));

    let inputs = [
        ("artifacts/feed-plan.md", GOOD_PLAN, PLAN_FAULTS),
        ("doc/guide.md", GOOD_DOCUMENT, DOCUMENT_FAULTS),
        ("feed/HINTS.md", GOOD_INDEX, INDEX_FAULTS),
        ("src/feed.rs", GOOD_SOURCE, SOURCE_FAULTS),
    ];
    let input = LintInput::Paths(vec![PathBuf::from(".")]);
    for (file, good_text, faults) in inputs {
        let lint_text = |text: &str| {
            write_file(&repository, file, text);
            let report = lint(&git, &repository, &input).unwrap();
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

    // A named file is checked also where git ignores it, and it can link to itself.
    write_file(
        &repository,
        IGNORED_FILE,
        "# Words\n\n[a](#words) [b](#gone)\n",
    );
    let input = LintInput::Paths(vec![PathBuf::from(IGNORED_FILE)]);
    let report = lint(&git, &repository, &input).unwrap();
    assert_eq!(
        lines_and_rules(&report.diagnostics, Path::new(IGNORED_FILE)),
        [(3, LintRule::BrokenAnchor)]
    );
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
    /// One comment names two steps, with this text between the two numbers.
    TwoInOne(Index, &'static str),
    Dropped(Index),
    AllDropped,
    Doubled(Index),
    Swapped(Index),
    /// The reference gets the number of the step beside it.
    Renumbered(Index),
}

fn drawn_damage() -> impl Strategy<Value = Damage> {
    let separator =
        proptest::sample::select(&[". and ", ", ", " & ", "/", " + ", "-", ". or ", " to "]);
    prop_oneof![
        Just(Damage::None),
        any::<Index>().prop_map(Damage::ItemTaken),
        any::<Index>().prop_map(Damage::WordsLost),
        (any::<Index>(), separator).prop_map(|(i, separator)| Damage::TwoInOne(i, separator)),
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
        Damage::TwoInOne(i, separator) => {
            let at = i.index(steps - 1);
            references[at] = format!("{}{separator}{}. start", at + 1, at + 2);
            references.remove(at + 1);
            // The comment counts for both steps, so neither is without one.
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
            // Two references then have one number, and the diagnostic is on the second.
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
    /// It runs on texts alone, because each case would need a repository otherwise. It writes a
    /// body with a list and its references, damages both, and notes the line of each, so that
    /// the expected diagnostics can name their lines.
    #[test]
    fn a_damaged_list_of_steps_is_found(
        (ending, marker) in proptest::sample::select(LANGUAGES),
        steps in 3usize..7,
        // One for each reference: six steps at most, and one reference that is doubled.
        code in proptest::collection::vec(drawn_code(), 7),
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
            // It stands below code and its first number does not come back, so it is no list. A
            // block with two items is no reference either.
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
        let found = check_comments(&file, syntax, &lines.join("\n"));
        let mut diagnostics: Vec<_> = found.into_iter().map(|d| d.diagnostic).collect();
        diagnostics.sort_by_key(|d| d.line);
        prop_assert_eq!(lines_and_rules(&diagnostics, &file), expected, "{}", lines.join("\n"));
    }
}

/// The index of `feed/` in `only_what_changed_is_reported`. It has no row for `old.rs`. That is
/// an old fault, which was there before the change.
const OLD_INDEX: &str = "\
| File      | What       | When to open   |
| --------- | ---------- | -------------- |
| `log.rs`  | The log    | Writing a line |
| `gone.rs` | The reader | Reading a feed |
";

const THREE_STEPS: &str = "\
fn read_feed() {
    // 1. We open it.
    // 2. We read it.
    // 3. We close it.

    // 1. open
    open();

    // 2. read
    read();

    // 3. close
    close();
}
";

/// The index of `store/`. Before the change `first/` has no index and `lost/` has one.
const STORE_INDEX: &str = "\
| File         | What | When to open |
| ------------ | ---- | ------------ |
| `first/a.rs` | a    | b            |
| `lost/`      | a    | b            |
";

/// The index of `first/` and of `lost/`.
const INNER_INDEX: &str = "\
| File   | What | When to open |
| ------ | ---- | ------------ |
| `a.rs` | a    | b            |
";

/// Writes the files from before the change of `only_what_changed_is_reported`. The empty file of
/// the root gives the instruction files their name, and the empty one of `store/first/` is no
/// index yet. `wrong` is a source whose list has a fault, and `index_of_tests` the index of
/// `feed/log/`.
fn write_old_files(repository: &Path, wrong: &str, index_of_tests: &str) {
    let number_behind_code = THREE_STEPS.replace(
        "    // 3. close\n    close();\n",
        "    close(); // 3. close\n",
    );
    for (path, text) in [
        ("HINTS.md", ""),
        ("feed/HINTS.md", OLD_INDEX),
        ("feed/old.rs", ""),
        ("feed/gone.rs", ""),
        ("feed/log.rs", ""),
        ("feed/log/HINTS.md", index_of_tests),
        ("feed/log/tests.rs", ""),
        ("store/HINTS.md", STORE_INDEX),
        ("store/first/HINTS.md", ""),
        ("store/first/a.rs", ""),
        ("store/lost/HINTS.md", INNER_INDEX),
        ("store/lost/a.rs", ""),
        ("src/old_fault.rs", wrong),
        ("src/fault_below.rs", wrong),
        ("src/middle_gone.rs", THREE_STEPS),
        ("src/last_gone.rs", THREE_STEPS),
        ("src/list_gone.rs", THREE_STEPS),
        ("src/item_gone.rs", THREE_STEPS),
        ("src/trailing_gone.rs", &number_behind_code),
        ("src/renamed.rs", wrong),
    ] {
        write_file(repository, path, text);
    }
}

/// Changes the files of `only_what_changed_is_reported` on the disk. `wrong` is the source with
/// a fault in its list that `write_old_files` wrote.
fn change_files(repository: &Path, wrong: &str) {
    let write = |path: &str, text: &str| write_file(repository, path, text);
    // Beside an old fault, and in the comments of its list.
    write("src/old_fault.rs", &wrong.replace("open();", "open_it();"));
    let changed = wrong.replace("// 3. close\n", "// 3. close it\n");
    write("src/fault_below.rs", &changed);
    // A number goes: in the middle, at the end with its code, and out of the list.
    let without = |part: &str| THREE_STEPS.replace(part, "");
    write("src/middle_gone.rs", &without("    // 2. read\n"));
    let last = "\n    // 3. close\n    close();\n";
    write("src/last_gone.rs", &without(last));
    write("src/item_gone.rs", &without("    // 2. We read it.\n"));
    // The whole list goes.
    let all_items = "    // 1. We open it.\n    // 2. We read it.\n    // 3. We close it.\n\n";
    write("src/list_gone.rs", &without(all_items));
    // A number goes that stood behind code.
    let close = "    // 3. close\n    close();\n";
    let uncommented = THREE_STEPS.replace(close, "    close();\n");
    write("src/trailing_gone.rs", &uncommented);
    write("src/new.rs", wrong);
    // An index comes, and one goes.
    write("store/first/HINTS.md", INNER_INDEX);
    fs::remove_file(repository.join("store/lost/HINTS.md")).unwrap();
}

/// New files that the linter cannot check, or that can hold no fault.
const FILES_WITHOUT_A_CHECK: [(&str, &[u8]); 7] = [
    ("Dockerfile", b"FROM scratch\n"),
    ("feed.zig", b"const a = 1;\n"),
    // Latin-1, where one byte is a letter.
    ("latin.md", b"caf\xe9\n"),
    ("latin.rs", b"// caf\xe9\n"),
    ("LICENSE", b"Do what you like.\n"),
    ("feed.lock", b"a = 1\n"),
    ("feed.png", b"\x89PNG\x00"),
];

/// Those of `FILES_WITHOUT_A_CHECK` that can hold a fault.
const UNCHECKED_FILES: [&str; 4] = ["Dockerfile", "feed.zig", "latin.md", "latin.rs"];

#[test]
fn only_what_changed_is_reported() {
    // One commit has files with old faults and files without one. The branch then changes them,
    // first in a commit and then on the disk alone.

    let git = Git::find().unwrap();
    let tmp = TempDir::new().unwrap();
    let repository = tmp.path().join("feed");
    make_repository(&git, &repository);
    let write = |path: &str, text: &str| write_file(&repository, path, text);
    let wrong = THREE_STEPS.replace("// 2. We", "// 4. We");
    let index_of_tests = OLD_INDEX
        .replace("`log.rs`", "`tests.rs`")
        .replace("| `gone.rs` | The reader | Reading a feed |\n", "");
    write_old_files(&repository, &wrong, &index_of_tests);
    commit_all(&git, &repository);
    run_git(&git, &repository, &["checkout", "-q", "-b", "base"]);
    run_git(&git, &repository, &["checkout", "-q", "-b", "work"]);

    // The base goes on and repairs a fault. The branch still has it and did not cause it.
    run_git(&git, &repository, &["checkout", "-q", "base"]);
    write("src/old_fault.rs", THREE_STEPS);
    commit_all(&git, &repository);
    run_git(&git, &repository, &["checkout", "-q", "work"]);

    // Committed: a file without a row, one that is gone while its row stays, a folder that held
    // only tests until now, and a source with an old fault that only gets another name.
    write("feed/new.rs", "");
    fs::remove_file(repository.join("feed/gone.rs")).unwrap();
    write("feed/log/line.rs", "");
    fs::rename(
        repository.join("src/renamed.rs"),
        repository.join("src/new_name.rs"),
    )
    .unwrap();
    commit_all(&git, &repository);

    // On the disk alone.
    change_files(&repository, &wrong);
    for (path, bytes) in FILES_WITHOUT_A_CHECK {
        fs::write(repository.join(path), bytes).unwrap();
    }

    let lint_since = |base: &str| {
        let input = LintInput::DiffBase(base.to_owned());
        lint(&git, &repository, &input)
    };
    // A base with a slip of the key is no clean result.
    let failed = lint_since("bsae").unwrap_err();
    assert!(
        matches!(&failed, LintError::UnknownBase { base } if base == "bsae"),
        "{failed}"
    );
    let lint_change = || {
        let report = lint_since("base").unwrap();
        let root = resolve_folder(&repository).unwrap();
        let from_root = |file: &PathBuf| path_from(Path::new(root.as_str()), file);
        let unchecked: Vec<_> = report.unchecked_files.iter().map(from_root).collect();
        assert_eq!(unchecked, UNCHECKED_FILES);
        let of_diagnostic = |d: &LintDiagnostic| (from_root(&d.file), d.line, d.rule);
        report
            .diagnostics
            .iter()
            .map(of_diagnostic)
            .collect::<Vec<_>>()
    };
    let no_reference = LintRule::UnreferencedCommentStep;
    let wrong_reference = LintRule::InvalidCommentStepReference;
    // Each source has one change at most, and only what that change can have caused is here.
    let elsewhere = [
        // The item with the number 4 makes a gap, and no line comes back to it. The comment of
        // step 2 falls into the gap, which has its diagnostic already.
        ("src/fault_below.rs", 3, LintRule::InvalidCommentStepList),
        ("src/fault_below.rs", 3, no_reference),
        ("src/item_gone.rs", 3, LintRule::InvalidCommentStepList),
        ("src/last_gone.rs", 4, no_reference),
        ("src/list_gone.rs", 2, wrong_reference),
        ("src/list_gone.rs", 5, wrong_reference),
        ("src/list_gone.rs", 8, wrong_reference),
        ("src/middle_gone.rs", 3, no_reference),
        ("src/new.rs", 3, LintRule::InvalidCommentStepList),
        ("src/new.rs", 3, no_reference),
        ("src/trailing_gone.rs", 4, no_reference),
        // The missing rows are those of `first/` and of `lost/a.rs`.
        ("store/HINTS.md", 4, LintRule::MissingIndexRow),
        ("store/HINTS.md", 4, LintRule::MissingIndexRow),
    ];
    let expect = |in_index: &[(&str, usize, LintRule)]| -> Vec<(String, usize, LintRule)> {
        let all = in_index.iter().chain(&elsewhere);
        all.map(|(file, line, rule)| ((*file).to_owned(), *line, *rule))
            .collect()
    };
    // No index changed. The missing rows are those of `log/` and `new.rs`, and in the index of
    // `log/` that of `line.rs`.
    let in_index = [
        ("feed/HINTS.md", 4, LintRule::DanglingIndexRow),
        ("feed/HINTS.md", 4, LintRule::MissingIndexRow),
        ("feed/HINTS.md", 4, LintRule::MissingIndexRow),
        ("feed/log/HINTS.md", 3, LintRule::MissingIndexRow),
    ];
    assert_eq!(lint_change(), expect(&in_index));

    // An index that changed is checked whole, so the old fault in it counts now. The file
    // `untracked.rs` has its row before `git add`.
    write("feed/untracked.rs", "");
    write(
        "feed/HINTS.md",
        &OLD_INDEX.replace(
            "| `gone.rs` | The reader | Reading a feed |\n",
            "| `new.rs`, `untracked.rs` | The reader | Reading a feed |\n| `log/` | The line | Reading a line |\n",
        ),
    );
    write(
        "feed/log/HINTS.md",
        &format!("{index_of_tests}| `line.rs` | The line | Reading a line |\n"),
    );
    let in_index = [("feed/HINTS.md", 5, LintRule::MissingIndexRow)];
    assert_eq!(lint_change(), expect(&in_index));
}

#[test]
fn katai_passes_its_own_linter() {
    let git = Git::find().unwrap();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The untracked folders that a developer has beside these do not count.
    let paths = ["AGENTS.md", ".github", "doc", "skills", "stages", "crates"];
    let input = LintInput::Paths(paths.map(PathBuf::from).to_vec());
    let report = lint(&git, &repository, &input).unwrap();
    assert_eq!(report.diagnostics, []);
}

#[test]
fn each_cited_title_stands_in_its_file() {
    let standards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/katai-standards");
    // One of the lint rules for each citation.
    for rule in [
        LintRule::DeadLink,
        LintRule::WrongRecordNumber,
        LintRule::MissingIndexRow,
        LintRule::InvalidCommentStepList,
    ] {
        let (file, title) = rule.citation().unwrap();
        let text = fs::read_to_string(standards.join(file)).unwrap();
        assert!(text.contains(&format!("- **{title}.**")), "{file}: {title}");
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
        let form = format!("below `## {heading}` with the columns {others} and `{last}`.");
        assert!(document.contains(&form), "{form}");
    }
}
