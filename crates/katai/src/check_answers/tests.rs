//! The unit test of the findings in an answer file and of the lines that close
//! them, on texts alone. Through the command each case would start a server.

use super::*;
use proptest::prelude::*;
use proptest::sample::Index;

/// What is wrong with an answer that is nearly right.
#[derive(Clone, Copy, Debug)]
enum AnswerMistake {
    /// Neither a finding nor the line `no findings` is there.
    NoFindings,
    /// One entry among the findings starts with this mark and not with a number.
    Mark(&'static str),
    /// Another heading stands above the findings.
    HeadingAbove,
    /// The heading `## Closed` stands below the findings with a closing line, which
    /// only whoever repairs the findings may write.
    ClosedBelow,
    OpenFence,
    NotUtf8,
}

/// One answer of a reader.
#[derive(Clone, Debug)]
struct DrawnAnswer {
    /// One entry per finding, which says whether it quotes code in a fenced block.
    findings: Vec<bool>,
    has_heading: bool,
    has_notes: bool,
    /// katai refuses the answer where it has one.
    mistake: Option<AnswerMistake>,
}

fn drawn_answers() -> impl Strategy<Value = Vec<DrawnAnswer>> {
    let mistake = prop::sample::select(vec![
        AnswerMistake::NoFindings,
        AnswerMistake::Mark("-"),
        AnswerMistake::Mark("2)"),
        AnswerMistake::HeadingAbove,
        AnswerMistake::ClosedBelow,
        AnswerMistake::OpenFence,
        AnswerMistake::NotUtf8,
    ]);
    let answer = (
        prop::collection::vec(any::<bool>(), 0..=5),
        any::<bool>(),
        any::<bool>(),
        prop::option::weighted(0.3, mistake),
    )
        .prop_map(|(findings, has_heading, has_notes, mistake)| DrawnAnswer {
            findings,
            has_heading,
            has_notes,
            mistake,
        });
    prop::collection::vec(answer, 1..=4)
}

impl DrawnAnswer {
    /// Returns the lines that the answer would have without its mistake. The heading
    /// is not among them, and the findings are numbered from `first_number`.
    fn lines(&self, first_number: usize) -> Vec<String> {
        let mut lines = Vec::new();
        if self.findings.is_empty() {
            lines.push(NO_FINDINGS_LINE.to_owned());
        }
        for (number, has_fence) in (first_number..).zip(&self.findings) {
            // The text has a second number and a second `. `, and only the number at
            // its start may change.
            lines.push(format!("{number}. `a.rs:9`: it is wrong. 1.5 is right."));
            if *has_fence {
                // Each quoted line would count if it stood outside the block.
                let quoted = ["```text", "99. a finding", CLOSED_HEADING, "- b", "```"];
                lines.extend(quoted.map(str::to_owned));
            }
            lines.push("   1. A line of the same finding.".to_owned());
        }
        if self.has_notes {
            let notes = [NOTES_HEADING, "- A claim that held.", "1. Another one."];
            lines.extend(notes.map(str::to_owned));
        }
        lines
    }

    /// Returns what the reader hands in, and why katai refuses it where it has a
    /// mistake.
    fn submitted(&self) -> (Vec<u8>, Option<CheckAnswerParseError>) {
        // Every reader numbers its findings from 1.
        let mut lines = self.lines(1);
        if self.has_heading {
            lines.splice(0..0, [FINDINGS_HEADING.to_owned(), String::new()]);
        }
        let mut last_byte = None;
        let error = self.mistake.map(|mistake| match mistake {
            AnswerMistake::NoFindings => {
                lines = vec!["It looks good.".to_owned(), NOTES_HEADING.to_owned()];
                CheckAnswerParseError::MissingFindings
            }
            AnswerMistake::Mark(mark) => {
                let notes = lines.iter().position(|l| l == NOTES_HEADING);
                let end = notes.unwrap_or(lines.len());
                lines.insert(end, format!("{mark} `b.rs:9`: it is wrong."));
                CheckAnswerParseError::UnnumberedFinding { line: end + 1 }
            }
            AnswerMistake::HeadingAbove => {
                lines.insert(0, "## Summary".to_owned());
                CheckAnswerParseError::UnexpectedHeading {
                    line: 1,
                    text: "## Summary".to_owned(),
                }
            }
            AnswerMistake::ClosedBelow => {
                lines.extend([CLOSED_HEADING, "1: ticket"].map(str::to_owned));
                CheckAnswerParseError::UnexpectedHeading {
                    line: lines.len() - 1,
                    text: CLOSED_HEADING.to_owned(),
                }
            }
            AnswerMistake::OpenFence => {
                lines.push("```text".to_owned());
                CheckAnswerParseError::OpenFence { line: lines.len() }
            }
            AnswerMistake::NotUtf8 => {
                last_byte = Some(0xff);
                CheckAnswerParseError::NotUtf8 { line: lines.len() }
            }
        });
        let bytes = lines.join("\n").into_bytes().into_iter().chain(last_byte);
        (bytes.collect(), error)
    }
}

/// What is wrong with a closing line that is nearly right.
#[derive(Clone, Copy, Debug)]
enum ClosingMistake {
    NoReason,
    NoCommit,
    NoRangeEnd,
    /// It names the number after the last finding.
    UnknownNumber,
}

/// One line below a heading `## Closed`.
#[derive(Clone, Debug)]
struct DrawnClosing {
    /// The answer that the line stands below.
    answer: Index,
    /// The two ends of the range that the line names, in any order. Where both are
    /// one finding, the line names it by its number alone.
    range: [Index; 2],
    /// One more finding, which the line names after the range.
    other: Option<Index>,
    form: String,
    status: FindingStatus,
    mistake: Option<ClosingMistake>,
}

/// Draws what stands after the first colon of a closing line, such as `fixed 9e01d4a`, with
/// the status that it gives.
fn drawn_closing_form() -> impl Strategy<Value = (String, FindingStatus)> {
    let closed = |commit| FindingStatus::Closed { commit };
    prop_oneof![
        Just(("question".to_owned(), FindingStatus::AwaitingOwner)),
        Just(("ticket".to_owned(), closed(None))),
        Just(("applied in the plan".to_owned(), closed(None))),
        // A reason can hold the signs that divide the line before it, such as the
        // colon of `main.rs:12`.
        "[a-z:,0-9-]{1,8}( [a-z:,0-9-]{1,8}){0,3}"
            .prop_map(move |reason| (format!("declined: {reason}"), closed(None))),
        ("applied|fixed", "[0-9a-f]{7,40}")
            .prop_map(move |(word, commit)| (format!("{word} {commit}"), closed(Some(commit)))),
    ]
}

fn drawn_closing_lines() -> impl Strategy<Value = Vec<DrawnClosing>> {
    let mistake = prop::sample::select(vec![
        ClosingMistake::NoReason,
        ClosingMistake::NoCommit,
        ClosingMistake::NoRangeEnd,
        ClosingMistake::UnknownNumber,
    ]);
    let closing = (
        any::<Index>(),
        any::<[Index; 2]>(),
        any::<Option<Index>>(),
        drawn_closing_form(),
        prop::option::weighted(0.3, mistake),
    )
        .prop_map(
            |(answer, range, other, (form, status), mistake)| DrawnClosing {
                answer,
                range,
                other,
                form,
                status,
                mistake,
            },
        );
    prop::collection::vec(closing, 0..8)
}

impl DrawnClosing {
    /// Returns the numbers of the findings that the line names, of `count`.
    fn numbers(&self, count: usize) -> Vec<usize> {
        let [first, last] = self.sorted_range(count);
        (first..=last)
            .chain(self.other.map(|i| i.index(count) + 1))
            .collect()
    }

