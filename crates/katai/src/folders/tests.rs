//! The tests of the folders.

use super::*;
use proptest::strategy::Strategy;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// How many repositories the listing of units draws at most. This bound
/// and the one below it are small, so that a case that makes the folders
/// on the disk stays fast.
const MAX_LISTED_REPOSITORIES: usize = 3;
/// How many units a drawn repository has at most.
const MAX_LISTED_WORK_UNITS: usize = 4;
/// How many cases the property of the listing runs, fewer than the
/// default of 256, because each case makes folders on the disk.
const CASES_ON_DISK: u32 = 32;
/// The first unit number whose folder's name has five digits.
const FIRST_FIVE_DIGITS: u32 = 10_000;
/// How far a drawn unit number lies at most from 1, where the numbers
/// of a repository's units start, or from `FIRST_FIVE_DIGITS`.
const NUMBERS_BESIDE_A_BOUND: u32 = 40;

/// What a row of a table expects of `katai_paths`.
enum Expected {
    Paths(&'static str, &'static str),
    NoUserHomeFolder,
    SettingsInsideData,
}

fn system(data: &str, settings: &str) -> SystemFolders {
    SystemFolders {
        data_folder: PathBuf::from(data),
        settings_folder: PathBuf::from(settings),
    }
}

fn assert_katai_paths(name: &str, got: Result<KataiPaths, FoldersError>, expected: &Expected) {
    match (got, expected) {
        (Ok(f), Expected::Paths(data, settings)) => {
            assert_eq!(f.data_folder(), &PathBuf::from(data), "{name}");
            assert_eq!(f.user_settings_file(), &PathBuf::from(settings), "{name}");
        }
        (Err(FoldersError::NoUserHomeFolder), Expected::NoUserHomeFolder)
        | (Err(FoldersError::SettingsInsideData { .. }), Expected::SettingsInsideData) => {}
        (got, _) => panic!("{name}: got {got:?}"),
    }
}

fn overrides(home: Option<&str>, user_settings_file: Option<&str>) -> PathOverrides {
    PathOverrides {
        home: home.map(PathBuf::from),
        user_settings_file: user_settings_file.map(PathBuf::from),
    }
}

fn raw_path_overrides(home: Option<&str>, user_settings_file: Option<&str>) -> RawPathOverrides {
    RawPathOverrides {
        home: home.map(PathBuf::from),
        user_settings_file: user_settings_file.map(PathBuf::from),
    }
}

#[test]
fn katai_paths_resolve_data_and_settings_by_home_config_and_system() {
    let sys = || Some(system("/sys/data", "/sys/prefs"));
    let rows = [
        (
            "system folders only",
            overrides(None, None),
            sys(),
            Expected::Paths("/sys/data/katai", "/sys/prefs/katai/config.yaml"),
        ),
        (
            "home only",
            overrides(Some("/h"), None),
            sys(),
            Expected::Paths("/h/data", "/h/config.yaml"),
        ),
        (
            "config only",
            overrides(None, Some("/c/k.yaml")),
            sys(),
            Expected::Paths("/sys/data/katai", "/c/k.yaml"),
        ),
        (
            "home and config",
            overrides(Some("/h"), Some("/c/k.yaml")),
            sys(),
            Expected::Paths("/h/data", "/c/k.yaml"),
        ),
        (
            "home only without system folders",
            overrides(Some("/h"), None),
            None,
            Expected::Paths("/h/data", "/h/config.yaml"),
        ),
        (
            "home and config without system folders",
            overrides(Some("/h"), Some("/c/k.yaml")),
            None,
            Expected::Paths("/h/data", "/c/k.yaml"),
        ),
        (
            "config only without system folders",
            overrides(None, Some("/c/k.yaml")),
            None,
            Expected::NoUserHomeFolder,
        ),
        (
            "neither without system folders",
            overrides(None, None),
            None,
            Expected::NoUserHomeFolder,
        ),
        (
            "the system's two folders one",
            overrides(None, None),
            Some(system("/sys/x", "/sys/x")),
            Expected::SettingsInsideData,
        ),
        (
            "config inside the home's data",
            overrides(Some("/h"), Some("/h/data/k.yaml")),
            sys(),
            Expected::SettingsInsideData,
        ),
    ];
    for (name, o, s, expected) in rows {
        assert_katai_paths(name, katai_paths(&o, s.as_ref()), &expected);
    }
}

