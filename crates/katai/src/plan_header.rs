//! The reader of a plan's header, the lines at the top of a plan that hold
//! what the plan stage decided for one work item (ADR-26).

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::files::{self, FileError};
use crate::repository_state::BranchName;
use crate::settings::{ParseError, decode_utf8};
use crate::slug::Slug;
use crate::stage_settings::{BASE_BRANCH, FreeText, describe_expected_value};
use crate::typed_key::TextSerializable;
use crate::word_enum::WordEnum;

#[cfg(test)]
mod tests;

/// A field of the header, by the word that the plan writes before the colon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanHeaderField {
    Branch,
    Base,
    Needs,
    PrTitle,
}

impl WordEnum for PlanHeaderField {
    const ALL: &'static [Self] = &[Self::Branch, Self::Base, Self::Needs, Self::PrTitle];

    fn word(self) -> &'static str {
        match self {
            Self::Branch => "Branch",
            Self::Base => "Base",
            Self::Needs => "Needs",
            Self::PrTitle => "PR title",
        }
    }
}

/// The value of `Needs:` in a plan whose work item needs no other one.
const NO_NEEDS: &str = "none";

/// What the header of a plan says of its work item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanHeader {
    pub branch: BranchName,
    /// The branch that the pull request goes into. Where the work item builds on
    /// another one of its unit that is not merged yet, it is the branch of that one.
    /// It is the work item's value of the setting `BASE_BRANCH`.
    pub base_branch: BranchName,
    /// The work items of the unit whose code this one uses, each once, in the order in
    /// which the plan names them. The reader of a header sees one plan alone, so a slug here
    /// can be one that the unit does not have.
    pub needs: Vec<Slug>,
    pub pr_title: FreeText,
}

/// The values of the lines read so far. A field has the value of its last
/// line, and is `None` where it has no line or where that value does not
/// parse.
#[derive(Default)]
struct PartialHeader {
    branch: Option<BranchName>,
    base_branch: Option<BranchName>,
    needs: Option<Vec<Slug>>,
    pr_title: Option<FreeText>,
}

/// Parses the value of `Needs:`, which is `none` or the slugs of work items with commas
/// between them. Returns `None` where a part is no slug or stands there twice.
fn parse_needs(value: &str) -> Option<Vec<Slug>> {
    if value == NO_NEEDS {
        return Some(Vec::new());
    }
    let mut needs = Vec::new();
    for part in value.split(',') {
        let slug = Slug::parse(part.trim())?;
        // `none` is a slug too. Beside others it would name a work item, and alone it says
        // that there is none, so the line takes it only alone.
        if slug.as_str() == NO_NEEDS || needs.contains(&slug) {
            return None;
        }
        needs.push(slug);
    }
    Some(needs)
}

impl PartialHeader {
    /// Parses `value` as the value of the field `f` and keeps it. Returns
    /// whether it is a value of the field.
    fn parse_and_set(&mut self, f: PlanHeaderField, value: &str) -> bool {
        match f {
            PlanHeaderField::Branch => {
                self.branch = BranchName::parse(value);
                self.branch.is_some()
            }
            PlanHeaderField::Base => {
                self.base_branch = BranchName::parse(value);
                self.base_branch.is_some()
            }
            PlanHeaderField::Needs => {
                self.needs = parse_needs(value);
                self.needs.is_some()
            }
            PlanHeaderField::PrTitle => {
                self.pr_title = FreeText::parse(value);
                self.pr_title.is_some()
            }
        }
    }

    /// Returns the header, or `None` where a field has no value.
    fn complete(self) -> Option<PlanHeader> {
        Some(PlanHeader {
            branch: self.branch?,
            base_branch: self.base_branch?,
            needs: self.needs?,
            pr_title: self.pr_title?,
        })
    }
}

/// Says what the value of the field `f` is, for the error of a wrong one.
fn describe_expected_field(f: PlanHeaderField) -> String {
    match f {
        // Both values are a `BranchName`, and the setting's description says
        // which texts are one.
        PlanHeaderField::Branch | PlanHeaderField::Base => {
            describe_expected_value(BASE_BRANCH.untyped_key())
        }
        PlanHeaderField::Needs => format!(
            "`{NO_NEEDS}`, or the slugs of other work items of the unit, each once and with commas between them"
        ),
        PlanHeaderField::PrTitle => "a title, which is not empty".to_owned(),
    }
}

/// Splits a line of the header into its key and its value, without the
/// whitespace around the value. The key is all that stands before the colon,
/// so `Branch : x` has the unknown key `Branch ` with a space. Returns `None`
/// where the line has no colon or no word in front of it.
fn split_line(line: &str) -> Option<(&str, &str)> {
    // The first colon ends the key, because a title such as
    // `feat(plans): read the header` has a colon of its own.
    let (key, value) = line.split_once(':')?;
    // An unknown-key error for a blank key would name no key.
    (!key.trim().is_empty()).then(|| (key, value.trim()))
}

