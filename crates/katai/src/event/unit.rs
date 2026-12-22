//! The kinds of events about a unit.

use serde::{Deserialize, Serialize};

use super::{Event, FIRST_VERSION, Kind, KindVersion, NoPreviousVersion, UnitLog};

/// A unit was made. Its line says which unit and who made it under
/// `meta`, so the kind has no data of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitStarted {}

impl KindVersion for UnitStarted {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for UnitStarted {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl Kind for UnitStarted {
    const NAME: &'static str = "unit_started";
    type Log = UnitLog;
}

impl From<UnitStarted> for Event {
    fn from(k: UnitStarted) -> Self {
        Self::UnitStarted(k)
    }
}

/// Draws a `UnitStarted` event, which has one value.
#[cfg(test)]
pub fn drawn_unit_started() -> impl proptest::strategy::Strategy<Value = UnitStarted> {
    proptest::strategy::Just(UnitStarted {})
}