#[test]
fn combine_prefers_each_option_over_its_variable_and_home_over_katai_config() {
    // A row has its name, the paths of the options, those of the variables,
    // and the expected combination.
    let rows = [
        (
            "options only",
            raw_path_overrides(Some("/oh"), Some("/oc")),
            raw_path_overrides(None, None),
            raw_path_overrides(Some("/oh"), Some("/oc")),
        ),
        (
            "variables only",
            raw_path_overrides(None, None),
            raw_path_overrides(Some("/vh"), Some("/vc")),
            raw_path_overrides(Some("/vh"), Some("/vc")),
        ),
        (
            "--home with KATAI_HOME",
            raw_path_overrides(Some("/oh"), None),
            raw_path_overrides(Some("/vh"), None),
            raw_path_overrides(Some("/oh"), None),
        ),
        (
            "--config with KATAI_CONFIG",
            raw_path_overrides(None, Some("/oc")),
            raw_path_overrides(None, Some("/vc")),
            raw_path_overrides(None, Some("/oc")),
        ),
        // The user's shell exports KATAI_CONFIG, and a build from a
        // clone must not read that file.
        (
            "--home with KATAI_CONFIG",
            raw_path_overrides(Some("/oh"), None),
            raw_path_overrides(None, Some("/vc")),
            raw_path_overrides(Some("/oh"), None),
        ),
        (
            "--config with KATAI_HOME",
            raw_path_overrides(None, Some("/oc")),
            raw_path_overrides(Some("/vh"), None),
            raw_path_overrides(Some("/vh"), Some("/oc")),
        ),
        (
            "KATAI_HOME with KATAI_CONFIG",
            raw_path_overrides(None, None),
            raw_path_overrides(Some("/vh"), Some("/vc")),
            raw_path_overrides(Some("/vh"), Some("/vc")),
        ),
        (
            "an empty variable",
            raw_path_overrides(None, None),
            raw_path_overrides(Some(""), Some("")),
            raw_path_overrides(None, None),
        ),
        // An empty `--home` is unset, so it lets `KATAI_CONFIG` count.
        (
            "an empty option",
            raw_path_overrides(Some(""), Some("")),
            raw_path_overrides(Some("/vh"), Some("/vc")),
            raw_path_overrides(Some("/vh"), Some("/vc")),
        ),
    ];
    for (name, options, variables, expected) in rows {
        let got = combine(options, variables);
        assert_eq!(
            (got.home, got.user_settings_file),
            (expected.home, expected.user_settings_file),
            "{name}"
        );
    }
}

#[cfg(unix)]
#[test]
fn to_slash_refuses_a_path_not_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let p = Path::new(OsStr::from_bytes(b"/a/\xff"));
    assert!(matches!(to_slash(p), Err(FoldersError::PathNotUtf8 { .. })));
}

#[test]
fn repository_folder_name_of_known_paths() {
    // Each hash is the start of `printf '%s' '<path>' | shasum -a 256`.
    let mut rows = vec![
        ("a checkout", "/Users/a/feed", "feed-887c83"),
        ("the root", "/", "root-8a5eda"),
    ];
    // On Linux and macOS `\` belongs to the name `a\b`, so the hash is
    // that of `/srv/a\b/feed` as written, and no `\` turns into `/`.
    if cfg!(unix) {
        rows.push(("a backslash in a name", r"/srv/a\b/feed", "feed-618f15"));
    }
    for (name, path, expected) in rows {
        let c = MainCheckoutPath(to_slash(Path::new(path)).unwrap());
        assert_eq!(repository_folder_name(&c), expected, "{name}");
    }
}

#[cfg(windows)]
#[test]
fn to_slash_spells_a_windows_path_with_forward_slashes() {
    let s = to_slash(Path::new(r"C:\work\feed")).unwrap();
    assert_eq!(s, "C:/work/feed");
    // The start of `printf 'C:/work/feed' | shasum -a 256`.
    assert_eq!(repository_folder_name(&MainCheckoutPath(s)), "feed-15f489");
}

proptest::proptest! {
    #[test]
    fn repository_folder_name_has_its_form(
        // A resolved path holds no `.` and no `..`.
        components in proptest::collection::vec(
            "[A-Za-z0-9._-]{1,8}".prop_filter("not . or ..", |c| c != "." && c != ".."),
            1..=5,
        )
    ) {
        let path = format!("/{}", components.join("/"));
        let c = MainCheckoutPath(to_slash(Path::new(&path)).unwrap());
        let folder = repository_folder_name(&c);
        let (name, hash) = folder.rsplit_once('-').unwrap();
        proptest::prop_assert_eq!(name, components.last().unwrap().as_str());
        proptest::prop_assert!(
            hash.len() == 6 && hash.chars().all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
        );
    }
}

