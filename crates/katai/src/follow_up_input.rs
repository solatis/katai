//! Composes what a follow-up read gets: what changed since an earlier reading, and around
//! it what the changed lines speak of.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;

use crate::branch_points::{WorkUnitStack, list_files_changed_below};
use crate::check_answers::list_unfenced_lines;
use crate::checks::{CheckTask, StackSnapshot};
use crate::checks_report::{
    ChecksReportError, ChecksReportInput, PresentChange, RebaseOntoChange, UnreadChanges,
    list_present_commits,
};
use crate::event::CommitId;
use crate::files::{artifacts_folder, read_file};
use crate::git_queries::{
    ChangedFile, CommitText, FileLine, find_commit, list_changed_files, read_commit_text,
    read_diff, read_diff_of_files, read_file_at_commit, read_range_diff, search_lines_at_commit,
};
use crate::programs::{Git, GitQueryError};
use crate::steps::format::join_parts;

/// The words that stand before the name in a definition, in the languages that have such a
/// word. In C and Java a function has none, so katai does not find it.
const DEFINITION_WORDS: [&str; 14] = [
    "class",
    "const",
    "def",
    "defn",
    "defn-",
    "deftest",
    "enum",
    "fn",
    "func",
    "function",
    "interface",
    "struct",
    "trait",
    "type",
];

/// The words that can stand before one of `DEFINITION_WORDS`. Any other word there makes
/// the line no definition, as in a sentence that speaks of a class.
const MODIFIERS: [&str; 21] = [
    "abstract",
    "async",
    "declare",
    "default",
    "export",
    "extern",
    "final",
    "inline",
    "internal",
    "local",
    "partial",
    "private",
    "protected",
    "pub",
    "public",
    "readonly",
    "sealed",
    "static",
    "typedef",
    "unsafe",
    "virtual",
];

/// How many definitions of one name the input shows. A name such as `new` can have hundreds.
const MAX_DEFINITIONS_PER_NAME: usize = 3;

/// Says whether `c` can stand in a name of most languages.
fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Says whether `c` can stand in a name of any language. Clojure has names such as
/// `valid-page?`, and JavaScript has `$page`.
fn is_name_char(c: char) -> bool {
    is_identifier_char(c) || matches!(c, '-' | '?' | '!' | '$')
}

/// Returns what stands after the group in parentheses at the start of `text`, or `text`
/// where there is none.
fn skip_parentheses(text: &str) -> &str {
    text.strip_prefix('(')
        .and_then(|inside| inside.split_once(')'))
        .map_or(text, |(_, after)| after)
}

