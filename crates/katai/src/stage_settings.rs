//! The settings that the stages read, each as a typed key with the scopes that
//! may give it (ADR-19). A stage lists the settings that it reads in
//! `StageDefinition::SETTINGS`. `LayeredSettings` holds the values that the
//! scopes give and looks a setting up, and the narrowest scope that gives a
//! value wins. The values that a command sets are parsed here too. No function
//! here reads a file.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::adapter::CodingAgent;
use crate::event::Effort;
use crate::programs::escape_control_characters;
use crate::repository_state::BranchName;
use crate::settings::{
    EFFORT_KEY, MODEL_KEY, MODELS_SECTION, OwnerSettingsKey, RoleModel, SubagentModel,
    SubagentRole, describe_expected_effort, describe_expected_model, format_name_list,
    join_key_path, parse_subagent_model,
};
use crate::typed_key::{
    DynValue, KeyLookupError, TextSerializable, TypedKey, UntypedKey, find_keys_by_name,
    is_single_word,
};
use crate::word_enum::WordEnum;

#[cfg(test)]
pub(crate) mod tests;

/// Where a setting holds, from the narrowest scope to the widest. The order
/// of the cases is the order of the lookup. `doc/overview.md` says what a unit
/// and its work items are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingScope {
    WorkItem,
    WorkUnit,
    Repository,
    Owner,
}

impl fmt::Display for SettingScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WorkItem => "work item",
            Self::WorkUnit => "work unit",
            Self::Repository => "repository",
            Self::Owner => "owner",
        })
    }
}

// The types of the values

/// Text for the agent to read, which the program does not interpret. It is
/// not empty and has no whitespace at its ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreeText(String);

impl TextSerializable for FreeText {
    /// Returns `text` without the whitespace at its ends, or `None` where
    /// nothing is left.
    fn parse(text: &str) -> Option<Self> {
        // A text that YAML folds over several lines ends in a line end, which
        // is no part of what the owner wrote.
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| Self(trimmed.to_owned()))
    }

    fn to_text(&self) -> String {
        self.0.clone()
    }
}

/// The text of a setting that names no skill.
const NO_SKILL: &str = "none";

/// The name of a skill, which is one word. It is never `none`. Only the
/// `parse` of an optional skill makes a name, and it reads `none` as no skill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillName(String);

/// The skill that takes a kind of step, or no skill, which the text `none`
/// says.
impl TextSerializable for Option<SkillName> {
    /// Parses `text`, or returns `None` where it is no single word. The word
    /// `none` gives `Some(None)`.
    fn parse(text: &str) -> Option<Self> {
        is_single_word(text).then(|| (text != NO_SKILL).then(|| SkillName(text.to_owned())))
    }

    fn to_text(&self) -> String {
        match self {
            Some(SkillName(name)) => name.clone(),
            None => NO_SKILL.to_owned(),
        }
    }
}

/// How a pull request lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeStyle {
    Squash,
    FastForward,
    MergeCommit,
    /// None of the other styles fits the repository. The skill of
    /// `MERGE_SKILL` lands the pull request.
    Skill,
}

impl WordEnum for MergeStyle {
    const ALL: &'static [Self] = &[
        Self::Squash,
        Self::FastForward,
        Self::MergeCommit,
        Self::Skill,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::Squash => "squash",
            Self::FastForward => "fast-forward",
            Self::MergeCommit => "merge-commit",
            Self::Skill => "skill",
        }
    }
}

/// Who checks a pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CiProvider {
    GitHub,
    /// The agent runs the checks itself, on this machine.
    LocalCommands,
    /// Neither GitHub nor the agent checks a pull request. The skill of
    /// `CI_SKILL` takes the step.
    Skill,
    None,
}

impl WordEnum for CiProvider {
    const ALL: &'static [Self] = &[Self::GitHub, Self::LocalCommands, Self::Skill, Self::None];

    fn word(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::LocalCommands => "local",
            Self::Skill => "skill",
            Self::None => "none",
        }
    }
}

/// Where the tickets are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketTracker {
    GitHub,
    /// The tickets are in a tracker that a skill works with. The skill of
    /// `TICKET_TRACKER_SKILL` takes each step on a ticket.
    Skill,
    /// The tickets are in a tracker other than GitHub, and no step asks for a
    /// skill. Where `TICKET_TRACKER_SKILL` names none, the merge reports the
    /// ticket and does not close it.
    Other,
    None,
}