#[test]
fn resolve_folder_gives_one_path_for_two_spellings_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let feed = tmp.path().join("feed");
    fs::create_dir(&feed).unwrap();
    let other = tmp.path().join("feed").join("..").join("feed");
    assert_eq!(
        resolve_folder(&other).unwrap(),
        resolve_folder(&feed).unwrap()
    );
}

#[cfg(unix)]
#[test]
fn resolve_folder_follows_a_link_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let feed = tmp.path().join("feed");
    fs::create_dir(&feed).unwrap();
    let alias = tmp.path().join("alias");
    std::os::unix::fs::symlink(&feed, &alias).unwrap();
    assert_eq!(
        resolve_folder(&alias).unwrap(),
        resolve_folder(&feed).unwrap()
    );
}

proptest::proptest! {
    // The paths are ASCII, so that a change of case swaps one letter for
    // one letter, which a letter such as `ß` does not.
    #[test]
    fn paths_that_differ_only_in_case_name_one_folder(
        p in "[A-Za-z0-9/._-]{1,40}",
        flips in proptest::collection::vec(proptest::bool::ANY, 40),
    ) {
        let flipped: String = p
            .chars()
            .zip(flips)
            .map(|(c, flip)| match (flip, c.is_ascii_uppercase()) {
                (false, _) => c,
                (true, true) => c.to_ascii_lowercase(),
                (true, false) => c.to_ascii_uppercase(),
            })
            .collect();
        proptest::prop_assert!(paths_eq_ignore_case(Path::new(&p), Path::new(&flipped)));
    }

    #[test]
    fn paths_that_differ_in_a_letter_name_two_folders(
        before in "[A-Za-z0-9/._-]{0,20}",
        letter in proptest::char::range('a', 'z'),
        shift in 1u8..26,
        after in "[A-Za-z0-9/._-]{0,20}",
    ) {
        // `shift` moves the letter by 1 to 25 positions around the alphabet,
        // so that the other letter differs from it in more than case, as
        // `c` and `x`, and both texts keep their length. The other letter
        // is upper case, so that the texts also differ in case, and the
        // test shows that a comparison without case still tells two
        // letters apart.
        let other = char::from(b'a' + (letter as u8 - b'a' + shift) % 26);
        let a = format!("{before}{letter}{after}");
        let b = format!("{before}{}{after}", other.to_ascii_uppercase());
        proptest::prop_assert!(!paths_eq_ignore_case(Path::new(&a), Path::new(&b)));
    }
}

#[test]
fn a_path_that_ends_in_a_sigma_names_one_folder_in_each_case() {
    // An example, because sigma is the one letter whose lower case depends
    // on its place in the word.
    let [capital, middle, last] = ["/a\u{3a3}", "/a\u{3c3}", "/a\u{3c2}"].map(Path::new);
    assert!(paths_eq_ignore_case(capital, middle));
    assert!(paths_eq_ignore_case(capital, last));
}

proptest::proptest! {
    #[test]
    fn work_unit_folder_names_below_10000_sort_as_their_numbers(a in 0u32..10000, b in 0u32..10000) {
        let (na, nb) = (work_unit_folder_name(a), work_unit_folder_name(b));
        proptest::prop_assert_eq!(na.cmp(&nb), a.cmp(&b));
        proptest::prop_assert_eq!(na.parse::<u32>().unwrap(), a);
    }
}

#[test]
fn work_unit_folder_name_of_10000_has_five_digits() {
    assert_eq!(work_unit_folder_name(10000), "10000");
}

#[test]
fn claim_work_unit_folder_makes_work_units_and_skips_a_taken_number_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let work_units = tmp.path().join("work_units");
    let (n, folder) = claim_work_unit_folder(&work_units, 1).unwrap();
    assert_eq!((n, folder.clone()), (1, work_units.join("0001")));
    assert!(folder.is_dir());
    // Unit 1 is taken now, so a claim from 1 takes 2.
    let (n, folder) = claim_work_unit_folder(&work_units, 1).unwrap();
    assert_eq!((n, folder), (2, work_units.join("0002")));
}

#[test]
fn claim_work_unit_folder_fails_when_no_number_is_left_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let work_units = tmp.path().join("work_units");
    fs::create_dir_all(work_units.join(work_unit_folder_name(u32::MAX))).unwrap();
    assert!(matches!(
        claim_work_unit_folder(&work_units, u32::MAX),
        Err(FoldersError::NoWorkUnitNumberLeft { .. })
    ));
}

