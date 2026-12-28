use super::{Adapter, Capability};

/// Codex.
pub struct Codex;

impl Adapter for Codex {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn session_variable(&self) -> &'static str {
        // A subagent of Codex has a thread of its own in `CODEX_THREAD_ID`.
        // This variable keeps the main session's id, and katai sends the
        // owner's replies to the main session.
        "CODEX_SESSION_ID"
    }

    fn capabilities(&self) -> &'static [Capability] {
        // The end of a background command does not wake a session of Codex, which
        // reads the running command again until it ends (ADR-3). A subagent of
        // Codex takes a model only where the owner turned that feature on, and
        // katai cannot see yet whether they did.
        &[]
    }
}
