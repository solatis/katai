//! Composes the text that the reader of a follow-up read gets. A follow-up read is a check of
//! a change or a plan that other readers have read before. The text holds what changed since
//! then, and the definitions that the changed lines name.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;

use crate::branch_points::{WorkItemStack, list_files_changed_below};
use crate::check_answers::list_unfenced_lines;
use crate::checks::{CheckTask, StackSnapshot};
use crate::checks_report::{
    ChecksReportError, ChecksReportInput, CurrentChange, RebaseOntoChangedWorkItem, UnreadChanges,
    list_current_commits,
};
use crate::event::CommitId;
use crate::files::{artifacts_folder, read_file};
use crate::git_queries::{
    ChangedFile, CommitText, DiffTarget, FileLine, has_commit, list_changed_files,
    read_commit_text, read_diff, read_diff_of_files, read_file_at_commit, read_range_diff,
    search_lines_at_commit,
};
use crate::programs::{Git, GitQueryError};
use crate::steps::format::join_parts;

/// The words that stand before the name in a definition, in the languages that have such a
/// word. katai finds a definition by them and its end by the indentation, which works in
/// each of these languages. A parser for each one would be a large dependency for one text.
/// katai does not find a function of C or Java, which has no such word, nor a test of
/// JavaScript such as `test("opens the page", ...)`, which has a text in place of a name.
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
/// Nobody measured which number is the best.
const MAX_DEFINITIONS_PER_NAME: usize = 3;

/// Says whether `c` can stand in a name of most languages.
fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Says whether `c` can stand in a name of most languages, or is one of the marks that some
/// add. Clojure has names such as `valid-page?`, and JavaScript has `$page`. The rarer marks
/// of Clojure, as in `map->page` and `swap*`, are left out, so katai does not find such a
/// name.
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
    // We read the line word by word and pass over the modifiers and the definition words. The
    // first other word after a definition word is the name. Where another word comes before
    // any definition word, the line is no definition.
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

/// Finds the definitions of `name` in the source text `text`, as ranges of indexes into its
/// lines. The first line has the index 0, and the end is the line after the definition.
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
        // `a-b` is one name in Clojure and a subtraction elsewhere, so `a-b`, `a` and `b` all
        // count. Those that are no name do no harm, because no definition of them is found.
        let whole = line.split(|c| !is_name_char(c)).filter(is_name);
        let parts = line.split(|c| !is_identifier_char(c)).filter(is_name);
        names.words.extend(whole.chain(parts).map(str::to_owned));
        // Clojure writes the `(` of a call before the name, so a name with a `(` behind it is
        // one of another language, and `a-b(1)` calls `b`.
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
    /// The indexes of its lines in the file, as `find_definitions` returns them.
    lines: Range<usize>,
    text: String,
}

/// The definitions of what the changed lines name, such as functions, tests, types and
/// constants.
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

/// Groups the lines `found`, which can be definitions, by the name that they define. For each
/// name of `names` the result has the paths of the files that define it, with those in
/// `changed_paths` first. A name without a definition is missing.
fn group_paths_by_name<'a>(
    found: &'a [FileLine],
    names: &ChangedNames,
    changed_paths: &BTreeSet<String>,
) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut paths_by_name: BTreeMap<&str, BTreeSet<(bool, &str)>> = BTreeMap::new();
    for FileLine { path, text } in found {
        if let Some(name) = parse_defined_name(text).filter(|name| names.words.contains(*name)) {
            // The set sorts `false` before `true`, and so the changed files before the others.
            let is_unchanged = !changed_paths.contains(path);
            paths_by_name
                .entry(name)
                .or_default()
                .insert((is_unchanged, path));
        }
    }
    paths_by_name
        .into_iter()
        .map(|(name, paths)| (name, paths.into_iter().map(|(_, path)| path).collect()))
        .collect()
}

