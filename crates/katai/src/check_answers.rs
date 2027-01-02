//! The findings in the answers to a check and the lines that close them, as an
//! answer file holds them. Each task, which is the file that tells a reader what to
//! check, has one answer file. The module works on texts alone.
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
use std::error::Error;
use std::fmt;
use std::ops::RangeInclusive;

use crate::programs::escape_control_characters;
use crate::settings::{ParseError, decode_utf8};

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
    /// line says what the owner's answer led to. Only where katai decides which
    /// checks have to run does it count as closed, so that no check waits for the
    /// owner (ADR-18).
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

/// What `list_unfenced_lines` finds in a text. Each line is given with its number,
/// from 1.
pub struct UnfencedLines<'a> {
    pub lines: Vec<(usize, &'a str)>,
    /// The line at which a fenced block starts that does not end.
    open_fence: Option<usize>,
}

/// Lists the lines of `text` outside fenced blocks. Whoever wrote the text, such as the
/// reader of a check, quotes code in such blocks, and a quoted line can look like a finding
/// or a heading.
pub fn list_unfenced_lines(text: &str) -> UnfencedLines<'_> {
    let mut lines = Vec::new();
    let mut open_fence: Option<(usize, Fence)> = None;
    for (number, line) in (1..).zip(text.lines()) {
        match &open_fence {
            Some((_, f)) if is_fence_end(line, f) => open_fence = None,
            Some(_) => {}
            None => match parse_fence_start(line) {
                Some(f) => open_fence = Some((number, f)),
                None => lines.push((number, line)),
            },
        }
    }
    UnfencedLines {
        lines,
        open_fence: open_fence.map(|(number, _)| number),
    }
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
/// `git log --oneline` prints it, which is to seven digits or more. In full it has
/// 40 digits, or 64 in a repository that uses SHA-256.
fn is_commit_id(text: &str) -> bool {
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
            ("applied" | "fixed", commit) if is_commit_id(commit) => FindingStatus::Closed {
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
    // A block without an end would hide the lines below it. `parse_check_answer`
    // refuses an answer with one, so no answer brings one into the file.
    for (number, line) in list_unfenced_lines(text).lines {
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
    //    of a finding counts. We need all findings before that, because whoever
    //    closes a finding of the second answer may write the line below the
    //    `## Closed` of the first one, which stands above that finding.

    // 1. go over the lines
    let (numbers, closing_lines) = split_answer_file(text);

    // 2. apply the closing lines
    let known: BTreeSet<u32> = numbers.iter().copied().collect();
    // A range is known where as many findings lie in it as it has numbers. We do not
    // look each number up, because a typing error can make a range of billions. The
    // length of the longest range is one more than a `u32` can hold.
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
            // closed by a typing error. A line with one unknown number closes none
            // of its findings, because `1, 33` can be meant as `1, 3`, and whoever
            // wrote the line has to look at it again.
            _ => file.unknown_closing_lines.push(UnknownClosingLine {
                line,
                text: text.to_owned(),
            }),
        }
    }
    file
}

/// Why an answer cannot be added to an answer file. Each line is counted from 1.
#[derive(Debug, PartialEq, Eq)]
pub enum CheckAnswerParseError {
    /// `line` holds the first byte that is no UTF-8.
    NotUtf8 { line: usize },
    /// It has neither a finding nor the line `no findings`.
    MissingFindings,
    /// A heading of the second level that the form does not have at that place, such
    /// as `## Closed`, by which a reader would close its own findings.
    UnexpectedHeading { line: usize, text: String },
    /// A list entry at the first column among the findings that does not start with a
    /// number, a period and a space. It would be saved and never be open.
    UnnumberedFinding { line: usize },
    /// A fenced block that starts at this line does not end. It would hide every later
    /// answer.
    OpenFence { line: usize },
}

impl fmt::Display for CheckAnswerParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtf8 { line } => write!(f, "its line {line} is not UTF-8"),
            Self::MissingFindings => write!(
                f,
                "it has neither a finding nor the line `{NO_FINDINGS_LINE}`"
            ),
            Self::UnexpectedHeading { line, text } => write!(
                f,
                "its line {line} is the heading `{}`, which has no place there",
                escape_control_characters(text)
            ),
            Self::UnnumberedFinding { line } => write!(
                f,
                "the entry at its line {line} does not start with a number, a period and a space"
            ),
            Self::OpenFence { line } => {
                write!(
                    f,
                    "the fenced block that starts at its line {line} does not end"
                )
            }
        }
    }
}

impl Error for CheckAnswerParseError {}

/// One answer that katai could read: numbered findings, or the line `no findings`.
/// Where it has both, the findings count.
#[derive(Debug, PartialEq, Eq)]
pub struct CheckAnswer {
    /// The text without a heading `## Findings` of the reader, because
    /// `format_answer_block` writes one.
    text: String,
    /// The lines of `text` at which a finding starts, from 0.
    finding_starts: Vec<usize>,
}

