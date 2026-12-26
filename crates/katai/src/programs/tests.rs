//! The tests of the programs. The runs start the real `git` of the machine,
//! and one starts the shell of the system.

use super::*;
use proptest::prelude::*;
use std::fs;

/// A limit that no run of these tests reaches unless it hangs.
const AMPLE_TIMEOUT: Duration = Duration::from_mins(1);
/// The limit of the late runs, which each sleep for 10 seconds.
const SHORT_TIMEOUT: Duration = Duration::from_secs(1);
/// A late run that took less than this did not wait for its sleep. The
/// seconds after `SHORT_TIMEOUT` leave room for a slow machine.
const BEFORE_THE_SLEEP_ENDS: Duration = Duration::from_secs(8);

/// How many entries a drawn search path has at most. It is small, so that a
/// case that makes a folder for an entry stays fast.
const MAX_ENTRIES: usize = 5;
/// How many folders a drawn search has at most. It is small, so that a case
/// that makes the folders on the disk stays fast.
const MAX_FOLDERS: usize = 5;
/// How many cases the property on the disk runs, fewer than the default of
/// 256, because each case makes folders on the disk.
const CASES_ON_DISK: u32 = 32;
/// The name of the program that the drawn folders hold. Nothing starts it.
const PROGRAM: &str = "drawn-program";
/// What an absolute path starts with on this system.
const ROOT: &str = if cfg!(windows) { r"C:\" } else { "/" };

/// What a drawn folder holds under the name of the program.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FolderState {
    Empty,
    Program,
    FolderOfItsName,
    #[cfg(unix)]
    FileNotExecutable,
}

const FOLDER_STATES: &[FolderState] = &[
    FolderState::Empty,
    FolderState::Program,
    FolderState::FolderOfItsName,
    #[cfg(unix)]
    FolderState::FileNotExecutable,
];

/// Draws what each folder of a search holds, in the order of the search.
fn drawn_folder_states() -> impl Strategy<Value = Vec<FolderState>> {
    prop::collection::vec(prop::sample::select(FOLDER_STATES), 0..=MAX_FOLDERS)
}

/// Writes a file at `p` whose Unix permissions are `mode`. Windows has no
/// such permissions.
fn write_file(p: &Path, mode: u32) {
    fs::write(p, b"").unwrap();
    #[cfg(unix)]
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
    #[cfg(not(unix))]
    let _ = mode;
}

/// Returns the path that the file of the program has in `folder`.
fn program_file(folder: &Path) -> PathBuf {
    folder.join(format!("{PROGRAM}{EXE_SUFFIX}"))
}