impl WordEnum for TicketTracker {
    const ALL: &'static [Self] = &[Self::GitHub, Self::Skill, Self::Other, Self::None];

    fn word(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::Skill => "skill",
            Self::Other => "other",
            Self::None => "none",
        }
    }
}

/// Whether a milestone whose goals are met is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MilestoneClosePolicy {
    Always,
    /// The step that meets such a milestone asks the owner.
    Ask,
    Never,
}

impl WordEnum for MilestoneClosePolicy {
    const ALL: &'static [Self] = &[Self::Always, Self::Ask, Self::Never];

    fn word(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Ask => "ask",
            Self::Never => "never",
        }
    }
}

impl TextSerializable for RoleModel {
    /// Parses `opus`, or `opus high` for a model with an effort. Returns
    /// `None` where the model is not a single word, or where the rest after
    /// the first space is no effort.
    fn parse(text: &str) -> Option<Self> {
        let (model, effort) = match text.split_once(' ') {
            Some((model, effort)) => (model, Some(Effort::from_word(effort)?)),
            None => (text, None),
        };
        Some(Self {
            model: parse_subagent_model(model)?,
            effort,
        })
    }

    fn to_text(&self) -> String {
        match self.effort {
            Some(e) => format!("{} {}", self.model.as_str(), e.word()),
            None => self.model.as_str().to_owned(),
        }
    }
}

// The definition of a setting

/// Says where a missing setting is settled. A setting is missing where no scope
/// gives it. The session takes a value that it is confident of, and asks the
/// owner otherwise (ADR-32).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskPolicy {
    /// In the stage `setup`, before the stage that reads the setting. `setup`
    /// runs again as long as the setting is missing, so there has to be an
    /// answer for every repository. For a repository that has no CI, for
    /// example, the answer is `none`.
    AtSetup,
    /// At the step that finds that it needs the setting.
    AtStep,
}

/// What is declared about a setting beside its name and its type.
#[derive(Clone, Copy, Debug)]
pub struct SettingDefinition {
    /// Says what a value is, such as "a merge style". The error of a wrong
    /// value shows it.
    pub value_description: &'static str,
    /// The scopes that may give the setting.
    pub allowed_scopes: &'static [SettingScope],
    pub ask_policy: AskPolicy,
}

/// The key of a setting whose value has type `T`. Its name is the key of the
/// setting in the settings file of a repository. The owner's settings file and
/// the header of a plan have words of their own for a setting.
pub type SettingKey<T> = TypedKey<T, SettingDefinition>;

// The settings, in the order of the stages document

/// Returns the key of the model of a subagent's role, which only the owner
/// gives. `SubagentRole` says what each role does. The owner's settings file
/// has a model of the role for each coding agent. The value of this setting is
/// the model for the agent whose session calls.
const fn role_model_key(name: &'static str) -> SettingKey<RoleModel> {
    SettingKey::new(
        name,
        SettingDefinition {
            value_description: "a model, or a model and an effort as in `opus high`",
            allowed_scopes: &[SettingScope::Owner],
            ask_policy: AskPolicy::AtSetup,
        },
    )
}

/// Returns the key of a setting that only the repository gives.
const fn repository_only_key<T: TextSerializable>(
    name: &'static str,
    value_description: &'static str,
    ask_policy: AskPolicy,
) -> SettingKey<T> {
    SettingKey::new(
        name,
        SettingDefinition {
            value_description,
            allowed_scopes: &[SettingScope::Repository],
            ask_policy,
        },
    )
}

/// Returns the key of the skill that takes one kind of step: the steps on a
/// ticket, on a pull request, on the CI or on the merge. A skill that is
/// named takes the step, also where `MERGE_STYLE`, `CI_PROVIDER` or
/// `TICKET_TRACKER` has another word than `skill`. That word only makes the
/// step ask for a skill where none is named.
const fn step_skill_key(name: &'static str) -> SettingKey<Option<SkillName>> {
    SettingKey::new(
        name,
        SettingDefinition {
            value_description: "the name of a skill, or `none`",
            // A unit may give the setting, because the owner may name a skill
            // in the words that start the unit.
            allowed_scopes: &[SettingScope::WorkUnit, SettingScope::Repository],
            ask_policy: AskPolicy::AtSetup,
        },
    )
}

