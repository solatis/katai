//! The tests of the sources of the settings. One property runs on drawn
//! texts and touches no disk. Another one changes the two real settings files
//! of a call in a temporary folder. The other tests are examples with a
//! repository of the real `git` and real files.

use std::fs;
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use tempfile::TempDir;

use super::*;
use crate::files::{FileError, FileOperation, resolve_folder};
use crate::programs::Git;
use crate::read_model::tests::CASES_ON_DISK;
use crate::repository_location::read_repository_location;
use crate::repository_location::tests::{add_worktree, make_repository};
use crate::settings::tests::{
    DrawnFile, DrawnKey, PlainRoles, Quotes, RoleValue, RoleWords, comments_of, drawn_effort,
    drawn_file, drawn_key, drawn_model, every_role, join_lines, plain_role, plain_settings_of,
    quoted, role_key_path,
};
use crate::stage_settings::tests::{
    DOCUMENTED, drawn_repository_values, other_documented, repository_documented,
};
use crate::stage_settings::{
    ALL_SETTINGS, DEVELOPER_MODEL, EXPLORE_MODEL, JUDGE_MODEL, MERGE_STYLE, SettingDefinition,
    SettingKey, TRACE_MODEL, parse_setting_assignments,
};
use crate::typed_key::{TextSerializable, UntypedKey};

// Drawn files

/// Returns the setting of the program with the name `name`.
fn setting_named(name: &str) -> &'static UntypedKey<SettingDefinition> {
    let found = ALL_SETTINGS.iter().find(|s| s.name == name);
    found.expect("a documented setting is one of the program")
}

