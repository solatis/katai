use super::{Adapter, Capability, SubagentWaitMethod};

/// Claude Code.
pub struct ClaudeCode;

impl Adapter for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude-code"
    }

    fn session_variable(&self) -> &'static str {
        "CLAUDE_CODE_SESSION_ID"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[
            Capability::BackgroundCommand,
            Capability::SubagentModelOverride,
        ]
    }

    fn subagent_wait_method(&self) -> SubagentWaitMethod {
        SubagentWaitMethod::WakeOnEnd
    }
}