    fn sorted_range(&self, count: usize) -> [usize; 2] {
        let mut ends = self.range.map(|i| i.index(count) + 1);
        ends.sort_unstable();
        ends
    }

    /// Returns the line, with its mistake where it has one.
    fn line(&self, count: usize) -> String {
        let [first, last] = self.sorted_range(count);
        let range = if first == last {
            first.to_string()
        } else {
            format!("{first}-{last}")
        };
        let numbers = match self.other {
            Some(i) => format!("{range}, {}", i.index(count) + 1),
            None => range,
        };
        let form = &self.form;
        match self.mistake {
            None => format!("{numbers}: {form}"),
            Some(ClosingMistake::NoReason) => format!("{numbers}: declined:"),
            Some(ClosingMistake::NoCommit) => format!("{numbers}: fixed"),
            Some(ClosingMistake::NoRangeEnd) => format!("{first}-: {form}"),
            Some(ClosingMistake::UnknownNumber) => format!("{numbers}, {}: {form}", count + 1),
        }
    }
}

proptest! {
    #[test]
    fn a_finding_keeps_its_number_and_its_closing(
        answers in drawn_answers(),
        closings in drawn_closing_lines(),
    ) {
        // We write a file answer by answer, as the command does, with closing lines
        // below some answers, and note beside it the status that each finding then has.
        // At the end the whole file has to read back as we noted it.

        // An answer with a mistake adds nothing to the file.
        let accepted = answers.iter().filter(|a| a.mistake.is_none());
        let count: usize = accepted.map(|a| a.findings.len()).sum();
        let mut lines: Vec<String> = Vec::new();
        let mut statuses = vec![FindingStatus::Open; count];
        let mut unknown = Vec::new();
        let mut first_number = 1;
        for (i, answer) in answers.iter().enumerate() {
            let (submitted, error) = answer.submitted();
            match (parse_check_answer(&submitted), error) {
                (Ok(parsed), None) => {
                    let first = u32::try_from(first_number).unwrap();
                    let block = format_answer_block(&parsed, first);
                    // Only the numbers differ from what the reader wrote.
                    let below_heading = answer.lines(first_number).join("\n");
                    prop_assert_eq!(&block, &format!("{FINDINGS_HEADING}\n\n{below_heading}\n"));
                    lines.extend(block.lines().map(str::to_owned));
                    first_number += answer.findings.len();
                }
                // An answer with a mistake has to fail with the error of that mistake,
                // and one without a mistake must not fail.
                (parsed, error) => prop_assert_eq!(parsed.err(), error),
            }

            // A line can name a finding of an answer that comes after it. Without
            // a finding there is nothing that a line could name.
            let below = closings
                .iter()
                .filter(|c| count > 0 && c.answer.index(answers.len()) == i);
            for (k, closing) in below.enumerate() {
                if k == 0 {
                    lines.push(CLOSED_HEADING.to_owned());
                }
                let text = closing.line(count);
                lines.push(text.clone());
                if closing.mistake.is_some() {
                    unknown.push(UnknownClosingLine { line: lines.len(), text });
                } else {
                    // The last line that names a finding counts, as in the program.
                    for number in closing.numbers(count) {
                        statuses[number - 1] = closing.status.clone();
                    }
                }
            }
        }

        let findings = (1..)
            .zip(statuses)
            .map(|(number, status)| CheckFinding { number, status })
            .collect();
        let expected = CheckAnswerFile { findings, unknown_closing_lines: unknown };
        prop_assert_eq!(parse_answer_file(&lines.join("\n")), expected);
    }
}