/// Spells `text` as a YAML value in double quotes.
fn in_double_quotes(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

/// Spells `text`, a text that a setting takes, on one line of a file.
fn spelled(text: &str, q: Quotes) -> String {
    match q {
        Quotes::None | Quotes::Single if !text.contains('\n') => quoted(text, q),
        // Only double quotes can hold a line end on one line.
        _ => in_double_quotes(text),
    }
}

/// A setting by its name, and what a drawn file holds for it.
type DrawnSetting = (&'static str, DrawnKey<&'static str>);

/// Draws what a file holds for each setting that a repository may give, in any
/// order.
fn drawn_repository_file() -> impl Strategy<Value = Vec<DrawnSetting>> {
    repository_documented()
        .into_iter()
        .map(|d| (Just(d.name), drawn_key(select(d.texts))))
        .collect::<Vec<_>>()
        .prop_shuffle()
}

/// Writes the line of the key `name`, with a comment beside it.
fn line_of_key(name: &str, spelled: &str) -> String {
    format!("{name}: {spelled} # beside {name}")
}

/// Writes the line of a drawn setting, or `None` where the file has none.
fn line_of_setting((name, key): &DrawnSetting) -> Option<String> {
    match key {
        DrawnKey::Absent => None,
        DrawnKey::Bare => Some(line_of_key(name, "")),
        DrawnKey::Named(text, q) => Some(line_of_key(name, &spelled(text, *q))),
    }
}

/// Writes the lines of a file that holds `keys`, with a comment at its top.
fn lines_of(keys: &[DrawnSetting]) -> Vec<String> {
    std::iter::once("# the settings".to_owned())
        .chain(keys.iter().filter_map(line_of_setting))
        .collect()
}

// Wrong lines

/// One line that a repository's file must not have.
#[derive(Clone, Debug)]
enum WrongLine {
    /// The value of the setting `name` is none of its type.
    Value { name: &'static str, spelled: String },
    /// No repository may give the key.
    Key(String),
}

/// Draws a wrong line. A list and a mapping are no value of any setting.
fn drawn_wrong_line() -> impl Strategy<Value = WrongLine> {
    let value = select(repository_documented()).prop_flat_map(|d| {
        prop_oneof![
            d.wrong_text.prop_map(|text| in_double_quotes(&text)),
            Just("[a, b]".to_owned()),
            Just("{a: b}".to_owned()),
        ]
        .prop_map(|spelled| WrongLine::Value {
            name: d.name,
            spelled,
        })
    });
    let key = prop_oneof![
        // These are the models, which only the owner gives.
        select(other_documented()).prop_map(|d| d.name.to_owned()),
        // The reader takes a key as text, so a word such as `null` is an
        // unknown key like any other.
        "[a-z]{1,8}".prop_filter("the key is a setting", |k| {
            DOCUMENTED.iter().all(|d| d.name != k)
        }),
    ];
    prop_oneof![value, key.prop_map(WrongLine::Key)]
}

proptest! {
    #[test]
    fn a_repositorys_settings_read_as_the_file_names_them_and_a_wrong_line_is_refused(
        mut file in drawn_repository_file(),
        wrong in drawn_wrong_line(),
        at in any::<Index>(),
    ) {
        // The drawn file is a good one, and reads as the values that it names.
        let mut named = LayeredSettings::default();
        for (name, key) in &file {
            if let DrawnKey::Named(text, _) = key {
                named
                    .parse_and_insert(SettingScope::Repository, setting_named(name), text)
                    .expect("a documented text is a value of its setting");
            }
        }
        let read = parse_repository_settings(&join_lines(&lines_of(&file), "\n"));
        // The values have no `==`, because their types are not known. The
        // debug text shows each value with its name and scope, and nothing for
        // a setting that is missing.
        prop_assert_eq!(format!("{read:?}"), format!("{:?}", Ok::<_, ParseError>(named)));

        // With a wrong line at a drawn place, the file is refused for that
        // line. A second line of the setting would be refused for being there
        // twice.
        if let WrongLine::Value { name, .. } = &wrong {
            file.retain(|(n, _)| n != name);
        }
        let mut lines = lines_of(&file);
        let position = at.index(lines.len() + 1);
        let line = position + 1;
        let (wrong_line, expected) = match wrong {
            WrongLine::Value { name, spelled } => (
                line_of_key(name, &spelled),
                ParseError::InvalidValue {
                    key: name.to_owned(),
                    line,
                    // The error shows the value as the file spells it.
                    found: spelled,
                    expected: describe_expected_value(setting_named(name)),
                },
            ),
            WrongLine::Key(key) => (
                line_of_key(&key, "x"),
                ParseError::UnknownKey {
                    key,
                    line,
                    known_keys: repository_documented().iter().map(|d| d.name.to_owned()).collect(),
                },
            ),
        };
        lines.insert(position, wrong_line);

        let error = parse_repository_settings(&join_lines(&lines, "\n")).err();
        prop_assert_eq!(error, Some(expected));
    }
}

// A change of the file

/// Texts that YAML reads as something else where they stand without quotes,
/// and texts of several lines.
const TEXTS_THAT_NEED_QUOTES: [&str; 8] = [
    "# x",
    "yes",
    "null",
    "a: b",
    "*a",
    "12",
    "two\nlines",
    "a text\n---\nwith the start of a document",
];

/// Returns the text that `file` holds for the setting `name`.
fn text_in_file(file: &[DrawnSetting], name: &str) -> Option<&'static str> {
    file.iter().find_map(|(n, key)| match key {
        DrawnKey::Named(text, _) if *n == name => Some(*text),
        _ => None,
    })
}

/// What a drawn call of `change_settings_files` sets of one role: a model, an
/// effort, or both.
type DrawnRoleUpdate = (Option<String>, Option<&'static str>);

/// An owner's file and what a drawn call sets of the roles.
#[derive(Clone, Debug)]
struct DrawnOwnerChange {
    /// The file, or `None` where the owner has none.
    file: Option<DrawnFile>,
    /// Whether the file is written in flow style, which has no comments.
    in_flow_style: bool,
    updates: BTreeMap<RoleWords, DrawnRoleUpdate>,
}

/// Draws an owner's file and what a call sets of each role. An effort without a
/// model is drawn only for a role that has a model in the file.
fn drawn_owner_change() -> impl Strategy<Value = DrawnOwnerChange> {
    let file = prop::option::weighted(0.8, drawn_file());
    (file, any::<bool>()).prop_flat_map(|(file, in_flow_style)| {
        let roles = file.as_ref().map_or_default(|f| f.roles.clone());
        let updates: Vec<_> = every_role()
            .map(|words| {
                let in_file = roles.get(&words).map(|r| r.value().0);
                let has_model = in_file.is_some();
                // Some calls name the model that the file has already. Such a call
                // removes an effort that it does not name, as a new model does.
                let same_or_new = in_file.map_or_else(
                    || drawn_model().boxed(),
                    |same| prop_oneof![Just(same), drawn_model()].boxed(),
                );
                (prop::option::of(same_or_new), drawn_effort()).prop_map(move |(model, effort)| {
                    let effort = effort.filter(|_| has_model || model.is_some());
                    (words, (model, effort))
                })
            })
            .collect();
        updates.prop_map(move |updates| DrawnOwnerChange {
            file: file.clone(),
            in_flow_style,
            updates: updates
                .into_iter()
                .filter(|(_, (model, effort))| model.is_some() || effort.is_some())
                .collect(),
        })
    })
}

impl DrawnOwnerChange {
    /// Returns the text of the file, or `None` where the owner has none.
    fn text(&self) -> Option<String> {
        let file = self.file.as_ref()?;
        Some(if self.in_flow_style {
            file.flow_text()
        } else {
            file.text()
        })
    }

    /// Returns the model and the effort that the file gives the role of `words`.
    fn role_in_file(&self, words: RoleWords) -> Option<RoleValue> {
        let role = self.file.as_ref()?.roles.get(&words)?;
        Some(role.value())
    }

    /// Returns the assignments of the call.
    fn assignments(&self) -> Vec<(String, String)> {
        self.updates
            .iter()
            .flat_map(|(&words, (model, effort))| {
                let path = |key: &str| role_key_path(words, key);
                let model = model.clone().map(|m| (path("model"), m));
                let effort = effort.map(|e| (path("effort"), e.to_owned()));
                model.into_iter().chain(effort)
            })
            .collect()
    }

    /// Returns the roles that the file must name after the call.
    fn roles_after(&self) -> PlainRoles {
        every_role()
            .filter_map(|words| {
                let in_file = self.role_in_file(words);
                let (model, effort) = match self.updates.get(&words) {
                    None => in_file?,
                    // A model and its effort are one choice, so the old effort does
                    // not stay beside a model that the call names (ADR-19).
                    Some((Some(model), effort)) => (model.clone(), *effort),
                    Some((None, effort)) => (in_file?.0, *effort),
                };
                Some((words, plain_role(&model, effort)))
            })
            .collect()
    }

    /// Returns what the call must report, in the order of the agents and the
    /// roles.
    fn changes(&self) -> Vec<AppliedSettingChange> {
        let named = every_role().filter_map(|words| Some((words, self.updates.get(&words)?)));
        named
            .flat_map(|(words, (model, effort))| {
                let path = |key: &str| role_key_path(words, key);
                let (old_model, old_effort) = self.role_in_file(words).unzip();
                let old_effort = old_effort.flatten().map(str::to_owned);
                let of_model = model.clone().map(|new_value| AppliedSettingChange::Set {
                    key: path("model"),
                    old_value: old_model,
                    new_value,
                });
                let of_effort = match (*effort, old_effort) {
                    (Some(e), old_value) => Some(AppliedSettingChange::Set {
                        key: path("effort"),
                        old_value,
                        new_value: e.to_owned(),
                    }),
                    (None, old_effort) => {
                        old_effort.map(|old_value| AppliedSettingChange::Removed {
                            key: path("effort"),
                            old_value,
                        })
                    }
                };
                of_model.into_iter().chain(of_effort)
            })
            .collect()
    }

    /// Returns the comments of the file that must be there after the call: all but
    /// the one beside an effort that goes.
    fn comments_after(&self, text: &str) -> Vec<String> {
        let goes = |comment: &str| {
            self.updates.iter().any(|((agent, role), (_, effort))| {
                let had_effort = self
                    .role_in_file((agent, role))
                    .is_some_and(|(_, old)| old.is_some());
                // `DrawnRole` writes this comment beside each effort.
                had_effort && effort.is_none() && comment == format!("effort of {agent} {role}")
            })
        };
        comments_of(text)
            .into_iter()
            .filter(|c| !goes(c))
            .map(str::to_owned)
            .collect()
    }
}

/// Checks that the owner's file at `path` holds what the call of `d` leaves in
/// it.
fn check_owner_file(d: &DrawnOwnerChange, path: &Path) -> Result<(), TestCaseError> {
    let Some(before) = d.text() else {
        // A call that sets no role makes no file where none was. A new file names
        // no address, no public URL and no host.
        prop_assert_eq!(path.exists(), !d.updates.is_empty());
        if path.exists() {
            let read = read_settings_file(path, parse_owner_settings).unwrap();
            let expected = (None, None, Vec::new(), d.roles_after());
            prop_assert_eq!(plain_settings_of(&read), expected);
        }
        return Ok(());
    };
    let mut expected = plain_settings_of(&parse_owner_settings(&before).unwrap());
    expected.3 = d.roles_after();
    let read = read_settings_file(path, parse_owner_settings).unwrap();
    prop_assert_eq!(plain_settings_of(&read), expected);
    let after = fs::read_to_string(path).unwrap();
    prop_assert_eq!(comments_of(&after), d.comments_after(&before), "{}", after);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_call_sets_its_values_and_keeps_the_other_values_and_comments_of_both_files(
        file in prop::option::of(drawn_repository_file()),
        new_values in drawn_repository_values(&TEXTS_THAT_NEED_QUOTES),
        owner in drawn_owner_change(),
        // One index per assignment, and more than any call has.
        order in Just((0..64).collect::<Vec<usize>>()).prop_shuffle(),
    ) {
        // We change two drawn files by one drawn call. Then we check the owner's file,
        // the values that katai reads from the repository's file, the lines and
        // comments of that file, which a read of the values does not see, and at last
        // the changes that the call returned.

        let tmp = tempfile::tempdir().unwrap();
        // The owner's file lies in the folder `owner`. Where the owner has no file,
        // that folder is missing too.
        let owner_file = tmp.path().join("owner").join("config.yaml");
        if let Some(text) = owner.text() {
            fs::create_dir(owner_file.parent().unwrap()).unwrap();
            fs::write(&owner_file, text).unwrap();
        }
        let worktree = tmp.path().join("worktree");
        fs::create_dir(&worktree).unwrap();
        let main_worktree = MainWorktreePath::from_resolved(resolve_folder(&worktree).unwrap());
        let path = repository_settings_path(&main_worktree);
        let exists = file.is_some();
        let file = file.unwrap_or_default();
        // The drawn file of the repository has a comment on a line above each key
        // and one beside its value.
        let comment_above = |name: &str| format!("# above {name}");
        let lines: Vec<String> = file
            .iter()
            .filter_map(|s| Some([comment_above(s.0), line_of_setting(s)?]))
            .flatten()
            .collect();
        // A missing file has no `.katai` either.
        if exists {
            fs::create_dir(path.parent().unwrap()).unwrap();
            fs::write(&path, join_lines(&lines, "\n")).unwrap();
        }

        // The call sets the new texts. Some equal the text of the file, and
        // some belong to a setting that the file does not have. The assignments
        // of the two files stand in a drawn order.
        let in_order: Vec<_> = new_values
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .chain(owner.assignments())
            .collect();
        let assignments: Vec<_> = order.iter().filter_map(|i| in_order.get(*i).cloned()).collect();
        prop_assert_eq!(assignments.len(), in_order.len());
        let new = parse_setting_assignments(&assignments).unwrap();
        // The server hands on only the files that the call has a value for.
        let owner_update = (!new.role_model_updates.is_empty())
            .then_some((owner_file.as_path(), &new.role_model_updates));
        let repository_update = (!new.repository_settings.is_empty())
            .then_some((&main_worktree, &new.repository_settings));
        let changes = change_settings_files(owner_update, repository_update).unwrap();

        check_owner_file(&owner, &owner_file)?;
        prop_assert_eq!(path.exists(), exists || !new_values.is_empty());

        // The settings of the repository's file after the call are held against the
        // draw.
        let mut expected = LayeredSettings::default();
        let old_values = file.iter().filter_map(|(n, _)| Some((*n, text_in_file(&file, n)?)));
        // The new values come last, so each replaces the old one of its setting.
        for (name, text) in old_values.chain(new_values.iter().copied()) {
            expected
                .parse_and_insert(SettingScope::Repository, setting_named(name), text)
                .expect("a drawn text is a value of its setting");
        }
        let read = read_repository_settings(&main_worktree).unwrap();
        prop_assert_eq!(format!("{read:?}"), format!("{expected:?}"));

        // A call without a value for the repository makes no file where none was.
        let after = fs::read_to_string(&path).unwrap_or_default();
        // The comments and the lines of the repository's file are held against the
        // draw.
        // A line stays whole where the call does not name its setting, or
        // gives it the text that it has.
        for s in &file {
            let (name, _) = s;
            let Some(line) = line_of_setting(s) else {
                continue;
            };
            let above = comment_above(name);
            prop_assert!(after.lines().any(|l| l == above), "{} in {}", above, after);
            let beside = format!("# beside {name}");
            prop_assert!(after.lines().any(|l| l.ends_with(&beside)), "{} in {}", beside, after);
            let new_text = new_values.iter().find(|(n, _)| n == name).map(|(_, text)| *text);
            if new_text.is_none() || new_text == text_in_file(&file, name) {
                prop_assert!(after.lines().any(|l| l == line), "{} in {}", line, after);
            }
        }

        // The returned changes are held against the draw. Those of the owner's file
        // come first, and those of the repository's are in the order of
        // `ALL_SETTINGS`. The answer names each file that the call has a value
        // for.
        let repository_changes: Vec<_> = new_values
            .iter()
            .map(|(name, text)| AppliedSettingChange::Set {
                key: (*name).to_owned(),
                old_value: text_in_file(&file, name).map(str::to_owned),
                new_value: (*text).to_owned(),
            })
            .collect();
        let expected_changes: Vec<_> = [(&owner_file, owner.changes()), (&path, repository_changes)]
            .into_iter()
            .filter(|(_, changes)| !changes.is_empty())
            .map(|(file, changes)| SettingsFileChanges {
                settings_file: file.to_str().unwrap().to_owned(),
                changes,
            })
            .collect();
        prop_assert_eq!(changes, expected_changes);
    }
}

// A repository on the disk

/// A repository with one commit, and the paths of the files that
/// `load_layered_settings` reads, of which none exists at first.
struct Scratch {
    /// The temporary folder, which holds everything below.
    tmp: TempDir,
    git: Git,
    main_worktree: MainWorktreePath,
    repository_file: PathBuf,
    owner_file: PathBuf,
    plan_file: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let git = Git::find().unwrap();
        let main = tmp.path().join("main");
        make_repository(&git, &main);
        // This is the resolved path, which differs from `main` where the
        // temporary folder lies below a link, as on macOS.
        let main_worktree = main_worktree_of(&git, &main);
        let katai_folder = main_worktree.as_path().join(".katai");
        fs::create_dir(&katai_folder).unwrap();
        Self {
            repository_file: katai_folder.join("config.yaml"),
            owner_file: tmp.path().join("config.yaml"),
            plan_file: tmp.path().join("plan.md"),
            main_worktree,
            git,
            tmp,
        }
    }

    /// Returns the sources of a lookup for a session of Claude Code, with no
    /// value at the scope of the work unit and no plan.
    fn sources(&self) -> SettingSources<'_> {
        SettingSources {
            coding_agent: CodingAgent::ClaudeCode,
            owner_settings_file: &self.owner_file,
            main_worktree: &self.main_worktree,
            work_unit_settings: LayeredSettings::default(),
            plan_file: None,
        }
    }

    /// Returns the sources of a lookup for a work item with a plan.
    fn sources_with_plan(&self) -> SettingSources<'_> {
        SettingSources {
            plan_file: Some(&self.plan_file),
            ..self.sources()
        }
    }
}

