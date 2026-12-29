use super::{Adapter, Capability, SubagentWaitMethod};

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
        // reads the running command again until it ends (ADR-3).
        &[Capability::SubagentModelOverride]
    }

    fn subagent_wait_method(&self) -> SubagentWaitMethod {
        // The feature `wake_on_agent_messages` of Codex would wake the session at
        // the end of a subagent. It is off by default (ADR-3).
        SubagentWaitMethod::Tool("wait_agent".to_owned())
    }
}