/// Draws a few repository names, each with a few unit numbers. A number
/// lies near 1, the first number of a unit, or on either side of 10000,
/// where a folder's name gets a fifth digit.
fn drawn_work_unit_numbers_by_repository()
-> impl Strategy<Value = std::collections::BTreeMap<String, std::collections::BTreeSet<u32>>> {
    proptest::collection::btree_map(
        "[a-z]{1,6}-[0-9a-f]{6}",
        proptest::collection::btree_set(
            proptest::prop_oneof![
                1..NUMBERS_BESIDE_A_BOUND,
                FIRST_FIVE_DIGITS - NUMBERS_BESIDE_A_BOUND
                    ..FIRST_FIVE_DIGITS + NUMBERS_BESIDE_A_BOUND
            ],
            1..=MAX_LISTED_WORK_UNITS,
        ),
        0..=MAX_LISTED_REPOSITORIES,
    )
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(CASES_ON_DISK))]

    #[test]
    fn list_work_units_lists_the_drawn_work_units_in_order_on_disk(
        drawn in drawn_work_unit_numbers_by_repository(),
    ) {
        let tmp = tempfile::tempdir().unwrap();
        // The drawn map and its sets hold the units by repository name
        // and then by number, which is the order of the listing.
        let expected: Vec<WorkUnitKey> = drawn
            .iter()
            .flat_map(|(repository, numbers)| {
                numbers.iter().map(|number| WorkUnitKey { repository: repository.clone(), number: *number })
            })
            .collect();
        for u in &expected {
            fs::create_dir_all(work_unit_folder(tmp.path(), u)).unwrap();
        }
        proptest::prop_assert_eq!(list_work_units(tmp.path()).unwrap(), expected);
    }
}

#[test]
fn list_work_units_passes_over_what_is_no_work_unit_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path();
    let work_unit = WorkUnitKey {
        repository: "a-111111".to_owned(),
        number: 1,
    };
    let work_units = work_units_folder(data, &work_unit.repository);
    // The unit's folder holds a folder whose name is a unit's number.
    // The listing does not look into a unit's folder.
    fs::create_dir_all(
        work_unit_folder(data, &work_unit)
            .join("versions")
            .join("0001"),
    )
    .unwrap();
    // `41` is a number without the four digits of a unit's folder, and
    // `0003x` has more than a number.
    fs::create_dir(work_units.join("41")).unwrap();
    fs::create_dir(work_units.join("0003x")).unwrap();
    // A file has the name of a unit's folder.
    fs::write(work_units.join("0004"), b"").unwrap();
    // A repository holds a note and no `work_units/`.
    let noted = data.join("repos").join("c-333333");
    fs::create_dir(&noted).unwrap();
    fs::write(noted.join("note.md"), b"").unwrap();
    // `repos/` holds a file, as a file browser leaves one.
    fs::write(data.join("repos").join(".DS_Store"), b"").unwrap();

    assert_eq!(list_work_units(data).unwrap(), [work_unit]);
}

#[cfg(unix)]
#[test]
fn list_work_units_follows_a_link_to_a_folder_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir_all(elsewhere.join("repository").join("work_units")).unwrap();
    fs::create_dir_all(elsewhere.join("work_unit")).unwrap();
    fs::create_dir_all(data.join("repos")).unwrap();
    // The repository's folder and the unit's folder are each a link to a
    // folder outside the data folder.
    std::os::unix::fs::symlink(
        elsewhere.join("repository"),
        data.join("repos").join("a-111111"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        elsewhere.join("work_unit"),
        work_units_folder(&data, "a-111111").join("0007"),
    )
    .unwrap();

    let linked = WorkUnitKey {
        repository: "a-111111".to_owned(),
        number: 7,
    };
    assert_eq!(list_work_units(&data).unwrap(), [linked]);
}

#[cfg(unix)]
#[test]
fn list_work_units_passes_over_a_link_to_nothing_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let repos = tmp.path().join("repos");
    fs::create_dir(&repos).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("gone"), repos.join("b-222222")).unwrap();
    assert_eq!(list_work_units(tmp.path()).unwrap(), []);
}

#[test]
fn list_work_units_of_a_data_folder_without_repos_is_empty_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(list_work_units(tmp.path()).unwrap(), []);
}

#[test]
fn make_folder_makes_each_missing_parent_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("a").join("b").join("c");
    make_folder(&folder).unwrap();
    assert!(folder.is_dir());
    // A folder that exists is made again without an error.
    make_folder(&folder).unwrap();
}

#[test]
fn make_folder_fails_below_a_plain_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a");
    fs::write(&file, b"").unwrap();
    assert!(matches!(
        make_folder(&file.join("b")),
        Err(FoldersError::FolderNotMade { .. })
    ));
}