/// Returns the main worktree of the folder `folder`, as git gives it.
fn main_worktree_of(git: &Git, folder: &Path) -> MainWorktreePath {
    let location = read_repository_location(git, folder).unwrap();
    location.expect("the folder is a worktree").main_worktree
}

/// Returns the text of a plan with the base branch `base`.
fn plan_with_base(base: &str) -> String {
    format!("Branch: feature\nBase: {base}\nNeeds: none\nPR title: feat: add it\n\n# Outcome\n")
}

/// Looks `s` up in `settings` and returns its value as text.
fn text_of_setting<T: TextSerializable>(
    settings: &LayeredSettings,
    s: &SettingKey<T>,
) -> Option<String> {
    settings.resolve(s).map(T::to_text)
}

/// Loads the settings from `s` and returns the base branch.
fn base_branch_from(s: SettingSources) -> Option<String> {
    text_of_setting(&load_layered_settings(s).unwrap(), &BASE_BRANCH)
}

/// Checks that a lookup from `s` finds the base branch `base`, the merge style
/// `style` and `models`, the models of the roles explore, trace, judge and
/// developer in this order, each as text.
#[track_caller]
fn assert_found(
    s: SettingSources,
    base: Option<&str>,
    style: Option<&str>,
    models: [Option<&str>; 4],
) {
    let settings = load_layered_settings(s).unwrap();
    assert_eq!(text_of_setting(&settings, &BASE_BRANCH).as_deref(), base);
    assert_eq!(text_of_setting(&settings, &MERGE_STYLE).as_deref(), style);
    let found = [EXPLORE_MODEL, TRACE_MODEL, JUDGE_MODEL, DEVELOPER_MODEL]
        .map(|key| text_of_setting(&settings, &key));
    assert_eq!(found.each_ref().map(Option::as_deref), models);
}

