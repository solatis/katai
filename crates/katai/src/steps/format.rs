//! The text of what the step engine answers, as a session reads it: a step
//! with its commands and the frame, a refusal, and an error of a call. The
//! frame is the introduction to a run, which a session reads above the first
//! step that it gets. `format_step` says which calls print it. The functions
//! return the text, and the command that a session runs writes it out.

use askama::Template;
use jiff::Timestamp;

use crate::files::ResolvedPath;
use crate::read_model::LastHolder;

use super::{
    CallError, DeferredStartCommand, NextCommand, NextCommandOption, OptionRequirement,
    OptionValue, RecordedStepError, Refusal, START, StageDefinition, StepContent,
    format_shell_option, render_text, target_name,
};

/// The part of the frame on the unit, the numbered container of the work that
/// a run is for. A run without a unit leaves the part out. It is a template
/// of its own, because a template of katai holds no condition (ADR-27).
#[derive(Clone, Template)]
#[template(path = "shared/work-unit-frame.md")]
pub struct WorkUnitFrameTemplate {
    pub work_unit_number: u32,
    /// The path of the folder with the unit's artifacts, the files that the
    /// stages write for the unit.
    pub artifacts_folder: String,
}

/// The values of the frame, which the caller read for the run. The type is the
/// template of the part that every stage shares.
#[derive(Clone, Template)]
#[template(path = "shared/frame.md")]
pub struct FrameValues<'a> {
    /// The path of the worktree's folder.
    pub worktree: &'a str,
    /// The name of the repository, such as `octocat/hello-world`, or the name
    /// of the main worktree's folder where the worktree has no remote
    /// repository. `RepositoryLocation::repository_display_name` gives it. The field
    /// `repository_folder_name` of a `WorkUnitKey` holds another name, that of
    /// the repository's folder in the data folder, such as `feed-518cce`.
    pub repository_display_name: &'a str,
    /// The path of the local note, in which the owner writes how agents work in this
    /// repository. The file may not exist.
    pub local_note_path: String,
    /// The part on the unit, or `None` for a run without a unit.
    pub work_unit: Option<WorkUnitFrameTemplate>,
}

/// Returns the parts of the frame of a run of `S`, in the order in which a
/// session reads them: the shared part, the part on the unit where the run
/// has one, and the stage's own.
fn format_frame<S: StageDefinition>(v: &FrameValues) -> Vec<String> {
    std::iter::once(render_text(v))
        .chain(v.work_unit.as_ref().map(render_text))
        .chain(std::iter::once(S::frame()))
        .collect()
}

/// The notice at a `start` that takes a unit from another session. The type is
/// its template.
#[derive(Template)]
#[template(path = "shared/earlier-holder.md")]
struct EarlierHolderTemplate<'a> {
    agent: &'a str,
    session: &'a str,
    last_event_at: Timestamp,
    stage: &'a str,
    step: &'a str,
    working_folder: &'a str,
}

/// Returns the notice on `h`. A value that `h` does not have reads
/// `not recorded`.
fn format_earlier_holder(h: &LastHolder) -> String {
    const NOT_RECORDED: &str = "not recorded";
    let step = h.last_step.as_ref();
    render_text(&EarlierHolderTemplate {
        agent: &h.session.name,
        session: &h.session.session,
        last_event_at: h.last_event_at,
        stage: step.map_or(NOT_RECORDED, |s| &s.stage),
        step: step.map_or(NOT_RECORDED, |s| &s.step),
        working_folder: step
            .and_then(|s| s.working_folder.as_ref())
            .map_or(NOT_RECORDED, ResolvedPath::as_str),
    })
}

/// What stands above the title of a step in the cases that `format_step` lists.
pub struct StepPreamble<'a> {
    pub frame: FrameValues<'a>,
    /// The session that held the unit before this `start` took it, where that was
    /// another one. A `start` that its session repeats has `None`, because that
    /// session holds the unit by then. So where the answer of the `start` was
    /// lost, or a crash cut the `start` short after it took the unit, the notice
    /// is lost. A call of a step has `None` too, because it takes no unit.
    pub earlier_holder: Option<&'a LastHolder>,
}

/// Returns the text that stands where a session fills a value in:
/// `<first|second>` for a value with the listed `words`, or `<name>` for any
/// other.
pub fn format_placeholder(name: &str, words: &[&str]) -> String {
    if words.is_empty() {
        format!("<{name}>")
    } else {
        format!("<{}>", words.join("|"))
    }
}

/// Returns option `o` as a command shows it. An option that the program
/// filled has its value, quoted for a shell. An option that the session fills
/// shows its words, as `--choice <first|second|third>`, or its name, as
/// `--start-at <start-at>`, and stands in square brackets where it is
/// optional.
fn format_option(o: &NextCommandOption) -> String {
    match &o.value {
        OptionValue::Filled(text) => format_shell_option(o.name, text),
        OptionValue::Unfilled(requirement) => {
            let placeholder = format_placeholder(o.name, &o.allowed_words);
            let option = format!("--{} {placeholder}", o.name);
            match requirement {
                OptionRequirement::Required => option,
                OptionRequirement::Optional => format!("[{option}]"),
            }
        }
    }
}

