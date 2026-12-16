//! Which coding-agent session calls a command. Each agent gives the shell
//! commands of a session and of its subagents the main session's id in a
//! variable of its own. A command with the variables of two agents is
//! refused, because one agent runs inside the other and the command cannot
//! tell which one calls (ADR-6).

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;

use crate::adapter::{ADAPTERS, Adapter};
use crate::event::Agent;

#[cfg(test)]
mod tests;

/// Why katai cannot say which session calls a command.
#[derive(Debug)]
pub enum SessionError {
    /// The variables of the agents named `agents` are all set, so one agent
    /// runs inside another, and the command cannot tell which session calls
    /// (ADR-6).
    AmbiguousSession { agents: Vec<&'static str> },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AmbiguousSession { agents } => write!(
                f,
                "cannot tell which session calls: the session variables of {} are all set",
                agents.join(" and ")
            ),
        }
    }
}

impl Error for SessionError {}

/// Returns the session with the id `id` in the agent that adapter `a`
/// stands for. Its version, model and effort stay unknown, because a
/// variable carries only the id.
fn session_of(a: &dyn Adapter, id: String) -> Agent {
    Agent {
        name: a.name().to_owned(),
        session: id,
        version: None,
        model: None,
        effort: None,
    }
}

/// Decides which session calls a command from `variables`, each adapter with
/// the raw value of its variable. A value that is empty or not UTF-8 counts
/// as not set. Returns no session where none is set and the session of the
/// one that is set. Fails with `AmbiguousSession` where more than one is set.
fn calling_session(
    variables: Vec<(&'static dyn Adapter, Option<OsString>)>,
) -> Result<Option<Agent>, SessionError> {
    let mut set: Vec<(&dyn Adapter, String)> = variables
        .into_iter()
        .filter_map(|(a, v)| {
            // Only a variable set by hand holds a value that is not UTF-8,
            // because the agents write their ids in ASCII. katai trusts the
            // session variables and does not refuse such a value.
            let id = v?.into_string().ok()?;
            // An empty value counts as not set, because a user clears a
            // variable for one command with `VAR= cmd`, which leaves it set
            // and empty.
            (!id.is_empty()).then_some((a, id))
        })
        .collect();
    // Where both variables are set, one agent runs inside the other, and
    // each set its own variable. The command cannot tell which of the two
    // runs it, so it is refused.
    if set.len() > 1 {
        return Err(SessionError::AmbiguousSession {
            agents: set.iter().map(|(a, _)| a.name()).collect(),
        });
    }
    // The guard above leaves at most one entry, which `pop` takes.
    Ok(set.pop().map(|(a, id)| session_of(a, id)))
}

/// Reads which session calls this command from the environment: the agent
/// and its main session's id, or none in a plain terminal. Fails where the
/// variables of more than one agent are set.
pub fn read_calling_session() -> Result<Option<Agent>, SessionError> {
    calling_session(
        ADAPTERS
            .into_iter()
            .map(|a| (a, env::var_os(a.session_variable())))
            .collect(),
    )
}