/// Returns the name that the definition at the start of `line` defines, as `parse` for
/// `pub(crate) const fn parse(text: &str)`, or `None` where `line` starts no definition.
fn parse_defined_name(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    // In Clojure the whole definition stands in parentheses.
    rest = rest.strip_prefix('(').unwrap_or(rest);
    let mut is_definition = false;
    loop {
        let end = rest.find(|c| !is_name_char(c)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        // A definition can have two of these words, as `const fn`. A name can be one of
        // them too, as in `def type(text)`, and then no space follows it.
        if DEFINITION_WORDS.contains(&word) && after.starts_with([' ', '\t', '*']) {
            is_definition = true;
            // JavaScript marks a generator by a star, as in `function* pages()`.
            rest = after.trim_start_matches([' ', '\t', '*']);
            if word == "func" {
                // A method of Go has its receiver there, as in `func (p *Page) Next()`.
                rest = skip_parentheses(rest).trim_start();
            }
        } else if is_definition {
            return (!word.is_empty()).then_some(word);
        } else if MODIFIERS.contains(&word) {
            // Rust has `pub(crate)` and `extern "C"`.
            rest = skip_parentheses(after).trim_start();
            if let Some(inside) = rest.strip_prefix('"') {
                rest = inside.split_once('"')?.1.trim_start();
            }
        } else {
            return None;
        }
    }
}

/// Returns how far `line` is indented.
fn measure_indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Finds the definitions of `name` in the source text `text`, as ranges of lines.
fn find_definitions(text: &str, name: &str) -> Vec<Range<usize>> {
    let lines: Vec<&str> = text.lines().collect();
    let find_end = |start: usize| {
        let indent = measure_indent(lines[start]);
        // The definition goes on until a line that is indented no deeper. Some lines stand
        // at the indent of the first one and still belong to it: the bracket that closes
        // the parameters or the body, the `{` that opens the body, and Rust's `where`.
        let belongs = |line: &str| {
            let text = line.trim_start();
            let is_part = text.starts_with([')', ']', '}', '{'])
                || text.split_whitespace().next() == Some("where");
            measure_indent(line) > indent || (measure_indent(line) == indent && is_part)
        };
        (start + 1..lines.len())
            .filter(|i| !lines[*i].trim().is_empty())
            .take_while(|i| belongs(lines[*i]))
            .last()
            .unwrap_or(start)
            + 1
    };
    (0..lines.len())
        .filter(|i| parse_defined_name(lines[*i]) == Some(name))
        .map(|start| start..find_end(start))
        .collect()
}

/// Lists the lines that the diff `diff` takes out or adds, without their marks.
fn list_changed_lines(diff: &str) -> Vec<&str> {
    let mut changed = Vec::new();
    // The header of each file has lines that start with `---` and `+++`. A line that was
    // taken out can look the same, as a comment of SQL does, so the place decides.
    let mut is_in_header = true;
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            is_in_header = true;
        } else if line.starts_with("@@") {
            is_in_header = false;
        } else if !is_in_header {
            changed.extend(line.strip_prefix(['+', '-']));
        }
    }
    changed
}

/// The names that stand in the changed lines.
#[derive(Default)]
struct ChangedNames {
    /// Every word that could be a name.
    words: BTreeSet<String>,
    /// Those with a `(` behind them, which are most likely functions.
    called: BTreeSet<String>,
}

/// Lists the names in `lines`.
fn list_names<'a>(lines: impl IntoIterator<Item = &'a str>) -> ChangedNames {
    let mut names = ChangedNames::default();
    let is_name = |word: &&str| word.starts_with(|c: char| !c.is_numeric() && is_name_char(c));
    for line in lines {
        // `a-b` is one name in Clojure and a subtraction elsewhere, so both readings count.
        // A reading that names nothing has no definition.
        let whole = line.split(|c| !is_name_char(c)).filter(is_name);
        let parts = line.split(|c| !is_identifier_char(c)).filter(is_name);
        names.words.extend(whole.chain(parts).map(str::to_owned));
        let before_parentheses = line.match_indices('(').filter_map(|(i, _)| {
            line[..i]
                .rsplit(|c| !is_identifier_char(c))
                .next()
                .filter(is_name)
        });
        names.called.extend(before_parentheses.map(str::to_owned));
    }
    names
}

/// A definition that a changed line names.
struct Definition {
    path: String,
    /// The lines of the file, from 0.
    lines: Range<usize>,
    text: String,
}

/// The functions, tests and types that the changed lines name.
struct NamedDefinitions {
    definitions: Vec<Definition>,
    /// The names that have more definitions than `definitions` holds.
    incomplete: Vec<String>,
    /// The names of functions of which katai found no definition.
    missing: Vec<String>,
}

/// Returns the extended regular expression of git that each definition matches, and some
/// other lines too.
fn format_definition_pattern() -> String {
    format!(
        "(^|[^[:alnum:]_])({})[[:space:]*]",
        DEFINITION_WORDS.join("|")
    )
}