pub const EXPLORE_MODEL: SettingKey<RoleModel> = role_model_key("explore_model");
pub const TRACE_MODEL: SettingKey<RoleModel> = role_model_key("trace_model");
pub const JUDGE_MODEL: SettingKey<RoleModel> = role_model_key("judge_model");
/// The model of the role `developer`. No stage starts such a subagent yet, so
/// no stage declares the setting and nobody is asked for it.
pub const DEVELOPER_MODEL: SettingKey<RoleModel> = role_model_key("developer_model");

/// Returns the setting that holds the model of the role `r`.
pub fn model_setting(r: SubagentRole) -> &'static SettingKey<RoleModel> {
    match r {
        SubagentRole::Explore => &EXPLORE_MODEL,
        SubagentRole::Trace => &TRACE_MODEL,
        SubagentRole::Judge => &JUDGE_MODEL,
        SubagentRole::Developer => &DEVELOPER_MODEL,
    }
}

/// The base branch. For a work item it is the branch that its pull request
/// targets, which is the branch of another work item where the two are
/// stacked. For a unit or a repository it is the branch that holds all work
/// items of a unit once they are merged.
pub const BASE_BRANCH: SettingKey<BranchName> = SettingKey::new(
    "base_branch",
    SettingDefinition {
        value_description: "a branch, which is one word that does not start with `-`",
        allowed_scopes: &[
            SettingScope::WorkItem,
            SettingScope::WorkUnit,
            SettingScope::Repository,
        ],
        ask_policy: AskPolicy::AtSetup,
    },
);
pub const MERGE_STYLE: SettingKey<MergeStyle> =
    repository_only_key("merge_style", "a merge style", AskPolicy::AtSetup);
pub const CI_PROVIDER: SettingKey<CiProvider> = repository_only_key(
    "ci_provider",
    "who checks a pull request",
    AskPolicy::AtSetup,
);
/// How the CI is started. A repository without a CI has no answer, so only
/// the step that has to start it asks.
pub const CI_TRIGGER_INSTRUCTIONS: SettingKey<FreeText> = repository_only_key(
    "ci_trigger_instructions",
    "a text that says how the CI is started",
    AskPolicy::AtStep,
);
pub const TICKET_TRACKER: SettingKey<TicketTracker> = repository_only_key(
    "ticket_tracker",
    "where the tickets are",
    AskPolicy::AtSetup,
);
pub const MILESTONE_CLOSE_POLICY: SettingKey<MilestoneClosePolicy> = repository_only_key(
    "milestone_close_policy",
    "whether a met milestone is closed",
    AskPolicy::AtSetup,
);
pub const PULL_REQUEST_REVIEWER: SettingKey<FreeText> = repository_only_key(
    "pull_request_reviewer",
    "a text that says who reviews a pull request",
    AskPolicy::AtSetup,
);
/// The form of the names in git, such as those of a branch and a commit.
pub const GIT_NAMING_CONVENTION: SettingKey<FreeText> = repository_only_key(
    "git_naming_convention",
    "a text that says how a branch and a commit are named",
    AskPolicy::AtSetup,
);
pub const PULL_REQUEST_BODY_FORMAT: SettingKey<FreeText> = repository_only_key(
    "pull_request_body_format",
    "a text that says what the body of a pull request holds",
    AskPolicy::AtSetup,
);
pub const PRE_COMMIT_CHECKS: SettingKey<FreeText> = repository_only_key(
    "pre_commit_checks",
    "a text that says what is checked before a commit",
    AskPolicy::AtSetup,
);
pub const TICKET_TRACKER_SKILL: SettingKey<Option<SkillName>> =
    step_skill_key("ticket_tracker_skill");
/// The skill for the steps on a pull request. No other setting has the word
/// `skill` for these steps.
pub const PULL_REQUEST_SKILL: SettingKey<Option<SkillName>> = step_skill_key("pull_request_skill");
pub const CI_SKILL: SettingKey<Option<SkillName>> = step_skill_key("ci_skill");
pub const MERGE_SKILL: SettingKey<Option<SkillName>> = step_skill_key("merge_skill");
/// The order of the milestones. Only the stage `seed` needs it, and only where
/// it takes the work of a new unit from the backlog, so the step that reads
/// the backlog asks.
pub const MILESTONE_ORDER: SettingKey<FreeText> = repository_only_key(
    "milestone_order",
    "a text that says in which order the milestones are worked on",
    AskPolicy::AtStep,
);

