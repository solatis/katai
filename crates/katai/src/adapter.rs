//! The adapters, one per coding agent that katai serves. An adapter knows
//! what differs for its agent, and the rest of the program asks an adapter
//! and names no agent (ADR-3).

mod claude_code;
mod codex;

/// What katai knows of one coding agent.
pub trait Adapter {
    /// Returns the agent's name in an event, as `claude-code`.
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
