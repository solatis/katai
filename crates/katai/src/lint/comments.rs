//! The check of the numbers in the comments of a source file: the numbered list of the steps
//! at the top of a body, and the number that comes back at the line where a step starts. In
//! this file a list is such a list, and a reference is such a number at a line.
//!
//! Known limits:
//! - A list in a block comment, as `/* 1. ... */`, is not read.
//! - A numbered list at the top of a script, which runs code at the first column, is taken for
//!   the steps of the script, also where it lists something else.
//! - The body that a list explains is found by the indent of its lines, so it is wrong in code
//!   that is not formatted.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::Path;

use crate::lint::source_scanner::{CommentSyntax, LineKind, SourceLine, scan_source};
use crate::lint::{LintDiagnostic, LintRule};

/// Splits `text` behind the number at its start.
fn split_number(text: &str) -> Option<(usize, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    // A number that is too large for a step is none.
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// Splits `text` behind a number with a period and a space at its start, as `2. read`. The
/// period can also end the text.
fn split_step_number(text: &str) -> Option<(usize, &str)> {
    let (number, rest) = split_number(text)?;
    let words = rest.strip_prefix('.')?;
    (words.is_empty() || words.starts_with(char::is_whitespace)).then(|| (number, words.trim()))
}

/// What can stand between two steps that one comment names, as in `2. and 3.` and `2-3.`.
const STEP_SEPARATORS: [&str; 8] = [",", "&", "/", "+", "-", "and ", "or ", "to "];

/// Returns the numbers of the steps that the comment `line` starts with, and its words behind
/// them, or `None` for another line. A number of a step has a period behind it, and then a
/// space or the end of the line, so `403 says that` has none. There are two numbers where the
/// comment names two steps, which no comment should.
fn parse_numbered_comment<'a>(s: &CommentSyntax, line: &'a str) -> Option<(Vec<usize>, &'a str)> {
    let text = s.strip_marker(line.trim_start())?.trim_start();
    let (first, rest) = split_number(text)?;
    let rest = rest.strip_prefix('.').unwrap_or(rest).trim_start();
    let second = STEP_SEPARATORS
        .iter()
        .find_map(|separator| split_step_number(rest.strip_prefix(separator)?.trim_start()));
    if let Some((second, words)) = second {
        return Some((vec![first, second], words));
    }
    let (number, words) = split_step_number(text)?;
    Some((vec![number], words))
}

/// Says whether `line` has a comment with the number of a step, also one behind code.
pub fn holds_step_number(s: &CommentSyntax, line: &str) -> bool {
    scan_source(s, line)
        .iter()
        .filter_map(|scanned| scanned.comment_start)
        .any(|start| parse_numbered_comment(s, &line[start..]).is_some())
}

/// A numbered list of the steps of a body.
struct CommentStepList {
    /// The number of each step, with its line.
    steps: Vec<(usize, usize)>,
    /// The lines of the comment that holds the list.
    lines: Range<usize>,
    indent: usize,
    /// The lines below the list that it explains.
    scope: Range<usize>,
}

impl CommentStepList {
    /// Says whether `r` stands in the body that the list explains. A comment further out does
    /// not, although it can stand above the line of code that ends the scope.
    fn encloses(&self, r: &CommentStepReference<'_>) -> bool {
        self.scope.contains(&r.line) && self.indent <= r.indent
    }

    /// Says whether the list has the step `number`, or a gap in its place. The gap has a
    /// diagnostic of its own, so the comment of that step gets none.
    fn reaches(&self, number: usize) -> bool {
        number > 0 && self.steps.iter().any(|(n, _)| *n >= number)
    }
}

/// A number of a step at a line of a body. A comment that names two steps is two of them.
struct CommentStepReference<'a> {
    number: usize,
    line: usize,
    indent: usize,
    words: &'a str,
    /// Whether it stands behind code, on the line of that code.
    is_behind_code: bool,
}

/// A source file, as its lines and what the scanner says of each.
struct Source<'a> {
    syntax: &'a CommentSyntax,
    texts: Vec<&'a str>,
    lines: Vec<SourceLine>,
}

/// The words that start the line above the body of a type or a module. The comments directly in
/// such a body document its members.
const CONTAINER_WORDS: &[&str] = &[
    "struct",
    "class",
    "enum",
    "union",
    "trait",
    "impl",
    "interface",
    "object",
    "record",
    "protocol",
    "namespace",
    "extension",
    "module",
    "mod",
    "extern",
];

/// What can stand in front of a word of `CONTAINER_WORDS`.
const CONTAINER_MODIFIERS: &[&str] = &[
    "pub",
    "pub(crate)",
    "pub(super)",
    "public",
    "private",
    "protected",
    "internal",
    "export",
    "default",
    "declare",
    "static",
    "final",
    "abstract",
    "sealed",
    "partial",
    "data",
    "open",
    "inner",
    "companion",
    "unsafe",
    "inline",
];