/// Every setting that a stage may declare, each with a name of its own. The
/// settings file of a repository may name those of the list that a repository
/// may give. Add a new setting here too, and to the table that the tests
/// compare the list with. No test notices a setting that both lack, except the
/// model of a role, because a test asks for one per case of `SubagentRole`.
pub const ALL_SETTINGS: &[&UntypedKey<SettingDefinition>] = &[
    EXPLORE_MODEL.untyped_key(),
    TRACE_MODEL.untyped_key(),
    JUDGE_MODEL.untyped_key(),
    DEVELOPER_MODEL.untyped_key(),
    BASE_BRANCH.untyped_key(),
    MERGE_STYLE.untyped_key(),
    CI_PROVIDER.untyped_key(),
    CI_TRIGGER_INSTRUCTIONS.untyped_key(),
    TICKET_TRACKER.untyped_key(),
    MILESTONE_CLOSE_POLICY.untyped_key(),
    PULL_REQUEST_REVIEWER.untyped_key(),
    GIT_NAMING_CONVENTION.untyped_key(),
    PULL_REQUEST_BODY_FORMAT.untyped_key(),
    PRE_COMMIT_CHECKS.untyped_key(),
    TICKET_TRACKER_SKILL.untyped_key(),
    PULL_REQUEST_SKILL.untyped_key(),
    CI_SKILL.untyped_key(),
    MERGE_SKILL.untyped_key(),
    MILESTONE_ORDER.untyped_key(),
];

/// Returns the settings that the scope `s` may give, in the order of
/// `ALL_SETTINGS`.
pub fn allowed_setting_keys(
    s: SettingScope,
) -> impl Iterator<Item = &'static UntypedKey<SettingDefinition>> {
    ALL_SETTINGS
        .iter()
        .copied()
        .filter(move |k| k.attributes.allowed_scopes.contains(&s))
}

// The values and the lookup

/// Why a value cannot be the value of a setting at a scope.
#[derive(Debug, PartialEq, Eq)]
pub enum SettingValueError {
    /// `scope` may not give the setting.
    DisallowedScope {
        setting: &'static str,
        scope: SettingScope,
    },
    /// `text` is no value of the setting's type. `expected` says what the
    /// setting takes.
    InvalidValue {
        /// The name of the setting, or the path of its key in the owner's file.
        setting: String,
        scope: SettingScope,
        text: String,
        expected: String,
    },
}

impl fmt::Display for SettingValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DisallowedScope { setting, scope } => {
                write!(f, "the setting `{setting}` cannot be given for a {scope}")
            }
            Self::InvalidValue {
                setting,
                scope,
                text,
                expected,
            } => write!(
                f,
                "the setting `{setting}` of the {scope} is `{}`, and it takes {expected}",
                // A text of YAML may have several lines, and the message has
                // to stay on one line.
                escape_control_characters(text)
            ),
        }
    }
}

impl Error for SettingValueError {}

/// Says what a value of `s` is, with the listed words of its type where it
/// has some.
pub fn describe_expected_value(s: &UntypedKey<SettingDefinition>) -> String {
    let description = s.attributes.value_description;
    let words = (s.allowed_words)();
    if words.is_empty() {
        description.to_owned()
    } else {
        format!("{description}, one of {}", format_name_list(&words))
    }
}

/// Fails with `DisallowedScope` where `scope` may not give `s`.
fn check_scope(
    scope: SettingScope,
    s: &UntypedKey<SettingDefinition>,
) -> Result<(), SettingValueError> {
    if s.attributes.allowed_scopes.contains(&scope) {
        Ok(())
    } else {
        Err(SettingValueError::DisallowedScope {
            setting: s.name,
            scope,
        })
    }
}

