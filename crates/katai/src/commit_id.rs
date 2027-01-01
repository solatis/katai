//! The id of a commit. It has a module of its own, because the events and the state of a
//! pull request both hold one, and the events use the module of that state.

use std::fmt;

#[cfg(test)]
use proptest::strategy::Strategy;
use serde::{Deserialize, Serialize};

/// Why a text is no id of a commit.
#[derive(Debug)]
pub struct NotACommitId {
    pub text: String,
}

impl fmt::Display for NotACommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no id of a commit, which has 40 or 64 hex digits in lower case",
            self.text
        )
    }
}

/// The id of a commit, as git prints it in full: 40 hex digits in lower case,
/// or 64 in a repository that uses SHA-256.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CommitId(String);

impl TryFrom<String> for CommitId {
    type Error = NotACommitId;

    /// Refuses a text of another length or with another character, such as an
    /// abbreviated id.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let is_hex = s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if matches!(s.len(), 40 | 64) && is_hex {
            Ok(Self(s))
        } else {
            Err(NotACommitId { text: s })
        }
    }
}

impl From<CommitId> for String {
    fn from(c: CommitId) -> Self {
        c.0
    }
}

impl CommitId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the first seven digits, for a line that a person reads and for the name of
    /// the worktree that katai makes for the readers of a change. Two commits can have the
    /// same ones, so whoever looks for a commit compares the whole id.
    pub fn abbreviated(&self) -> &str {
        // git abbreviates to seven digits in a small repository.
        &self.0[..7]
    }
}

/// Draws the id of a commit, with the length of SHA-1 or of SHA-256.
#[cfg(test)]
pub fn drawn_commit_id() -> impl Strategy<Value = CommitId> {
    "[0-9a-f]{40}|[0-9a-f]{64}"
        .prop_map(|t| CommitId::try_from(t).expect("the pattern draws an id of a commit"))
}
