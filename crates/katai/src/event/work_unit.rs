use serde::{Deserialize, Serialize};

use super::{
    AgentSessionKey, Event, EventKind, FIRST_VERSION, KindVersion, NoPreviousVersion, WorkUnitLog,
};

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

impl EventKind for WorkUnitStarted {
    const NAME: &'static str = "work_unit_started";
    type Log = WorkUnitLog;
}

impl From<WorkUnitStarted> for Event {
    fn from(k: WorkUnitStarted) -> Self {
        Self::WorkUnitStarted(k)
    }
}

/// A session became the holder of the unit, the one session that the owner's
/// replies go to. It replaces an earlier holder, also where no
/// `WorkUnitReleased` came before (ADR-22).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitAcquired {
    /// The session that took the unit. The event names it itself, because
    /// `meta` says only which session caused the event, and none did where the
    /// owner assigns the unit on the web.
    pub holder: AgentSessionKey,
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

impl EventKind for WorkUnitAcquired {
    const NAME: &'static str = "work_unit_acquired";
    type Log = WorkUnitLog;
}

impl From<WorkUnitAcquired> for Event {
    fn from(k: WorkUnitAcquired) -> Self {
        Self::WorkUnitAcquired(k)
    }
}

/// A session let go of the unit, because it took another one. The unit then has
/// no holder, unless another session took it before this event (ADR-22).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitReleased {
    /// The session that let go.
    pub holder: AgentSessionKey,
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

impl EventKind for WorkUnitReleased {
    const NAME: &'static str = "work_unit_released";
    type Log = WorkUnitLog;
}

impl From<WorkUnitReleased> for Event {
    fn from(k: WorkUnitReleased) -> Self {
        Self::WorkUnitReleased(k)
    }
}

/// The unit was given up: by the owner, or by the program where a run ended
/// without work, such as a seed that wrote no brief. It keeps everything that
/// it holds (ADR-11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitArchived {}

impl KindVersion for WorkUnitArchived {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkUnitArchived {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for WorkUnitArchived {
    const NAME: &'static str = "work_unit_archived";
    type Log = WorkUnitLog;
}

impl From<WorkUnitArchived> for Event {
    fn from(k: WorkUnitArchived) -> Self {
        Self::WorkUnitArchived(k)
    }
}

/// An archived unit was taken back, so work on it goes on or waits again. The
/// documents call such a unit one in flight (ADR-11). A finished unit is not
/// taken back by this event. The correction that reopens it says so itself, in
/// `StatusCorrected`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitRestored {}

impl KindVersion for WorkUnitRestored {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkUnitRestored {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for WorkUnitRestored {
    const NAME: &'static str = "work_unit_restored";
    type Log = WorkUnitLog;
}

impl From<WorkUnitRestored> for Event {
    fn from(k: WorkUnitRestored) -> Self {
        Self::WorkUnitRestored(k)
    }
}

/// The last stage of the unit printed its last step, and at that moment every
/// work item was merged and the lessons were recorded. The unit stays finished
/// until a correction of a status reopens it. A correction that completes the
/// work of a unit finishes it by its own event, `StatusCorrected`, and not by
/// this one. A finished unit is no archived one, which was given up (ADR-11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkUnitFinished {}

impl KindVersion for WorkUnitFinished {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for WorkUnitFinished {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl EventKind for WorkUnitFinished {
    const NAME: &'static str = "work_unit_finished";
    type Log = WorkUnitLog;
}

impl From<WorkUnitFinished> for Event {
    fn from(k: WorkUnitFinished) -> Self {
        Self::WorkUnitFinished(k)
    }
}

/// Draws a `WorkUnitStarted` event, which has one value.
#[cfg(test)]
pub fn drawn_work_unit_started() -> impl proptest::strategy::Strategy<Value = WorkUnitStarted> {
    proptest::strategy::Just(WorkUnitStarted {})
}

#[cfg(test)]
pub fn drawn_work_unit_acquired() -> impl proptest::strategy::Strategy<Value = WorkUnitAcquired> {
    use proptest::prelude::*;
    super::tests::an_agent().prop_map(|a| WorkUnitAcquired { holder: a.key() })
}

#[cfg(test)]
pub fn drawn_work_unit_released() -> impl proptest::strategy::Strategy<Value = WorkUnitReleased> {
    use proptest::prelude::*;
    super::tests::an_agent().prop_map(|a| WorkUnitReleased { holder: a.key() })
}

/// Draws a `WorkUnitArchived` event, which has one value.
#[cfg(test)]
pub fn drawn_work_unit_archived() -> impl proptest::strategy::Strategy<Value = WorkUnitArchived> {
    proptest::strategy::Just(WorkUnitArchived {})
}

/// Draws a `WorkUnitRestored` event, which has one value.
#[cfg(test)]
pub fn drawn_work_unit_restored() -> impl proptest::strategy::Strategy<Value = WorkUnitRestored> {
    proptest::strategy::Just(WorkUnitRestored {})
}

/// Draws a `WorkUnitFinished` event, which has one value.
#[cfg(test)]
pub fn drawn_work_unit_finished() -> impl proptest::strategy::Strategy<Value = WorkUnitFinished> {
    proptest::strategy::Just(WorkUnitFinished {})
}