/// The values of settings, each at the scope that gives it. Each value has the
/// type of its setting, and its setting may be given at its scope, because
/// both are checked when a value enters.
#[derive(Debug, Default)]
pub struct LayeredSettings(BTreeMap<(&'static str, SettingScope), Box<dyn DynValue>>);

impl LayeredSettings {
    /// Says whether no setting has a value at any scope.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Sets the value of `s` at `scope` to `v`. Fails with `DisallowedScope`.
    pub fn insert<T: TextSerializable>(
        &mut self,
        scope: SettingScope,
        s: &SettingKey<T>,
        v: T,
    ) -> Result<(), SettingValueError> {
        let s = s.untyped_key();
        check_scope(scope, s)?;
        self.0.insert((s.name, scope), Box::new(v));
        Ok(())
    }

    /// Parses `text` as the value of `s` and sets it at `scope`. Fails with
    /// `DisallowedScope` or `InvalidValue`. The caller hands no values on
    /// after an error, because a lookup would then find the value of a wider
    /// scope, which the owner did not mean (ADR-19).
    pub fn parse_and_insert(
        &mut self,
        scope: SettingScope,
        s: &UntypedKey<SettingDefinition>,
        text: &str,
    ) -> Result<(), SettingValueError> {
        check_scope(scope, s)?;
        let v = (s.parse)(text).ok_or_else(|| SettingValueError::InvalidValue {
            setting: s.name.to_owned(),
            scope,
            text: text.to_owned(),
            expected: describe_expected_value(s),
        })?;
        self.0.insert((s.name, scope), v);
        Ok(())
    }

    /// Returns these values with those of `other` added. A value of `other`
    /// replaces the value of the same setting at the same scope.
    #[must_use]
    pub fn merge(mut self, other: LayeredSettings) -> Self {
        self.0.extend(other.0);
        self
    }

    /// Returns the value of the setting named `name` at the narrowest scope that
    /// gives one, or `None` where the setting is missing at every scope.
    fn narrowest_value(&self, name: &'static str) -> Option<&dyn DynValue> {
        // The map sorts the values of one name by their scope, and
        // `SettingScope` lists the narrowest scope first, so the first value
        // of the range is the one that wins. Without its upper end the range
        // would go on to the next name.
        self.0
            .range((name, SettingScope::WorkItem)..=(name, SettingScope::Owner))
            .next()
            .map(|(_, v)| &**v)
    }

    /// Returns the value of `s` at the narrowest scope that gives one, or
    /// `None` where the setting is missing at every scope.
    ///
    /// # Panics
    ///
    /// Panics where the value under the name of `s` has another type, which
    /// only two settings of one name cause.
    pub fn resolve<T: TextSerializable>(&self, s: &SettingKey<T>) -> Option<&T> {
        self.narrowest_value(s.untyped_key().name)
            .map(|v| s.downcast(v))
    }

    /// Says whether the setting `s` is missing at every scope.
    pub fn is_missing(&self, s: &UntypedKey<SettingDefinition>) -> bool {
        self.narrowest_value(s.name).is_none()
    }

    /// Returns the value that `scope` gives the setting `key`, as text, or
    /// `None` where it gives none.
    pub fn value_as_text(
        &self,
        scope: SettingScope,
        key: &UntypedKey<SettingDefinition>,
    ) -> Option<String> {
        self.0.get(&(key.name, scope)).map(|v| v.to_text())
    }
}

// The assignments of a command

/// What a call sets of one role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoleModelUpdate {
    /// The call names a model. Where it names no effort, the effort in the file is
    /// removed, also where the file has the same model, because a model and its
    /// effort are one choice.
    Replace(RoleModel),
    /// The call names only an effort, which joins the model of the file. The call
    /// is refused where the file has none.
    SetEffort(Effort),
}

/// What one call of `katai settings set` changes, by the file that it belongs
/// to.
#[derive(Debug, Default)]
pub struct SettingsUpdate {
    pub repository_settings: LayeredSettings,
    /// What the call sets of each role that it names.
    pub role_model_updates: BTreeMap<(CodingAgent, SubagentRole), RoleModelUpdate>,
}

/// Why a list of assignments is refused, such as that of `katai settings set` or
/// that of a call of a step.
#[derive(Debug, PartialEq, Eq)]
pub enum SettingAssignmentError {
    /// The key is no setting that `scope` may give, or the list gives it two
    /// values there.
    Key {
        scope: SettingScope,
        error: KeyLookupError,
    },
    /// The key starts with `models.` and is no key of a model. `Key` does not fit,
    /// because its text would list the names by which a stage looks a model up,
    /// such as `judge_model`, and not the keys of the file.
    UnknownModelKey { name: String },
    /// The value does not fit its setting.
    Value(SettingValueError),
}

impl fmt::Display for SettingAssignmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key {
                scope,
                error: KeyLookupError::UnknownKey { name, .. },
            } => {
                let known: Vec<&str> = allowed_setting_keys(*scope).map(|k| k.name).collect();
                let article = match scope {
                    SettingScope::Owner => "an",
                    _ => "a",
                };
                write!(
                    f,
                    "{article} {scope} has no setting `{}`, and it has {}",
                    // The name was typed, so it may hold any character, and
                    // the message has to stay on one line.
                    escape_control_characters(name),
                    format_name_list(&known)
                )
            }
            Self::Key {
                error: KeyLookupError::DuplicateKey { name, value },
                ..
            } => write!(
                f,
                // An unknown name is refused first, so this one is the name of
                // a setting or the path of a role's key, and needs no escape.
                "the setting `{name}` is given twice, the second time as `{}`",
                escape_control_characters(value)
            ),
            Self::UnknownModelKey { name } => {
                let role_section =
                    join_key_path(&join_key_path(MODELS_SECTION, "<agent>"), "<role>");
                let agents = CodingAgent::all().map(CodingAgent::as_str);
                write!(
                    f,
                    "no model has the key `{}`. The keys of a model are `{}` and `{}`, with {} for the agent and {} for the role",
                    escape_control_characters(name),
                    join_key_path(&role_section, MODEL_KEY),
                    join_key_path(&role_section, EFFORT_KEY),
                    format_name_list(&agents),
                    format_name_list(&SubagentRole::words())
                )
            }
            Self::Value(e) => write!(f, "{e}"),
        }
    }
}

