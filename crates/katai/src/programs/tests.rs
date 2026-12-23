//! The tests of the programs.

use super::*;
use proptest::prelude::*;
use std::fs;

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

/// Makes the folder `folder` and puts into it what `s` says.
fn make_folder(folder: &Path, s: FolderState) {
    fs::create_dir(folder).unwrap();
    let program = folder.join(format!("{PROGRAM}{EXE_SUFFIX}"));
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
                prop_assert_eq!(found.parent(), Some(folders[i].as_path()));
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