#[cfg(unix)]
#[test]
fn write_atomic_replaces_a_link_by_a_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("target.json");
    fs::write(&target, b"old").unwrap();
    let path = tmp.path().join("summary.json");
    std::os::unix::fs::symlink(&target, &path).unwrap();
    write_atomic(&path, b"new").unwrap();
    assert!(!fs::symlink_metadata(&path).unwrap().is_symlink());
    assert_eq!(fs::read(&path).unwrap(), b"new");
    // The file that the link named keeps its bytes.
    assert_eq!(fs::read(&target).unwrap(), b"old");
}

#[test]
fn write_atomic_replaces_the_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("summary.json");
    fs::write(&path, b"old").unwrap();
    write_atomic(&path, b"new").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
    // No temporary file stays beside the path.
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn write_atomic_fails_cleanly_when_the_path_is_held_on_disk() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("summary.json");
    fs::write(&path, b"old").unwrap();
    // Opening the file with a share mode of 0 keeps every other handle
    // from deleting or replacing it while this one is open, as another
    // program on Windows can hold a file.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert!(matches!(
        write_atomic(&path, b"new"),
        Err(FoldersError::Write { .. })
    ));
    drop(held);
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[test]
fn read_from_the_start_gives_the_bytes_or_none() {
    let tmp = tempfile::tempdir().unwrap();
    let rows: [(&str, Option<&[u8]>); 2] = [("a file", Some(b"kept")), ("a missing file", None)];
    for (name, bytes) in rows {
        let path = tmp.path().join(name);
        if let Some(b) = bytes {
            fs::write(&path, b).unwrap();
        }
        assert_eq!(
            read_from(&path, FROM_THE_START).unwrap().as_deref(),
            bytes,
            "{name}"
        );
    }
}

#[test]
fn lock_file_of_gives_two_files_of_one_folder_two_locks() {
    let yaml = lock_file_of(Path::new("/k/config.yaml"));
    assert_eq!(yaml, Path::new("/k/config.yaml.lock"));
    assert_ne!(yaml, lock_file_of(Path::new("/k/config.json")));
}

#[test]
fn lock_for_edit_reads_the_file_and_replace_writes_it() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("settings");
    let path = folder.join("config.yaml");

    // The first change finds no folder and no file.
    let locked = lock_for_edit(&path).unwrap();
    assert_eq!(locked.bytes(), None);
    assert!(folder.is_dir());
    locked.replace(b"a").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"a");

    // A holder that decides to write nothing drops the value.
    let locked = lock_for_edit(&path).unwrap();
    assert_eq!(locked.bytes(), Some(b"a".as_slice()));
    drop(locked);
    assert_eq!(fs::read(&path).unwrap(), b"a");
}

#[test]
fn a_second_lock_for_edit_waits_and_reads_what_the_first_wrote() {
    // Two holders meet at one lock, and the second one must read what
    // the first one wrote.
    //
    // 1. The main thread takes the lock of a file that holds "a".
    // 2. A second thread calls `lock_for_edit` on the same file and
    //    sends the bytes that it read over a channel.
    // 3. The main thread waits a short time, finds the channel still
    //    empty, and replaces the file with "b", which gives the lock
    //    back.
    // 4. The second thread's bytes arrive and are "b". Without the lock
    //    it would have read "a" during the wait of step 3.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("config.yaml");
    fs::write(&path, b"a").unwrap();

    // 1. take the lock
    let first = lock_for_edit(&path).unwrap();

    // 2. start the second holder
    let (sent, received) = mpsc::channel();
    let second = thread::spawn({
        let path = path.clone();
        move || {
            let locked = lock_for_edit(&path).unwrap();
            sent.send(locked.bytes().map(<[u8]>::to_vec)).unwrap();
        }
    });

    // 3. wait, then write
    // Where the second thread starts late, the test passes without
    // having shown the wait, and it never fails for that reason.
    assert!(received.recv_timeout(Duration::from_millis(100)).is_err());
    first.replace(b"b").unwrap();

    // 4. read what the second holder got
    let bytes = received.recv().unwrap();
    assert_eq!(bytes.as_deref(), Some(b"b".as_slice()));
    second.join().unwrap();
}

#[test]
fn try_lock_makes_its_folder_refuses_while_held_and_takes_after_drop() {
    // The three moments of one lock, held, given back and taken again,
    // form one scenario.
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("data");
    let path = folder.join("server.json");

    let first = try_lock(&path).unwrap();
    assert!(first.is_some());
    assert!(folder.is_dir());

    assert!(try_lock(&path).unwrap().is_none());

    drop(first);
    assert!(try_lock(&path).unwrap().is_some());
}
