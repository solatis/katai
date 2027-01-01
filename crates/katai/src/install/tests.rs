use super::*;
use proptest::prelude::*;
use proptest::sample::select;
use std::fs;

use crate::agent_files::read_agent_folders;
use crate::event::tests::resolved_path_of;
use crate::files::{
    PathOverrides, RawPathOverrides, katai_paths, path_overrides_from_options_and_variables,
    to_slash,
};
#[cfg(unix)]
use crate::programs::Git;
#[cfg(unix)]
use crate::repository_location::tests::make_repository;

/// The agent that the property installs, and its counterpart, which may read the
/// same files.
const AGENT: CodingAgent = CodingAgent::ClaudeCode;
const OTHER_AGENT: CodingAgent = CodingAgent::Codex;

/// The bytes that the binary holds for a path.
const WANTED: &[u8] = b"wanted";
/// The bytes that an earlier install wrote.
const OLD: &[u8] = b"old";
/// Bytes that only the owner can have written.
const EDITED: &[u8] = b"edited";

/// What an install has to do at a path.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    NoChange,
    Write,
    /// The manifest no longer names the agent for the file, which is removed if no
    /// other agent reads it.
    Release,
    Conflict,
}

/// What an install finds for one path.
#[derive(Clone, Debug)]
struct PathState {
    is_wanted: bool,
    /// The bytes whose hash the manifest has, and the agents that it names.
    installed: Option<(&'static [u8], Vec<CodingAgent>)>,
    on_disk: DiskEntry,
}

/// Returns states of a path that each lead to `outcome` with the given `force`.
fn states_with_outcome(outcome: Outcome, force: bool) -> Vec<PathState> {
    let file = |bytes: &[u8]| DiskEntry::File(bytes.to_vec());
    let state = |is_wanted, installed, on_disk| PathState {
        is_wanted,
        installed,
        on_disk,
    };
    let any_agents = || [vec![AGENT], vec![OTHER_AGENT], vec![AGENT, OTHER_AGENT]];
    let with_agent = || [vec![AGENT], vec![AGENT, OTHER_AGENT]];

    // Two kinds of files are the owner's: one that is not in the manifest, also
    // where it has the wanted bytes, and one that was edited since. The first list
    // has the paths at which the agent gets a file, and the second those of files
    // that it gets no more.
    let owners_wanted = [WANTED, EDITED]
        .into_iter()
        .map(|b| state(true, None, file(b)))
        .chain(any_agents().map(|a| state(true, Some((OLD, a)), file(EDITED))));
    let owners_unwanted = with_agent().map(|a| state(false, Some((OLD, a)), file(EDITED)));

    match outcome {
        // The hash of `OLD` stands for a run that wrote the file and could not write
        // the manifest.
        Outcome::NoChange => any_agents()
            .into_iter()
            .flat_map(|a| {
                [WANTED, OLD].map(|hashed| state(true, Some((hashed, a.clone())), file(WANTED)))
            })
            // A file of the other agent alone is no concern of this install.
            .chain([state(false, Some((OLD, vec![OTHER_AGENT])), file(EDITED))])
            .collect(),
        Outcome::Write => any_agents()
            .into_iter()
            .flat_map(|a| {
                [DiskEntry::Missing, file(OLD)].map(|d| state(true, Some((OLD, a.clone())), d))
            })
            .chain([state(true, None, DiskEntry::Missing)])
            .chain(owners_wanted.filter(|_| force))
            .collect(),
        Outcome::Release => with_agent()
            .into_iter()
            .flat_map(|a| {
                [DiskEntry::Missing, file(OLD)].map(|d| state(false, Some((OLD, a.clone())), d))
            })
            .chain(owners_unwanted.into_iter().filter(|_| force))
            .collect(),
        // `Other` is a folder or a link. A write cannot replace the one and would
        // cut the other off from its target, so it is a conflict also with `force`.
        Outcome::Conflict => [state(true, None, DiskEntry::Other)]
            .into_iter()
            .chain(any_agents().map(|a| state(true, Some((OLD, a)), DiskEntry::Other)))
            .chain(with_agent().map(|a| state(false, Some((OLD, a)), DiskEntry::Other)))
            .chain(owners_wanted.chain(owners_unwanted).filter(|_| !force))
            .collect(),
    }
}

/// Draws an outcome first and then a state that leads to it, so that each
/// outcome comes up as often as the others.
fn a_path(force: bool) -> impl Strategy<Value = (Outcome, PathState)> {
    select(vec![
        Outcome::NoChange,
        Outcome::Write,
        Outcome::Release,
        Outcome::Conflict,
    ])
    .prop_flat_map(move |outcome| (Just(outcome), select(states_with_outcome(outcome, force))))
}

proptest! {
    #[test]
    fn a_file_is_changed_only_where_it_is_katais_or_the_owner_forces_it(
        (force, paths) in any::<bool>()
            .prop_flat_map(|force| (Just(force), prop::collection::vec(a_path(force), 1..5))),
    ) {
        let mut wanted = BTreeMap::new();
        let mut installed = BTreeMap::new();
        let mut on_disk = BTreeMap::new();
        let mut changes = BTreeMap::new();
        let mut conflicts = Vec::new();
        for (i, (outcome, state)) in paths.into_iter().enumerate() {
            let path = format!("/home/skills/{i}");
            if state.is_wanted {
                wanted.insert(path.clone(), WANTED.to_vec());
            }
            if let Some((bytes, agents)) = state.installed {
                let f = InstalledFile {
                    sha256: Sha256Hex::of(bytes),
                    agents: agents.into_iter().collect(),
                };
                installed.insert(path.clone(), f);
            }
            on_disk.insert(path.clone(), state.on_disk);
            match outcome {
                Outcome::NoChange => {}
                Outcome::Write => {
                    changes.insert(path, FileChange::Write(WANTED.to_vec()));
                }
                Outcome::Release => {
                    changes.insert(path, FileChange::Release);
                }
                Outcome::Conflict => conflicts.push(path),
            }
        }

        let decided = decide_file_changes(AGENT, wanted, &installed, &on_disk, force);

        // One path in conflict stops the whole agent, and only such paths are
        // named.
        let expected = if conflicts.is_empty() { Ok(changes) } else { Err(conflicts) };
        prop_assert_eq!(decided, expected);
    }
}

#[test]
fn an_install_ends_with_the_command_that_the_server_needs() {
    // Every build has the version 0.0.0 until releases, so a real server never has
    // a lower version than an install.
    let rows = [
        ("a lower version", "1.9.3", true),
        ("a pre-release of the own version", "1.10.0-rc.1", true),
        ("a higher version", "1.11.0", false),
    ];
    for (name, running, is_hinted) in rows {
        let hint = format_serve_hint(Some(running), "1.10.0");
        assert_eq!(hint.is_some(), is_hinted, "{name}: {hint:?}");
    }
}

const BOTH_AGENTS: [CodingAgent; 2] = [CodingAgent::ClaudeCode, CodingAgent::Codex];

/// Returns what the option `--home` gives with the folder `home`.
fn overrides_with_home(home: &Path) -> PathOverrides {
    path_overrides_from_options_and_variables(RawPathOverrides {
        home: Some(home.to_path_buf()),
        owner_settings_file: None,
    })
    .unwrap()
}

/// Prepares an install or an uninstall of `agents` below `home`, as the command
/// does with `--home` in the repository with the git folder `common_git_folder`.
fn prepare(
    home: &Path,
    common_git_folder: Option<&ResolvedPath>,
    agents: &[CodingAgent],
    operation: InstallOperation,
    force: bool,
) -> Result<PreparedInstall, InstallError> {
    let o = overrides_with_home(home);
    // The `None` stands for the account's own folders, which nothing reads where a
    // home is given.
    let folders = agents
        .iter()
        .map(|&a| (a, read_agent_folders(a, &o, None).unwrap()))
        .collect();
    let paths = katai_paths(&o, None).unwrap();
    prepare_install(&paths, &folders, common_git_folder, operation, force)
}

/// Runs an install or an uninstall in which the owner says yes to every setting.
fn run(
    home: &Path,
    agents: &[CodingAgent],
    operation: InstallOperation,
    force: bool,
) -> InstallReport {
    let prepared = prepare(home, None, agents, operation, force).unwrap();
    prepared.apply(Consent::Given)
}

/// Installs katai into both agents. A conflict is no failure and stands in the
/// report, for the caller to check.
#[track_caller]
fn install(home: &Path, force: bool) -> InstallReport {
    let r = run(home, &BOTH_AGENTS, InstallOperation::Install, force);
    assert!(r.result.is_ok(), "{r:?}");
    r
}

/// Installs katai into the agent `a` alone and asserts that nothing was in its
/// way. Only the cases with a link, which are left out on Windows, need it.
#[cfg(unix)]
#[track_caller]
fn install_one(home: &Path, a: CodingAgent) {
    let r = run(home, &[a], InstallOperation::Install, false);
    assert!(r.result.is_ok() && r.conflicts.is_empty(), "{r:?}");
}

#[track_caller]
fn uninstall(home: &Path, agents: &[CodingAgent]) -> InstallReport {
    let r = run(home, agents, InstallOperation::Uninstall, false);
    assert!(r.result.is_ok(), "{r:?}");
    r
}

/// Returns each file, folder and link below `folder` with the bytes of a file.
/// Two kinds are left out, because they stay after an uninstall: katai's own
/// folder `data`, whose manifest changes with each run, and the lock files beside
/// the settings files.
fn read_tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut tree = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let entry_type = entry.file_type().unwrap();
        let is_lock_file = entry.path().extension().is_some_and(|e| e == "lock");
        if entry.file_name() == "data" || is_lock_file {
            continue;
        }
        let mut bytes = Vec::new();
        if entry_type.is_file() {
            bytes = fs::read(entry.path()).unwrap();
        } else if entry_type.is_dir() {
            tree.extend(read_tree(&entry.path()));
        }
        tree.insert(entry.path(), bytes);
    }
    tree
}