/// Reads the definitions of `names` from the files at `commit`. Of a name with many
/// definitions, those in `changed_paths` come first.
fn read_definitions(
    git: &Git,
    folder: &Path,
    commit: &CommitId,
    names: &ChangedNames,
    changed_paths: &BTreeSet<String>,
) -> Result<NamedDefinitions, ChecksReportError> {
    let found = search_lines_at_commit(git, folder, commit, &format_definition_pattern())
        .map_err(ChecksReportError::Git)?;
    // The paths of each name, those of the changed files first.
    let mut paths_by_name: BTreeMap<&str, BTreeSet<(bool, &str)>> = BTreeMap::new();
    for FileLine { path, text } in &found {
        if let Some(name) = parse_defined_name(text).filter(|name| names.words.contains(*name)) {
            let is_unchanged = !changed_paths.contains(path);
            paths_by_name
                .entry(name)
                .or_default()
                .insert((is_unchanged, path));
        }
    }

    let mut definitions = Vec::new();
    let mut incomplete = Vec::new();
    for (name, paths) in &paths_by_name {
        let mut of_name = Vec::new();
        for (_, path) in paths.iter().take(MAX_DEFINITIONS_PER_NAME) {
            let bytes =
                read_file_at_commit(git, folder, commit, path).map_err(ChecksReportError::Git)?;
            let text = String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned();
            let file_lines: Vec<&str> = text.lines().collect();
            of_name.extend(
                find_definitions(&text, name)
                    .into_iter()
                    .map(|lines| Definition {
                        path: (*path).to_owned(),
                        text: file_lines[lines.clone()].join("\n"),
                        lines,
                    }),
            );
        }
        // Each path has one definition at least, and a file can have several.
        if paths.len().max(of_name.len()) > MAX_DEFINITIONS_PER_NAME {
            incomplete.push((*name).to_owned());
        }
        of_name.truncate(MAX_DEFINITIONS_PER_NAME);
        definitions.extend(of_name);
    }
    let missing = names
        .called
        .iter()
        .filter(|name| !paths_by_name.contains_key(name.as_str()))
        .cloned()
        .collect();
    Ok(NamedDefinitions {
        definitions,
        incomplete,
        missing,
    })
}

/// The heading of the part of a review that explains how the change works.
const HOW_IT_WORKS: &str = "How it works";

/// Returns the level of the heading `line` and its text, or `None` for any other line.
fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let text = line.trim_start_matches('#');
    let level = line.len() - text.len();
    (level > 0 && text.starts_with(' ')).then(|| (level, text.trim()))
}

/// Returns the part "How it works" of the review `text`, without its heading, or `None`
/// where the review has no such part.
fn find_how_it_works(text: &str) -> Option<String> {
    // A line of a sample can look like a heading, as a comment of a shell script does.
    let headings: Vec<_> = list_unfenced_lines(text)
        .lines
        .into_iter()
        .filter_map(|(number, line)| Some((number, parse_heading(line)?)))
        .collect();
    let start = headings
        .iter()
        .position(|(_, (_, heading))| *heading == HOW_IT_WORKS)?;
    let (first, (level, _)) = headings[start];
    let end = headings[start + 1..]
        .iter()
        .find(|(_, (next_level, _))| *next_level <= level)
        .map_or(usize::MAX, |(number, _)| number - 1);
    let lines: Vec<&str> = text.lines().take(end).skip(first).collect();
    Some(lines.join("\n").trim().to_owned())
}

/// A commit that the reader gets.
struct FollowUpCommit {
    commit: CommitId,
    text: CommitText,
    /// Whether no reader has read its lines. After a rebase the reader also gets those that
    /// only have another commit below them.
    is_new: bool,
}

/// What the reader gets beside the commits where the work item was rebased onto a changed
/// one.
struct RebaseParts {
    /// The output of `git range-diff`, or `None` where git has removed the old commits.
    range_diff: Option<String>,
    /// The diff of what lies below the work item, from before the rebase to now, or `None`
    /// where git has removed the old commit.
    changed_below: Option<String>,
    /// A sentence for each thing that git could not say.
    gaps: Vec<String>,
}

