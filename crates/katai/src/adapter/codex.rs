//! The adapter of Codex.

use super::Adapter;

/// Codex.
pub struct Codex;

impl Adapter for Codex {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn session_variable(&self) -> &'static str {
        // A subagent of Codex has a thread of its own in `CODEX_THREAD_ID`,
        // and this variable keeps the main session's id, where a reply goes.
        "CODEX_SESSION_ID"
    }
}