/// Makes the folder `folder` and puts into it what `s` says.
fn make_folder(folder: &Path, s: FolderState) {
    fs::create_dir(folder).unwrap();
    let program = program_file(folder);
    match s {
        FolderState::Empty => {}
        FolderState::Program => write_file(&program, 0o755),
        FolderState::FolderOfItsName => fs::create_dir(&program).unwrap(),
        #[cfg(unix)]
        FolderState::FileNotExecutable => write_file(&program, 0o644),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn the_first_folder_with_the_program_wins(states in drawn_folder_states()) {
        let tmp = tempfile::tempdir().unwrap();
        let folders: Vec<PathBuf> = (0..states.len())
            .map(|i| tmp.path().join(i.to_string()))
            .collect();
        for (folder, state) in folders.iter().zip(&states) {
            make_folder(folder, *state);
        }
        let first = states.iter().position(|s| *s == FolderState::Program);
        match (find_program(PROGRAM, &folders), first) {
            (Ok(found), Some(i)) => {
                prop_assert_eq!(found, program_file(&folders[i]));
            }
            (Err(ProgramError::NotFound { name, folders: searched }), None) => {
                prop_assert_eq!(name, PROGRAM);
                prop_assert_eq!(searched, folders);
            }
            (got, _) => prop_assert!(false, "got {got:?}"),
        }
    }
}

/// An entry of a drawn search path.
#[derive(Clone, Debug)]
enum SearchPathEntry {
    Absolute(PathBuf),
    Relative(PathBuf),
}

/// Draws the entries of a search path, among them an empty one, `.` and
/// `..`.
fn drawn_entries() -> impl Strategy<Value = Vec<SearchPathEntry>> {
    prop::collection::vec(
        prop_oneof![
            "[a-z]{1,8}".prop_map(|n| SearchPathEntry::Absolute(Path::new(ROOT).join(n))),
            r"(\.|\.\.)?|[a-z]{1,8}".prop_map(|p| SearchPathEntry::Relative(PathBuf::from(p))),
        ],
        0..=MAX_FOLDERS,
    )
}

proptest! {
    #[test]
    fn the_search_path_comes_before_the_usual_folders(entries in drawn_entries()) {
        let search_path = env::join_paths(entries.iter().map(|e| match e {
            SearchPathEntry::Absolute(p) | SearchPathEntry::Relative(p) => p,
        }))
        .unwrap();
        let mut expected: Vec<PathBuf> = entries
            .iter()
            .filter_map(|e| match e {
                SearchPathEntry::Absolute(p) => Some(p.clone()),
                SearchPathEntry::Relative(_) => None,
            })
            .collect();
        expected.extend(USUAL_FOLDERS.iter().map(PathBuf::from));
        prop_assert_eq!(program_folders(Some(&search_path)), expected);
    }
}

/// What an entry of a drawn search path is: a relative path, or a folder
/// below the temporary folder. Such a folder is missing, or it is there and
/// its kind says what it holds under the name of the program.
#[derive(Clone, Copy, Debug, PartialEq)]
enum EntryKind {
    Relative,
    Missing,
    Empty,
    Program,
    FolderOfItsName,
    #[cfg(unix)]
    FileNotExecutable,
}

/// The kinds that are a folder below the temporary folder.
const FOLDER_KINDS: &[EntryKind] = &[
    EntryKind::Missing,
    EntryKind::Empty,
    EntryKind::Program,
    EntryKind::FolderOfItsName,
    #[cfg(unix)]
    EntryKind::FileNotExecutable,
];

/// Draws the entries of a search path, in the order of the search. Each has
/// its kind and its text: a relative path, among them an empty one, `.` and
/// `..`, or the name of a folder. A folder is drawn three times as often as
/// a relative path, because a search that stops before its last folder shows
/// only in a long list of folders.
fn drawn_search_path() -> impl Strategy<Value = Vec<(EntryKind, String)>> {
    prop::collection::vec(
        prop_oneof![
            1 => (Just(EntryKind::Relative), r"(\.|\.\.)?|[a-z]{1,8}"),
            3 => (prop::sample::select(FOLDER_KINDS), "[a-z]{1,8}"),
        ],
        0..=MAX_ENTRIES,
    )
}

/// Makes the folder at `path` and puts into it what `k` says. A relative path
/// and a missing folder get nothing on the disk.
fn make_entry(path: &Path, k: EntryKind) {
    if matches!(k, EntryKind::Relative | EntryKind::Missing) {
        return;
    }
    fs::create_dir(path).unwrap();
    let program = program_file(path);
    match k {
        // An empty folder gets nothing. The match has to name the two kinds
        // that returned above.
        EntryKind::Relative | EntryKind::Missing | EntryKind::Empty => {}
        EntryKind::Program => write_file(&program, 0o755),
        EntryKind::FolderOfItsName => fs::create_dir(&program).unwrap(),
        #[cfg(unix)]
        EntryKind::FileNotExecutable => write_file(&program, 0o644),
    }
}

proptest! {
    // The test runs the default of 256 cases, although each case makes
    // folders on the disk. A search in the wrong order shows only in a case
    // with two folders that hold the program, and about one entry of seven
    // is such a folder.
    #[test]
    fn the_search_path_without_its_relative_entries_comes_before_the_usual_folders_and_the_first_folder_with_the_program_wins(
        entries in drawn_search_path(),
    ) {
        // Each entry that is no relative path names a folder below the
        // temporary folder. The drawn name of a folder that is there comes
        // first, so that the folders do not stand in the order of their
        // names, which a search that sorts them would keep. The number after
        // it keeps two folders of one drawn name apart.
        let tmp = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = entries
            .iter()
            .enumerate()
            .map(|(i, (kind, text))| match kind {
                EntryKind::Relative => PathBuf::from(text),
                // Every missing folder has this one path and not its drawn
                // name, so a search path with two of them names one folder
                // twice.
                EntryKind::Missing => tmp.path().join("missing"),
                _ => tmp.path().join(format!("{text}{i}")),
            })
            .collect();
        for ((kind, _), path) in entries.iter().zip(&paths) {
            make_entry(path, *kind);
        }

        // The search looks in the entries that are no relative path, in
        // their order, also where the folder is not there and where two
        // entries name one folder, and then in the usual folders.
        let folders = program_folders(Some(&env::join_paths(&paths).unwrap()));
        let mut expected: Vec<PathBuf> = entries
            .iter()
            .zip(&paths)
            .filter(|((kind, _), _)| *kind != EntryKind::Relative)
            .map(|(_, path)| path.clone())
            .collect();
        expected.extend(USUAL_FOLDERS.iter().map(PathBuf::from));
        prop_assert_eq!(&folders, &expected);

        // A search goes through the folders that the search path gave, and
        // through no folder where the search path gave none. The first folder
        // that holds the program as an executable file gives it. Where none
        // does, the error names the program and every folder of the search.
        // The usual folders are left out, because the test does not know
        // what they hold on this machine.
        let first = entries.iter().position(|(kind, _)| *kind == EntryKind::Program);
        let of_the_path = &folders[..folders.len() - USUAL_FOLDERS.len()];
        match (find_program(PROGRAM, of_the_path), first) {
            (Ok(found), Some(i)) => prop_assert_eq!(found, program_file(&paths[i])),
            (Err(ProgramError::NotFound { name, folders: searched }), None) => {
                prop_assert_eq!(name, PROGRAM);
                prop_assert_eq!(searched, of_the_path);
            }
            (got, _) => prop_assert!(false, "got {got:?}"),
        }
    }
}

/// What a row of the table of runs expects.
enum ExpectedRun {
    Prints(&'static str),
    PrintsFirst(&'static str),
    PrintsBytes(usize),
    /// The run ends with this exit code. Its message shows the line of the
    /// error output that starts with this text, or the exit status where the
    /// row gives none.
    Exits(i32, Option<&'static str>),
    DoesNotStart,
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per way in which a run ends"
)]
fn a_run_returns_the_output_or_its_reason_and_changes_the_variables_it_names() {
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let here = tmp.path();
    let missing = here.join("missing");
    let missing_git = Git {
        program: missing.clone(),
    };

    // Each row is a run of git and the way in which it ends.
    let rows = [
        // A run that succeeds returns what git printed.
        (
            "a version",
            &git,
            here,
            &["--version"][..],
            ExpectedRun::PrintsFirst("git version "),
        ),
        (
            "an empty input",
            &git,
            here,
            &["hash-object", "--stdin"],
            // git gives an empty file this id.
            ExpectedRun::Prints("e69de29bb2d1d6434b8b29ae775ad8c2e48c5391\n"),
        ),
        (
            "a long error output before the output",
            &git,
            here,
            // A git alias that starts with `!` runs in a shell, which Git for
            // Windows brings along, so the row runs on every system.
            &[
                "-c",
                // The error output is more than a pipe holds, so a reader
                // that read the output first would wait forever.
                "alias.loud=!head -c 1000000 /dev/zero >&2; echo done",
                "loud",
            ],
            ExpectedRun::Prints("done\n"),
        ),
        (
            "a long output",
            &git,
            here,
            // The output is more than a pipe holds, so a reader that read the
            // error output first would wait forever.
            &["-c", "alias.long=!head -c 1000000 /dev/zero", "long"],
            ExpectedRun::PrintsBytes(1_000_000),
        ),
        (
            "the three variables that every run of git gets",
            &git,
            here,
            // No row shows the six variables that `GIT_VARIABLES` removes,
            // because they would have to be set for the whole test process.
            &[
                "-c",
                "alias.variables=!echo $GIT_TERMINAL_PROMPT $GIT_OPTIONAL_LOCKS $LC_ALL",
                "variables",
            ],
            ExpectedRun::Prints("0 0 C\n"),
        ),
        // A run that ends with a failure gives its exit code and one line
        // that says why.
        (
            "a folder of no repository",
            &git,
            here,
            // The line feed of an argument starts no new line in the message.
            &["log", "--format=%H\n%s"],
            ExpectedRun::Exits(128, Some("fatal: not a git repository")),
        ),
        (
            "a fatal line between other lines",
            &git,
            here,
            &[
                "-c",
                "alias.fails=!(echo warning: a; echo fatal: b; echo error: c; echo hint: d) >&2; exit 3",
                "fails",
            ],
            ExpectedRun::Exits(3, Some("fatal: b")),
        ),
        (
            "an error line between other lines",
            &git,
            here,
            &[
                "-c",
                "alias.fails=!(echo warning: a; echo error: b; echo fatal: c; echo hint: d) >&2; exit 3",
                "fails",
            ],
            ExpectedRun::Exits(3, Some("error: b")),
        ),
        (
            "neither a fatal nor an error line",
            &git,
            here,
            &[
                "-c",
                "alias.fails=!(echo; echo warning: a; echo hint: b) >&2; exit 3",
                "fails",
            ],
            ExpectedRun::Exits(3, Some("warning: a")),
        ),
        (
            "a hint before a warning",
            &git,
            here,
            &[
                "-c",
                "alias.fails=!(echo hint: a; echo warning: b) >&2; exit 3",
                "fails",
            ],
            ExpectedRun::Exits(3, Some("hint: a")),
        ),
        (
            "a hint and an empty line before a fatal line",
            &git,
            here,
            &[
                "-c",
                "alias.fails=!(echo hint: a; echo; echo fatal: b) >&2; exit 3",
                "fails",
            ],
            ExpectedRun::Exits(3, Some("fatal: b")),
        ),
        (
            "a fatal line that no line feed ends",
            &git,
            here,
            &["-c", "alias.fails=!printf 'fatal: a' >&2; exit 3", "fails"],
            ExpectedRun::Exits(3, Some("fatal: a")),
        ),
        (
            "an error output of an empty line",
            &git,
            here,
            &["-c", "alias.fails=!echo >&2; exit 3", "fails"],
            ExpectedRun::Exits(3, None),
        ),
        (
            "no error output",
            &git,
            here,
            // The `#` keeps the shell from reading the argument, whose line
            // feed starts no new line in the message.
            &["-c", "alias.fails=!exit 3 #", "fails", "a\nb"],
            ExpectedRun::Exits(3, None),
        ),
        // A run that the system does not start.
        (
            "a program that is not there",
            &missing_git,
            here,
            &["--version"],
            ExpectedRun::DoesNotStart,
        ),
        (
            "a folder that is not there",
            &git,
            &missing,
            &["--version"],
            ExpectedRun::DoesNotStart,
        ),
    ];
    for (name, git, folder, arguments, expected) in rows {
        match (git.run(folder, arguments, AMPLE_TIMEOUT), expected) {
            (Ok(got), ExpectedRun::Prints(text)) => {
                assert_eq!(String::from_utf8(got).unwrap(), text, "{name}");
            }
            (Ok(got), ExpectedRun::PrintsFirst(text)) => {
                assert!(got.starts_with(text.as_bytes()), "{name}: got {got:?}");
            }
            (Ok(got), ExpectedRun::PrintsBytes(count)) => assert_eq!(got.len(), count, "{name}"),
            (
                Err(ref e @ ProgramError::Exited { status, .. }),
                ExpectedRun::Exits(code, reason),
            ) => {
                assert_eq!(status.code(), Some(code), "{name}");
                let text = e.to_string();
                // The arguments in the message hold the reason too, so we
                // look for it after `failed:`.
                let shown = reason.map_or_else(|| status.to_string(), String::from);
                assert!(
                    text.contains(&format!(" failed: {shown}")),
                    "{name}: got {text:?}"
                );
                assert_eq!(text.lines().count(), 1, "{name}: got {text:?}");
            }
            (Err(ProgramError::NotStarted { .. }), ExpectedRun::DoesNotStart) => {}
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }

    // A run through `run_program` changes the variables that it names, here
    // one that it sets and one that it removes. cargo sets the removed one
    // for every test, so the test changes nothing of its own process.
    let removed = "CARGO_MANIFEST_DIR";
    assert!(env::var_os(removed).is_some());
    let named = run_program(&Invocation {
        program: &git.program,
        arguments: &[
            "-c",
            "alias.variables=!echo ${KATAI_TEST_SET-unset} ${CARGO_MANIFEST_DIR-unset}",
            "variables",
        ],
        folder: here,
        variables: &[("KATAI_TEST_SET", Some("given")), (removed, None)],
        timeout: AMPLE_TIMEOUT,
    })
    .unwrap();
    assert_eq!(String::from_utf8(named).unwrap(), "given unset\n");
}

#[test]
fn every_control_character_is_escaped_and_no_other_character_changes() {
    for c in '\0'..=char::MAX {
        let expected = if c.is_control() {
            c.escape_default().to_string()
        } else {
            c.to_string()
        };
        assert_eq!(escape_control_characters(&c.to_string()), expected);
    }
}

#[test]
fn a_late_run_ends_at_its_limit() {
    let git = Git::find().unwrap();
    // In both rows the sleep goes on after the run, and holds the output
    // open.
    let rows = [
        ("git waits for the sleep", "alias.late=!sleep 10"),
        (
            "git ends before the sleep",
            "alias.late=!sleep 10 & echo done",
        ),
    ];
    for (name, alias) in rows {
        let start = Instant::now();
        // Windows does not delete a folder that a process works in, so the
        // run uses a folder that the test does not remove.
        let got = git.run(&env::temp_dir(), &["-c", alias, "late"], SHORT_TIMEOUT);
        let elapsed = start.elapsed();
        match got {
            Err(ProgramError::TimedOut { timeout, .. }) => {
                assert_eq!(timeout, SHORT_TIMEOUT, "{name}");
            }
            got => panic!("{name}: got {got:?}"),
        }
        assert!(elapsed >= SHORT_TIMEOUT, "{name}: ended after {elapsed:?}");
        assert!(
            elapsed < BEFORE_THE_SLEEP_ENDS,
            "{name}: ended after {elapsed:?}"
        );
    }
}

/// Runs `script` in the shell of the system, in `folder`.
#[cfg(unix)]
fn run_script(script: &str, folder: &Path, timeout: Duration) -> Result<Vec<u8>, ProgramError> {
    run_program(&Invocation {
        program: Path::new("/bin/sh"),
        arguments: &["-c", script],
        folder,
        variables: &[],
        timeout,
    })
}

// The test runs on Unix alone, because a process of Git for Windows has two
// ids, and its shell prints the one that Windows does not know.
#[cfg(unix)]
#[test]
fn a_late_program_that_closed_its_output_is_ended() {
    // We let a program run past its limit and then look for its process.
    //
    // 1. We run a program that writes its process id into a file, closes its
    //    output and sleeps past the limit. Because the output is closed, the
    //    run waits only for the exit status.
    // 2. We ask with a second program whether a process still has the id.

    // 1. run a program past its limit
    let tmp = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let got = run_script(
        // `exec sleep` keeps the id that the shell wrote, so the id is the
        // one of the program that katai started.
        "echo $$ > id; exec >&- 2>&-; exec sleep 10",
        tmp.path(),
        SHORT_TIMEOUT,
    );
    let elapsed = start.elapsed();
    assert!(
        matches!(got, Err(ProgramError::TimedOut { .. })),
        "got {got:?}"
    );
    assert!(elapsed < BEFORE_THE_SLEEP_ENDS, "ended after {elapsed:?}");

    // 2. ask whether a process has the id
    let id = fs::read_to_string(tmp.path().join("id")).unwrap();
    // `kill -0` sends no signal, and fails where no process has the id.
    let alive = run_script(&format!("kill -0 {}", id.trim()), tmp.path(), AMPLE_TIMEOUT);
    assert!(
        matches!(alive, Err(ProgramError::Exited { .. })),
        "got {alive:?}"
    );
}

#[test]
fn a_run_changes_the_variables_it_names() {
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();

    // The run through `Git::run` shows the three variables that
    // `GIT_VARIABLES` sets. No test checks the six that it removes, because
    // they would have to be set for the whole test process.
    let of_every_run = git
        .run(
            tmp.path(),
            &[
                "-c",
                "alias.variables=!echo $GIT_TERMINAL_PROMPT $GIT_OPTIONAL_LOCKS $LC_ALL",
                "variables",
            ],
            AMPLE_TIMEOUT,
        )
        .unwrap();
    assert_eq!(String::from_utf8(of_every_run).unwrap(), "0 0 C\n");

    // The run through `run_program` names its own variables, one to set and
    // one to remove. cargo sets the removed one for every test, so the test
    // changes nothing of its own process.
    let removed = "CARGO_MANIFEST_DIR";
    assert!(env::var_os(removed).is_some());
    let named = run_program(&Invocation {
        program: &git.program,
        arguments: &[
            "-c",
            "alias.variables=!echo ${KATAI_TEST_SET-unset} ${CARGO_MANIFEST_DIR-unset}",
            "variables",
        ],
        folder: tmp.path(),
        variables: &[("KATAI_TEST_SET", Some("given")), (removed, None)],
        timeout: AMPLE_TIMEOUT,
    })
    .unwrap();
    assert_eq!(String::from_utf8(named).unwrap(), "given unset\n");
}