/// The name of the option that says which unit a call is for.
pub const WORK_UNIT_OPTION: &str = "work-unit";

/// Returns the shell command of the target `target` of the stage named `stage`,
/// with `options`, each of which is an option as a command shows it. Where the
/// run has a unit, every command names it, and it stands before the options.
fn join_command(
    stage: &str,
    target: &str,
    work_unit_number: Option<u32>,
    options: impl Iterator<Item = String>,
) -> String {
    std::iter::once(format!("katai step {stage} {target}"))
        .chain(work_unit_number.map(|n| format!("--{WORK_UNIT_OPTION} {n}")))
        .chain(options)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns the shell command of `c`, as
/// `katai step test work --work-unit 41 --work-item a`.
fn format_command<S: StageDefinition>(c: &NextCommand<S>, work_unit_number: Option<u32>) -> String {
    let options = c.options.iter().map(format_option);
    join_command(S::NAME, target_name(c.target), work_unit_number, options)
}

/// Returns the shell command that makes a call, such as
/// `katai step test start --work-unit 41 --selection 'a and b'`. `options` are
/// the names and the values of its options, and this function quotes the values.
/// `unfilled_options` come last. Each is a whole option with a place for its
/// value, as `--selection <name>`, and is printed as it is.
pub fn format_call_command<'a>(
    stage: &str,
    target: &str,
    work_unit_number: Option<u32>,
    options: impl Iterator<Item = (&'a str, &'a str)>,
    unfilled_options: impl Iterator<Item = String>,
) -> String {
    // A call carries each text without the quotes of the shell.
    let options = options
        .map(|(name, text)| format_shell_option(name, text))
        .chain(unfilled_options);
    join_command(stage, target, work_unit_number, options)
}

/// Returns the section "Next" with one entry per pair of a label and a
/// command, as
/// "- the work is done: `katai step test show --work-unit 41 --work-item a`",
/// or `None` where there is no pair, so that no heading stands above an empty
/// list.
pub fn format_command_section(commands: impl Iterator<Item = (String, String)>) -> Option<String> {
    let entries: Vec<String> = commands
        // A value with a line feed makes its entry span lines, and one with a
        // backtick ends the code mark early. The command itself stays right.
        .map(|(label, command)| format!("- {label}: `{command}`"))
        .collect();
    (!entries.is_empty()).then(|| format!("## Next\n\n{}", entries.join("\n")))
}

/// Returns the section "Next" with one entry per command of `next_commands`,
/// and after them one for `deferred_start_command`, or `None` where there is no
/// command.
fn format_next_commands<S: StageDefinition>(
    next_commands: &[NextCommand<S>],
    deferred_start_command: Option<&DeferredStartCommand>,
    work_unit_number: Option<u32>,
) -> Option<String> {
    let within_run = next_commands
        .iter()
        .map(|c| (c.label.to_owned(), format_command(c, work_unit_number)));
    // The stage is the one that was started and not the one that prints the
    // command.
    let back = deferred_start_command.map(|c| {
        let options = c
            .start
            .options
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()));
        let command = format_call_command(
            &c.start.stage,
            START,
            work_unit_number,
            options,
            std::iter::empty(),
        );
        (c.label.to_owned(), command)
    });
    format_command_section(within_run.chain(back))
}

/// Joins the parts of a text with one empty line between them, and ends the
/// text with a line feed. No part ends with a line feed of its own, because
/// askama leaves out the one that ends a template file.
pub fn join_parts(parts: impl IntoIterator<Item = String>) -> String {
    let mut text = parts.into_iter().collect::<Vec<_>>().join("\n\n");
    text.push('\n');
    text
}

/// Returns the text of a step of `S`: its title after the name of the stage,
/// its texts and its commands. Where `preamble` is there, the frame stands
/// above them, and below the frame the notice on an earlier holder, if there was
/// one.
/// The caller passes `preamble` in three cases. The step is the first of its run,
/// or the first of the codebase analysis, which keeps no run (ADR-10). A call
/// is repeated, and its step was printed with the frame before (ADR-26). A
/// `start` picks a run up, and its session may not hold the frame (ADR-29).
/// `work_unit_number` is `None` for a run without a unit, such as the
/// codebase analysis (ADR-10).
pub fn format_step<S: StageDefinition>(
    content: &StepContent<S>,
    work_unit_number: Option<u32>,
    preamble: Option<&StepPreamble>,
) -> String {
    let frame_parts = preamble.map_or_else(Vec::new, |p| format_frame::<S>(&p.frame));
    let notice = preamble
        .and_then(|p| p.earlier_holder)
        .map(format_earlier_holder);
    let title = format!("# {}: {}", S::NAME, content.title);
    join_parts(
        frame_parts
            .into_iter()
            .chain(notice)
            .chain(std::iter::once(title))
            .chain(content.texts.iter().cloned())
            .chain(format_next_commands(
                &content.next_commands,
                content.deferred_start_command.as_ref(),
                work_unit_number,
            )),
    )
}