/// Says whether `line` is the entry of a list, with a mark such as `-`, `1.` or `2)` at
/// the first column.
fn is_list_entry(line: &str) -> bool {
    if let Some(after_mark) = line.strip_prefix(['-', '*', '+']) {
        // `---` and `**a word**` are no entries.
        return after_mark.is_empty() || after_mark.starts_with(char::is_whitespace);
    }
    let after_number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let has_number = after_number.len() < line.len();
    // `1.5` is a number and no entry. An entry without a space, as `1.a`, is meant as
    // one.
    has_number
        && after_number
            .strip_prefix(['.', ')'])
            .is_some_and(|text| !text.starts_with(|c: char| c.is_ascii_digit()))
}

/// Checks the form of the answer `bytes`, and returns the answer as a file of answers
/// takes it. Fails with the first thing that is wrong with its form.
pub fn parse_check_answer(bytes: &[u8]) -> Result<CheckAnswer, CheckAnswerParseError> {
    // We refuse what katai could not read back from the file later, and keep the rest
    // as the reader wrote it.
    //
    // 1. We read the bytes as text and find the lines outside fenced blocks, because
    //    only those can be a heading or a finding.
    // 2. We go over these lines. We note where each finding starts and where the
    //    heading of the findings ends, and refuse a heading or an entry that has no
    //    place there.
    // 3. We refuse an answer without a result.
    // 4. We cut off the heading and the blank lines around the text, and count the
    //    starts of the findings from the first line that is left.

    // 1. read the text
    let text = decode_utf8(Some(bytes)).map_err(|e| match e {
        ParseError::NotUtf8 { line } => CheckAnswerParseError::NotUtf8 { line },
        e => unreachable!("the decoding of a text fails only with `NotUtf8`, and not with: {e}"),
    })?;
    let UnfencedLines { lines, open_fence } = list_unfenced_lines(text);
    if let Some(line) = open_fence {
        return Err(CheckAnswerParseError::OpenFence { line });
    }

    // 2. go over the lines
    let is_first = |number| text.lines().take(number - 1).all(|l| l.trim().is_empty());
    // How many lines of the text end with the heading `## Findings`: none where the
    // reader wrote no heading.
    let mut heading_end = 0;
    let mut is_in_notes = false;
    let mut says_no_findings = false;
    let mut finding_lines = Vec::new();
    for (number, line) in lines {
        if line.starts_with("## ") {
            match line.trim_end() {
                FINDINGS_HEADING if is_first(number) => heading_end = number,
                NOTES_HEADING if !is_in_notes => is_in_notes = true,
                // `parse_answer_file` reads findings only below `## Findings`, so one
                // below any other heading would be lost once it is in the file.
                _ => {
                    return Err(CheckAnswerParseError::UnexpectedHeading {
                        line: number,
                        text: line.trim_end().to_owned(),
                    });
                }
            }
        } else if is_in_notes {
            // What stands below the notes is no finding.
        } else if parse_finding_start(line).is_some() {
            finding_lines.push(number);
        } else if is_list_entry(line) {
            return Err(CheckAnswerParseError::UnnumberedFinding { line: number });
        } else {
            says_no_findings |= line.trim_end() == NO_FINDINGS_LINE;
        }
    }

    // 3. refuse an answer without a result
    // An answer that broke off would otherwise look like a check that found nothing.
    if finding_lines.is_empty() && !says_no_findings {
        return Err(CheckAnswerParseError::MissingFindings);
    }

    // 4. cut off the heading and the blank lines
    let is_blank = |line: &&str| line.trim().is_empty();
    let blank_count = text.lines().skip(heading_end).take_while(is_blank).count();
    let start = heading_end + blank_count;
    let mut kept: Vec<&str> = text.lines().skip(start).collect();
    while kept.last().is_some_and(is_blank) {
        kept.pop();
    }
    Ok(CheckAnswer {
        text: kept.join("\n"),
        // The numbers of the lines count from 1 and the starts from 0. No finding
        // stands above `start`, because all lines there are the heading or blank.
        finding_starts: finding_lines.iter().map(|n| n - 1 - start).collect(),
    })
}

/// Returns the block that is added to an answer file for `a`, with its findings
/// numbered from `first_number` on.
pub fn format_answer_block(a: &CheckAnswer, first_number: u32) -> String {
    let mut lines: Vec<String> = a.text.lines().map(str::to_owned).collect();
    // The reader does not know how many findings the other answers have, so its own
    // numbers do not count. The rest stays as it wrote it.
    for (number, start) in (first_number..).zip(&a.finding_starts) {
        let (_, text) = lines[*start]
            .split_once(". ")
            .expect("a finding starts with a number, a period and a space");
        lines[*start] = format!("{number}. {text}");
    }
    format!("{FINDINGS_HEADING}\n\n{}\n", lines.join("\n"))
}