#[test]
fn a_lookup_finds_the_value_of_each_scope_the_models_of_the_calling_agent_and_an_edit_by_hand() {
    let scratch = Scratch::new();
    let repository_text =
        |style: &str| format!("base_branch: of-the-repository\nmerge_style: {style}\n");

    // No file gives no value.
    assert_found(scratch.sources(), None, None, [None; 4]);

    // The repository's file gives its values, and an edit of the file holds
    // at the next lookup. The first edit makes the file longer. The second
    // keeps its length, as those of the plan and of the owner's file below do.
    // A lookup that took a file for unchanged while its size is the same, or
    // that read it only up to its first length, would not find the new value.
    let of_repository = Some("of-the-repository");
    fs::write(&scratch.repository_file, repository_text("squash")).unwrap();
    assert_found(scratch.sources(), of_repository, Some("squash"), [None; 4]);
    fs::write(&scratch.repository_file, repository_text("fast-forward")).unwrap();
    let style = Some("fast-forward");
    assert_found(scratch.sources(), of_repository, style, [None; 4]);
    fs::write(&scratch.repository_file, repository_text("merge-commit")).unwrap();
    let style = Some("merge-commit");
    assert_found(scratch.sources(), of_repository, style, [None; 4]);

    // The unit's values come from no file. The caller hands them in, and they
    // win over those of the repository.
    let with_unit = || {
        let mut work_unit_settings = LayeredSettings::default();
        let unit = SettingScope::WorkUnit;
        work_unit_settings
            .parse_and_insert(unit, BASE_BRANCH.untyped_key(), "of-the-unit")
            .unwrap();
        SettingSources {
            work_unit_settings,
            ..scratch.sources()
        }
    };
    assert_found(with_unit(), Some("of-the-unit"), style, [None; 4]);

    // The plan of the work item wins over the unit and the repository, and
    // an edit of the plan holds.
    let with_unit_and_plan = || SettingSources {
        plan_file: Some(&scratch.plan_file),
        ..with_unit()
    };
    fs::write(&scratch.plan_file, plan_with_base("main")).unwrap();
    assert_found(with_unit_and_plan(), Some("main"), style, [None; 4]);
    fs::write(&scratch.plan_file, plan_with_base("next")).unwrap();
    assert_found(with_unit_and_plan(), Some("next"), style, [None; 4]);

    // The owner's file gives the models of the calling agent, and none of
    // those that it names for another agent.
    let owner_text = "\
models:
  claude-code:
    explore: {model: a}
    trace: {model: b, effort: low}
    judge: {model: c}
    developer: {model: d}
  codex:
    judge: {model: e}
";
    fs::write(&scratch.owner_file, owner_text).unwrap();
    // `b low` is how `RoleModel::to_text` writes the model `b` with the
    // effort `low`.
    let models = [Some("a"), Some("b low"), Some("c"), Some("d")];
    assert_found(with_unit_and_plan(), Some("next"), style, models);
    let of_codex = SettingSources {
        coding_agent: CodingAgent::Codex,
        ..with_unit_and_plan()
    };
    assert_found(of_codex, Some("next"), style, [None, None, Some("e"), None]);

    // An edit of one model holds at the next lookup too.
    let edited = owner_text.replace("model: c", "model: x");
    fs::write(&scratch.owner_file, edited).unwrap();
    let models = [Some("a"), Some("b low"), Some("x"), Some("d")];
    assert_found(with_unit_and_plan(), Some("next"), style, models);

    // Each source gives its values without the others. The plan needs no
    // value of the unit, and an edit of the plan and of the owner's file holds
    // without one.
    assert_found(scratch.sources_with_plan(), Some("next"), style, models);
    fs::write(&scratch.plan_file, plan_with_base("main")).unwrap();
    fs::write(&scratch.owner_file, owner_text).unwrap();
    let models = [Some("a"), Some("b low"), Some("c"), Some("d")];
    assert_found(scratch.sources_with_plan(), Some("main"), style, models);

    // A repository's file that names no base branch gives its merge style.
    fs::write(&scratch.repository_file, "merge_style: squash\n").unwrap();
    let style = Some("squash");
    assert_found(scratch.sources_with_plan(), Some("main"), style, models);
    // The merge style and the models need no plan.
    assert_found(scratch.sources(), None, style, models);
    // The owner's file alone gives the models, for a session of each agent.
    fs::remove_file(&scratch.repository_file).unwrap();
    assert_found(scratch.sources(), None, None, models);
    let of_codex = SettingSources {
        coding_agent: CodingAgent::Codex,
        ..scratch.sources()
    };
    assert_found(of_codex, None, None, [None, None, Some("e"), None]);
}

