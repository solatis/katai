//! The tests of the stages' settings. The functions touch nothing outside the
//! process, so the tests are unit tests of these functions. The table
//! `DOCUMENTED` writes each setting out as the stages document has it, with
//! texts that it takes.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;
use crate::settings::tests::{EFFORT_WORDS, drawn_model, every_role, role_key_path};

// The settings of the stages document

/// What the table "Settings" of doc/stages.md says of one setting, with texts
/// to try.
#[derive(Debug)]
pub(crate) struct DocumentedSetting {
    pub(crate) name: &'static str,
    pub(crate) scopes: &'static [SettingScope],
    ask_policy: AskPolicy,
    /// Texts that the setting takes. For a list of words these are all its
    /// words.
    pub(crate) texts: &'static [&'static str],
    /// Whether `texts` are the words of a list.
    listed: bool,
    /// A regular expression, from which a test draws texts that the setting
    /// refuses.
    pub(crate) wrong_text: &'static str,
}

const EVERY_SCOPE: [SettingScope; 4] = [
    SettingScope::WorkItem,
    SettingScope::WorkUnit,
    SettingScope::Repository,
    SettingScope::Owner,
];

/// Returns the documented setting of a role's model.
const fn model(name: &'static str) -> DocumentedSetting {
    DocumentedSetting {
        name,
        scopes: &[SettingScope::Owner],
        ask_policy: AskPolicy::AtSetup,
        // `session` is the model of the calling session, and `none` is an
        // effort.
        texts: &["session", "opus", "opus high", "session none"],
        listed: false,
        // The pattern draws blanks, a second word that is no effort, a third
        // word, or an effort after anything but one space.
        wrong_text: "[ \t\n]{0,3}|[a-z]{1,5} [A-Z]{1,5}|[a-z]{1,5} high [a-z]{1,5}|[a-z]{1,5}(  |\t|\n)high",
    }
}

/// Returns a documented setting whose values are `words`.
const fn listed(name: &'static str, words: &'static [&'static str]) -> DocumentedSetting {
    DocumentedSetting {
        name,
        scopes: &[SettingScope::Repository],
        ask_policy: AskPolicy::AtSetup,
        texts: words,
        listed: true,
        // The pattern draws blanks, a word in capitals, which no list has, or
        // two words. The CI and the ticket tracker take each of the two alone, so there only
        // their number is wrong.
        wrong_text: "[ \t\n]{0,3}|[A-Z]{1,8}|(skill|none)[ \t\n](skill|none)",
    }
}

/// Returns a documented setting in prose.
const fn prose(name: &'static str, ask_policy: AskPolicy) -> DocumentedSetting {
    DocumentedSetting {
        name,
        scopes: &[SettingScope::Repository],
        ask_policy,
        texts: &["nobody", "one line\n\nand another"],
        listed: false,
        wrong_text: "[ \t\n]{0,3}",
    }
}

/// Returns the documented setting of the skill that takes one kind of step,
/// such as the merge.
const fn skill(name: &'static str) -> DocumentedSetting {
    DocumentedSetting {
        name,
        scopes: &[SettingScope::WorkUnit, SettingScope::Repository],
        ask_policy: AskPolicy::AtSetup,
        texts: &["none", "deploy"],
        listed: false,
        // The pattern draws blanks or two words.
        wrong_text: "[ \t\n]{0,3}|[a-z]{1,5}[ \t\n][a-z]{1,5}",
    }
}

/// The table of the document, written out. An owner's file depends on each name
/// and each word, so a change of one has to fail here.
pub(crate) const DOCUMENTED: &[DocumentedSetting] = &[
    model("explore_model"),
    model("trace_model"),
    model("judge_model"),
    model("developer_model"),
    DocumentedSetting {
        name: "base_branch",
        scopes: &[
            SettingScope::WorkItem,
            SettingScope::WorkUnit,
            SettingScope::Repository,
        ],
        ask_policy: AskPolicy::AtSetup,
        texts: &["main", "release/3.x"],
        listed: false,
        // The pattern draws blanks, two words, or a word after `-`.
        wrong_text: "[ \t\n]{0,3}|[a-z]{1,5}[ \t\n][a-z]{1,5}|-[a-z]{0,5}",
    },
    listed(
        "merge_style",
        &["squash", "fast-forward", "merge-commit", "skill"],
    ),
    listed("ci_provider", &["github", "local", "skill", "none"]),
    prose("ci_trigger_instructions", AskPolicy::AtStep),
    listed("ticket_tracker", &["github", "skill", "other", "none"]),
    listed("milestone_close_policy", &["always", "ask", "never"]),
    prose("pull_request_reviewer", AskPolicy::AtSetup),
    prose("git_naming_convention", AskPolicy::AtSetup),
    prose("pull_request_body_format", AskPolicy::AtSetup),
    prose("pre_commit_checks", AskPolicy::AtSetup),
    skill("ticket_tracker_skill"),
    skill("pull_request_skill"),
    skill("ci_skill"),
    skill("merge_skill"),
    prose("milestone_order", AskPolicy::AtStep),
];

fn may_be_of_repository(d: &DocumentedSetting) -> bool {
    d.scopes.contains(&SettingScope::Repository)
}

/// Returns the documented settings that a repository may give.
pub(crate) fn repository_documented() -> Vec<&'static DocumentedSetting> {
    DOCUMENTED
        .iter()
        .filter(|d| may_be_of_repository(d))
        .collect()
}

