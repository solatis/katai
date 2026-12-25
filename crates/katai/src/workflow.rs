//! The workflow: the stages that a unit passes, in their order (ADR-10).

use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// A stage that a unit passes. `doc/stages.md` says what each does.
/// The test stage in `steps/test_stage.rs` is no such stage, because no unit
/// waits for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkflowStage {
    Setup,
    Seed,
    Plan,
    Build,
    Retrospective,
    Merge,
}

impl WordEnum for WorkflowStage {
    /// The stages in the order in which a unit passes them.
    const ALL: &'static [Self] = &[
        Self::Setup,
        Self::Seed,
        Self::Plan,
        Self::Build,
        Self::Retrospective,
        Self::Merge,
    ];

    /// Returns the stage's name, as `katai step <stage>` carries it.
    fn word(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Seed => "seed",
            Self::Plan => "plan",
            Self::Build => "build",
            Self::Retrospective => "retrospective",
            Self::Merge => "merge",
        }
    }
}