#[test]
fn a_linked_worktree_reads_the_settings_of_the_main_worktree() {
    let scratch = Scratch::new();
    let main = scratch.main_worktree.as_path();
    add_worktree(&scratch.git, main, "../linked");
    let linked = scratch.tmp.path().join("linked");
    fs::create_dir(linked.join(".katai")).unwrap();
    let own_file = linked.join(".katai").join("config.yaml");
    fs::write(own_file, "base_branch: of-the-worktree\n").unwrap();
    fs::write(&scratch.repository_file, "base_branch: of-the-main\n").unwrap();

    let main_worktree = main_worktree_of(&scratch.git, &linked);
    let found = base_branch_from(SettingSources {
        main_worktree: &main_worktree,
        ..scratch.sources()
    });
    assert_eq!(found.as_deref(), Some("of-the-main"));
}

/// Returns the file that `e` names and what is wrong in it, which is nothing
/// for a plan that is missing.
fn faults_of(e: SettingsLoadError) -> (PathBuf, Vec<ParseError>) {
    match e {
        SettingsLoadError::SettingsFile(SettingsFileError::Parse { file, error }) => {
            (file, vec![error])
        }
        SettingsLoadError::Plan(PlanReadError::InvalidHeader { file, errors }) => (file, errors),
        SettingsLoadError::Plan(PlanReadError::MissingFile { file }) => (file, Vec::new()),
        e => panic!("the file was not refused for what it holds: {e:?}"),
    }
}

