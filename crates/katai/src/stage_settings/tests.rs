//! The tests of the stages' settings. The functions touch nothing outside the
//! process, so the tests are unit tests of these functions. The table `DOCUMENTED` writes each setting
//! out as the stages document has it, with texts that it takes. The tests of
//! `setting_sources` draw the values of a file from it too.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;
use crate::settings::{SubagentModel, SubagentRole};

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
    SettingScope::User,
];

/// Returns the documented setting of a role's model.
const fn model(name: &'static str) -> DocumentedSetting {
    DocumentedSetting {
        name,
        scopes: &[SettingScope::User],
        ask_policy: AskPolicy::UpFront,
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
        ask_policy: AskPolicy::UpFront,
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
        ask_policy: AskPolicy::UpFront,
        texts: &["none", "deploy"],
        listed: false,
        // The pattern draws blanks or two words.
        wrong_text: "[ \t\n]{0,3}|[a-z]{1,5}[ \t\n][a-z]{1,5}",
    }
}

/// The table of the document, written out. A user's file depends on each name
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
        ask_policy: AskPolicy::UpFront,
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
    prose("ci_trigger_instructions", AskPolicy::OnDemand),
    listed("ticket_tracker", &["github", "skill", "other", "none"]),
    listed("milestone_close_policy", &["always", "ask", "never"]),
    prose("pull_request_reviewer", AskPolicy::UpFront),
    prose("git_naming_convention", AskPolicy::UpFront),
    prose("pull_request_body_format", AskPolicy::UpFront),
    prose("pre_commit_checks", AskPolicy::UpFront),
    skill("ticket_tracker_skill"),
    skill("pull_request_skill"),
    skill("ci_skill"),
    skill("merge_skill"),
    prose("milestone_order", AskPolicy::OnDemand),
    prose("rule_conflict_resolutions", AskPolicy::OnDemand),
    prose("public_api_consumers", AskPolicy::OnDemand),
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
        SettingScope::User => "user",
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
        assert_eq!((s.choices)(), words, "{}", d.name);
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
    // narrower. A refused value leaves values that are there as they were.
    let (repository, user) = (SettingScope::Repository, SettingScope::User);
    let judge_model = JUDGE_MODEL.untyped_key();
    let mut values = LayeredSettings::default();
    values
        .insert(repository, &MERGE_STYLE, MergeStyle::Squash)
        .unwrap();
    values
        .parse_and_insert(user, judge_model, "session")
        .unwrap();
    // The values have no `==`, because their types are not known. The debug
    // text shows each value with its name and scope.
    let before = format!("{values:?}");
    let refused = [
        (
            values.insert(user, &MERGE_STYLE, MergeStyle::Skill),
            "merge_style",
            user,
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

/// Fails unless `done` is the error `DisallowedScope` of `setting` at `scope`,
/// with a text that names both.
fn assert_refused_scope(
    done: &Result<(), SettingValueError>,
    setting: &'static str,
    scope: SettingScope,
) {
    let refused = SettingValueError::DisallowedScope { setting, scope };
    let message = refused.to_string();
    assert_eq!(done, &Err(refused), "{setting} at the {scope}");
    assert!(message.contains(setting), "{message}");
    assert!(message.contains(scope_word(scope)), "{message}");
}

#[test]
fn a_setting_is_refused_at_a_scope_that_it_may_not_have() {
    // The settings and the scopes are few, so the test goes through each
    // pair.
    for (s, d) in documented_settings() {
        for scope in EVERY_SCOPE {
            let mut values = LayeredSettings::default();
            values
                .parse_and_insert(d.scopes[0], s, d.texts[0])
                .expect("the first documented scope may give the setting");
            // The values have no `==`, because their types are not known. The
            // debug text shows each value with its name and scope.
            let before = format!("{values:?}");
            let done = values.parse_and_insert(scope, s, d.texts[1]);
            if d.scopes.contains(&scope) {
                assert_eq!(done, Ok(()), "{} at the {scope}", d.name);
            } else {
                assert_refused_scope(&done, d.name, scope);
                // A refused value leaves the values as they were.
                assert_eq!(format!("{values:?}"), before);
            }
        }
    }

    // `insert` takes a value that is typed already, and checks the scope too.
    for scope in EVERY_SCOPE {
        let mut values = LayeredSettings::default();
        let model = RoleModel {
            model: SubagentModel::Inherit,
            effort: None,
        };
        let done = values.insert(scope, &JUDGE_MODEL, model.clone());
        if scope == SettingScope::User {
            assert_eq!(done, Ok(()));
            assert_eq!(values.resolve(&JUDGE_MODEL), Some(&model));
        } else {
            assert_refused_scope(&done, "judge_model", scope);
            assert_eq!(values.resolve(&JUDGE_MODEL), None);
        }
    }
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
        // Each drawn case has a wrong text for every setting. If it had one
        // setting only, the one setting with a branch would come up too rarely
        // to test the refusal of a `-`.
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
            // The user picks one of the listed words, so the error has each.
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
                SettingValueError::InvalidValue { setting: d.name, scope, text: wrong, expected }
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
        check_reads_back(repository, &BASE_BRANCH, &BranchName(branch), bare)?;
        check_reads_back(repository, &MERGE_SKILL, &skill.map(SkillName), bare)?;
        // A drawn `session` is the session's model, as the settings file
        // reads it.
        let model = RoleModel {
            model: parse_subagent_model(&model).expect("a drawn word is a model"),
            effort,
        };
        check_reads_back(SettingScope::User, &TRACE_MODEL, &model, bare)?;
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

/// Returns the key of a setting that only the test has and that every scope
/// may give. Among the settings of the stages, none has all four scopes
/// today.
const fn at_every_scope<T: TextSerializable>(name: &'static str) -> SettingKey<T> {
    SettingKey::new(
        name,
        SettingDefinition {
            value_description: "a value of the test",
            allowed_scopes: &EVERY_SCOPE,
            ask_policy: AskPolicy::UpFront,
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
    BranchName(format!("branch-{i}"))
}

proptest! {
    #[test]
    fn the_narrowest_scope_that_gives_a_value_wins(given in drawn_given()) {
        // 1. We give both neighbours of the tested name a value at each
        //    scope.
        // 2. We put the drawn values into two sets.
        // 3. We work out from the draw which value wins.
        // 4. We merge the sets and look the setting up.

        // 1. fill the neighbours
        let mut first = LayeredSettings::default();
        let mut second = LayeredSettings::default();
        for scope in EVERY_SCOPE {
            for s in [&BEFORE, &AFTER] {
                first.insert(scope, s, FreeText("other".to_owned())).unwrap();
            }
        }

        // 2. put the drawn values in
        for (i, g) in given.iter().enumerate() {
            let set = if g.in_second { &mut second } else { &mut first };
            let done = if g.as_text {
                set.parse_and_insert(g.scope, TESTED.untyped_key(), &branch_at(i).0)
            } else {
                set.insert(g.scope, &TESTED, branch_at(i))
            };
            prop_assert_eq!(done, Ok(()));
        }

        // 3. work out the winner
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

        // 4. merge and look up
        let merged = first.merge(second);
        prop_assert_eq!(merged.resolve(&TESTED), expected.as_ref());
    }
}

// The assignments of a command

/// What is wrong in the assignments of a drawn call.
#[derive(Clone, Debug)]
enum WrongAssignment {
    /// No repository may give the name.
    UnknownName { name: String, value: String },
    /// The call gives the setting two values. Each alone would be right.
    SecondValue {
        name: &'static str,
        first: &'static str,
        second: &'static str,
    },
    /// The setting does not take the text.
    WrongValue { name: &'static str, text: String },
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

fn drawn_wrong_assignment() -> impl Strategy<Value = WrongAssignment> {
    let name = prop_oneof![
        // A name may hold dots, as the path of a model does, and characters
        // that would break the one line of the error.
        "[a-z.\n\t]{0,12}",
        // These are the models, which only the user gives.
        proptest::sample::select(other_documented()).prop_map(|d| d.name.to_owned()),
        Just("models.claude-code.judge.model".to_owned()),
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
                name,
                first,
                second
            }),
        setting()
            .prop_flat_map(|d| (Just(d.name), d.wrong_text))
            .prop_map(|(name, text)| WrongAssignment::WrongValue { name, text }),
    ]
}

proptest! {
    #[test]
    fn one_invalid_assignment_refuses_all_assignments(
        right in drawn_repository_values(&[]).prop_shuffle(),
        wrong in drawn_wrong_assignment(),
        at in any::<proptest::sample::Index>(),
        first_at in any::<proptest::sample::Index>(),
    ) {
        // We build one call with a drawn mistake among right assignments, and
        // expect the error of that mistake.
        //
        // 1. We take the right assignments without the setting of the
        //    mistake, and check that they parse.
        // 2. We put the mistake at a drawn position. For a second value, the
        //    first one goes to a drawn position before it.
        // 3. We add an unknown name at the end. The error is still that of the
        //    drawn mistake, because the first one of a call is reported.

        // 1. take the right assignments
        let pair = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        let wrong_name = match &wrong {
            WrongAssignment::UnknownName { name, .. } => name.as_str(),
            WrongAssignment::SecondValue { name, .. }
            | WrongAssignment::WrongValue { name, .. } => name,
        };
        let mut assignments: Vec<_> = right
            .iter()
            .filter(|(name, _)| *name != wrong_name)
            .map(|(name, text)| pair(name, text))
            .collect();
        prop_assert!(parse_setting_assignments(&assignments).is_ok());

        // 2. put the mistake in
        let position = at.index(assignments.len() + 1);
        let (assignment, expected) = match &wrong {
            WrongAssignment::UnknownName { name, value } => (
                pair(name, value),
                SettingAssignmentError::Key(KeyLookupError::UnknownKey {
                    name: name.clone(),
                    value: value.clone(),
                }),
            ),
            WrongAssignment::SecondValue { name, second, .. } => (
                pair(name, second),
                SettingAssignmentError::Key(KeyLookupError::DuplicateKey {
                    name: (*name).to_owned(),
                    value: (*second).to_owned(),
                }),
            ),
            WrongAssignment::WrongValue { name, text } => {
                let (s, _) = documented_settings()
                    .find(|(s, _)| s.name == *name)
                    .expect("the drawn setting is documented");
                (
                    pair(name, text),
                    SettingAssignmentError::Value(SettingValueError::InvalidValue {
                        setting: s.name,
                        scope: SettingScope::Repository,
                        text: text.clone(),
                        expected: describe_expected_value(s),
                    }),
                )
            }
        };
        assignments.insert(position, assignment);
        if let WrongAssignment::SecondValue { name, first, .. } = &wrong {
            assignments.insert(first_at.index(position + 1), pair(name, first));
        }

        // 3. add an unknown name and compare
        // No setting has the name `port`.
        assignments.push(pair("port", "1"));
        let error = parse_setting_assignments(&assignments).err();
        prop_assert_eq!(error.as_ref(), Some(&expected));
        // A command prints its error as one line.
        let message = expected.to_string();
        prop_assert_eq!(message.lines().count(), 1, "{}", &message);
        let shown_name = escape_control_characters(wrong_name);
        prop_assert!(message.contains(&format!("`{shown_name}`")), "{}", &message);
    }
}
