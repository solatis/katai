//! The kinds of events about a repository.

use serde::{Deserialize, Serialize};

use super::{Event, FIRST_VERSION, Kind, KindVersion, NoPreviousVersion, RootLog};
use crate::folders::MainCheckoutPath;

/// A command started something in a repository for the first time (ADR-23).
/// Where the root log has several of these events for one main checkout, the
/// first counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositorySeen {
    /// The name of the repository's folder in the data folder, as
    /// `feed-518cce`: the name of the checkout's folder and six hex
    /// characters of a hash of the checkout's path when the repository
    /// was recorded. The name never changes after that.
    pub repository: String,
    /// The resolved path of its main checkout, which alone identifies the
    /// repository.
    pub checkout: MainCheckoutPath,
}

impl KindVersion for RepositorySeen {
    const VERSION: u32 = FIRST_VERSION;
    type Previous = NoPreviousVersion;
}

impl From<NoPreviousVersion> for RepositorySeen {
    fn from(n: NoPreviousVersion) -> Self {
        match n {}
    }
}

impl Kind for RepositorySeen {
    const NAME: &'static str = "repository_seen";
    type Log = RootLog;
}

impl From<RepositorySeen> for Event {
    fn from(k: RepositorySeen) -> Self {
        Self::RepositorySeen(k)
    }
}

/// Draws a repository seen: a folder's name and a path.
#[cfg(test)]
pub fn drawn_repository_seen() -> impl proptest::strategy::Strategy<Value = RepositorySeen> {
    use super::tests::{REPOSITORY_FOLDER_PATTERN, a_checkout_path};
    use proptest::strategy::Strategy;
    (REPOSITORY_FOLDER_PATTERN, a_checkout_path()).prop_map(|(repository, checkout)| {
        RepositorySeen {
            repository,
            checkout,
        }
    })
}