/// Says whether the line of code `line` opens the body of a type or a module.
fn opens_container(line: &str) -> bool {
    let line = line.trim();
    // The parameters of a template come first, as in `template <typename T> class Queue {`.
    let line = match line.strip_prefix("template") {
        Some(rest) => rest.split_once("> ").map_or("", |(_, rest)| rest),
        None => line,
    };
    // A value can have such a name, as in `record = {`. In parentheses stands a parameter, as
    // in `class Feed(metaclass=Meta):`.
    let head = line.split('(').next().unwrap_or_default();
    if !line.ends_with(['{', ':']) || head.contains('=') {
        return false;
    }
    let mut words = line
        .split([' ', '<'])
        .skip_while(|word| CONTAINER_MODIFIERS.contains(word));
    match words.next() {
        // Go has the name first, as in `type Feed struct {`.
        Some("type") => words
            .nth(1)
            .is_some_and(|word| CONTAINER_WORDS.contains(&word)),
        // A function can start with such a word too, as `struct feed *open(int id) {` in C and
        // `extern "C" fn open() {` in Rust.
        Some("struct" | "enum" | "union" | "extern") => !line.contains('('),
        Some(word) => CONTAINER_WORDS.contains(&word),
        None => false,
    }
}

impl<'a> Source<'a> {
    fn new(syntax: &'a CommentSyntax, text: &'a str) -> Self {
        Self {
            syntax,
            texts: text.lines().collect(),
            lines: scan_source(syntax, text),
        }
    }