/// Returns the documented settings that no repository may give.
pub(crate) fn other_documented() -> Vec<&'static DocumentedSetting> {
    DOCUMENTED
        .iter()
        .filter(|d| !may_be_of_repository(d))
        .collect()
}

/// Returns each setting with what the document says of it.
/// `the_settings_are_those_of_the_stages_document` holds the two lists against
/// each other.
fn documented_settings() -> impl Iterator<
    Item = (
        &'static UntypedKey<SettingDefinition>,
        &'static DocumentedSetting,
    ),
> {
    ALL_SETTINGS.iter().copied().zip(DOCUMENTED)
}

/// Returns the word by which a message names `scope`. It is written out here,
/// so that a message that names another scope fails a test.
fn scope_word(scope: SettingScope) -> &'static str {
    match scope {
        SettingScope::WorkItem => "work item",
        SettingScope::WorkUnit => "work unit",
        SettingScope::Repository => "repository",
        SettingScope::Owner => "owner",
    }
}

#[test]
fn the_settings_are_those_of_the_stages_document() {
    // The set of settings is small and fixed, so the test goes through all of
    // it and draws nothing.
    let names: Vec<_> = ALL_SETTINGS.iter().map(|s| s.name).collect();
    let documented: Vec<_> = DOCUMENTED.iter().map(|d| d.name).collect();
    assert_eq!(names, documented);
    // Two settings of one name in both lists would pass the comparison above.
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    // Each role of a subagent has a setting for its model.
    for role in SubagentRole::ALL {
        let name = format!("{}_model", role.word());
        assert!(names.contains(&name.as_str()), "{name}");
    }

    for (s, d) in documented_settings() {
        assert_eq!(s.attributes.ask_policy, d.ask_policy, "{}", d.name);
        assert_eq!(s.attributes.allowed_scopes, d.scopes, "{}", d.name);
        for text in d.texts {
            LayeredSettings::default()
                .parse_and_insert(d.scopes[0], s, text)
                .unwrap_or_else(|e| panic!("{} takes `{text}`: {e}", d.name));
        }
        let words = if d.listed { d.texts } else { &[] };
        assert_eq!((s.allowed_words)(), words, "{}", d.name);
        // The setting is taken at each scope that the document lists and
        // refused at each other one, with a message that names both.
        for scope in EVERY_SCOPE {
            let mut values = LayeredSettings::default();
            let done = values.parse_and_insert(scope, s, d.texts[0]);
            if d.scopes.contains(&scope) {
                assert_eq!(done, Ok(()), "{} at the {scope}", d.name);
                continue;
            }
            let setting = d.name;
            let error = SettingValueError::DisallowedScope { setting, scope };
            let message = error.to_string();
            assert_eq!(done, Err(error), "{setting} at the {scope}");
            assert!(message.contains(setting), "{message}");
            assert!(message.contains(scope_word(scope)), "{message}");
            assert!(values.0.is_empty(), "{setting} at the {scope}");
        }
    }

    // The insert of a typed value refuses a scope that the document does not
    // list too: one that is wider than those of its setting, and one that is
    // narrower.
    let (repository, owner) = (SettingScope::Repository, SettingScope::Owner);
    let judge_model = JUDGE_MODEL.untyped_key();
    let mut values = LayeredSettings::default();
    values
        .insert(repository, &MERGE_STYLE, MergeStyle::Squash)
        .unwrap();
    values
        .parse_and_insert(owner, judge_model, "session")
        .unwrap();
    // The values have no `==`, because their types are not known. The debug
    // text shows each value with its name and scope.
    let before = format!("{values:?}");
    let refused = [
        (
            values.insert(owner, &MERGE_STYLE, MergeStyle::Skill),
            "merge_style",
            owner,
        ),
        (
            values.insert(SettingScope::WorkUnit, &MERGE_STYLE, MergeStyle::Skill),
            "merge_style",
            SettingScope::WorkUnit,
        ),
        (
            values.parse_and_insert(repository, judge_model, "opus"),
            "judge_model",
            repository,
        ),
    ];
    for (done, setting, scope) in refused {
        let error = SettingValueError::DisallowedScope { setting, scope };
        let message = error.to_string();
        assert_eq!(done, Err(error), "{setting} at the {scope}");
        assert!(message.contains(setting), "{message}");
        assert!(message.contains(scope_word(scope)), "{message}");
    }
    // A refused value leaves the values as they were.
    assert_eq!(format!("{values:?}"), before);
}