/// Selects the definitions that the input shows. `paths_by_name` is what
/// `group_paths_by_name` returns, and `called` are the names that are most likely functions.
/// `texts` has the files by their paths, and it has to have the first
/// `MAX_DEFINITIONS_PER_NAME` files of each name.
fn select_definitions(
    paths_by_name: &BTreeMap<&str, Vec<&str>>,
    texts: &BTreeMap<&str, String>,
    called: &BTreeSet<String>,
) -> NamedDefinitions {
    let mut definitions = Vec::new();
    let mut incomplete = Vec::new();
    for (name, paths) in paths_by_name {
        let mut of_name = Vec::new();
        for path in paths.iter().take(MAX_DEFINITIONS_PER_NAME) {
            let text = &texts[path];
            let file_lines: Vec<&str> = text.lines().collect();
            of_name.extend(
                find_definitions(text, name)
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
    let missing = called
        .iter()
        .filter(|name| !paths_by_name.contains_key(name.as_str()))
        .cloned()
        .collect();
    NamedDefinitions {
        definitions,
        incomplete,
        missing,
    }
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
    let paths_by_name = group_paths_by_name(&found, names, changed_paths);
    // `select_definitions` needs the text of these files and of no other.
    let shown = paths_by_name
        .values()
        .flat_map(|paths| paths.iter().take(MAX_DEFINITIONS_PER_NAME));
    let mut texts = BTreeMap::new();
    for path in shown {
        if !texts.contains_key(path) {
            let bytes =
                read_file_at_commit(git, folder, commit, path).map_err(ChecksReportError::Git)?;
            // A path that is no UTF-8 was changed when it was read, so git finds no file there.
            let text = String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned();
            texts.insert(*path, text);
        }
    }
    Ok(select_definitions(&paths_by_name, &texts, &names.called))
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
    // The numbers count from 1. So `first` lines, up to the heading itself, are left out, and
    // `end` is the number of the line before the next heading.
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

/// What git compares of a work item from before a rebase with what is there now.
struct RebaseComparison {
    /// The diff of what lies below the work item.
    changed_below: String,
    /// The output of `git range-diff` on the commits of the work item.
    range_diff: String,
}

/// What the reader gets beside the commits where the work item was rebased onto a changed
/// one.
struct RebaseParts {
    /// `None` where git has removed the commits from before the rebase.
    comparison: Option<RebaseComparison>,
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
fn list_rebase_gaps(
    r: &RebaseOntoChangedWorkItem,
    old: &StackSnapshot,
    new: &StackSnapshot,
) -> Vec<String> {
    // A branch point is a guess where git has no record of the earlier commits of a branch
    // below. It can be too old then, and commits of that branch come after it.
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
/// led to the change `current`.
fn read_rebase_parts(
    git: &Git,
    folder: &Path,
    s: &WorkItemStack,
    current: &CurrentChange,
    earlier: &CheckTask,
    r: &RebaseOntoChangedWorkItem,
) -> Result<RebaseParts, GitQueryError> {
    let snapshot = earlier.header.stack_snapshot.as_ref();
    let old = snapshot.expect("a rebase is found only for a task with a snapshot");
    let new = &current.stack_snapshot;
    let (old_point, new_point) = (&old.branch_point.commit, &new.branch_point.commit);
    let old_head = &earlier.header.commit;
    let mut gaps = list_rebase_gaps(r, old, new);
    if !has_commit(git, folder, old_point)? || !has_commit(git, folder, old_head)? {
        gaps.push(
            "git has removed the commits that the work item had before the rebase, so nothing is compared here."
                .to_owned(),
        );
        return Ok(RebaseParts {
            comparison: None,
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
    let (old_range, new_range) = ((old_point, old_head), (new_point, &current.head));
    Ok(RebaseParts {
        comparison: Some(RebaseComparison {
            changed_below,
            range_diff: read_range_diff(git, folder, old_range, new_range)?,
        }),
        gaps,
    })
}

/// Reads what the follow-up read of the change `current` of the work item `w` gets. `unread`
/// says what it has to read. `folder` is in the repository, and the unit of `w` has the
/// folder `work_unit_folder`.
pub fn read_change_follow_up_parts(
    git: &Git,
    folder: &Path,
    work_unit_folder: &Path,
    w: &ChecksReportInput,
    current: &CurrentChange,
    unread: &UnreadChanges,
) -> Result<ChangeFollowUpParts, ChecksReportError> {
    // We read the parts one after the other. Only the definitions need an earlier part. The
    // names that we search for stand in the changed lines of the commits.
    //
    // 1. We read the commits: the new ones, or all of them after a rebase onto a changed
    //    work item, because a commit that nobody changed can be wrong on other code.
    // 2. We read what the rebase changed below the work item.
    // 3. We read the definitions that the commits name.
    // 4. We read how the change works by its review, where that is written.

    // 1. read the commits
    let rebase = unread.rebase_onto_changed_work_item.as_ref();
    let mut commits = Vec::new();
    for c in list_current_commits(git, folder, current).map_err(ChecksReportError::Git)? {
        let is_new = unread.new_commits.contains(&c.commit);
        if is_new || rebase.is_some() {
            let text = read_commit_text(git, folder, &c.commit).map_err(ChecksReportError::Git)?;
            commits.push(FollowUpCommit {
                commit: c.commit,
                text,
                is_new,
            });
        }
    }

    // 2. read what the rebase changed
    let rebase = rebase
        .map(|r| read_rebase_parts(git, folder, &w.stack, current, &unread.earlier_reading, r))
        .transpose()
        .map_err(ChecksReportError::Git)?;

    // 3. read the definitions
    let changed_lines = commits
        .iter()
        .flat_map(|c| list_changed_lines(&c.text.diff));
    let names = list_names(changed_lines);
    // A name with many definitions most likely means the one in a file of this work item,
    // also where an older commit than these changed the file.
    let point = &current.stack_snapshot.branch_point.commit;
    let head = DiffTarget::Commit(current.head.clone());
    let changed_paths = list_changed_files(git, folder, point, &head)
        .map_err(ChecksReportError::Git)?
        .into_iter()
        .flat_map(ChangedFile::into_paths)
        .collect();
    let found = read_definitions(git, folder, &current.head, &names, &changed_paths)?;

    // 4. read how the change works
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
        // A line that is no part of a block leaves an empty piece. The first and the last
        // line of a block are its fences. One that nobody closed loses its last line here.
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
            "## What the changed lines name\n\nThese are the definitions as they are now. katai finds where a definition ends by its indentation, so a definition that holds a text of several lines can be cut off. If the end of one is missing, open the file."
                .to_owned(),
        );
        parts.extend(n.definitions.iter().map(|d| {
            // The index after the last line is the number of the last line, counted from 1.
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
    let mut parts = Vec::new();
    if let Some(c) = &r.comparison {
        parts.push(format!(
            "## What changed below the work item\n\nThis is the diff of the files of the work items below, from what lay there before the rebase to what lies there now.\n\n{}",
            format_block("diff", &c.changed_below)
        ));
        parts.push(format!(
            "## The commits before and after the rebase\n\n`git range-diff` compares them. A `=` says that the two commits have the same diff, and not that the commit is still right.\n\n{}",
            format_block("text", &c.range_diff)
        ));
    }
    if !r.gaps.is_empty() {
        parts.push(format!(
            "## What git could not say\n\n{}",
            r.gaps.join("\n\n")
        ));
    }
    parts
}

/// Composes what the follow-up read of a change gets from its parts.
pub fn compose_change_follow_up_input(p: &ChangeFollowUpParts) -> String {
    // What changed comes first, and the context that it needs below it.
    //
    // 1. We write each commit with its message, so that the reader sees what each repair is
    //    for. The diff also shows what was taken out, because something can still need it
    //    (ADR-18). After a rebase we write all commits of the work item, and mark those of
    //    `UnreadChanges::new_commits`.
    // 2. After a rebase we add what changed in the code of the other work items on which this
    //    one lies, and how git compares the commits from before with those from after the
    //    rebase. Commits that git calls equal can be wrong on that code now.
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