/// Asserts that a run changed the files `changes` and found the files
/// `conflicts` in conflict, and no others. `conflicts` has at most one file of
/// each agent.
#[track_caller]
fn assert_report(
    r: &InstallReport,
    changes: &[(CodingAgent, &Path, FileOutcome)],
    conflicts: &[(CodingAgent, &Path)],
) {
    let got: Vec<_> = r
        .file_changes
        .iter()
        .map(|c| (c.agent, c.path.clone(), &c.outcome))
        .collect();
    let expected: Vec<_> = changes
        .iter()
        .map(|(a, path, outcome)| (*a, to_slash(path).unwrap(), outcome))
        .collect();
    assert_eq!(got, expected);
    let expected: BTreeMap<_, _> = conflicts
        .iter()
        .map(|(a, path)| (*a, vec![to_slash(path).unwrap()]))
        .collect();
    assert_eq!(r.conflicts, expected);
}

/// Runs `operation` on both agents with the owner's answer `consent`, and returns
/// the number of settings that it asked about.
#[track_caller]
fn run_with_consent(home: &Path, operation: InstallOperation, consent: Consent) -> usize {
    let prepared = prepare(home, None, &BOTH_AGENTS, operation, false).unwrap();
    let asked = prepared.consent_lines().len();
    let r = prepared.apply(consent);
    assert!(r.result.is_ok() && r.conflicts.is_empty(), "{r:?}");
    asked
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "each run starts from the settings that the last one left"
)]
fn settings_follow_the_owners_answer_and_an_uninstall_takes_back_only_katais() {
    // One home goes through a sequence of installs and uninstalls. A run needs what
    // the last one recorded, so the parts stand in the order of an owner's use:
    // installs with each answer, uninstalls with each answer, and an install in a
    // repository.
    use InstallOperation::{Install, Uninstall};

    let tmp = tempfile::tempdir().unwrap();
    let home = dunce::canonicalize(tmp.path()).unwrap();
    let data_folder = to_slash(&home.join("data")).unwrap();
    let claude_settings = home.join(".claude").join("settings.json");
    let codex_settings = home.join(".codex").join("config.toml");
    fs::create_dir(claude_settings.parent().unwrap()).unwrap();
    fs::create_dir(codex_settings.parent().unwrap()).unwrap();
    // The owner keeps the settings of one agent among their dotfiles. Their rule is
    // not that of katai, because it differs in its case.
    let owners_claude = "{\n  \"permissions\": {\n    \"allow\": [\"Bash(KATAI:*)\"]\n  }\n}\n";
    fs::write(&claude_settings, owners_claude).unwrap();
    #[cfg(unix)]
    {
        let dotfile = home.join("dotfile.json");
        fs::rename(&claude_settings, &dotfile).unwrap();
        std::os::unix::fs::symlink(&dotfile, &claude_settings).unwrap();
    }
    // The data folder is a root already, in another case.
    let owners_codex = format!(
        "# mine\nmodel = \"x\"\n\n[features]\nmulti_agent_v2 = false # slow\n\n[sandbox_workspace_write]\nwritable_roots = [\"{}\"]\n",
        data_folder.to_uppercase()
    );
    fs::write(&codex_settings, &owners_codex).unwrap();
    let read_settings = || {
        (
            fs::read_to_string(&claude_settings).unwrap(),
            fs::read_to_string(&codex_settings).unwrap(),
        )
    };

    // Without a yes an install writes only the approval of katai's commands, about
    // which it does not ask. It asks about the data folder and the folder of the standards
    // for Claude Code, and about the network and the feature `multi_agent_v2` for Codex.
    let missing = 4;
    let approval = ", \"Bash(katai:*)\"";
    let approved_claude = owners_claude.replace(']', &format!("{approval}]"));
    for consent in [Consent::Refused, Consent::NotAsked] {
        assert_eq!(run_with_consent(&home, Install, consent), missing);
        assert_eq!(
            read_settings(),
            (approved_claude.clone(), owners_codex.clone())
        );
    }

    // While the question waits, the owner adds a key of their own.
    let prepared = prepare(&home, None, &BOTH_AGENTS, Install, false).unwrap();
    let owners_codex = owners_codex.replace("model = \"x\"\n", "model = \"x\"\neffort = \"y\"\n");
    fs::write(&codex_settings, &owners_codex).unwrap();
    let r = prepared.apply(Consent::Given);
    assert!(r.result.is_ok(), "{r:?}");
    assert_eq!(r.setting_changes.len(), missing);
    let (claude, codex) = read_settings();
    let claude: serde_json::Value = serde_json::from_str(&claude).unwrap();
    let standards = to_slash(&home.join(".claude/skills/katai-standards")).unwrap();
    assert!(Path::new(&standards).join("code.md").is_file());
    let expected = serde_json::json!({
        "permissions": {
            "allow": ["Bash(KATAI:*)", "Bash(katai:*)"],
            "additionalDirectories": [data_folder, standards],
        }
    });
    assert_eq!(claude, expected);
    let expected = owners_codex.replace("multi_agent_v2 = false", "multi_agent_v2 = true")
        + "network_access = true\n";
    assert_eq!(codex, expected);
    if cfg!(unix) {
        assert!(claude_settings.is_symlink());
    }
    let written = read_settings();
    assert_eq!(run_with_consent(&home, Install, Consent::Given), 0);
    assert_eq!(read_settings(), written);

    // An uninstall that nobody was asked about takes back only the approval, and the
    // next one asks about the other settings.
    let owners_settings = (owners_claude.to_owned(), owners_codex.clone());
    let without_approval = (written.0.replace(approval, ""), written.1.clone());
    assert_eq!(
        run_with_consent(&home, Uninstall, Consent::NotAsked),
        missing
    );
    assert_eq!(read_settings(), without_approval);
    assert_eq!(run_with_consent(&home, Uninstall, Consent::Given), missing);
    assert_eq!(read_settings(), owners_settings);

    // What the owner changed after the install is theirs. They remove one entry, turn
    // one switch off and remove the key of the other.
    run_with_consent(&home, Install, Consent::Given);
    fs::write(&claude_settings, &approved_claude).unwrap();
    let changed_codex = written
        .1
        .replace("multi_agent_v2 = true # slow\n", "")
        .replace("network_access = true", "network_access = false");
    fs::write(&codex_settings, &changed_codex).unwrap();
    assert_eq!(run_with_consent(&home, Uninstall, Consent::Given), 0);
    assert_eq!(read_settings(), (owners_claude.to_owned(), changed_codex));

    // After a no the settings but the approval are the owner's, and no later uninstall
    // asks.
    fs::write(&codex_settings, &owners_codex).unwrap();
    run_with_consent(&home, Install, Consent::Given);
    assert_eq!(
        run_with_consent(&home, Uninstall, Consent::Refused),
        missing
    );
    assert_eq!(read_settings(), without_approval);
    // It does not read the file either, so a damaged one does not stop it.
    fs::write(&codex_settings, "[features\n").unwrap();
    assert_eq!(run_with_consent(&home, Uninstall, Consent::Given), 0);
    assert_eq!(
        fs::read_to_string(&claude_settings).unwrap(),
        without_approval.0
    );
    fs::write(&codex_settings, &written.1).unwrap();

    // An install in a repository asks about its git folder too. The first install
    // here puts the files back and has nothing to ask, because the settings from
    // before the no are in place as the owner's. Where a file of the agent is in
    // conflict, its settings stay as they are.
    let git_folder = resolved_path_of(&to_slash(&home.join("feed").join(".git")).unwrap());
    let prepare_in_repository =
        || prepare(&home, Some(&git_folder), &BOTH_AGENTS, Install, false).unwrap();
    assert_eq!(run_with_consent(&home, Install, Consent::Given), 0);
    let codex_attacker = home.join(".codex/agents/katai-attacker.toml");
    let attacker_text = fs::read(&codex_attacker).unwrap();
    fs::write(&codex_attacker, "edited").unwrap();
    let r = prepare_in_repository().apply(Consent::Given);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(read_settings().1, written.1);
    fs::write(&codex_attacker, attacker_text).unwrap();
    let prepared = prepare_in_repository();
    let lines = prepared.consent_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(git_folder.as_str()), "{lines:?}");
    prepared.apply(Consent::Given);
    let with_git_folder = read_settings();
    assert!(with_git_folder.1.contains(git_folder.as_str()));
    // A run outside the repository keeps the setting, and an uninstall there lists it
    // alone.
    assert_eq!(run_with_consent(&home, Install, Consent::Given), 0);
    assert_eq!(read_settings(), with_git_folder);
    assert_eq!(run_with_consent(&home, Uninstall, Consent::Given), 1);
    assert_eq!(read_settings().1, written.1);

    // The owner's comment beside a setting that katai wrote outlives the uninstall.
    // So does the list, the switch or the section that the comment belongs to. In
    // each row the install records its settings, and the owner then writes the file
    // anew with one of them and a comment beside it.
    let section = "[sandbox_workspace_write]\n";
    for (place, changed, expected) in [
        (
            "between two entries",
            format!(
                "{section}writable_roots = [\n  \"/a\", # a\n  \"{data_folder}\", # katai\n  \"/b\", # b\n]\n"
            ),
            format!("{section}writable_roots = [\n  \"/a\", # a\n   # katai\n  \"/b\", # b\n]\n"),
        ),
        (
            "in a list that is then empty",
            format!("{section}writable_roots = [\n  # katai\n  \"{data_folder}\"\n]\n"),
            format!("{section}writable_roots = [\n  # katai\n  \n]\n"),
        ),
        (
            "above a switch",
            format!("{section}# for katai\nnetwork_access = true\n"),
            format!("{section}# for katai\nnetwork_access = false\n"),
        ),
        (
            "above a section that is then empty",
            format!("# for katai\n{section}network_access = true\n"),
            format!("# for katai\n{section}"),
        ),
    ] {
        fs::write(&codex_settings, "").unwrap();
        run_with_consent(&home, Install, Consent::Given);
        fs::write(&codex_settings, changed).unwrap();
        run_with_consent(&home, Uninstall, Consent::Given);
        assert_eq!(read_settings().1, expected, "{place}");
    }

    // The keys of one section stand apart, the feature is a table that does not say
    // whether it is on, and the last line has no line feed. The feature is on by
    // default, so Codex misses only its folder and the network. The edit moves the
    // keys of the section together and ends the last line (ADR-12), and every key and
    // comment stays.
    let first_key = "sandbox_workspace_write.exclude_slash_tmp = true # a\n";
    let model = "model = \"x\" # b\n";
    let roots = "sandbox_workspace_write.writable_roots = [\"/a\"] # c\n";
    let feature = "\n[features.multi_agent_v2] # d\nmax = 3";
    fs::write(&codex_settings, [first_key, model, roots, feature].concat()).unwrap();
    let codex_alone = prepare(&home, None, &[CodingAgent::Codex], Install, false).unwrap();
    assert_eq!(codex_alone.consent_lines().len(), 2);
    codex_alone.apply(Consent::Given);
    let root_added = roots.replace("\"/a\"", &format!("\"/a\", \"{data_folder}\""));
    let network_on = "sandbox_workspace_write.network_access = true\n";
    assert_eq!(
        read_settings().1,
        [first_key, &root_added, network_on, model, feature, "\n"].concat()
    );
    run_with_consent(&home, Uninstall, Consent::Given);
    assert_eq!(
        read_settings().1,
        [first_key, roots, model, feature, "\n"].concat()
    );

    // A file that only katai filled goes with its settings. A link stays, and its
    // file is empty. Without a setting in either file, the install asks about the data
    // folder for each agent, about the folder of the standards for Claude Code and about
    // the network for Codex. The feature is on by default, so it is not missing.
    fs::write(&claude_settings, "").unwrap();
    fs::remove_file(&codex_settings).unwrap();
    assert_eq!(run_with_consent(&home, Install, Consent::Given), 4);
    assert!(codex_settings.is_file());
    run_with_consent(&home, Uninstall, Consent::Given);
    assert!(!codex_settings.exists());
    assert_eq!(claude_settings.exists(), cfg!(unix));
    if cfg!(unix) {
        assert!(claude_settings.is_symlink());
        assert_eq!(fs::read_to_string(&claude_settings).unwrap(), "");
    }

    // A settings file that does not read stops the run before it changes a file.
    run_with_consent(&home, Install, Consent::Given);
    let attacker = home
        .join(".claude")
        .join("agents")
        .join("katai-attacker.md");
    fs::remove_file(&attacker).unwrap();
    fs::write(&codex_settings, "[features\n").unwrap();
    let refused = prepare(&home, None, &BOTH_AGENTS, Install, false);
    assert!(
        matches!(&refused, Err(InstallError::InvalidAgentSettings { path, .. }) if *path == codex_settings),
        "{refused:?}"
    );
    assert!(!attacker.exists());
}