    fn text(&self, line: &SourceLine) -> &'a str {
        self.texts[line.number - 1]
    }

    /// Returns the lines above `line`, the nearest first.
    fn above(&self, line: &SourceLine) -> impl Iterator<Item = &SourceLine> {
        self.lines[..line.number - 1].iter().rev()
    }

    /// Returns the line of code that opens the body around `line`.
    fn find_enclosing(&self, line: &SourceLine) -> Option<&SourceLine> {
        self.above(line).find(|above| {
            above.kind == LineKind::Code
                && !above.has_arbitrary_indent
                && above.indent < line.indent
        })
    }

    /// Says whether `line` opens the body of a type or a module.
    fn opens_container(&self, line: &SourceLine) -> bool {
        let text = self.text(line).trim();
        if text != "{" {
            return opens_container(text);
        }
        // The brace has a line of its own, below the one that says what it opens. Between the
        // two can stand the bounds of a Rust type, which start with `where`.
        self.above(line)
            .filter(|above| above.kind == LineKind::Code && !above.has_arbitrary_indent)
            .find(|above| {
                above.indent <= line.indent && !self.text(above).trim().starts_with("where")
            })
            .is_some_and(|above| opens_container(&format!("{} {{", self.text(above))))
    }

    /// Returns the lines of the outermost function around `line`, or those of the whole file
    /// where it stands in none. They include the line that opens the body and the first line
    /// of code behind the body, which is the closing brace in most languages.
    fn find_function(&self, line: &SourceLine) -> Range<usize> {
        let mut opening = None;
        let mut inner = line;
        while let Some(outer) = self.find_enclosing(inner) {
            if self.opens_container(outer) {
                break;
            }
            opening = Some(outer);
            inner = outer;
        }
        let file_end = self.lines.len() + 1;
        let Some(opening) = opening else {
            return 1..file_end;
        };
        let closing = self.lines[line.number..].iter().find(|below| {
            below.kind == LineKind::Code
                && !below.has_arbitrary_indent
                && below.indent <= opening.indent
        });
        opening.number..closing.map_or(file_end, |below| below.number + 1)
    }

    /// Returns the numbered items of `block`, each with its number and its line. They stand at
    /// one column. A number further in belongs to a list inside an item.
    fn read_steps(&self, block: &[SourceLine]) -> Vec<(usize, usize)> {
        let mut column = None;
        let mut steps = Vec::new();
        for line in block {
            let text = self.text(line);
            let Some((numbers, _)) = parse_numbered_comment(self.syntax, text) else {
                continue;
            };
            let own = text.find(|c: char| c.is_ascii_digit());
            if *column.get_or_insert(own) == own {
                steps.push((numbers[0], line.number));
            }
        }
        steps
    }

    /// Says whether the comment `block` documents the file, a type, a member or a function,
    /// and no step of a body.
    fn documents_item(&self, block: &[SourceLine]) -> bool {
        let (first, last) = (&block[0], &block[block.len() - 1]);
        if first.indent == 0 && !self.syntax.has_top_level_statements {
            return true;
        }
        let continues_doc_comment = self
            .above(first)
            .next()
            .is_some_and(|line| line.kind == LineKind::DocComment && line.indent == first.indent);
        let is_in_container = self
            .find_enclosing(first)
            .is_some_and(|line| self.opens_container(line));
        if continues_doc_comment || is_in_container {
            return true;
        }

        // One numbered comment above a nested function is the number of a step.
        let is_list = self.read_steps(block).len() > 1;
        let below = self.lines.get(last.number);
        is_list
            && below.is_some_and(|line| {
                let text = self.text(line).trim();
                // A statement can start with the same word, as `struct feed f;` in C.
                line.kind == LineKind::Code
                    && line.indent == first.indent
                    && !text.ends_with(';')
                    && self.syntax.starts_declaration(text)
            })
    }

    /// Lists the references in `blocks` and behind code, in the order of their lines.
    fn list_references(&self, blocks: &[&[SourceLine]]) -> Vec<CommentStepReference<'a>> {
        let in_blocks = blocks.iter().flat_map(|block| {
            let steps = self.read_steps(block);
            // Where the first line has the number of a step, each further number below it is
            // one too. Otherwise the numbers are a part of the text.
            let starts_with_step = steps.first().is_some_and(|(_, at)| *at == block[0].number);
            block.iter().filter(move |line| {
                starts_with_step && steps.iter().any(|(_, at)| *at == line.number)
            })
        });
        let behind_code = self
            .lines
            .iter()
            .filter(|line| line.kind == LineKind::Code && line.comment_start.is_some());
        let mut references: Vec<_> = in_blocks
            .chain(behind_code)
            .filter_map(|line| {
                let comment = &self.text(line)[line.comment_start?..];
                let (numbers, words) = parse_numbered_comment(self.syntax, comment)?;
                Some(numbers.into_iter().map(move |number| CommentStepReference {
                    number,
                    line: line.number,
                    indent: line.indent,
                    words,
                    is_behind_code: line.kind == LineKind::Code,
                }))
            })
            .flatten()
            .collect();
        references.sort_by_key(|r| r.line);
        references
    }

    /// Returns the lines of the body below `block`: up to the first line of code that is
    /// indented less.
    fn find_scope(&self, block: &[SourceLine]) -> Range<usize> {
        let start = block[block.len() - 1].number + 1;
        let end = self.lines[start - 1..].iter().find(|line| {
            line.kind == LineKind::Code
                && !line.has_arbitrary_indent
                && line.indent < block[0].indent
        });
        start..end.map_or(self.lines.len() + 1, |line| line.number)
    }

    /// Says whether code of the same body stands above `block`.
    fn is_below_code(&self, block: &[SourceLine]) -> bool {
        self.above(&block[0])
            .filter(|line| line.kind == LineKind::Code)
            .take_while(|line| line.has_arbitrary_indent || line.indent >= block[0].indent)
            .any(|line| line.indent == block[0].indent)
    }

    /// Finds the lists of steps among `blocks`. Each block is numbered as a list is, and can
    /// still be an ordinary note.
    fn find_lists(
        &self,
        blocks: &[&[SourceLine]],
        references: &[CommentStepReference<'_>],
    ) -> Vec<CommentStepList> {
        let mut lists: Vec<CommentStepList> = Vec::new();
        for block in blocks {
            let list = CommentStepList {
                steps: self.read_steps(block),
                lines: block[0].number..block[block.len() - 1].number + 1,
                indent: block[0].indent,
                scope: self.find_scope(block),
            };
            // Below code a numbered list can be an ordinary note. It is a list of the steps
            // only where its first number comes back.
            let comes_back = references.iter().any(|r| r.number == 1 && list.encloses(r));
            if self.is_below_code(block) && !comes_back {
                continue;
            }
            // From here on this list explains the body, and not an earlier one beside it.
            for earlier in &mut lists {
                if list.indent <= earlier.indent {
                    earlier.scope.end = earlier.scope.end.min(block[0].number);
                }
            }
            lists.push(list);
        }
        lists
    }
}