/// Says which of the three files is wrong in a row.
#[derive(Clone, Copy)]
enum WrongFile {
    Repository,
    Owner,
    Plan,
}

/// A name, the file that is wrong, its bytes, or `None` where it is missing,
/// and what is wrong in it.
type WrongRow = (
    &'static str,
    WrongFile,
    Option<&'static [u8]>,
    Vec<ParseError>,
);

fn wrong_rows() -> [WrongRow; 10] {
    let repository_keys: Vec<&str> = repository_documented().iter().map(|d| d.name).collect();
    let unknown_key = |key: &str, line, known_keys: &[&str]| ParseError::UnknownKey {
        key: key.to_owned(),
        line,
        known_keys: known_keys.iter().map(|&k| k.to_owned()).collect(),
    };
    let wrong_branch = |key: &str, line, found: &str| ParseError::InvalidValue {
        key: key.to_owned(),
        line,
        found: found.to_owned(),
        expected: describe_expected_value(BASE_BRANCH.untyped_key()),
    };
    [
        (
            "a model in the repository's file",
            WrongFile::Repository,
            Some(b"base_branch: main\njudge_model: opus\n"),
            vec![unknown_key("judge_model", 2, &repository_keys)],
        ),
        (
            "a key that holds a line end",
            WrongFile::Repository,
            Some(b"\"base\\nbranch\": main\n"),
            vec![unknown_key("base\nbranch", 1, &repository_keys)],
        ),
        (
            "a list over two lines",
            WrongFile::Repository,
            Some(b"base_branch:\n  - main\n  - next\n"),
            vec![wrong_branch("base_branch", 2, "- main\n  - next")],
        ),
        (
            "a second document",
            WrongFile::Repository,
            Some(b"base_branch: main\n---\nbase_branch: next\n"),
            vec![ParseError::SeveralDocuments { line: 2 }],
        ),
        (
            "an unknown key below an invalid value",
            WrongFile::Repository,
            Some(b"base_branch: two words\nport: 1\n"),
            vec![unknown_key("port", 2, &repository_keys)],
        ),
        (
            "two invalid values in another order than `ALL_SETTINGS`",
            WrongFile::Repository,
            Some(b"merge_style: rebase\nbase_branch: two words\n"),
            vec![wrong_branch("base_branch", 2, "two words")],
        ),
        (
            "an unknown key of the owner's file",
            WrongFile::Owner,
            Some(b"server:\n  port: 1\n"),
            vec![unknown_key(
                "server.port",
                2,
                &["server.bind", "server.public_url", "server.hosts"],
            )],
        ),
        (
            "three errors in a plan",
            WrongFile::Plan,
            Some(b"Branch: feature\nBase: two words\n\n# Outcome\n"),
            vec![
                wrong_branch("Base", 2, "two words"),
                // The line is that of the heading, above which the key can go.
                ParseError::MissingKey {
                    key: "Needs".to_owned(),
                    line: 4,
                },
                ParseError::MissingKey {
                    key: "PR title".to_owned(),
                    line: 4,
                },
            ],
        ),
        (
            "a plan that is not UTF-8",
            WrongFile::Plan,
            Some(b"Branch: feature\nBase: \xff\n"),
            vec![ParseError::NotUtf8 { line: 2 }],
        ),
        ("a missing plan", WrongFile::Plan, None, Vec::new()),
    ]
}