/// Reads the header at the top of the text of a plan, which ends at the first
/// heading. Any line with `#` at its start is a heading, also `#12`. Fails
/// with every error of the header, in the order of the lines, and the missing
/// keys last.
pub fn parse_plan_header(text: &str) -> Result<PlanHeader, Vec<ParseError>> {
    // We read the header line by line and collect every error on the way.
    //
    // 1. We split the text at the first heading and leave out the blank lines
    //    above it.
    // 2. We parse each line and keep its value under its field. A line with
    //    an error does not end the read, so that a session can mend the
    //    header in one pass. The value of an unknown key is not parsed,
    //    because nothing says what it has to be.
    // 3. We add an error for each field that no line has. A line whose value
    //    is wrong has the field, so it gets no second error here.
    // 4. We build the header where there is no error. Every field has a value
    //    then, because step 3 reports each field without a line, and step 2
    //    reports each line whose value is wrong.

    // 1. split at the heading
    let lines: Vec<&str> = text.lines().collect();
    let heading = lines
        .iter()
        .position(|l| l.starts_with('#'))
        .unwrap_or(lines.len());
    let header_lines = (1..)
        .zip(&lines[..heading])
        .filter(|(_, l)| !l.trim().is_empty());

    // 2. parse each line
    let mut partial = PartialHeader::default();
    let mut seen = Vec::new();
    let mut errors = Vec::new();
    for (line, &line_text) in header_lines {
        let Some((key, value)) = split_line(line_text) else {
            errors.push(ParseError::MalformedLine {
                line,
                text: line_text.to_owned(),
            });
            continue;
        };
        let Some(field) = PlanHeaderField::from_word(key) else {
            errors.push(ParseError::UnknownKey {
                key: key.to_owned(),
                line,
                known_keys: PlanHeaderField::words()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            });
            continue;
        };
        if seen.contains(&field) {
            errors.push(ParseError::DuplicateKey {
                key: key.to_owned(),
                line,
            });
        }
        // The field counts as seen before its value is parsed, so that an
        // invalid value hides no second line of the same field.
        seen.push(field);
        // The value of a second line is parsed too, so that a wrong one is
        // reported in the same pass.
        if !partial.parse_and_set(field, value) {
            errors.push(ParseError::InvalidValue {
                key: key.to_owned(),
                line,
                found: value.to_owned(),
                expected: describe_expected_field(field),
            });
        }
    }

    // 3. find the missing fields
    let missing = PlanHeaderField::ALL.iter().filter(|f| !seen.contains(f));
    errors.extend(missing.map(|f| ParseError::MissingKey {
        key: f.word().to_owned(),
        line: heading + 1,
    }));

    // 4. build the header
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(partial
        .complete()
        .expect("a plan header without an error has a value for each field"))
}

/// What failed while katai read the header of the plan at `file`.
#[derive(Debug)]
pub enum PlanReadError {
    MissingFile {
        file: PathBuf,
    },
    /// What is wrong in the header, at least one error. A plan that is not
    /// UTF-8 has the one error `NotUtf8`.
    InvalidHeader {
        file: PathBuf,
        errors: Vec<ParseError>,
    },
    /// The system refused the read. The error inside names the file.
    Unreadable(FileError),
}

impl fmt::Display for PlanReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFile { file } => write!(f, "there is no plan at {}", file.display()),
            Self::InvalidHeader { file, errors } => {
                // The error is one line, however many mistakes it names.
                let errors: Vec<String> = errors.iter().map(ParseError::to_string).collect();
                write!(f, "{}: {}", file.display(), errors.join("; "))
            }
            Self::Unreadable(e) => write!(f, "{e}"),
        }
    }
}

impl Error for PlanReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unreadable(e) => Some(e),
            Self::MissingFile { .. } | Self::InvalidHeader { .. } => None,
        }
    }
}

/// Reads the text of the plan at `file`, whose header can be wrong. Fails with each
/// case of `PlanReadError`. The one error of an `InvalidHeader` is then `NotUtf8`.
pub fn read_plan_text(file: &Path) -> Result<String, PlanReadError> {
    let bytes = files::read_file(file)
        .map_err(PlanReadError::Unreadable)?
        .ok_or_else(|| PlanReadError::MissingFile {
            file: file.to_path_buf(),
        })?;
    // `decode_utf8` reads `None` as an empty file. A missing plan is an error,
    // so it does not get here.
    decode_utf8(Some(&bytes))
        .map(str::to_owned)
        .map_err(|e| PlanReadError::InvalidHeader {
            file: file.to_path_buf(),
            errors: vec![e],
        })
}

/// Reads the header of the plan at `file`. Fails with each case of
/// `PlanReadError`.
pub fn read_plan_header(file: &Path) -> Result<PlanHeader, PlanReadError> {
    parse_plan_header(&read_plan_text(file)?).map_err(|errors| PlanReadError::InvalidHeader {
        file: file.to_path_buf(),
        errors,
    })
}