impl Error for SettingAssignmentError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Key { .. } | Self::UnknownModelKey { .. } => None,
            Self::Value(e) => Some(e),
        }
    }
}

/// Parses `assignments`, each a setting's name and the text of its value, at the
/// scope `s`, and puts them into `settings`. Fails with the first assignment
/// that is wrong, and `settings` then holds those before it.
fn parse_assignments_at(
    settings: &mut LayeredSettings,
    s: SettingScope,
    assignments: &[(String, String)],
) -> Result<(), SettingAssignmentError> {
    // Each scope may give only some of the settings, and any other name is refused
    // as an unknown one. A repository, for example, may not give a model, which
    // only the owner sets.
    let find_key = |name: &str| allowed_setting_keys(s).find(|k| k.name == name);
    for found in find_keys_by_name(find_key, assignments) {
        let (key, text) = found.map_err(|error| SettingAssignmentError::Key { scope: s, error })?;
        settings
            .parse_and_insert(s, key, text)
            .map_err(SettingAssignmentError::Value)?;
    }
    Ok(())
}

/// Joins the models and the efforts that one call names into an update per
/// role.
fn join_role_model_updates(
    models: BTreeMap<(CodingAgent, SubagentRole), SubagentModel>,
    efforts: &BTreeMap<(CodingAgent, SubagentRole), Effort>,
) -> BTreeMap<(CodingAgent, SubagentRole), RoleModelUpdate> {
    // Each role with an effort first gets `SetEffort`. A role that also has a
    // model then gets `Replace` with both in its place.
    let mut updates: BTreeMap<_, _> = efforts
        .iter()
        .map(|(&role, &e)| (role, RoleModelUpdate::SetEffort(e)))
        .collect();
    updates.extend(models.into_iter().map(|(role, model)| {
        let effort = efforts.get(&role).copied();
        (role, RoleModelUpdate::Replace(RoleModel { model, effort }))
    }));
    updates
}

/// A property of the model of a role that a key of the owner's file sets.
/// `RoleModel` has a field for each.
#[derive(Clone, Copy)]
enum RoleModelProperty {
    Model,
    Effort,
}

impl RoleModelProperty {
    /// Returns the last word of the property's key.
    fn key_name(self) -> &'static str {
        match self {
            Self::Model => MODEL_KEY,
            Self::Effort => EFFORT_KEY,
        }
    }
}

/// Finds the role that the key `path` of the owner's file belongs to, and
/// returns it with the property that the key sets. Returns `None` where no
/// role has the key.
fn find_role_of_key(path: &str) -> Option<((CodingAgent, SubagentRole), RoleModelProperty)> {
    // The two paths of every role are built and compared with the text, so that
    // only `OwnerSettingsKey::key_path` and `join_key_path` know how a path is
    // spelled.
    CodingAgent::all()
        .into_iter()
        .flat_map(|coding_agent| {
            SubagentRole::ALL
                .iter()
                .map(move |&role| (coding_agent, role))
        })
        .flat_map(|role| {
            [RoleModelProperty::Model, RoleModelProperty::Effort].map(|property| (role, property))
        })
        .find(|&((coding_agent, role), property)| {
            let section = OwnerSettingsKey::RoleModel { coding_agent, role }.key_path();
            join_key_path(&section, property.key_name()) == path
        })
}

