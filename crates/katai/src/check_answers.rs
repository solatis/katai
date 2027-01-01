//! The findings in the answers to a check and the lines that close them, as the
//! answer file of a task holds them. The module works on texts alone.
//!
//! An answer file is a list of blocks, one per answer, and a new one only ever
//! goes to the end. Whoever closes a finding writes a line below `## Closed`:
//!
//! ```text
//! ## Findings
//!
//! 1. `cache.py:40`, `expire`: it keeps an entry for a second too long.
//!    The comparison is `>` and has to be `>=`.
//! 2. `cache.py:52`: the comment names a function that is gone.
//!
//! ## Notes
//!
//! - `cache.py:80`, "`get` never returns an expired entry": held.
//!
//! ## Closed
//!
//! 1: fixed 9e01d4a
//! 2: declined: refuted, the function is in clock.py
//!
//! ## Findings
//!
//! 3. `clock.py:7`: a second answer to the same task goes on with its numbers.
//! ```

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

#[cfg(test)]
mod tests;

/// The line of an answer that found nothing.
pub const NO_FINDINGS_LINE: &str = "no findings";

/// The heading above the findings of an answer.
const FINDINGS_HEADING: &str = "## Findings";
/// The heading above what is no finding, such as a claim that held.
pub const NOTES_HEADING: &str = "## Notes";
/// The heading above the lines that close findings.
const CLOSED_HEADING: &str = "## Closed";

/// Whether a finding is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindingStatus {
    /// No line closes it.
    Open,
    /// Its last closing line is `question`. The finding is open until a second
    /// line says what the owner's answer led to. For what has to run it counts as
    /// closed, so that no check waits for the owner (ADR-18).
    AwaitingOwner,
    /// `commit` is what its closing line names, as it was written there.
    Closed { commit: Option<String> },
}

/// A finding in an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckFinding {
    pub number: u32,
    pub status: FindingStatus,
}

/// A line below `## Closed` that closes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownClosingLine {
    /// The number of the line in the file, from 1.
    pub line: usize,
    pub text: String,
}

/// What an answer file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckAnswerFile {
    pub findings: Vec<CheckFinding>,
    pub unknown_closing_lines: Vec<UnknownClosingLine>,
}

/// The mark that starts a fenced block: three or more backticks or tildes.
struct Fence {
    mark: char,
    length: usize,
}

/// Returns the fence that `line` starts, at any indentation, because a block
/// inside a finding is indented.
fn parse_fence_start(line: &str) -> Option<Fence> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let after_mark = line.trim_start_matches(mark);
    let length = line.len() - after_mark.len();
    // A line such as "```a``` and b" is code inside a sentence and no block.
    let is_inline = mark == '`' && after_mark.contains('`');
    (length >= 3 && !is_inline).then_some(Fence { mark, length })
}

/// Says whether `line` ends the block that `f` started: the same mark, at least
/// as often, and nothing else.
fn is_fence_end(line: &str, f: &Fence) -> bool {
    let line = line.trim();
    line.len() >= f.length && line.chars().all(|c| c == f.mark)
}

/// Lists the lines of `text` outside fenced blocks, each with its number from 1.
/// A reader quotes code in such blocks, and a quoted line can look like a finding
/// or a heading.
fn list_unfenced_lines(text: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut open_fence: Option<Fence> = None;
    for (number, line) in (1..).zip(text.lines()) {
        match &open_fence {
            Some(f) if is_fence_end(line, f) => open_fence = None,
            Some(_) => {}
            None => match parse_fence_start(line) {
                Some(f) => open_fence = Some(f),
                None => lines.push((number, line)),
            },
        }
    }
    lines
}

/// Reads the number at the start of a finding, as 12 in `12. a line`. Returns
/// `None` for a line that starts no finding.
fn parse_finding_start(line: &str) -> Option<u32> {
    let (number, _) = line.split_once(". ")?;
    parse_number(number)
}

/// Parses a number that is written in digits alone. The standard parser also
/// takes a plus sign.
fn parse_number(text: &str) -> Option<u32> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

/// Parses `3` or `3-5` as the numbers of findings.
fn parse_number_range(text: &str) -> Option<RangeInclusive<u32>> {
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    let range = parse_number(first)?..=parse_number(last)?;
    (!range.is_empty()).then_some(range)
}

