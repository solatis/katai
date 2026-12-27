//! `WordEnum` has a module of its own, because the events, the settings and
//! the workflow all have such enums, and neither the events nor the settings
//! use the workflow.

use std::fmt;

/// An enum whose values are picked by listed words, such as the effort of a
/// session, whose words go from `none` to `max`. `word` names each value in a
/// `match`. `ALL` lists every value, and no check finds a value that it
/// lacks, so a new value goes into both.
pub trait WordEnum: Copy + PartialEq + fmt::Debug + Send + Sync + 'static {
    const ALL: &'static [Self];
    fn word(self) -> &'static str;

    /// Returns the word of each value, in the order of `ALL`.
    fn words() -> Vec<&'static str> {
        Self::ALL.iter().map(|v| v.word()).collect()
    }

    /// Returns the value that `text` names, or `None` where no value has
    /// that word.
    fn from_word(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.word() == text)
    }
}
