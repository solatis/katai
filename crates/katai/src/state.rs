//! Where everything stands, built from the logs alone. The state is a
//! projection of the events: `apply` takes the state and one recorded
//! event and returns the state.

use std::collections::BTreeMap;

use crate::event::{Event, EventId, Recorded};
use crate::folders::{CheckoutPath, ThreadKey};
use crate::log::LogError;

#[cfg(test)]
mod tests;

/// A repository as its latest event names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    pub checkout: CheckoutPath,
    pub remote: Option<String>,
}

/// A thread that stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    /// The id of the event that started it.
    pub started: EventId,
}

/// A thread in the state. A damaged thread takes no command, and the
/// others are served (ADR-5).
#[derive(Debug)]
pub enum ThreadState {
    Standing(Thread),
    /// The thread's log could not be opened. The error names the file,
    /// and for a line that cannot be read, the line and why.
    Damaged(LogError),
}

/// Where everything stands, built from the logs alone (ADR-5).
#[derive(Debug, Default)]
pub struct State {
    /// Each repository that was seen, by the name of its folder.
    pub repositories: BTreeMap<String, Repository>,
    /// Each thread that was started, or whose log cannot be opened. A
    /// thread's folder whose log holds no thread started is no thread
    /// here.
    pub threads: BTreeMap<ThreadKey, ThreadState>,
}

/// Applies one recorded event to the state and returns the state. It
/// writes no file and answers nobody, and the read of the logs and a new
/// event both go through it (ADR-5).
pub fn apply(mut s: State, e: &Recorded) -> State {
    // The thread of an event is the one that its line names under `meta`,
    // and an event of the log without a thread names none.
    match (&e.meta.thread, &e.event) {
        // The first thread started of a thread counts, and a second one in
        // the same log changes nothing, so the id that a thread holds never
        // changes.
        (Some(t), Event::ThreadStarted(_)) => {
            s.threads
                .entry(t.clone())
                .or_insert(ThreadState::Standing(Thread { started: e.id }));
        }
        // A repository that is seen again replaces what the state held of
        // it, so its latest path and remote count.
        (None, Event::RepositorySeen(r)) => {
            s.repositories.insert(
                r.repository.clone(),
                Repository {
                    checkout: r.checkout.clone(),
                    remote: r.remote.clone(),
                },
            );
        }
        // A kind of a thread's log without a thread, or a kind of the other
        // log with one, cannot come here, because the read of a log refuses
        // such a line and the compiler refuses such a write. The case names
        // each such pair and leaves the state as it is, so that a new kind
        // does not compile until it has a case.
        (None, Event::ThreadStarted(_)) | (Some(_), Event::RepositorySeen(_)) => {}
    }
    s
}
