//! `WordEnum` has a module of its own, because the events, the settings and
//! the workflow all have such enums, and neither the events nor the settings
//! use the workflow.

use std::fmt;

/// An enum whose values each have one word. A person or a program picks a value by
/// its word, such as the effort of a session, or a command only prints the word,
/// such as the state of a unit. `word` names each value in a `match`. `ALL` lists
/// every value, and no check finds a value that it lacks, so a new value goes into
/// both.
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

/// Why a text names no value of a `WordEnum`.
#[derive(Debug)]
pub struct UnknownWordError {
    pub text: String,
    /// What the enum lists, in the words of a message, such as `effort`.
    pub noun: &'static str,
    /// The words that the enum has.
    pub words: Vec<&'static str>,
}

impl fmt::Display for UnknownWordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no {}, which is one of {}",
            self.text,
            self.noun,
            self.words.join(", ")
        )
    }
}

/// Parses `text` as the word of a value of `W`, for the `TryFrom` through which
/// serde reads such an enum. `noun` is what the error calls a value of `W`.
pub fn parse_word<W: WordEnum>(text: String, noun: &'static str) -> Result<W, UnknownWordError> {
    W::from_word(&text).ok_or_else(|| UnknownWordError {
        text,
        noun,
        words: W::words(),
    })
}
