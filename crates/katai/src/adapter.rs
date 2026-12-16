//! The adapters, one per coding agent that katai serves. An adapter knows
//! what differs for its agent, and the rest of the program asks an adapter
//! and names no agent (ADR-3).

mod claude_code;
mod codex;

/// What katai knows of one coding agent.
pub trait Adapter {
    /// Returns the agent's name in an event, as `claude-code`.
    fn name(&self) -> &'static str;

    /// Returns the variable that holds the id of the main session in each
    /// shell command of the agent's sessions and of their subagents.
    fn session_variable(&self) -> &'static str;
}

/// Every adapter, in the order in which a command reads their variables.
pub const ADAPTERS: [&dyn Adapter; 2] = [&claude_code::ClaudeCode, &codex::Codex];