/// Checks the numbers of `list` in `file` and its `references`, which are in the order of their
/// lines.
fn check_step_list(
    file: &Path,
    list: &CommentStepList,
    references: &[&CommentStepReference<'_>],
) -> Vec<LintDiagnostic> {
    let report = |line, rule, message| LintDiagnostic::new(file, line, rule, message);
    let mut found = Vec::new();
    let gap = (1..)
        .zip(&list.steps)
        .find(|(expected, (number, _))| expected != number);
    if let Some((expected, (number, line))) = gap {
        found.push(report(
            *line,
            LintRule::InvalidCommentStepList,
            format!(
                "this step has the number {number}, and the next number of the list is {expected}"
            ),
        ));
    }

    let mut highest = 0;
    let mut seen: Vec<&CommentStepReference<'_>> = Vec::new();
    for r in references {
        let number = r.number;
        // A reference gets one message. That on two steps in one comment comes first, because
        // the second number can be a repeated or a lower one only by being there.
        let message = if seen.iter().any(|other| other.line == r.line) {
            Some("this comment names two steps, and each step has a comment of its own".to_owned())
        } else if let Some(other) = seen.iter().find(|other| other.number == number) {
            let line = other.line;
            Some(format!(
                "step {number} has its comment at line {line} already"
            ))
        } else if number < highest {
            Some(format!("step {number} comes after step {highest}"))
        } else if r.words.is_empty() {
            Some(format!("the comment of step {number} has no words"))
        } else {
            None
        };
        if let Some(message) = message {
            found.push(report(
                r.line,
                LintRule::InvalidCommentStepReference,
                message,
            ));
        }
        highest = highest.max(number);
        seen.push(r);
    }

    if seen.is_empty() {
        // One line says it for the whole list.
        found.push(report(
            list.steps[0].1,
            LintRule::UnreferencedCommentStep,
            "no step of this list has a comment with its number at the line where it starts"
                .to_owned(),
        ));
        return found;
    }
    for (number, line) in &list.steps {
        if !seen.iter().any(|r| r.number == *number) {
            found.push(report(
                *line,
                LintRule::UnreferencedCommentStep,
                format!("step {number} has no comment with its number at the line where it starts"),
            ));
        }
    }
    found
}

/// A diagnostic on a list or a reference, with what decides whether a change is answerable
/// for it.
pub struct CommentDiagnostic {
    pub diagnostic: LintDiagnostic,
    /// The lines of the list and of its references. For a reference without a list it is the
    /// line of the reference.
    pub lines: BTreeSet<usize>,
    /// The lines of the list and of the body that it explains. For a reference without a list
    /// they are those of the function around it, because the change can have taken the list
    /// away.
    pub scope: Range<usize>,
}

/// Checks the lists of steps in the source text of `file`. The numbers of a list have to run
/// from 1 without a gap, and each has to come back once, in order, in a comment of its own with
/// words. A number at a line has to belong to a list above it.
pub fn check_comments(file: &Path, s: &CommentSyntax, text: &str) -> Vec<CommentDiagnostic> {
    // We find the lists, then the numbers at the lines, and hold them against each other.
    //
    // 1. We group the comment lines into blocks, and drop those that document an item, because
    //    a list there explains no body.
    // 2. We take each block with two or more items, numbered from 1, for a list. Every other
    //    comment that starts with a number is a reference. Then we find the body that each list
    //    explains. The references come first, because they tell a list below code from an
    //    ordinary note.
    // 3. We give each reference to the innermost list around it that reaches its number,
    //    because a nested body can have a list of its own. A number behind code can be a plain
    //    remark, so it counts only where there is such a list.
    // 4. We check each list with its references. That comes last, because a step is missing
    //    only when no reference is left for it.

    // 1. group the comment lines
    let source = Source::new(s, text);
    let blocks = source
        .lines
        .chunk_by(|a, b| {
            a.kind == LineKind::Comment && b.kind == LineKind::Comment && a.indent == b.indent
        })
        .filter(|block| block[0].kind == LineKind::Comment && !source.documents_item(block));

    // 2. tell the lists from the references
    let (list_blocks, other_blocks): (Vec<_>, Vec<_>) = blocks.partition(|block| {
        let steps = source.read_steps(block);
        steps.len() > 1 && steps[0].0 == 1
    });
    let references = source.list_references(&other_blocks);
    let lists = source.find_lists(&list_blocks, &references);

    // 3. give each reference to its list
    let mut diagnostics = Vec::new();
    let mut references_of_lists = vec![Vec::new(); lists.len()];
    for r in &references {
        let innermost = lists
            .iter()
            .enumerate()
            .filter(|(_, list)| list.encloses(r) && list.reaches(r.number))
            .max_by_key(|(_, list)| list.indent);
        if let Some((i, _)) = innermost {
            references_of_lists[i].push(r);
        } else if !r.is_behind_code {
            let number = r.number;
            let message = format!("no list of steps above this comment has a step {number}");
            let rule = LintRule::InvalidCommentStepReference;
            diagnostics.push(CommentDiagnostic {
                diagnostic: LintDiagnostic::new(file, r.line, rule, message),
                lines: BTreeSet::from([r.line]),
                scope: source.find_function(&source.lines[r.line - 1]),
            });
        }
    }

    // 4. check each list
    for (list, references) in lists.iter().zip(&references_of_lists) {
        let lines = list.lines.clone().chain(references.iter().map(|r| r.line));
        let lines: BTreeSet<usize> = lines.collect();
        let found = check_step_list(file, list, references).into_iter();
        diagnostics.extend(found.map(|diagnostic| CommentDiagnostic {
            diagnostic,
            lines: lines.clone(),
            scope: list.lines.start..list.scope.end,
        }));
    }
    diagnostics
}
