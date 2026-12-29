//! The stages that katai has, by the names that `katai step` takes. The command
//! asks a stage here what to read of the repository, and the server asks it
//! for the answer to a call, so both know the same stages.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::event_store::EventStore;
use crate::programs::escape_control_characters;
use crate::repository_state::RepositoryProperty;
use crate::seed::SeedStage;
use crate::settings::format_name_list;
use crate::setup::SetupStage;
use crate::stage_calls::{StageCall, StageCallError, StepResponse, call_stage};
use crate::steps::required_repository_properties;
#[cfg(test)]
use crate::steps::{StageDefinition, test_stage::TestStage};
use crate::word_enum::WordEnum;
use crate::workflow::WorkflowStage;

/// A stage whose definition katai has. `WorkflowStage` also lists the stages
/// that katai does not have yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Setup,
    Seed,
    /// The stage on which the tests try the step engine.
    #[cfg(test)]
    Test,
}

/// Why no stage answers to a name. The text is one line.
#[derive(Debug, PartialEq, Eq)]
pub enum StageLookupError {
    /// The stage belongs to the workflow, and this katai does not have it yet.
    NotBuilt { stage: WorkflowStage },
    /// The name is that of no stage. The line lists the stages of the workflow,
    /// also those that this katai does not have yet.
    Unknown { name: String },
}

impl fmt::Display for StageLookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotBuilt { stage } => {
                write!(
                    f,
                    "this katai does not have the stage `{}` yet",
                    stage.word()
                )
            }
            Self::Unknown { name } => write!(
                f,
                "there is no stage `{}`; the stages of the workflow are {}",
                // The name was typed, so it may hold any character, and the
                // message has to stay on one line.
                escape_control_characters(name),
                format_name_list(&WorkflowStage::words())
            ),
        }
    }
}

impl Error for StageLookupError {}

/// Returns the stage named `name`.
pub fn find_stage(name: &str) -> Result<Stage, StageLookupError> {
    // The test stage is no `WorkflowStage`, so it is looked for before the words
    // of those.
    #[cfg(test)]
    if name == TestStage::NAME {
        return Ok(Stage::Test);
    }
    match WorkflowStage::from_word(name) {
        Some(WorkflowStage::Setup) => Ok(Stage::Setup),
        Some(WorkflowStage::Seed) => Ok(Stage::Seed),
        Some(
            stage @ (WorkflowStage::Plan
            | WorkflowStage::Build
            | WorkflowStage::Retrospective
            | WorkflowStage::Merge),
        ) => Err(StageLookupError::NotBuilt { stage }),
        None => Err(StageLookupError::Unknown {
            name: name.to_owned(),
        }),
    }
}

impl Stage {
    /// Returns the properties of the repository that a command reads before it
    /// sends a call of `target`, which is `start` or the name of a step, to the
    /// stage. The set is empty for a step that reads nothing, and for a target that
    /// the stage does not have.
    pub fn required_repository_properties(self, target: &str) -> BTreeSet<RepositoryProperty> {
        match self {
            Self::Setup => required_repository_properties::<SetupStage>(target),
            Self::Seed => required_repository_properties::<SeedStage>(target),
            #[cfg(test)]
            Self::Test => required_repository_properties::<TestStage>(target),
        }
    }

    /// Serves the call `c` as `call_stage` does for the stage.
    pub async fn serve_call(
        self,
        store: &Arc<EventStore>,
        c: StageCall,
    ) -> Result<StepResponse, StageCallError> {
        match self {
            Self::Setup => call_stage::<SetupStage>(store, c).await,
            Self::Seed => call_stage::<SeedStage>(store, c).await,
            #[cfg(test)]
            Self::Test => call_stage::<TestStage>(store, c).await,
        }
    }
}
