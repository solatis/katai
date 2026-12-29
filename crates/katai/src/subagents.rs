//! The texts that tell a session how to start a subagent and how to wait for
//! it. A step or a command that needs a subagent takes both from here and words
//! neither itself, so that a session reads the same instructions everywhere
//! (ADR-3).

use std::collections::BTreeSet;

use askama::Template;

use crate::adapter::{Capability, SubagentWaitMethod};
use crate::settings::{RoleModel, SubagentModel, SubagentRole};
use crate::stage_settings::{LayeredSettings, model_setting};
use crate::steps::render_text;
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// A subagent that a session is to start.
pub struct SubagentSpec<'a> {
    /// The name by which the coding agent knows the subagent.
    pub name: &'a str,
    /// The role, whose setting gives the model and the effort.
    pub role: SubagentRole,
    /// The whole prompt. It may have several lines.
    pub prompt: &'a str,
}

/// How to start a subagent, for every session. The text puts the prompt between
/// two tags, so that a prompt with empty lines or headings of its own still has
/// two clear ends. Nothing escapes a closing tag inside the prompt.
#[derive(Template)]
#[template(path = "shared/subagents/start.md")]
pub(crate) struct SubagentStartTemplate<'a> {
    pub name: &'a str,
    pub prompt: &'a str,
}

/// The model and the effort of a subagent, for a session that can pass them.
#[derive(Template)]
#[template(path = "shared/subagents/start-model.md")]
pub(crate) struct SubagentModelTemplate<'a> {
    pub model_and_effort: &'a str,
}

/// How a session waits that the end of a subagent wakes.
#[derive(Template)]
#[template(path = "shared/subagents/wait-wake.md")]
pub(crate) struct SubagentWaitByWakeTemplate;

/// How a session waits with a tool.
#[derive(Template)]
#[template(path = "shared/subagents/wait-tool.md")]
pub(crate) struct SubagentWaitToolTemplate<'a> {
    pub tool: &'a str,
}

/// Returns the words for the model and the effort that the owner chose for a
/// role, such as "the model `opus` at the effort `high`". Without a choice, and
/// for `session`, the model is "your own model". Without an effort it is "your
/// own effort".
fn describe_model_and_effort(r: Option<&RoleModel>) -> String {
    // The session's own model and effort are named, although they sound like the
    // default. An agent can start a subagent on another model, or at another
    // effort, where the session names none.
    let model = match r.map(|r| &r.model) {
        Some(named @ SubagentModel::Named(_)) => format!("the model `{}`", named.as_str()),
        Some(SubagentModel::Inherit) | None => "your own model".to_owned(),
    };
    let effort = match r.and_then(|r| r.effort) {
        Some(effort) => format!("the effort `{}`", effort.word()),
        None => "your own effort".to_owned(),
    };
    format!("{model} at {effort}")
}

/// Returns the texts that tell a session to start the subagent `s`: how to start
/// it, and below that its model and effort where the session can pass them. A
/// caller prints `format_subagent_wait` once below the starts of its subagents.
pub fn format_subagent_start(
    s: &SubagentSpec,
    settings: &LayeredSettings,
    capabilities: &BTreeSet<Capability>,
) -> Vec<String> {
    let mut texts = vec![render_text(&SubagentStartTemplate {
        name: s.name,
        prompt: s.prompt,
    })];
    if capabilities.contains(&Capability::SubagentModelOverride) {
        // The model can be missing, although `setup` asks for each one that a
        // stage declares. The owner chooses the models per coding agent, and only
        // a `start` looks for a missing one. So a session of another agent can go
        // on with the run without one.
        let model = settings.resolve(model_setting(s.role));
        texts.push(render_text(&SubagentModelTemplate {
            model_and_effort: &describe_model_and_effort(model),
        }));
    }
    texts
}

/// Returns the text that tells a session how to wait for every subagent that it
/// started, in the way `m`.
pub fn format_subagent_wait(m: &SubagentWaitMethod) -> String {
    match m {
        SubagentWaitMethod::WakeOnEnd => render_text(&SubagentWaitByWakeTemplate),
        SubagentWaitMethod::Tool(tool) => render_text(&SubagentWaitToolTemplate { tool }),
    }
}
