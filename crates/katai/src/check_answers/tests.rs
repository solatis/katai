//! The unit test of the findings in an answer file and of the lines that close
//! them, on texts alone. Through the command each case would start a server.

use super::*;
use proptest::prelude::*;
use proptest::sample::Index;

/// One answer of a reader.
#[derive(Clone, Debug)]
struct DrawnAnswer {
    /// One entry per finding, which says whether it quotes code in a fenced block.
    findings: Vec<bool>,
    has_notes: bool,
}

fn drawn_answers() -> impl Strategy<Value = Vec<DrawnAnswer>> {
    let answer = (prop::collection::vec(any::<bool>(), 0..=5), any::<bool>()).prop_map(
        |(findings, has_notes)| DrawnAnswer {
            findings,
            has_notes,
        },
    );
    prop::collection::vec(answer, 1..=4)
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
    /// Two findings, which the line names as a range.
    range: [Index; 2],
    /// One more finding, which the line names after the range.
    other: Option<Index>,
    form: String,
    status: FindingStatus,
    mistake: Option<ClosingMistake>,
}

/// Draws the form of a closing line with the status that it gives.
fn drawn_closing_form() -> impl Strategy<Value = (String, FindingStatus)> {
    let closed = |commit| FindingStatus::Closed { commit };
    prop_oneof![
        Just(("question".to_owned(), FindingStatus::AwaitingOwner)),
        Just(("ticket".to_owned(), closed(None))),
        Just(("applied in the plan".to_owned(), closed(None))),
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

/// The text of an answer file that grows line by line.
#[derive(Default)]
struct AnswerFileText {
    lines: Vec<String>,
}

impl AnswerFileText {
    fn push(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    /// Adds the block of `a`, whose findings are numbered from `first_number`.
    fn push_answer(&mut self, a: &DrawnAnswer, first_number: usize) {
        self.push(FINDINGS_HEADING);
        if a.findings.is_empty() {
            self.push(NO_FINDINGS_LINE);
        }
        for (number, has_fence) in (first_number..).zip(&a.findings) {
            self.push(format!("{number}. `a.rs:9`: it is wrong."));
            if *has_fence {
                // Each quoted line would count if it stood outside the block.
                for quoted in ["```text", "99. a finding", CLOSED_HEADING, "```"] {
                    self.push(quoted);
                }
            }
            self.push("   1. A line of the same finding.");
        }
        if a.has_notes {
            self.push(NOTES_HEADING);
            self.push("1. A claim that held.");
        }
    }
}

proptest! {
    #[test]
    fn a_finding_keeps_its_number_and_its_closing(
        answers in drawn_answers(),
        closings in drawn_closing_lines(),
    ) {
        let count: usize = answers.iter().map(|a| a.findings.len()).sum();
        let mut file = AnswerFileText::default();
        let mut statuses = vec![FindingStatus::Open; count];
        let mut unknown = Vec::new();
        let mut first_number = 1;
        for (i, answer) in answers.iter().enumerate() {
            file.push_answer(answer, first_number);
            first_number += answer.findings.len();

            // A line can name a finding of an answer that comes after it. Without
            // a finding there is nothing that a line could name.
            let below = closings
                .iter()
                .filter(|c| count > 0 && c.answer.index(answers.len()) == i);
            for (k, closing) in below.enumerate() {
                if k == 0 {
                    file.push(CLOSED_HEADING);
                }
                let text = closing.line(count);
                file.push(text.clone());
                if closing.mistake.is_some() {
                    unknown.push(UnknownClosingLine { line: file.lines.len(), text });
                } else {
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
        prop_assert_eq!(parse_answer_file(&file.lines.join("\n")), expected);
    }
}
