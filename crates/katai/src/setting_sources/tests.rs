//! The tests of the sources of the settings. Two properties over drawn texts,
//! which touch no disk, show that a good settings file of a repository is read
//! and that a wrong line in it is refused. A third one changes a real file in
//! a temporary folder. The other tests are examples with a
//! repository of the real `git` and real files. They show where each value
//! comes from and how the error names a file that is wrong.

use std::fs;
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use tempfile::TempDir;

use super::*;
use crate::checkout::read_checkout;
use crate::checkout::tests::{add_worktree, make_repository};
use crate::folders::{FoldersError, resolve_folder};
use crate::programs::Git;
use crate::settings::tests::{DrawnKey, Quotes, drawn_key, find_agent_by_name, join_lines, quoted};
use crate::stage_settings::tests::{
    DOCUMENTED, drawn_repository_values, other_documented, repository_documented,
};
use crate::stage_settings::{
    ALL_SETTINGS, MERGE_STYLE, SettingDefinition, parse_setting_assignments,
};
use crate::state::tests::CASES_ON_DISK;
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

proptest! {
    #[test]
    fn a_repositorys_settings_read_as_the_file_names_them(file in drawn_repository_file()) {
        let mut expected = LayeredSettings::default();
        for (name, key) in &file {
            if let DrawnKey::Named(text, _) = key {
                expected
                    .parse_and_insert(SettingScope::Repository, setting_named(name), text)
                    .expect("a documented text is a value of its setting");
            }
        }

        let read = parse_repository_settings(&join_lines(&lines_of(&file), "\n"));
        // The values have no `==`, because their types are not known. The
        // debug text shows each value with its name and scope, and nothing for
        // a setting that is missing.
        prop_assert_eq!(format!("{read:?}"), format!("{:?}", Ok::<_, ParseError>(expected)));
    }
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
        // These are the models, which only the user gives.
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
    fn a_wrong_line_of_a_repositorys_file_is_refused(
        mut file in drawn_repository_file(),
        wrong in drawn_wrong_line(),
        at in any::<Index>(),
    ) {
        // A second line of the setting would be refused for being there twice.
        if let WrongLine::Value { name, .. } = &wrong {
            file.retain(|(n, _)| n != name);
        }
        let mut lines = lines_of(&file);
        let position = at.index(lines.len() + 1);
        let line = position + 1;
        let (wrong_line, expected) = match wrong {
            WrongLine::Value { name, spelled } => (
                line_of_key(name, &spelled),
                ParseError::WrongValue {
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn changing_repository_settings_keeps_other_values_and_comments(
        file in prop::option::of(drawn_repository_file()),
        new_values in drawn_repository_values(&TEXTS_THAT_NEED_QUOTES),
    ) {
        // We change a drawn file by a drawn call, and check what the file
        // holds after it.
        //
        // 1. We write the drawn file, with a comment on a line above each key
        //    and one beside its value. A missing file has no `.katai` either.
        // 2. We set the new texts. Some equal the text of the file, and some
        //    belong to a setting that the file does not have.
        // 3. We hold the settings, the comments, the lines and the returned
        //    changes against the draw. A line stays whole where the call does
        //    not name its setting, or gives it the text that it has.

        // 1. write the file
        let tmp = tempfile::tempdir().unwrap();
        let main_checkout = MainCheckoutPath::from_resolved(resolve_folder(tmp.path()).unwrap());
        let path = repository_settings_path(&main_checkout);
        let exists = file.is_some();
        let file = file.unwrap_or_default();
        let comment_above = |name: &str| format!("# above {name}");
        let lines: Vec<String> = file
            .iter()
            .filter_map(|s| Some([comment_above(s.0), line_of_setting(s)?]))
            .flatten()
            .collect();
        if exists {
            fs::create_dir(path.parent().unwrap()).unwrap();
            fs::write(&path, join_lines(&lines, "\n")).unwrap();
        }

        // 2. set the new texts
        let assignments: Vec<_> = new_values
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect();
        let new = parse_setting_assignments(&assignments).unwrap();
        let changes = change_repository_settings(&main_checkout, &new).unwrap();

        // 3. hold the file and the changes against the draw
        let mut expected = LayeredSettings::default();
        let old_values = file.iter().filter_map(|(n, _)| Some((*n, text_in_file(&file, n)?)));
        // The new values come last, so each replaces the old one of its setting.
        for (name, text) in old_values.chain(new_values.iter().copied()) {
            expected
                .parse_and_insert(SettingScope::Repository, setting_named(name), text)
                .expect("a drawn text is a value of its setting");
        }
        let read = read_repository_settings(&main_checkout).unwrap();
        prop_assert_eq!(format!("{read:?}"), format!("{expected:?}"));

        // A call without values makes no file where none was.
        let after = fs::read_to_string(&path).unwrap_or_default();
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

        // The draw and the returned changes are both in the order of
        // `ALL_SETTINGS`.
        let expected_changes: Vec<_> = new_values
            .iter()
            .map(|(name, text)| AppliedSettingChange {
                key: (*name).to_owned(),
                old_value: text_in_file(&file, name).map(str::to_owned),
                new_value: (*text).to_owned(),
            })
            .collect();
        prop_assert_eq!(changes, expected_changes);
    }
}

// A repository on the disk

/// A repository with one commit, and the paths of the files that
/// `load_settings` reads, of which none exists at first.
struct Scratch {
    /// The temporary folder, which holds everything below.
    tmp: TempDir,
    git: Git,
    main_checkout: MainCheckoutPath,
    repository_file: PathBuf,
    user_file: PathBuf,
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
        let main_checkout = main_checkout_of(&git, &main);
        let katai_folder = main_checkout.as_path().join(".katai");
        fs::create_dir(&katai_folder).unwrap();
        Self {
            repository_file: katai_folder.join("config.yaml"),
            user_file: tmp.path().join("config.yaml"),
            plan_file: tmp.path().join("plan.md"),
            main_checkout,
            git,
            tmp,
        }
    }

    /// Returns the sources of a lookup for a session of Claude Code, with no
    /// value at the scope of the work unit and no plan.
    fn sources(&self) -> SettingSources<'_> {
        SettingSources {
            coding_agent: find_agent_by_name("claude-code"),
            user_settings_file: &self.user_file,
            main_checkout: &self.main_checkout,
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

/// Returns the main checkout of the folder `folder`, as git gives it.
fn main_checkout_of(git: &Git, folder: &Path) -> MainCheckoutPath {
    let checkout = read_checkout(git, folder).unwrap();
    checkout.expect("the folder is a checkout").main_checkout
}

/// Returns the text of a plan with the base branch `base`.
fn plan_with_base(base: &str) -> String {
    format!("Branch: feature\nBase: {base}\nPR title: feat: add it\n\n# Outcome\n")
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
    text_of_setting(&load_settings(s).unwrap(), &BASE_BRANCH)
}

#[test]
fn each_scope_gives_its_value_from_its_file() {
    let scratch = Scratch::new();
    // The unit's values come from no file. The caller hands them in.
    let unit_values = || {
        let mut settings = LayeredSettings::default();
        let unit = SettingScope::WorkUnit;
        settings
            .parse_and_insert(unit, BASE_BRANCH.untyped_key(), "of-the-unit")
            .unwrap();
        settings
    };

    // Each place is added to those before it and wins over them: the
    // repository, the unit and the work item. The user gives no base branch.
    assert_eq!(base_branch_from(scratch.sources()), None);

    fs::write(&scratch.repository_file, "base_branch: of-the-repository\n").unwrap();
    let found = base_branch_from(scratch.sources());
    assert_eq!(found.as_deref(), Some("of-the-repository"));

    let found = base_branch_from(SettingSources {
        work_unit_settings: unit_values(),
        ..scratch.sources()
    });
    assert_eq!(found.as_deref(), Some("of-the-unit"));

    fs::write(&scratch.plan_file, plan_with_base("of-the-plan")).unwrap();
    let found = base_branch_from(SettingSources {
        work_unit_settings: unit_values(),
        ..scratch.sources_with_plan()
    });
    assert_eq!(found.as_deref(), Some("of-the-plan"));
}

#[test]
fn the_user_gives_the_models_of_the_calling_agent() {
    let scratch = Scratch::new();
    let text = "\
models:
  claude-code:
    explore: {model: a}
    trace: {model: b, effort: low}
    judge: {model: c}
    developer: {model: d}
  codex:
    judge: {model: e}
";
    fs::write(&scratch.user_file, text).unwrap();

    let rows = [
        (
            // `b low` is how `RoleModel::to_text` writes the model `b` with
            // the effort `low`.
            "claude-code",
            [Some("a"), Some("b low"), Some("c"), Some("d")],
        ),
        ("codex", [None, None, Some("e"), None]),
    ];
    for (name, expected) in rows {
        let settings = load_settings(SettingSources {
            coding_agent: find_agent_by_name(name),
            ..scratch.sources()
        })
        .unwrap();
        let found = [EXPLORE_MODEL, TRACE_MODEL, JUDGE_MODEL, DEVELOPER_MODEL]
            .map(|s| text_of_setting(&settings, &s));
        let expected = expected.map(|m| m.map(str::to_owned));
        assert_eq!(found, expected, "{name}");
    }
}

#[test]
fn a_linked_worktree_reads_the_settings_of_the_main_checkout() {
    let scratch = Scratch::new();
    let main = scratch.main_checkout.as_path();
    add_worktree(&scratch.git, main, "../linked");
    let linked = scratch.tmp.path().join("linked");
    fs::create_dir(linked.join(".katai")).unwrap();
    let own_file = linked.join(".katai").join("config.yaml");
    fs::write(own_file, "base_branch: of-the-worktree\n").unwrap();
    fs::write(&scratch.repository_file, "base_branch: of-the-main\n").unwrap();

    let main_checkout = main_checkout_of(&scratch.git, &linked);
    let found = base_branch_from(SettingSources {
        main_checkout: &main_checkout,
        ..scratch.sources()
    });
    assert_eq!(found.as_deref(), Some("of-the-main"));
}

#[test]
fn an_edit_by_hand_holds_at_the_next_lookup() {
    let scratch = Scratch::new();
    let user_text = |model| format!("models: {{claude-code: {{judge: {{model: {model}}}}}}}\n");
    // One setting of each file, so that an edit changes one of the three.
    let look_up = || {
        let settings = load_settings(scratch.sources_with_plan()).unwrap();
        [
            text_of_setting(&settings, &BASE_BRANCH),
            text_of_setting(&settings, &MERGE_STYLE),
            text_of_setting(&settings, &JUDGE_MODEL),
        ]
        .map(|v| v.expect("each file gives its setting"))
    };
    fs::write(&scratch.plan_file, plan_with_base("main")).unwrap();
    fs::write(&scratch.repository_file, "merge_style: squash\n").unwrap();
    fs::write(&scratch.user_file, user_text("small")).unwrap();
    assert_eq!(look_up(), ["main", "squash", "small"]);

    fs::write(&scratch.plan_file, plan_with_base("next")).unwrap();
    assert_eq!(look_up(), ["next", "squash", "small"]);

    fs::write(&scratch.repository_file, "merge_style: fast-forward\n").unwrap();
    assert_eq!(look_up(), ["next", "fast-forward", "small"]);

    fs::write(&scratch.user_file, user_text("large")).unwrap();
    assert_eq!(look_up(), ["next", "fast-forward", "large"]);
}

/// Returns the file that `e` names and what is wrong in it, which is nothing
/// for a plan that is missing.
fn faults_of(e: SettingsLoadError) -> (PathBuf, Vec<ParseError>) {
    match e {
        SettingsLoadError::Settings(SettingsError::Parse { file, error }) => (file, vec![error]),
        SettingsLoadError::Plan(PlanReadError::InvalidHeader { file, errors }) => (file, errors),
        SettingsLoadError::Plan(PlanReadError::MissingFile { file }) => (file, Vec::new()),
        e => panic!("the file was not refused for what it holds: {e:?}"),
    }
}

/// Says which of the three files is wrong in a row.
#[derive(Clone, Copy)]
enum WrongFile {
    Repository,
    User,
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
    let wrong_branch = |key: &str, line, found: &str| ParseError::WrongValue {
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
            "an unknown key below a wrong value",
            WrongFile::Repository,
            Some(b"base_branch: two words\nport: 1\n"),
            vec![unknown_key("port", 2, &repository_keys)],
        ),
        (
            "two wrong values in another order than `ALL_SETTINGS`",
            WrongFile::Repository,
            Some(b"merge_style: rebase\nbase_branch: two words\n"),
            vec![wrong_branch("base_branch", 2, "two words")],
        ),
        (
            "an unknown key of the user's file",
            WrongFile::User,
            Some(b"server:\n  port: 1\n"),
            vec![unknown_key(
                "server.port",
                2,
                &["server.bind", "server.public_url", "server.hosts"],
            )],
        ),
        (
            "two errors in a plan",
            WrongFile::Plan,
            Some(b"Branch: feature\nBase: two words\n\n# Outcome\n"),
            vec![
                wrong_branch("Base", 2, "two words"),
                // The line is that of the heading, above which the key can go.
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
            WrongFile::User => &scratch.user_file,
            WrongFile::Plan => &scratch.plan_file,
        };
        match bytes {
            Some(b) => fs::write(file, b).unwrap(),
            None => fs::remove_file(file).unwrap(),
        }

        let error = load_settings(scratch.sources_with_plan()).unwrap_err();
        let shown = error.to_string();
        assert_one_line_names(name, &shown, file);
        // The error lists the keys that the file takes, so that the user can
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
    let error = load_settings(scratch.sources_with_plan()).unwrap_err();
    let shown = error.to_string();
    assert_one_line_names("a folder as the plan", &shown, &scratch.plan_file);
    assert!(
        matches!(
            error,
            SettingsLoadError::Plan(PlanReadError::Unreadable(FoldersError::Unreadable { .. }))
        ),
        "{shown}"
    );
}

#[test]
fn the_files_are_read_from_the_widest_scope_to_the_narrowest() {
    let scratch = Scratch::new();
    let files = [
        &scratch.user_file,
        &scratch.repository_file,
        &scratch.plan_file,
    ];
    for file in files {
        fs::write(file, "unknown: 1\n").unwrap();
    }
    for file in files {
        let error = load_settings(scratch.sources_with_plan()).unwrap_err();
        assert_eq!(&faults_of(error).0, file);
        // An empty settings file is a good one, so the next round reaches the
        // next file. The plan is the last file, and no round follows it.
        fs::write(file, "").unwrap();
    }
}

#[test]
fn a_plan_that_the_system_does_not_read_is_no_missing_plan() {
    let scratch = Scratch::new();
    // A folder cannot be read as a file on any system.
    fs::create_dir(&scratch.plan_file).unwrap();

    let error = load_settings(scratch.sources_with_plan()).unwrap_err();
    let shown = error.to_string();
    assert!(
        shown.contains(&scratch.plan_file.display().to_string()),
        "{shown}"
    );
    assert!(
        matches!(
            error,
            SettingsLoadError::Plan(PlanReadError::Unreadable(FoldersError::Unreadable { .. }))
        ),
        "{shown}"
    );
}