/// The parts of what the follow-up read of a change gets.
pub struct ChangeFollowUpParts {
    /// The oldest one comes first.
    commits: Vec<FollowUpCommit>,
    rebase: Option<RebaseParts>,
    found: NamedDefinitions,
    how_it_works: Option<String>,
}

/// Says what git could not tell of the rebase `r`, one sentence for each thing. `old` and
/// `new` are what the change lay on before it and after it.
fn list_rebase_gaps(r: &RebaseOntoChange, old: &StackSnapshot, new: &StackSnapshot) -> Vec<String> {
    let guesses = [(old, "before"), (new, "after")]
        .into_iter()
        .filter(|(snapshot, _)| snapshot.branch_point.is_guess)
        .map(|(snapshot, when)| {
            format!(
                "Where the work item started {when} the rebase is a guess, {}, so commits of a work item below can stand among its own.",
                snapshot.branch_point.commit.abbreviated()
            )
        });
    let uncompared = r.uncompared_work_items.iter().map(|slug| {
        format!(
            "git does not have all commits of the work item `{slug}` from before the rebase and after it, so nobody knows whether it changed."
        )
    });
    guesses.chain(uncompared).collect()
}

/// Reads what the reader gets of the rebase `r`, which came after the reading `earlier` and
/// led to the change `present`.
fn read_rebase_parts(
    git: &Git,
    folder: &Path,
    s: &WorkUnitStack,
    present: &PresentChange,
    earlier: &CheckTask,
    r: &RebaseOntoChange,
) -> Result<RebaseParts, GitQueryError> {
    let snapshot = earlier.header.stack_snapshot.as_ref();
    let old = snapshot.expect("the task of a change has a snapshot of what it lay on");
    let new = &present.stack_snapshot;
    let (old_point, new_point) = (&old.branch_point.commit, &new.branch_point.commit);
    let old_head = &earlier.header.commit;
    let is_there = |c: &CommitId| find_commit(git, folder, c.as_str()).map(|c| c.is_some());
    let mut gaps = list_rebase_gaps(r, old, new);
    if !is_there(old_point)? || !is_there(old_head)? {
        gaps.push(
            "git has removed the commits that the work item had before the rebase, so nothing is compared here."
                .to_owned(),
        );
        return Ok(RebaseParts {
            range_diff: None,
            changed_below: None,
            gaps,
        });
    }
    let (old_others, new_others) = (&old.other_work_items, &new.other_work_items);
    // Other work on the unit's base is left out, because the readers of this work item have
    // nothing to say of it.
    let files = list_files_changed_below(git, folder, s, old_others, new_others)?;
    let changed_below = if let Some(files) = files {
        read_diff_of_files(git, folder, old_point, new_point, &files)?
    } else {
        gaps.push(
            "git cannot say which files the work items below changed, so what changed below also shows other work on the base branch."
                .to_owned(),
        );
        read_diff(git, folder, old_point, new_point)?
    };
    Ok(RebaseParts {
        range_diff: Some(read_range_diff(
            git,
            folder,
            (old_point, old_head),
            (new_point, &present.head),
        )?),
        changed_below: Some(changed_below),
        gaps,
    })
}

