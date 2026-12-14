//! The kinds of events about a thread.

use serde::{Deserialize, Serialize};

use super::{Event, FIRST_VERSION, Kind, KindVersion, NoPreviousVersion, ThreadLog};

/// A thread was made. Its line says which thread and who made it under
/// `meta`, so the kind has no data of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadStarted {}

impl KindVersion for ThreadStarted {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for ThreadStarted {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl Kind for ThreadStarted {
    const NAME: &'static str = "thread_started";
    type Log = ThreadLog;
}

impl From<ThreadStarted> for Event {
    fn from(k: ThreadStarted) -> Self {
        Self::ThreadStarted(k)
    }
}

/// Draws a thread started, which has one value.
#[cfg(test)]
pub fn drawn_thread_started() -> impl proptest::strategy::Strategy<Value = ThreadStarted> {
    proptest::strategy::Just(ThreadStarted {})
}