/// Says whether `text` is the id of a commit, in full or abbreviated as
/// `git log --oneline` prints it, which is to seven digits or more.
fn is_commit(text: &str) -> bool {
    (7..=64).contains(&text.len()) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Reads a closing line, as `1, 3-5: declined: refuted, see main.rs:12`. Returns
/// `None` for a form that is not one of the six (ADR-18).
fn parse_closing_line(line: &str) -> Option<(Vec<RangeInclusive<u32>>, FindingStatus)> {
    let (numbers, form) = line.split_once(':')?;
    let numbers = numbers
        .split(',')
        .map(|n| parse_number_range(n.trim()))
        .collect::<Option<_>>()?;
    let form = form.trim();
    let status = match form {
        "question" => FindingStatus::AwaitingOwner,
        "ticket" | "applied in the plan" => FindingStatus::Closed { commit: None },
        _ => match form.split_once(' ')? {
            ("applied" | "fixed", commit) if is_commit(commit) => FindingStatus::Closed {
                commit: Some(commit.to_owned()),
            },
            // A reason has to follow, because the finding would otherwise close
            // without a trace.
            ("declined:", reason) if !reason.trim().is_empty() => {
                FindingStatus::Closed { commit: None }
            }
            _ => return None,
        },
    };
    Some((numbers, status))
}

/// The part of an answer file that a line stands in, by the heading above it.
#[derive(Clone, Copy)]
enum AnswerFilePart {
    Findings,
    Closed,
    /// The notes, or what stands below a heading that katai does not know.
    Other,
}

/// Splits the answer file `text` into the numbers of its findings and the lines
/// below `## Closed`, each with its number in the file.
fn split_answer_file(text: &str) -> (Vec<u32>, Vec<(usize, &str)>) {
    let mut part = AnswerFilePart::Other;
    let mut findings = Vec::new();
    let mut closing_lines = Vec::new();
    for (number, line) in list_unfenced_lines(text) {
        if line.starts_with("## ") {
            part = match line.trim_end() {
                FINDINGS_HEADING => AnswerFilePart::Findings,
                CLOSED_HEADING => AnswerFilePart::Closed,
                _ => AnswerFilePart::Other,
            };
            continue;
        }
        match part {
            AnswerFilePart::Findings => findings.extend(parse_finding_start(line)),
            AnswerFilePart::Closed if !line.trim().is_empty() => {
                closing_lines.push((number, line));
            }
            AnswerFilePart::Closed | AnswerFilePart::Other => {}
        }
    }
    (findings, closing_lines)
}

/// Reads the findings of the answer file `text` and how each was closed.
pub fn parse_answer_file(text: &str) -> CheckAnswerFile {
    // We collect the findings and the closing lines, and then apply the lines to
    // the findings.
    //
    // 1. We go over the lines outside fenced blocks and keep the findings and the
    //    closing lines. The last heading says which of the two a line can be.
    // 2. We apply the closing lines in the order of the file, so that the last one
    //    of a finding counts. We need all findings before that, because a line can
    //    close a finding of a later answer: whoever closes findings may add to the
    //    first list.

    // 1. go over the lines
    let (numbers, closing_lines) = split_answer_file(text);

    // 2. apply the closing lines
    let known: BTreeSet<u32> = numbers.iter().copied().collect();
    let is_known = |range: &RangeInclusive<u32>| {
        let length = u64::from(range.end() - range.start()) + 1;
        known.range(range.clone()).count() as u64 == length
    };
    let mut file = CheckAnswerFile {
        findings: numbers
            .into_iter()
            .map(|number| CheckFinding {
                number,
                status: FindingStatus::Open,
            })
            .collect(),
        unknown_closing_lines: Vec::new(),
    };
    for (line, text) in closing_lines {
        match parse_closing_line(text) {
            Some((ranges, status)) if ranges.iter().all(is_known) => {
                let is_named = |f: &CheckFinding| ranges.iter().any(|r| r.contains(&f.number));
                for f in file.findings.iter_mut().filter(|f| is_named(f)) {
                    f.status = status.clone();
                }
            }
            // Neither a form that the rules do not have nor a number that no
            // finding has closes anything. A finding would otherwise count as
            // closed by a typing error.
            _ => file.unknown_closing_lines.push(UnknownClosingLine {
                line,
                text: text.to_owned(),
            }),
        }
    }
    file
}