/// Reads the parts for what is `unread` of the change `present` of the work item `w`, which
/// is in the repository of `folder` and whose unit has the folder `work_unit_folder`.
pub fn read_change_follow_up_parts(
    git: &Git,
    folder: &Path,
    work_unit_folder: &Path,
    w: &ChecksReportInput,
    present: &PresentChange,
    unread: &UnreadChanges,
) -> Result<ChangeFollowUpParts, ChecksReportError> {
    let rebase = unread.rebase_onto_change.as_ref();
    let mut commits = Vec::new();
    for c in list_present_commits(git, folder, present).map_err(ChecksReportError::Git)? {
        let is_new = unread.new_commits.contains(&c.commit);
        // A commit that only has another one below it can be wrong there too.
        if is_new || rebase.is_some() {
            let text = read_commit_text(git, folder, &c.commit).map_err(ChecksReportError::Git)?;
            commits.push(FollowUpCommit {
                commit: c.commit,
                text,
                is_new,
            });
        }
    }
    let rebase = rebase
        .map(|r| read_rebase_parts(git, folder, &w.stack, present, &unread.earlier, r))
        .transpose()
        .map_err(ChecksReportError::Git)?;
    let changed_lines = commits
        .iter()
        .flat_map(|c| list_changed_lines(&c.text.diff));
    let names = list_names(changed_lines);
    let point = &present.stack_snapshot.branch_point.commit;
    let changed_paths = list_changed_files(git, folder, point, &present.head)
        .map_err(ChecksReportError::Git)?
        .into_iter()
        .flat_map(ChangedFile::into_paths)
        .collect();
    let found = read_definitions(git, folder, &present.head, &names, &changed_paths)?;
    let review = artifacts_folder(work_unit_folder).join(format!("{}-review.md", w.work_item));
    let how_it_works = read_file(&review)
        .map_err(ChecksReportError::File)?
        .and_then(|bytes| find_how_it_works(&String::from_utf8_lossy(&bytes)));
    Ok(ChangeFollowUpParts {
        commits,
        rebase,
        found,
        how_it_works,
    })
}

/// Returns `text` as a fenced block of Markdown with the language `language`.
fn format_block(language: &str, text: &str) -> String {
    // The text can have fences of its own, so the fence is longer than each of them.
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat((longest + 1).max(3));
    format!(
        "{fence}{language}\n{}\n{fence}",
        text.trim_end_matches('\n')
    )
}

/// Lists the texts of the fenced blocks of `text`, without their fences.
fn list_fenced_blocks(text: &str) -> Vec<String> {
    let outside: BTreeSet<usize> = list_unfenced_lines(text)
        .lines
        .into_iter()
        .map(|(number, _)| number)
        .collect();
    let lines: Vec<(usize, &str)> = (1..).zip(text.lines()).collect();
    lines
        .split(|(number, _)| outside.contains(number))
        // A line that is no part of a block leaves an empty piece, and the first and the
        // last line of a block are its fences.
        .filter(|block| block.len() > 2)
        .map(|block| {
            let inside = &block[1..block.len() - 1];
            let lines: Vec<&str> = inside.iter().map(|(_, line)| *line).collect();
            lines.join("\n")
        })
        .collect()
}

/// Composes what the follow-up read of the plan `plan` gets. `diff` leads from the text that
/// an earlier reader read to `plan`.
pub fn compose_plan_follow_up_input(plan: &str, diff: &str) -> String {
    let names = list_names(list_changed_lines(diff));
    // The sketches and the tests of a plan stand in fenced blocks. What a block defines is
    // what a sentence of the plan can name.
    let is_named = |block: &String| {
        block
            .lines()
            .filter_map(parse_defined_name)
            .any(|name| names.words.contains(name))
    };
    let blocks: Vec<String> = list_fenced_blocks(plan)
        .into_iter()
        .filter(is_named)
        .map(|block| format_block("", &block))
        .collect();
    let mut parts = vec![format!(
        "## Changed lines of the plan\n\nA line that starts with `-` was taken out.\n\n{}",
        format_block("diff", diff)
    )];
    if !blocks.is_empty() {
        parts.push(
            "## Sketches that the changed lines name\n\nEach block stands here whole, as the plan has it now."
                .to_owned(),
        );
        parts.extend(blocks);
    }
    join_parts(parts)
}

