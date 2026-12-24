//! The adapters, one per coding agent that katai serves. An adapter knows
//! what differs for its agent, and the rest of the program asks an adapter
//! and names no agent (ADR-3). This module also names the capabilities that
//! a session may have, because which of them a session has differs per
//! agent.

use std::collections::BTreeSet;

mod claude_code;
mod codex;

/// What katai knows of one coding agent.
pub trait Adapter {
    /// Returns the agent's name in an event, as `claude-code`. It is also the
    /// agent's key below `models` in the user's settings file, so another
    /// name would make a file that has the key fail to read.
    fn name(&self) -> &'static str;

    /// Returns the variable that holds the session's id in each shell
    /// command of the agent. In a subagent's command it holds the id of the
    /// main session, the one that the user started and that started the
    /// subagent.
    fn session_variable(&self) -> &'static str;
}

/// Every adapter. A command that finds the variables of several agents
/// names them in this order.
pub const ADAPTERS: [&dyn Adapter; 2] = [&claude_code::ClaudeCode, &codex::Codex];

/// A coding agent that has an adapter, by its name, as `claude-code`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CodingAgent(&'static str);

impl CodingAgent {
    /// Returns every agent that has an adapter, in the order of `ADAPTERS`.
    pub fn all() -> [CodingAgent; ADAPTERS.len()] {
        ADAPTERS.map(|a| Self(a.name()))
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }
}

/// What a coding-agent session can do beyond running a command. katai
/// prints a stage's step as a text made of templates. A template may ask for
/// a capability, and katai prints that template only to a session that has it
/// (ADR-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    /// The owner's reply starts the session's next turn by itself.
    Wake,
    /// The session can be handed over to a fresh one before the next stage.
    Handover,
    /// A command runs beside the work, and its end wakes the session.
    BackgroundCommand,
    /// The session passes a model when it starts a subagent.
    SubagentModelOverride,
}

/// The capabilities of the session that calls a command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Capabilities(BTreeSet<Capability>);

impl Capabilities {
    /// Says whether the session has capability `c`.
    pub fn contains(&self, c: Capability) -> bool {
        self.0.contains(&c)
    }
}

impl FromIterator<Capability> for Capabilities {
    fn from_iter<I: IntoIterator<Item = Capability>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}
