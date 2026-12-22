//! A slug, a short name such as the one that a unit gives a work item. It
//! has a module of its own, because the events and the step engine both use
//! it and neither uses the other.

use std::fmt;

#[cfg(test)]
use proptest::strategy::Strategy;
use serde::{Deserialize, Serialize};

/// Why a text is no slug.
#[derive(Debug)]
pub struct NotASlug {
    pub given: String,
}

impl fmt::Display for NotASlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is no slug, which has one or more lowercase ASCII letters, digits and hyphens",
            self.given
        )
    }
}

/// A slug is a text of one or more lowercase ASCII letters, digits and
/// hyphens, as `retry-backoff`. A work item is one piece of work with its
/// own branch and pull request, and its slug names it in its unit. A stage
/// may also keep another name of this form in a slug, such as the name of
/// a step.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Slug(String);

impl TryFrom<String> for Slug {
    type Error = NotASlug;

    /// Refuses the empty text and a text with any other character, such as
    /// `Retry` or `a_b`.
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let valid = !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if valid {
            Ok(Self(s))
        } else {
            Err(NotASlug { given: s })
        }
    }
}

impl From<Slug> for String {
    fn from(s: Slug) -> Self {
        s.0
    }
}

impl Slug {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Prints the slug as its text, so that a template can name it.
impl fmt::Display for Slug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Draws a slug.
#[cfg(test)]
pub fn drawn_slug() -> impl Strategy<Value = Slug> {
    "[a-z0-9-]{1,16}".prop_map(|t| Slug::try_from(t).expect("the pattern draws a slug"))
}