/// Parses `assignments`, whose keys all start with `models.`, into an update
/// per role. Fails with the first assignment that is wrong.
fn parse_role_model_assignments(
    assignments: &[(String, String)],
) -> Result<BTreeMap<(CodingAgent, SubagentRole), RoleModelUpdate>, SettingAssignmentError> {
    // The two keys of a role may stand in any order in the call, so they are
    // joined only after the loop.
    let mut models = BTreeMap::new();
    let mut efforts = BTreeMap::new();
    // The name comes along for the error of a wrong value.
    let find_key = |name: &str| find_role_of_key(name).map(|found| (name.to_owned(), found));
    for found in find_keys_by_name(find_key, assignments) {
        let ((name, (role, property)), text) = found.map_err(|error| match error {
            KeyLookupError::UnknownKey { name, .. } => {
                SettingAssignmentError::UnknownModelKey { name }
            }
            KeyLookupError::DuplicateKey { .. } => SettingAssignmentError::Key {
                scope: SettingScope::Owner,
                error,
            },
        })?;
        let invalid_value = |expected| {
            SettingAssignmentError::Value(SettingValueError::InvalidValue {
                setting: name,
                scope: SettingScope::Owner,
                text: text.to_owned(),
                expected,
            })
        };
        match property {
            RoleModelProperty::Model => {
                let model = parse_subagent_model(text)
                    .ok_or_else(|| invalid_value(describe_expected_model()))?;
                models.insert(role, model);
            }
            RoleModelProperty::Effort => {
                let effort = Effort::from_word(text)
                    .ok_or_else(|| invalid_value(describe_expected_effort()))?;
                efforts.insert(role, effort);
            }
        }
    }
    Ok(join_role_model_updates(models, &efforts))
}

/// Parses `assignments`, each a key of `katai settings set` and the text of its
/// value. Fails where one is wrong, so a caller never gets a part of them. The
/// error is that of the first wrong one among the settings of a repository, which
/// are parsed first, and else of the first among the models.
pub fn parse_setting_assignments(
    assignments: &[(String, String)],
) -> Result<SettingsUpdate, SettingAssignmentError> {
    let models_prefix = join_key_path(MODELS_SECTION, "");
    let (of_models, of_repository): (Vec<_>, Vec<_>) = assignments
        .iter()
        .cloned()
        .partition(|(name, _)| name.starts_with(&models_prefix));
    let mut repository_settings = LayeredSettings::default();
    parse_assignments_at(
        &mut repository_settings,
        SettingScope::Repository,
        &of_repository,
    )?;
    Ok(SettingsUpdate {
        repository_settings,
        role_model_updates: parse_role_model_assignments(&of_models)?,
    })
}

/// One value of `LayeredSettings`, in the form in which `katai step` sends it to
/// the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedSettingAssignment {
    pub scope: SettingScope,
    /// The name of the setting.
    pub setting: String,
    /// The value as a settings file would write it.
    pub text: String,
}

impl LayeredSettings {
    /// Returns every value with its scope, in the form that `from_assignments`
    /// reads.
    pub fn to_assignments(&self) -> Vec<ScopedSettingAssignment> {
        self.0
            .iter()
            .map(|((name, scope), v)| ScopedSettingAssignment {
                scope: *scope,
                setting: (*name).to_owned(),
                text: v.to_text(),
            })
            .collect()
    }

    /// Reads the values back. Fails with the first one, scope by scope, that
    /// names no setting of its scope, that is given twice there, or that does not
    /// parse.
    pub fn from_assignments(a: &[ScopedSettingAssignment]) -> Result<Self, SettingAssignmentError> {
        // A setting may have a value at each of several scopes, and is given twice
        // only where one scope has two. So each scope is parsed on its own.
        let mut by_scope: BTreeMap<SettingScope, Vec<(String, String)>> = BTreeMap::new();
        for x in a {
            let assignments = by_scope.entry(x.scope).or_default();
            assignments.push((x.setting.clone(), x.text.clone()));
        }
        let mut settings = Self::default();
        for (scope, assignments) in &by_scope {
            parse_assignments_at(&mut settings, *scope, assignments)?;
        }
        Ok(settings)
    }
}