/// Draws, for each documented setting in its order, a scope that may give it
/// and a text that it refuses.
fn drawn_wrong_texts() -> impl Strategy<Value = Vec<(SettingScope, String)>> {
    DOCUMENTED
        .iter()
        .map(|d| (proptest::sample::select(d.scopes), d.wrong_text))
        .collect::<Vec<_>>()
}

proptest! {
    #[test]
    fn a_value_of_the_wrong_type_is_refused(drawn in drawn_wrong_texts()) {
        // Each drawn case has a wrong text for every setting. A text that starts
        // with a `-` is wrong only for the setting that takes the name of a branch.
        // If a case had one setting only, such a text would come up too rarely to
        // test its refusal.
        for ((s, d), (scope, wrong)) in documented_settings().zip(drawn) {
            let mut values = LayeredSettings::default();
            let done = values.parse_and_insert(scope, s, &wrong);
            let Err(e) = done else {
                return Err(TestCaseError::fail(format!(
                    "{} takes {wrong:?} at the {scope}",
                    d.name
                )));
            };
            prop_assert!(values.0.is_empty(), "{} keeps {:?}", d.name, wrong);

            // A command prints its error as one line, also where the wrong
            // text has several.
            let message = e.to_string();
            prop_assert_eq!(message.lines().count(), 1, "{}", &message);
            prop_assert!(message.contains(d.name), "{}", &message);
            prop_assert!(message.contains(scope_word(scope)), "{}", &message);
            // The owner picks one of the listed words, so the error has each.
            // The rest of `expected` is wording. The test takes it from the
            // program and does not write it out.
            let expected = describe_expected_value(s);
            if d.listed {
                for word in d.texts {
                    prop_assert!(expected.contains(word), "{}", &expected);
                }
            }
            prop_assert_eq!(
                e,
                SettingValueError::InvalidValue {
                    setting: d.name.to_owned(),
                    scope,
                    text: wrong,
                    expected,
                }
            );
        }
    }
}