#[test]
fn an_uninstall_takes_the_settings_back_from_each_folder_that_the_agent_had() {
    // The owner names another folder for the agent before each install, as with
    // `CLAUDE_CONFIG_DIR`, and names none before the uninstall. Before the uninstall
    // something can also have happened to the first folder.
    use InstallOperation::{Install, Uninstall};

    type ChangeFolder = fn(&Path);
    let rows: [(&str, ChangeFolder, usize); 2] = [
        ("the first folder is still there", |_| {}, 4),
        // An uninstall must not make the folder again for its lock file.
        (
            "the owner deleted the first folder",
            |f| fs::remove_dir_all(f).unwrap(),
            2,
        ),
    ];
    #[cfg(unix)]
    let rows = {
        // Both paths then lead to one file, and its setting is listed once.
        let link: ChangeFolder = |f| {
            fs::remove_dir_all(f).unwrap();
            std::os::unix::fs::symlink(f.with_file_name("second"), f).unwrap();
        };
        let [there, deleted] = rows;
        [
            there,
            deleted,
            ("the first folder is a link to the second", link, 2),
        ]
    };
    for (name, change_first_folder, expected) in rows {
        let tmp = tempfile::tempdir().unwrap();
        let home = dunce::canonicalize(tmp.path()).unwrap();
        let paths = katai_paths(&overrides_with_home(&home), None).unwrap();
        let prepare_with_folder = |folder: &Path, operation| {
            let f = AgentFolders {
                home_folder: home.clone(),
                config_folder: folder.to_path_buf(),
            };
            let folders = BTreeMap::from([(CodingAgent::ClaudeCode, f)]);
            prepare_install(&paths, &folders, None, operation, false).unwrap()
        };
        let first = home.join("first");
        let second = home.join("second");
        for folder in [&first, &second] {
            let r = prepare_with_folder(folder, Install).apply(Consent::Given);
            assert!(r.result.is_ok(), "{name}: {r:?}");
            assert!(folder.join("settings.json").is_file(), "{name}");
        }
        change_first_folder(&first);
        let first_was_there = first.exists();

        let prepared = prepare_with_folder(&home.join(".claude"), Uninstall);
        // Of the three settings of Claude Code, the data folder and the folder of the
        // standards have a line.
        assert_eq!(prepared.consent_lines().len(), expected, "{name}");
        let r = prepared.apply(Consent::Given);
        assert!(r.result.is_ok(), "{name}: {r:?}");
        assert!(!first.join("settings.json").exists(), "{name}");
        assert!(!second.join("settings.json").exists(), "{name}");
        assert_eq!(first.exists(), first_was_there, "{name}");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "each run starts from the files that the last one left"
)]
fn installs_keep_the_owners_files_and_an_uninstall_leaves_the_folders_as_they_were() {
    // One home goes through a sequence of installs, and each run starts from the
    // files that the last one left. It goes from a first install over changed files
    // and obstacles to the uninstalls, and on Linux and macOS on to folders that
    // cannot be written and to links.

    let tmp = tempfile::tempdir().unwrap();
    // The manifest and the report name resolved paths, and a link leads to the
    // temporary folder on macOS.
    let home = dunce::canonicalize(tmp.path()).unwrap();
    let claude_skills = home.join(".claude").join("skills");
    let codex_skills = home.join(".agents").join("skills");
    let owners_file = claude_skills.join("mine").join("SKILL.md");
    fs::create_dir_all(owners_file.parent().unwrap()).unwrap();
    fs::write(&owners_file, "mine").unwrap();
    // The lock file of its settings keeps the folder of Codex after an uninstall.
    fs::create_dir(home.join(".codex")).unwrap();
    let before = read_tree(&home);

    // The first install writes the skills into both agents, and the settings that
    // only Codex reads into Codex alone.
    let first = install(&home, false);
    assert!(first.conflicts.is_empty(), "{first:?}");
    let settings_file = Path::new("katai-start").join("agents").join("openai.yaml");
    assert!(codex_skills.join(&settings_file).is_file());
    assert!(!claude_skills.join(&settings_file).exists());
    // A subagent goes into the agent's own folder, in the format of the agent.
    let claude_attacker = home.join(".claude/agents/katai-attacker.md");
    assert!(claude_attacker.is_file());
    assert!(home.join(".codex/agents/katai-attacker.toml").is_file());
    let claude_start = claude_skills.join("katai-start").join("SKILL.md");
    let codex_start = codex_skills.join("katai-start").join("SKILL.md");
    let start_text = fs::read(&claude_start).unwrap();
    assert_eq!(start_text, fs::read(&codex_start).unwrap());
    let installed = read_tree(&home);

    assert_report(&install(&home, false), &[], &[]);

    // The owner edits a skill of one agent and removes one of the other. The
    // first agent stays as it is, and the other gets its file back.
    fs::write(&claude_start, "edited").unwrap();
    fs::remove_file(&codex_start).unwrap();
    assert_report(
        &install(&home, false),
        &[(CodingAgent::Codex, &codex_start, FileOutcome::Written)],
        &[(CodingAgent::ClaudeCode, &claude_start)],
    );
    assert_eq!(fs::read(&claude_start).unwrap(), b"edited");
    assert_report(
        &install(&home, true),
        &[(CodingAgent::ClaudeCode, &claude_start, FileOutcome::Written)],
        &[],
    );
    assert_eq!(read_tree(&home), installed);

    // An earlier katai wrote a skill that this one does not have.
    let old_skill = claude_skills.join("katai-old").join("SKILL.md");
    fs::create_dir(old_skill.parent().unwrap()).unwrap();
    fs::write(&old_skill, "old").unwrap();
    let manifest_path = install_manifest_path(&home.join("data"));
    let mut manifest: InstallManifest =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest.add_file(
        &to_slash(&old_skill).unwrap(),
        &Sha256Hex::of(b"old"),
        CodingAgent::ClaudeCode,
    );
    fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert_report(
        &install(&home, false),
        &[(CodingAgent::ClaudeCode, &old_skill, FileOutcome::Removed)],
        &[],
    );
    assert_eq!(read_tree(&home), installed);

    // The settings of `katai-setup` and of `katai-start` have the same bytes. An
    // install that failed at the second recorded only the first, and the warning
    // must not take the one hash for both.
    let paths = katai_paths(&overrides_with_home(&home), None).unwrap();
    assert_eq!(
        find_outdated_files_warning(&paths, CodingAgent::Codex),
        None
    );
    let complete = fs::read(&manifest_path).unwrap();
    let mut manifest: InstallManifest = serde_json::from_slice(&complete).unwrap();
    let codex_settings = to_slash(&codex_skills.join(&settings_file)).unwrap();
    assert!(manifest.files.remove(&codex_settings).is_some());
    fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(find_outdated_files_warning(&paths, CodingAgent::Codex).is_some());
    fs::write(&manifest_path, complete).unwrap();

    // A folder at the path of a file is a conflict also with force, because it can
    // hold files of the owner.
    fs::remove_file(&claude_start).unwrap();
    fs::create_dir(&claude_start).unwrap();
    assert_report(
        &install(&home, true),
        &[],
        &[(CodingAgent::ClaudeCode, &claude_start)],
    );
    fs::remove_dir(&claude_start).unwrap();
    // A file in the place of the skill's folder is a conflict too. On Windows the
    // system does not tell it from a missing file, so the case is left out there.
    if cfg!(unix) {
        fs::remove_dir(claude_start.parent().unwrap()).unwrap();
        fs::write(claude_start.parent().unwrap(), "mine").unwrap();
        assert_report(
            &install(&home, true),
            &[],
            &[(CodingAgent::ClaudeCode, &claude_start)],
        );
        fs::remove_file(claude_start.parent().unwrap()).unwrap();
    }
    assert_report(
        &install(&home, false),
        &[(CodingAgent::ClaudeCode, &claude_start, FileOutcome::Written)],
        &[],
    );

    // Another spelling of the same home leads to the same files.
    assert_report(&install(&home.join("data").join(".."), false), &[], &[]);
    assert_eq!(read_tree(&home), installed);

    // Each agent is uninstalled on its own.
    let of_claude = uninstall(&home, &[CodingAgent::ClaudeCode]);
    assert!(of_claude.conflicts.is_empty(), "{of_claude:?}");
    assert!(!claude_start.exists());
    assert_eq!(fs::read(&codex_start).unwrap(), start_text);
    uninstall(&home, &[CodingAgent::Codex]);
    assert_eq!(read_tree(&home), before);

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        // The install fails in the middle of an agent, at a folder that it cannot
        // write into. It recorded what it wrote before, so the next install finds
        // no conflict.
        let locked = claude_start.parent().unwrap();
        fs::create_dir(locked).unwrap();
        fs::set_permissions(locked, fs::Permissions::from_mode(0o555)).unwrap();
        let failed = run(&home, &BOTH_AGENTS, InstallOperation::Install, false);
        assert!(
            matches!(&failed.result, Err(InstallError::File(FileError::Io { path, .. })) if *path == claude_start),
            "{failed:?}"
        );
        // The report still names what was written. The files are written in the
        // order of their paths, so a subagent came first.
        assert_eq!(
            failed.file_changes[0].path,
            to_slash(&claude_attacker).unwrap()
        );
        fs::set_permissions(locked, fs::Permissions::from_mode(0o755)).unwrap();
        let repeated = install(&home, false);
        assert!(repeated.conflicts.is_empty(), "{repeated:?}");
        assert_eq!(read_tree(&home), installed);

        // A file that could not be removed is still katai's for the next uninstall.
        fs::set_permissions(locked, fs::Permissions::from_mode(0o555)).unwrap();
        let failed = run(&home, &BOTH_AGENTS, InstallOperation::Uninstall, false);
        assert!(
            matches!(&failed.result, Err(InstallError::File(FileError::Io { path, .. })) if *path == claude_start),
            "{failed:?}"
        );
        fs::set_permissions(locked, fs::Permissions::from_mode(0o755)).unwrap();
        uninstall(&home, &BOTH_AGENTS);
        assert_eq!(read_tree(&home), before);

        // The owner links the skills folder of Codex to that of Claude Code, so
        // both agents read the same files. The second agent finds them written and
        // is recorded for them, and they stay until the last of the two is
        // uninstalled.
        fs::create_dir(codex_skills.parent().unwrap()).unwrap();
        symlink(&claude_skills, &codex_skills).unwrap();
        let linked = read_tree(&home);
        install_one(&home, CodingAgent::ClaudeCode);
        install_one(&home, CodingAgent::Codex);
        uninstall(&home, &[CodingAgent::ClaudeCode]);
        assert_eq!(fs::read(&codex_start).unwrap(), start_text);
        uninstall(&home, &[CodingAgent::Codex]);
        assert_eq!(read_tree(&home), linked);
        // One uninstall of both removes them too.
        install(&home, false);
        uninstall(&home, &BOTH_AGENTS);
        assert_eq!(read_tree(&home), linked);

        // The owner makes the link only after the install, in place of a folder
        // that had files of katai. An install of Codex then keeps the files that
        // both agents read.
        fs::remove_file(&codex_skills).unwrap();
        install(&home, false);
        fs::remove_dir_all(&codex_skills).unwrap();
        symlink(&claude_skills, &codex_skills).unwrap();
        install_one(&home, CodingAgent::Codex);
        assert_eq!(fs::read(&claude_start).unwrap(), start_text);
        uninstall(&home, &[CodingAgent::ClaudeCode]);
        assert_eq!(fs::read(&codex_start).unwrap(), start_text);
        uninstall(&home, &[CodingAgent::Codex]);
        assert_eq!(read_tree(&home), linked);

        // The owner moves a folder that has files of katai and links it from its
        // old place. The files are still katai's.
        fs::remove_file(&codex_skills).unwrap();
        install(&home, false);
        let moved_claude = home.join("moved-claude");
        fs::rename(home.join(".claude"), &moved_claude).unwrap();
        symlink(&moved_claude, home.join(".claude")).unwrap();
        assert_report(&install(&home, false), &[], &[]);
        assert_eq!(fs::read(&claude_start).unwrap(), start_text);
        fs::remove_file(home.join(".claude")).unwrap();
        fs::rename(&moved_claude, home.join(".claude")).unwrap();

        // A link at the path of a file is a conflict also with force, because a
        // write would replace it and leave its target.
        fs::remove_file(&claude_start).unwrap();
        symlink(&owners_file, &claude_start).unwrap();
        assert_report(
            &install(&home, true),
            &[],
            &[(CodingAgent::ClaudeCode, &claude_start)],
        );
        fs::remove_file(&claude_start).unwrap();
        install(&home, false);

        // The owner links the folder of one skill of Codex to that of Claude Code,
        // and not the whole skills folder. The two agents then share only the files
        // of this skill.
        let codex_start_folder = codex_start.parent().unwrap();
        fs::remove_dir_all(codex_start_folder).unwrap();
        symlink(claude_start.parent().unwrap(), codex_start_folder).unwrap();
        install(&home, false);
        uninstall(&home, &[CodingAgent::ClaudeCode]);
        assert_eq!(fs::read(&codex_start).unwrap(), start_text);
    }
}

