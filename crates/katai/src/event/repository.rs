//! The kinds of events about a repository.

use serde::{Deserialize, Serialize};

use super::{Event, FIRST_VERSION, Kind, KindVersion, NoPreviousVersion, RootLog};
use crate::folders::MainCheckoutPath;

/// The program saw a repository for the first time, or saw it again at
/// another path or with another remote (ADR-5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositorySeen {
    /// The name of the repository's folder in the data folder, as
    /// `feed-518cce`: the name of the checkout's folder and six hex
    /// characters of a hash of the checkout's path when the repository
    /// was first seen. The name never changes after that.
    pub repository: String,
    /// The resolved path of its main checkout.
    pub checkout: MainCheckoutPath,
    /// Its remote, where one is known, as text whose form this type does
    /// not check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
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

/// Draws a repository seen: a folder's name, a path and a remote or none.
#[cfg(test)]
pub fn drawn_repository_seen() -> impl proptest::strategy::Strategy<Value = RepositorySeen> {
    use proptest::strategy::Strategy;
    (
        "[a-z]{1,8}-[0-9a-f]{6}",
        super::tests::a_checkout_path(),
        proptest::option::of("[a-z:/@.]{1,24}"),
    )
        .prop_map(|(repository, checkout, remote)| RepositorySeen {
            repository,
            checkout,
            remote,
        })
}