// The texts of the values

/// Draws a word that a branch, a skill or a model can have.
fn drawn_word() -> impl Strategy<Value = String> {
    "[a-z0-9][a-z0-9/._-]{0,8}"
}

/// Draws whitespace, which may be empty.
fn drawn_whitespace() -> impl Strategy<Value = String> {
    "[ \t\n]{0,3}"
}

/// Fails unless the text of `v`, with `before` and `after` around it, reads
/// back as `v` through the setting `s` at `scope`.
fn check_reads_back<T: TextSerializable + PartialEq>(
    scope: SettingScope,
    s: &SettingKey<T>,
    v: &T,
    (before, after): (&str, &str),
) -> Result<(), TestCaseError> {
    let text = format!("{before}{}{after}", v.to_text());
    let mut values = LayeredSettings::default();
    prop_assert_eq!(
        values.parse_and_insert(scope, s.untyped_key(), &text),
        Ok(())
    );
    prop_assert_eq!(values.resolve(s), Some(v));
    Ok(())
}

proptest! {
    #[test]
    fn each_type_reads_what_it_writes(
        branch in drawn_word(),
        // `none` as a skill's name would read as no skill.
        skill in proptest::option::of(
            drawn_word().prop_filter("no skill's name is `none`", |w| w != "none"),
        ),
        model in drawn_word(),
        effort in proptest::option::of(proptest::sample::select(Effort::ALL)),
        prose in "[a-z][a-z \n]{0,12}[a-z]",
        around in (drawn_whitespace(), drawn_whitespace()),
        merge_style in proptest::sample::select(MergeStyle::ALL),
        ci_provider in proptest::sample::select(CiProvider::ALL),
        ticket_tracker in proptest::sample::select(TicketTracker::ALL),
        close_policy in proptest::sample::select(MilestoneClosePolicy::ALL),
    ) {
        let repository = SettingScope::Repository;
        let bare = ("", "");
        let branch = BranchName::parse(&branch).expect("a drawn branch is a branch");
        check_reads_back(repository, &BASE_BRANCH, &branch, bare)?;
        check_reads_back(repository, &MERGE_SKILL, &skill.map(SkillName), bare)?;
        // A drawn `session` is the session's model, as the settings file
        // reads it.
        let model = RoleModel {
            model: parse_subagent_model(&model).expect("a drawn word is a model"),
            effort,
        };
        check_reads_back(SettingScope::Owner, &TRACE_MODEL, &model, bare)?;
        // Only free text may have whitespace around it, which is no part of
        // the value.
        let around = (around.0.as_str(), around.1.as_str());
        check_reads_back(repository, &MILESTONE_ORDER, &FreeText(prose), around)?;
        check_reads_back(repository, &MERGE_STYLE, &merge_style, bare)?;
        check_reads_back(repository, &CI_PROVIDER, &ci_provider, bare)?;
        check_reads_back(repository, &TICKET_TRACKER, &ticket_tracker, bare)?;
        check_reads_back(repository, &MILESTONE_CLOSE_POLICY, &close_policy, bare)?;
    }
}

// The lookup

/// Returns the key of a setting that every scope may give. Only the test has
/// such a key, because no setting of the stages has all four scopes.
const fn at_every_scope<T: TextSerializable>(name: &'static str) -> SettingKey<T> {
    SettingKey::new(
        name,
        SettingDefinition {
            value_description: "a value of the test",
            allowed_scopes: &EVERY_SCOPE,
            ask_policy: AskPolicy::AtSetup,
        },
    )
}

const TESTED: SettingKey<BranchName> = at_every_scope("m");
// Two settings whose names sort before and after that of `TESTED`. The lookup
// takes the first value of a range of the sorted map, so a range with a wrong
// end would reach one of them. Their type is another one, so that lookup
// panics.
const BEFORE: SettingKey<FreeText> = at_every_scope("l");
const AFTER: SettingKey<FreeText> = at_every_scope("n");