#[cfg(unix)]
#[test]
fn a_git_folder_that_cannot_be_written_gives_a_warning_in_codex_alone() {
    // katai opens `HEAD` for writing to find out whether a session can commit. A `HEAD`
    // without write permission stands for the sandbox of Codex here, because both
    // refuse this open.
    use std::os::unix::fs::PermissionsExt as _;

    let tmp = tempfile::tempdir().unwrap();
    let git = Git::find().unwrap();
    let repository = |name: &str, mode: u32| {
        let folder = tmp.path().join(name);
        make_repository(&git, &folder);
        let head = folder.join(".git").join("HEAD");
        // The account that runs the tests must not be root, for which the permission
        // does not count.
        fs::set_permissions(head, fs::Permissions::from_mode(mode)).unwrap();
        folder
    };
    let writable = repository("writable", 0o644);
    let read_only = repository("read-only", 0o444);

    let warning = find_git_folder_warning(CodingAgent::Codex, &read_only).unwrap();
    assert!(warning.contains("`katai install codex`"), "{warning}");
    assert_eq!(warning.lines().count(), 1, "{warning}");
    let rows = [
        (CodingAgent::ClaudeCode, read_only.as_path()),
        (CodingAgent::Codex, writable.as_path()),
        // The temporary folder lies in no repository.
        (CodingAgent::Codex, tmp.path()),
    ];
    for (a, folder) in rows {
        assert_eq!(find_git_folder_warning(a, folder), None, "{a:?} {folder:?}");
    }
}
