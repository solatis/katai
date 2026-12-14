//! The kinds of events about a thread.

use serde::{Deserialize, Serialize};

use super::{Event, Kind, KindVersion, NoEarlierVersion, ThreadLog};

/// A thread was made. Its line says which thread and who made it under
/// `meta`, so the kind has no data of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadStarted {}

impl KindVersion for ThreadStarted {
    const VERSION: u32 = 1;
    type Previous = NoEarlierVersion;
}

impl From<NoEarlierVersion> for ThreadStarted {
    fn from(n: NoEarlierVersion) -> Self {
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