/// One value of `TESTED` that a test puts in.
#[derive(Clone, Copy, Debug)]
struct Given {
    scope: SettingScope,
    /// Whether the value goes into the second set, which `merge` adds.
    in_second: bool,
    /// Whether the value goes in as a text, through `parse_and_insert`.
    as_text: bool,
}

/// Draws the values that are put in, in their order. A scope may give several
/// in one set.
fn drawn_given() -> impl Strategy<Value = Vec<Given>> {
    let given = (
        proptest::sample::select(&EVERY_SCOPE),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(scope, in_second, as_text)| Given {
            scope,
            in_second,
            as_text,
        });
    proptest::collection::vec(given, 0..=10)
}

/// Returns the branch of the value at position `i`, which no other value has.
fn branch_at(i: usize) -> BranchName {
    BranchName::parse(&format!("branch-{i}")).expect("the text is a branch")
}

proptest! {
    #[test]
    fn the_narrowest_scope_that_gives_a_value_wins(given in drawn_given()) {
        // The neighbours of `TESTED` get a value at every scope.
        let mut first = LayeredSettings::default();
        let mut second = LayeredSettings::default();
        for scope in EVERY_SCOPE {
            for s in [&BEFORE, &AFTER] {
                first.insert(scope, s, FreeText("other".to_owned())).unwrap();
            }
        }

        // The drawn values go into their sets, in their order, and every
        // insert succeeds.
        for (i, g) in given.iter().enumerate() {
            let set = if g.in_second { &mut second } else { &mut first };
            let done = if g.as_text {
                let text = branch_at(i).to_string();
                set.parse_and_insert(g.scope, TESTED.untyped_key(), &text)
            } else {
                set.insert(g.scope, &TESTED, branch_at(i))
            };
            prop_assert_eq!(done, Ok(()));
        }

        // `EVERY_SCOPE` lists the scopes from the narrowest to the widest, so
        // the first scope with a value is the one that wins. Within one scope
        // the second set wins, and within one set the value put in last.
        let last_at = |scope, in_second| {
            given
                .iter()
                .rposition(|g| g.scope == scope && g.in_second == in_second)
        };
        let expected = EVERY_SCOPE
            .into_iter()
            .find_map(|scope| last_at(scope, true).or_else(|| last_at(scope, false)))
            .map(branch_at);

        // The merge adds the second set to the first, and the lookup gives
        // the value that wins, or none where the draw is empty.
        let merged = first.merge(second);
        prop_assert_eq!(merged.resolve(&TESTED), expected.as_ref());
        prop_assert_eq!(merged.is_missing(TESTED.untyped_key()), given.is_empty());
    }
}

// The assignments of a command

/// What is wrong in the assignments of a drawn call.
#[derive(Clone, Debug)]
enum WrongAssignment {
    /// No setting of a repository and no key of a model has the name.
    UnknownName { name: String, value: String },
    /// The call gives the setting two values. Each alone would be right.
    SecondValue {
        name: String,
        first: String,
        second: String,
    },
    /// The setting does not take the text.
    WrongValue { name: String, text: String },
}