/// Checks that the text `shown` of the error of the row `name` is one line,
/// as that of a command that refuses has to be (ADR-4), and names `file`.
fn assert_one_line_names(name: &str, shown: &str, file: &Path) {
    assert_eq!(shown.lines().count(), 1, "{name}: {shown}");
    assert!(
        shown.contains(&file.display().to_string()),
        "{name}: {shown}"
    );
}

#[test]
fn a_file_that_cannot_be_read_is_named() {
    for (name, wrong_file, bytes, expected) in wrong_rows() {
        let scratch = Scratch::new();
        fs::write(&scratch.plan_file, plan_with_base("main")).unwrap();
        let file = match wrong_file {
            WrongFile::Repository => &scratch.repository_file,
            WrongFile::Owner => &scratch.owner_file,
            WrongFile::Plan => &scratch.plan_file,
        };
        match bytes {
            Some(b) => fs::write(file, b).unwrap(),
            None => fs::remove_file(file).unwrap(),
        }

        let error = load_layered_settings(scratch.sources_with_plan()).unwrap_err();
        let shown = error.to_string();
        assert_one_line_names(name, &shown, file);
        // The error lists the keys that the file takes, so that the owner can
        // correct an unknown one.
        for e in &expected {
            if let ParseError::UnknownKey { known_keys, .. } = e {
                for k in known_keys {
                    assert!(shown.contains(k), "{name}: `{k}` in {shown}");
                }
            }
        }
        assert_eq!(faults_of(error), (file.clone(), expected), "{name}");
    }

    // A plan that the system does not read is no missing plan. A folder cannot
    // be read as a file on any system.
    let scratch = Scratch::new();
    fs::create_dir(&scratch.plan_file).unwrap();
    let error = load_layered_settings(scratch.sources_with_plan()).unwrap_err();
    let shown = error.to_string();
    assert_one_line_names("a folder as the plan", &shown, &scratch.plan_file);
    assert!(
        matches!(
            error,
            SettingsLoadError::Plan(PlanReadError::Unreadable(FileError::Io {
                doing: FileOperation::Read,
                ..
            }))
        ),
        "{shown}"
    );
}

#[test]
fn the_files_are_read_from_the_widest_scope_to_the_narrowest() {
    let scratch = Scratch::new();
    let files = [
        &scratch.owner_file,
        &scratch.repository_file,
        &scratch.plan_file,
    ];
    for file in files {
        fs::write(file, "unknown: 1\n").unwrap();
    }
    for file in files {
        let error = load_layered_settings(scratch.sources_with_plan()).unwrap_err();
        assert_eq!(&faults_of(error).0, file);
        // An empty settings file is a good one, so the next round reaches the
        // next file. The plan is the last file, and no round follows it.
        fs::write(file, "").unwrap();
    }
}