/// Returns the part of the input on the definitions `n`, or nothing where the changed lines
/// name none.
fn format_named_definitions(n: &NamedDefinitions) -> Vec<String> {
    let format_names = |names: &[String]| -> String {
        let names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
        names.join(", ")
    };
    let mut parts = Vec::new();
    if !n.definitions.is_empty() {
        parts.push(
            "## What the changed lines name\n\nThese are the functions, tests and types as they are now. katai finds the end of each one by its indentation, so one with a text of several lines in it can be cut off. Open the file where the end is missing."
                .to_owned(),
        );
        parts.extend(n.definitions.iter().map(|d| {
            let (first, last) = (d.lines.start + 1, d.lines.end);
            format!(
                "`{}:{first}-{last}`\n\n{}",
                d.path,
                format_block("", &d.text)
            )
        }));
    }
    if !n.incomplete.is_empty() {
        parts.push(format!(
            "katai shows {MAX_DEFINITIONS_PER_NAME} definitions of each of these names, and there are more: {}.",
            format_names(&n.incomplete)
        ));
    }
    if !n.missing.is_empty() {
        parts.push(format!(
            "katai found no definition of these names that the changed lines have: {}.",
            format_names(&n.missing)
        ));
    }
    parts
}

/// Returns the parts of the input on a rebase.
fn format_rebase_parts(r: &RebaseParts) -> Vec<String> {
    let changed_below = r.changed_below.as_ref().map(|diff| {
        format!(
            "## What changed below the work item\n\nThis is the diff of the files of the work items below, from what lay there before the rebase to what lies there now.\n\n{}",
            format_block("diff", diff)
        )
    });
    let range_diff = r.range_diff.as_ref().map(|text| {
        format!(
            "## The commits before and after the rebase\n\n`git range-diff` compares them. A `=` says that the two commits have the same diff, and not that the commit is still right.\n\n{}",
            format_block("text", text)
        )
    });
    let gaps = (!r.gaps.is_empty())
        .then(|| format!("## What git could not say\n\n{}", r.gaps.join("\n\n")));
    changed_below
        .into_iter()
        .chain(range_diff)
        .chain(gaps)
        .collect()
}

/// Composes what the follow-up read of a change gets from its parts.
pub fn compose_change_follow_up_input(p: &ChangeFollowUpParts) -> String {
    // What changed comes first, and the context that it needs below it.
    //
    // 1. We write each commit with its message, so that the reader sees what each repair is
    //    for. The diff also shows what was taken out, because something can still need it
    //    (ADR-18). After a rebase these are all commits of the work item, and each one that
    //    nobody has read is marked.
    // 2. After a rebase we add what changed below the work item, and how git compares the
    //    commits from before with those from after it. Commits that git calls equal can be
    //    wrong on what is below them now.
    // 3. We add what the changed lines name. A repair can be wrong at a place that it does
    //    not change, such as a caller or a test.
    // 4. We add how the change works by its review, where that is written, because a repair
    //    can make it untrue.

    // 1. write the commits
    let mut parts = vec![match &p.rebase {
        None => "## New commits\n\nNo reader has read these commits. The oldest one comes first.",
        Some(_) => {
            "## Commits of the work item\n\nThe work item was rebased onto a changed one. These are all its commits, the oldest first."
        }
    }
    .to_owned()];
    parts.extend(p.commits.iter().map(|c| {
        let mark = if p.rebase.is_some() && c.is_new {
            ", which no reader has read"
        } else {
            ""
        };
        format!(
            "### Commit {}{mark}\n\n{}\n\n{}",
            c.commit.abbreviated(),
            format_block("text", &c.text.message),
            format_block("diff", &c.text.diff)
        )
    }));

    // 2. add what the rebase changed
    parts.extend(p.rebase.iter().flat_map(format_rebase_parts));

    // 3. add what the changed lines name
    parts.extend(format_named_definitions(&p.found));

    // 4. add how the change works
    if let Some(text) = &p.how_it_works {
        parts.push(format!("## {HOW_IT_WORKS}, by the review\n\n{text}"));
    }
    join_parts(parts)
}
