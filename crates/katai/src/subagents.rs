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
    /// The whole prompt. It may have several lines. It may not hold the tag
    /// `</subagent_prompt>`, which ends the prompt in the text, so a session could
    /// take it for the end. Nothing checks that.
    pub prompt: &'a str,
}

/// How to start a subagent, for every session. The text puts the prompt between
/// two tags, so that a prompt with empty lines or headings of its own still has
/// two clear ends.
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

/// How a session waits where the end of a subagent wakes it.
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
/// role, such as "the model `opus` at the effort `high`". The model is "your own
/// model" where they chose none or chose that of the session, and the effort is
/// "your own effort" where they chose none.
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
        // The owner chooses a model for each coding agent. A `start` has `setup`
        // ask for the model of the agent that calls, and no later step asks. So
        // where a session of the other agent goes on with the run, the model for
        // that agent can be missing here.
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