/// Draws a part of the settings of a repository, in the order of
/// `ALL_SETTINGS`, each with a text that it takes: a documented one, or one of
/// `more_texts`.
pub(crate) fn drawn_repository_values(
    more_texts: &[&'static str],
) -> impl Strategy<Value = Vec<(&'static str, &'static str)>> + use<> {
    documented_settings()
        .filter(|(_, d)| may_be_of_repository(d))
        .map(|(s, d)| {
            let more = more_texts.iter().filter(|text| (s.parse)(text).is_some());
            let texts: Vec<_> = d.texts.iter().chain(more).copied().collect();
            proptest::option::of((Just(d.name), proptest::sample::select(texts)))
        })
        .collect::<Vec<_>>()
        .prop_map(|drawn| drawn.into_iter().flatten().collect())
}

/// Draws a right value for `key`, which is `model` or `effort`.
fn drawn_role_text(key: &str) -> BoxedStrategy<String> {
    match key {
        "model" => drawn_model().boxed(),
        _ => proptest::sample::select(&EFFORT_WORDS[..])
            .prop_map(str::to_owned)
            .boxed(),
    }
}

/// Returns the path of each key of a model with its last word.
fn role_keys() -> Vec<(String, &'static str)> {
    every_role()
        .flat_map(|words| ["model", "effort"].map(|key| (role_key_path(words, key), key)))
        .collect()
}

/// Draws the assignments of a part of the keys of the models, each with a text
/// that it takes.
fn drawn_role_assignments() -> impl Strategy<Value = Vec<(String, String)>> {
    role_keys()
        .into_iter()
        .map(|(path, key)| proptest::option::of((Just(path), drawn_role_text(key))))
        .collect::<Vec<_>>()
        .prop_map(|drawn| drawn.into_iter().flatten().collect())
}

/// Draws a mistake in the assignment of a model.
fn drawn_wrong_role_assignment() -> impl Strategy<Value = WrongAssignment> {
    let key = || proptest::sample::select(role_keys());
    // The path has one wrong level below `models`, or one level too few.
    let wrong_path = prop_oneof![
        (key(), 1..4usize, "[a-z\n]{0,6}").prop_map(|((path, _), level, word)| {
            let mut levels: Vec<&str> = path.split('.').collect();
            levels[level] = &word;
            levels.join(".")
        }),
        key().prop_map(|(path, key)| path[..path.len() - key.len() - 1].to_owned()),
    ]
    .prop_filter("the path is a right one", |path| {
        role_keys().iter().all(|(right, _)| right != path)
    });
    prop_oneof![
        (wrong_path, "[a-z\n]{0,5}")
            .prop_map(|(name, value)| WrongAssignment::UnknownName { name, value }),
        key()
            .prop_flat_map(|(path, key)| (Just(path), drawn_role_text(key), drawn_role_text(key)))
            .prop_map(|(name, first, second)| WrongAssignment::SecondValue {
                name,
                first,
                second
            }),
        key()
            .prop_flat_map(|(path, key)| {
                // A model is one word, and no effort has a capital. Both
                // patterns also draw an empty text and two words.
                let wrong_text = match key {
                    "model" => "[ \t\n]{0,3}|[a-z]{1,5}[ \n][a-z]{1,5}",
                    _ => "[A-Z]{0,5}|[a-z]{1,5}[ \n][a-z]{1,5}",
                };
                (Just(path), wrong_text)
            })
            .prop_map(|(name, text)| WrongAssignment::WrongValue { name, text }),
    ]
}

/// Draws a mistake in the assignment of a setting of a repository.
fn drawn_wrong_repository_assignment() -> impl Strategy<Value = WrongAssignment> {
    let name = prop_oneof![
        // A name may hold dots, as the path of a model does, and characters
        // that would break the one line of the error.
        "[a-z.\n\t]{0,12}",
        // These are the names by which a stage looks the models up. The command
        // takes the keys of the owner's file for them.
        proptest::sample::select(other_documented()).prop_map(|d| d.name.to_owned()),
        // The command takes no key of the server.
        Just("server.bind".to_owned()),
    ]
    .prop_filter("the name has to be unknown to a repository", |name| {
        repository_documented().iter().all(|d| d.name != name)
    });
    let setting = || proptest::sample::select(repository_documented());
    prop_oneof![
        (name, "[a-z\n]{0,5}")
            .prop_map(|(name, value)| WrongAssignment::UnknownName { name, value }),
        setting()
            .prop_flat_map(|d| {
                let text = || proptest::sample::select(d.texts);
                (Just(d.name), text(), text())
            })
            .prop_map(|(name, first, second)| WrongAssignment::SecondValue {
                name: name.to_owned(),
                first: first.to_owned(),
                second: second.to_owned(),
            }),
        setting()
            .prop_flat_map(|d| (Just(d.name.to_owned()), d.wrong_text))
            .prop_map(|(name, text)| WrongAssignment::WrongValue { name, text }),
    ]
}

proptest! {
    #[test]
    fn one_invalid_assignment_refuses_all_assignments(
        right in (drawn_repository_values(&[]), drawn_role_assignments()).prop_map(
            |(of_repository, of_models)| {
                let of_repository = of_repository
                    .into_iter()
                    .map(|(name, text)| (name.to_owned(), text.to_owned()));
                of_repository.chain(of_models).collect::<Vec<_>>()
            }
        ).prop_shuffle(),
        wrong in prop_oneof![drawn_wrong_repository_assignment(), drawn_wrong_role_assignment()],
        at in any::<proptest::sample::Index>(),
        first_at in any::<proptest::sample::Index>(),
    ) {
        // One call has a drawn mistake among right assignments, and its error
        // is that of the mistake.

        // The call holds the right assignments without the setting of the
        // mistake, and these parse by themselves.
        let pair = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        let wrong_name = match &wrong {
            WrongAssignment::UnknownName { name, .. } => name.as_str(),
            WrongAssignment::SecondValue { name, .. }
            | WrongAssignment::WrongValue { name, .. } => name,
        };
        let mut assignments = right;
        assignments.retain(|(name, _)| name != wrong_name);
        prop_assert!(parse_setting_assignments(&assignments).is_ok());

        // The mistake goes to a drawn position among the right assignments.
        let position = at.index(assignments.len() + 1);
        let is_of_model = wrong_name.starts_with("models.");
        let scope = if is_of_model { SettingScope::Owner } else { SettingScope::Repository };
        let (assignment, expected) = match &wrong {
            WrongAssignment::UnknownName { name, value } => (
                pair(name, value),
                if is_of_model {
                    SettingAssignmentError::UnknownModelKey { name: name.clone() }
                } else {
                    SettingAssignmentError::Key {
                        scope,
                        error: KeyLookupError::UnknownKey {
                            name: name.clone(),
                            value: value.clone(),
                        },
                    }
                },
            ),
            WrongAssignment::SecondValue { name, second, .. } => (
                pair(name, second),
                SettingAssignmentError::Key {
                    scope,
                    error: KeyLookupError::DuplicateKey {
                        name: name.clone(),
                        value: second.clone(),
                    },
                },
            ),
            WrongAssignment::WrongValue { name, text } => {
                let expected = if !is_of_model {
                    let (s, _) = documented_settings()
                        .find(|(s, _)| s.name == *name)
                        .expect("the drawn setting is documented");
                    describe_expected_value(s)
                } else if name.rsplit('.').next() == Some("effort") {
                    describe_expected_effort()
                } else {
                    describe_expected_model()
                };
                (
                    pair(name, text),
                    SettingAssignmentError::Value(SettingValueError::InvalidValue {
                        setting: name.clone(),
                        scope,
                        text: text.clone(),
                        expected,
                    }),
                )
            }
        };
        assignments.insert(position, assignment);
        // For a second value, the first one goes to a drawn position before
        // it.
        if let WrongAssignment::SecondValue { name, first, .. } = &wrong {
            assignments.insert(first_at.index(position + 1), pair(name, first));
        }

        // The call ends with a second mistake of the same kind of key, a name that
        // no setting has. The error is still that of the drawn mistake, because
        // the first one of a kind is reported.
        assignments.push(pair(if is_of_model { "models.port" } else { "port" }, "1"));
        // A mistake in a setting of a repository is reported before one in a model,
        // also where that one stands first.
        if !is_of_model {
            assignments.insert(0, pair("models.port", "1"));
        }
        let error = parse_setting_assignments(&assignments).err();
        prop_assert_eq!(error.as_ref(), Some(&expected));
        // A command prints its error as one line.
        let message = expected.to_string();
        prop_assert_eq!(message.lines().count(), 1, "{}", &message);
        let shown_name = escape_control_characters(wrong_name);
        prop_assert!(message.contains(&format!("`{shown_name}`")), "{}", &message);
    }
}

// The settings of a request

/// Draws the values that the scopes give. Each scope that may give a setting
/// gives it one of the documented texts, or no value.
fn drawn_scoped_assignments() -> impl Strategy<Value = Vec<ScopedSettingAssignment>> {
    DOCUMENTED
        .iter()
        .flat_map(|d| d.scopes.iter().map(move |scope| (d, *scope)))
        .map(|(d, scope)| {
            let text = proptest::sample::select(d.texts);
            proptest::option::of(text.prop_map(move |text| ScopedSettingAssignment {
                scope,
                setting: d.name.to_owned(),
                text: text.to_owned(),
            }))
        })
        .collect::<Vec<_>>()
        .prop_map(|drawn| drawn.into_iter().flatten().collect())
}

/// The part of an assignment that a test makes wrong.
#[derive(Clone, Copy, Debug)]
enum WrongPart {
    Name,
    Scope,
    Text,
}

proptest! {
    #[test]
    fn the_settings_of_a_request_read_back_at_their_scopes(
        given in drawn_scoped_assignments()
            .prop_filter("one assignment has to be made wrong", |g| !g.is_empty()),
        at in any::<proptest::sample::Index>(),
        part in proptest::sample::select(vec![WrongPart::Name, WrongPart::Scope, WrongPart::Text]),
        // No setting has a capital in its name.
        wrong_name in "[A-Z.\n]{1,8}",
        wrong_scope in any::<proptest::sample::Index>(),
        wrong_texts in drawn_wrong_texts(),
    ) {
        // The values come back from the form that a request carries, with their
        // texts and scopes. `LayeredSettings` keeps them by name and not in the
        // drawn order, so both lists are sorted.
        let sorted = |mut a: Vec<ScopedSettingAssignment>| {
            a.sort_by_key(|x| (x.scope, x.setting.clone()));
            a
        };
        let settings = LayeredSettings::from_assignments(&given).unwrap();
        prop_assert_eq!(sorted(settings.to_assignments()), sorted(given.clone()));

        // One part of one assignment is made wrong. A setting at a scope that may
        // not give it is an unknown name there.
        let mut wrong = given;
        let i = at.index(wrong.len());
        let (index, (s, d)) = documented_settings()
            .enumerate()
            .find(|(_, (s, _))| s.name == wrong[i].setting)
            .unwrap();
        match part {
            WrongPart::Name => wrong[i].setting = wrong_name,
            WrongPart::Scope => {
                // No setting may be given at every scope, so there is another one.
                let others: Vec<_> =
                    EVERY_SCOPE.into_iter().filter(|x| !d.scopes.contains(x)).collect();
                wrong[i].scope = *wrong_scope.get(&others);
            }
            WrongPart::Text => wrong[i].text.clone_from(&wrong_texts[index].1),
        }
        let ScopedSettingAssignment { scope, setting, text } = wrong[i].clone();
        let expected = match part {
            WrongPart::Name | WrongPart::Scope => SettingAssignmentError::Key {
                scope,
                error: KeyLookupError::UnknownKey { name: setting.clone(), value: text },
            },
            WrongPart::Text => SettingAssignmentError::Value(SettingValueError::InvalidValue {
                setting: s.name.to_owned(),
                scope,
                text,
                expected: describe_expected_value(s),
            }),
        };
        let error = LayeredSettings::from_assignments(&wrong).unwrap_err();
        // `katai step` prints the error that the server answers with as one line,
        // which names the setting and the scope.
        let message = error.to_string();
        prop_assert_eq!(error, expected);
        prop_assert_eq!(message.lines().count(), 1, "{}", &message);
        let shown_name = escape_control_characters(&setting);
        prop_assert!(message.contains(&format!("`{shown_name}`")), "{}", &message);
        prop_assert!(message.contains(scope_word(scope)), "{}", &message);
    }
}
