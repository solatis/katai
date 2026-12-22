//! The kinds of events about a unit.

use serde::{Deserialize, Serialize};

use super::{Event, FIRST_VERSION, Kind, KindVersion, NoPreviousVersion, WorkUnitLog};

/// A unit was made. Its line says which unit and who made it under
/// `meta`, so the kind has no data of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitStarted {}

impl KindVersion for WorkUnitStarted {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkUnitStarted {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl Kind for WorkUnitStarted {
    const NAME: &'static str = "work_unit_started";
    type Log = WorkUnitLog;
}

impl From<WorkUnitStarted> for Event {
    fn from(k: WorkUnitStarted) -> Self {
        Self::WorkUnitStarted(k)
    }
}

/// Draws a `WorkUnitStarted` event, which has one value.
#[cfg(test)]
pub fn drawn_work_unit_started() -> impl proptest::strategy::Strategy<Value = WorkUnitStarted> {
    proptest::strategy::Just(WorkUnitStarted {})
}
