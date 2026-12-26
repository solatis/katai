//! The kinds of events about a unit.

use serde::{Deserialize, Serialize};

use super::{Event, FIRST_VERSION, Kind, KindVersion, NoPreviousVersion, SessionKey, WorkUnitLog};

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

/// A session became the holder of the unit, the one session that the owner's
/// replies go to. An earlier holder is no longer one from this event on,
/// also without a `WorkUnitReleased` (ADR-22).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitAcquired {
    /// The session that took the unit. The event names it apart from the
    /// session under `meta`, which caused the event and is another one, or
    /// none, where the owner assigns the unit.
    pub holder: SessionKey,
}

impl KindVersion for WorkUnitAcquired {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkUnitAcquired {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl Kind for WorkUnitAcquired {
    const NAME: &'static str = "work_unit_acquired";
    type Log = WorkUnitLog;
}

impl From<WorkUnitAcquired> for Event {
    fn from(k: WorkUnitAcquired) -> Self {
        Self::WorkUnitAcquired(k)
    }
}

/// The holder let go of the unit, because it took another one. The unit has no
/// holder from this event on (ADR-22).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitReleased {
    /// The session that let go.
    pub holder: SessionKey,
}

impl KindVersion for WorkUnitReleased {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkUnitReleased {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl Kind for WorkUnitReleased {
    const NAME: &'static str = "work_unit_released";
    type Log = WorkUnitLog;
}

impl From<WorkUnitReleased> for Event {
    fn from(k: WorkUnitReleased) -> Self {
        Self::WorkUnitReleased(k)
    }
}

/// Draws a `WorkUnitStarted` event, which has one value.
#[cfg(test)]
pub fn drawn_work_unit_started() -> impl proptest::strategy::Strategy<Value = WorkUnitStarted> {
    proptest::strategy::Just(WorkUnitStarted {})
}

/// Draws a `WorkUnitAcquired` event of any session.
#[cfg(test)]
pub fn drawn_work_unit_acquired() -> impl proptest::strategy::Strategy<Value = WorkUnitAcquired> {
    use proptest::prelude::*;
    super::tests::an_agent().prop_map(|a| WorkUnitAcquired { holder: a.key() })
}

/// Draws a `WorkUnitReleased` event of any session.
#[cfg(test)]
pub fn drawn_work_unit_released() -> impl proptest::strategy::Strategy<Value = WorkUnitReleased> {
    use proptest::prelude::*;
    super::tests::an_agent().prop_map(|a| WorkUnitReleased { holder: a.key() })
}