/// Returns the text of refusal `r` with its commands below it, in the form
/// that the commands of a step have.
pub fn format_refusal<S: StageDefinition>(r: &Refusal<S>, work_unit_number: Option<u32>) -> String {
    // The command back to a deferred start is no command of the run, so a refusal
    // does not list it.
    join_parts(std::iter::once(r.text.clone()).chain(format_next_commands(
        &r.next_commands,
        None,
        work_unit_number,
    )))
}

// The templates of the errors of a call: one per case of `CallError`, where
// `InvalidValue` has two, and one for a run whose step cannot be read back.

#[derive(Template)]
#[template(path = "shared/errors/unknown-step.md")]
struct UnknownStepTemplate<'a> {
    stage: &'a str,
    name: &'a str,
}

/// `target` is the name of the step that the call names, or `start`.
#[derive(Template)]
#[template(path = "shared/errors/unknown-option.md")]
struct UnknownOptionTemplate<'a> {
    target: &'a str,
    option: &'a str,
    value: &'a str,
}

/// `value` is the second value that the call gives.
#[derive(Template)]
#[template(path = "shared/errors/duplicate-option.md")]
struct DuplicateOptionTemplate<'a> {
    option: &'a str,
    value: &'a str,
}

#[derive(Template)]
#[template(path = "shared/errors/missing-option.md")]
struct MissingOptionTemplate<'a> {
    option: &'a str,
}

#[derive(Template)]
#[template(path = "shared/errors/missing-work-unit.md")]
struct MissingWorkUnitTemplate<'a> {
    stage: &'a str,
}

/// The text for an option without listed words.
#[derive(Template)]
#[template(path = "shared/errors/invalid-value.md")]
struct InvalidValueTemplate<'a> {
    option: &'a str,
    value: &'a str,
}

/// The text for an option with listed words, which are `allowed_words`.
#[derive(Template)]
#[template(path = "shared/errors/invalid-word.md")]
struct InvalidWordTemplate<'a> {
    option: &'a str,
    value: &'a str,
    allowed_words: &'a [&'a str],
}

#[derive(Template)]
#[template(path = "shared/errors/unreadable-run.md")]
struct UnreadableRunTemplate<'a> {
    stage: &'a str,
    work_unit_number: u32,
    error: &'a RecordedStepError,
}

/// Returns the text for a call in the unit `work_unit_number` whose run of the
/// stage named `stage` cannot be read back because of `e`. It names the `start`
/// of the stage as the way on.
pub fn format_unreadable_run(stage: &str, work_unit_number: u32, e: &RecordedStepError) -> String {
    join_parts([render_text(&UnreadableRunTemplate {
        stage,
        work_unit_number,
        error: e,
    })])
}

/// Returns the text of `e` with the commands `next_commands` below it.
/// `next_commands` holds the commands that the run offers at its step, and is
/// empty where no run exists.
pub fn format_call_error<S: StageDefinition>(
    e: &CallError,
    next_commands: &[NextCommand<S>],
    work_unit_number: Option<u32>,
) -> String {
    let text = match e {
        CallError::UnknownStep { stage, name } => render_text(&UnknownStepTemplate { stage, name }),
        CallError::UnknownOption {
            target,
            option,
            value,
        } => render_text(&UnknownOptionTemplate {
            target,
            option,
            value,
        }),
        CallError::DuplicateOption { option, value } => {
            render_text(&DuplicateOptionTemplate { option, value })
        }
        CallError::MissingOption { option } => render_text(&MissingOptionTemplate { option }),
        CallError::MissingWorkUnit { stage } => render_text(&MissingWorkUnitTemplate { stage }),
        // A template holds no condition, so an option with listed words has a
        // text of its own (ADR-27).
        CallError::InvalidValue {
            option,
            value,
            allowed_words,
        } if allowed_words.is_empty() => render_text(&InvalidValueTemplate { option, value }),
        CallError::InvalidValue {
            option,
            value,
            allowed_words,
        } => render_text(&InvalidWordTemplate {
            option,
            value,
            allowed_words,
        }),
    };
    // At the last step of `setup`, the command back to a deferred start is left
    // out, because it is no command of the run. A session gets it by a call of
    // the step, which prints the step again.
    join_parts(std::iter::once(text).chain(format_next_commands(
        next_commands,
        None,
        work_unit_number,
    )))
}
