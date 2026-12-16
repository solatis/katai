//! The adapter of Claude Code.

use super::Adapter;

/// Claude Code.
pub struct ClaudeCode;

impl Adapter for ClaudeCode {
    fn name(&self) -> &'static str {
        "claude-code"
    }

    fn session_variable(&self) -> &'static str {
        "CLAUDE_CODE_SESSION_ID"
    }
}
