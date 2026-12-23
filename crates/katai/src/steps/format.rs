//! The text of what the step engine answers, as a session reads it: a step
//! with its commands. The functions return the text, and the command that a
//! session runs writes it out.

use super::{
    Need, NextCommand, NextOption, OptionValue, Stage, StepContent, format_shell_option,
    target_name,
};

/// Returns option `o` as a command shows it. An option that the program
/// filled has its value, quoted for a shell. An option that the session fills
/// shows its words, as `--choice <first|second|third>`, or its name, as
/// `--start-at <start-at>`, and stands in square brackets where it is
/// optional.
fn format_option(o: &NextOption) -> String {
    match &o.value {
        OptionValue::Filled(text) => format_shell_option(o.name, text),
        OptionValue::Unfilled(need) => {
            let placeholder = if o.choices.is_empty() {
                o.name.to_owned()
            } else {
                o.choices.join("|")
            };
            let option = format!("--{} <{placeholder}>", o.name);
            match need {
                Need::Required => option,
                Need::Optional => format!("[{option}]"),
            }
        }
    }
}

/// Returns the shell command of `c`, as
/// `katai step test work --unit 41 --work-item a`. The unit stands directly
/// after the step where the run has one, because the session names the unit
/// in every call.
fn format_command<S: Stage>(c: &NextCommand<S>, work_unit_number: Option<u32>) -> String {
    let step = format!("katai step {} {}", S::NAME, target_name(c.target));
    std::iter::once(step)
        .chain(work_unit_number.map(|n| format!("--unit {n}")))
        .chain(c.options.iter().map(format_option))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns the section "Next" with one entry per command of `next`, as
/// "- the work is done: `katai step test show --unit 41 --work-item a`", or
/// `None` where there is no command, so that no heading stands above an empty
/// list.
fn format_next<S: Stage>(next: &[NextCommand<S>], work_unit_number: Option<u32>) -> Option<String> {
    if next.is_empty() {
        return None;
    }
    let entries: Vec<String> = next
        .iter()
        .map(|c| format!("- {}: `{}`", c.label, format_command(c, work_unit_number)))
        .collect();
    Some(format!("## Next\n\n{}", entries.join("\n")))
}

/// Joins the parts of a text with one empty line between them, and ends the
/// text with a line feed. No part ends with a line feed of its own.
fn join_parts(parts: impl IntoIterator<Item = String>) -> String {
    let mut text = parts.into_iter().collect::<Vec<_>>().join("\n\n");
    text.push('\n');
    text
}

/// Returns the text of a step of `S`: its title below the name of the stage,
/// its texts and its commands.
/// `work_unit_number` is `None` for a run without a unit, such as the
/// codebase analysis (ADR-10).
pub fn format_step<S: Stage>(content: &StepContent<S>, work_unit_number: Option<u32>) -> String {
    let title = format!("# {}: {}", S::NAME, content.title);
    join_parts(
        std::iter::once(title)
            .chain(content.texts.iter().cloned())
            .chain(format_next(&content.next, work_unit_number)),
    )
}
