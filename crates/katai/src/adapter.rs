//! The adapters, one per coding agent that katai serves. An adapter knows
//! what differs for its agent, and the rest of the program asks an adapter
//! and names no agent (ADR-3). This module also names the capabilities that
//! a session may have and the ways in which it may wait for its subagents,
//! because both differ per agent.

mod claude_code;
mod codex;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// What a coding-agent session can do beyond running a command. katai
/// prints a stage's step as a text made of templates. A template may ask for
/// a capability, and katai prints that template only to a session that has it
/// (ADR-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    /// The owner's reply starts the session's next turn by itself.
    WakeOnReply,
    /// The session can be handed over to a fresh one before the next stage.
    Handover,
    /// A command runs beside the work, and its end wakes the session.
    BackgroundCommand,
    /// The session passes a model and an effort when it starts a subagent.
    SubagentModelOverride,
}

/// How a session waits for the subagents that it started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubagentWaitMethod {
    /// The end of a subagent starts the session's next turn by itself.
    WakeOnEnd,
    /// The end of a subagent starts no turn. The session calls the tool of this
    /// name, which returns once a subagent has ended or its own time limit has
    /// passed.
    Tool(String),
}

/// What katai knows of one coding agent.
pub trait Adapter {
    /// Returns the agent's name in an event, as `claude-code`. It is also the
    /// agent's key below `models` in the owner's settings file, so another
    /// name would make a file that has the key fail to read.
    fn name(&self) -> &'static str;

    /// Returns the variable that holds the session's id in each shell
    /// command of the agent. In a subagent's command it holds the id of the
    /// main session, the one that the owner started and that started the
    /// subagent.
    fn session_variable(&self) -> &'static str;

    /// Returns what each session of the agent can do with katai as it is
    /// installed now. A capability that rests on a plugin, such as the one that
    /// hands the owner's reply to a session, is left out, because nothing tells
    /// katai yet whether the plugin is there (ADR-3). One that rests on a setting
    /// of the agent, as `SubagentModelOverride` does in Codex, is listed where
    /// the setting is on by default. The owner may have turned it off, so a text
    /// for such a capability says what the session does without it.
    fn capabilities(&self) -> &'static [Capability];

    /// Returns how a session of the agent waits for its subagents, with the
    /// agent's default settings.
    fn subagent_wait_method(&self) -> SubagentWaitMethod;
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

    /// Returns the agent named `name`, or `None` where no adapter has the name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|a| a.0 == name)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// Returns the adapter of this agent.
    fn adapter(self) -> &'static dyn Adapter {
        ADAPTERS
            .into_iter()
            .find(|a| a.name() == self.0)
            // Only `all` makes a `CodingAgent`, and it takes each name from an
            // adapter.
            .expect("a `CodingAgent` has the name of an adapter")
    }

    /// Returns what a session of this agent can do, as `Adapter::capabilities`
    /// says.
    pub fn capabilities(self) -> BTreeSet<Capability> {
        self.adapter().capabilities().iter().copied().collect()
    }

    /// Returns how a session of this agent waits for its subagents, as
    /// `Adapter::subagent_wait_method` says.
    pub fn subagent_wait_method(self) -> SubagentWaitMethod {
        self.adapter().subagent_wait_method()
    }
}
