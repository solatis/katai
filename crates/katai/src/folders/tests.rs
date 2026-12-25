//! The tests of the folders.

use super::*;
use proptest::strategy::Strategy;
use std::collections::{BTreeMap, BTreeSet};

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

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table holds a case per way in which the paths are given"
)]
fn the_paths_come_from_the_options_then_the_variables_then_the_system_or_are_refused() {
    let sys = || Some(system("/sys/data", "/sys/prefs"));
    let nothing = || raw_path_overrides(None, None);
    let both_variables = || raw_path_overrides(Some("/vh"), Some("/vc"));
    // A row has its name, the paths of `--home` and `--config`, those of
    // `KATAI_HOME` and `KATAI_CONFIG`, the system's folders, and the expected
    // data folder and settings file, or the refusal.
    let rows = [
        // An empty variable counts as unset, so these are also the paths
        // where nothing is given.
        (
            "two empty variables",
            nothing(),
            raw_path_overrides(Some(""), Some("")),
            sys(),
            Expected::Paths("/sys/data/katai", "/sys/prefs/katai/config.yaml"),
        ),
        (
            "both variables",
            nothing(),
            both_variables(),
            sys(),
            Expected::Paths("/vh/data", "/vc"),
        ),
        // An empty option counts as unset too, so an empty `--home` lets
        // `KATAI_CONFIG` count.
        (
            "two empty options with both variables",
            raw_path_overrides(Some(""), Some("")),
            both_variables(),
            sys(),
            Expected::Paths("/vh/data", "/vc"),
        ),
        // An option wins over its own variable.
        (
            "--config with KATAI_CONFIG",
            raw_path_overrides(None, Some("/oc")),
            raw_path_overrides(None, Some("/vc")),
            sys(),
            Expected::Paths("/sys/data/katai", "/oc"),
        ),
        (
            "--config with KATAI_HOME",
            raw_path_overrides(None, Some("/oc")),
            raw_path_overrides(Some("/vh"), None),
            sys(),
            Expected::Paths("/vh/data", "/oc"),
        ),
        // `--home` wins over `KATAI_CONFIG` too. The user's shell exports
        // `KATAI_CONFIG`, and a build from a clone must not read that file.
        (
            "--home with both variables",
            raw_path_overrides(Some("/oh"), None),
            both_variables(),
            sys(),
            Expected::Paths("/oh/data", "/oh/config.yaml"),
        ),
        (
            "--home with KATAI_CONFIG",
            raw_path_overrides(Some("/oh"), None),
            raw_path_overrides(None, Some("/vc")),
            sys(),
            Expected::Paths("/oh/data", "/oh/config.yaml"),
        ),
        // With a home, no path comes from the system, so the next two rows
        // leave the system's folders out.
        (
            "--home with KATAI_HOME, no system folders",
            raw_path_overrides(Some("/oh"), None),
            raw_path_overrides(Some("/vh"), None),
            None,
            Expected::Paths("/oh/data", "/oh/config.yaml"),
        ),
        (
            "both options, no system folders",
            raw_path_overrides(Some("/oh"), Some("/oc")),
            nothing(),
            None,
            Expected::Paths("/oh/data", "/oc"),
        ),
        // Without a home, the data folder comes from the system.
        (
            "--config, no system folders",
            raw_path_overrides(None, Some("/oc")),
            nothing(),
            None,
            Expected::NoUserHomeFolder,
        ),
        (
            "nothing, no system folders",
            nothing(),
            nothing(),
            None,
            Expected::NoUserHomeFolder,
        ),
        // In the last two rows the settings file would lie inside the data
        // folder.
        (
            "the two folders of the system are one",
            nothing(),
            nothing(),
            Some(system("/sys/x", "/sys/x")),
            Expected::SettingsInsideData,
        ),
        (
            "--config inside the data of --home",
            raw_path_overrides(Some("/oh"), Some("/oh/data/k.yaml")),
            nothing(),
            sys(),
            Expected::SettingsInsideData,
        ),
    ];
    for (name, options, variables, system_folders, expected) in rows {
        let combined = combine(options, variables);
        // `read_overrides` would make each path absolute, which puts a drive
        // before it on Windows. So the test hands on what `combine` returned.
        let o = PathOverrides {
            home: combined.home,
            user_settings_file: combined.user_settings_file,
        };
        assert_katai_paths(name, katai_paths(&o, system_folders.as_ref()), &expected);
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
fn repository_folder_name_of_known_paths_and_none_for_a_path_not_utf8() {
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

    // A path that is not UTF-8 gets no name, because `to_slash` refuses it.
    // The test builds such a path from bytes, which only Linux and macOS
    // allow.
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let p = Path::new(OsStr::from_bytes(b"/a/\xff"));
        assert!(matches!(to_slash(p), Err(FoldersError::PathNotUtf8 { .. })));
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
    // A link to the folder is a spelling of it too.
    #[cfg(unix)]
    {
        let alias = tmp.path().join("alias");
        std::os::unix::fs::symlink(&feed, &alias).unwrap();
        assert_eq!(
            resolve_folder(&alias).unwrap(),
            resolve_folder(&feed).unwrap()
        );
    }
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
fn drawn_work_unit_numbers_by_repository() -> impl Strategy<Value = BTreeMap<String, BTreeSet<u32>>>
{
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

/// Returns the units by repository name and then by number, which is the
/// order that the map and its sets hold them in, and the order of the
/// listing.
fn work_units_in_order(
    numbers_by_repository: &BTreeMap<String, BTreeSet<u32>>,
) -> Vec<WorkUnitKey> {
    numbers_by_repository
        .iter()
        .flat_map(|(repository, numbers)| {
            numbers.iter().map(|number| WorkUnitKey {
                repository: repository.clone(),
                number: *number,
            })
        })
        .collect()
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(CASES_ON_DISK))]

    #[test]
    fn list_work_units_gives_each_unit_in_order_and_nothing_else_on_disk(
        drawn in drawn_work_unit_numbers_by_repository(),
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        // A data folder without `repos/` has no unit.
        proptest::prop_assert_eq!(list_work_units(data).unwrap(), []);

        // `mixed` is a repository that holds unit 1 beside entries that are
        // no unit. No draw gives its name, because a drawn name starts with
        // a letter. Each case makes it beside its drawn units, so that one
        // listing shows the units of both.
        let mixed = "0-000000";
        let mut numbers_by_repository = drawn;
        numbers_by_repository.insert(mixed.to_owned(), BTreeSet::from([1]));
        for u in work_units_in_order(&numbers_by_repository) {
            // Each unit's folder holds a folder whose name is a unit's
            // number. The listing does not look into a unit's folder.
            fs::create_dir_all(work_unit_folder(data, &u).join("versions").join("0001")).unwrap();
        }

        // What follows is no unit. `41` is a number without the four digits
        // of a unit's folder, and `0003x` has more than a number.
        let work_units = work_units_folder(data, mixed);
        fs::create_dir(work_units.join("41")).unwrap();
        fs::create_dir(work_units.join("0003x")).unwrap();
        // A file has the name of a unit's folder.
        fs::write(work_units.join("0004"), b"").unwrap();
        // A repository holds a note and no `work_units/`.
        let repositories = data.join("repos");
        fs::create_dir(repositories.join("0-333333")).unwrap();
        fs::write(repositories.join("0-333333").join("note.md"), b"").unwrap();
        // `repos/` holds a file, as a file browser leaves one.
        fs::write(repositories.join(".DS_Store"), b"").unwrap();
        // The listing has the drawn units and unit 1 of `mixed`, and none
        // of the entries that are no unit.
        proptest::prop_assert_eq!(
            list_work_units(data).unwrap(),
            work_units_in_order(&numbers_by_repository)
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let elsewhere = tempfile::tempdir().unwrap();
            // A link to a folder outside the data folder counts as that
            // folder. So `mixed` gets a unit 7, and the data folder gets a
            // repository with a unit 2.
            let work_unit_elsewhere = elsewhere.path().join("work_unit");
            fs::create_dir(&work_unit_elsewhere).unwrap();
            symlink(&work_unit_elsewhere, work_units.join("0007")).unwrap();
            numbers_by_repository.get_mut(mixed).unwrap().insert(7);
            let repository_elsewhere = elsewhere.path().join("repository");
            fs::create_dir_all(repository_elsewhere.join("work_units").join("0002")).unwrap();
            symlink(&repository_elsewhere, repositories.join("0-222222")).unwrap();
            numbers_by_repository.insert("0-222222".to_owned(), BTreeSet::from([2]));
            // A link to nothing is passed over, also where it has the name
            // of a unit's folder.
            let gone = elsewhere.path().join("gone");
            symlink(&gone, work_units.join("0005")).unwrap();
            symlink(&gone, repositories.join("0-444444")).unwrap();
            // The listing has the two new units and nothing for the links
            // to nothing.
            proptest::prop_assert_eq!(
                list_work_units(data).unwrap(),
                work_units_in_order(&numbers_by_repository)
            );
        }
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

    assert_eq!(
        list_work_units(data).unwrap(),
        std::slice::from_ref(&work_unit)
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        // A link to a folder outside the data folder counts as that folder,
        // for a unit and for a repository.
        let elsewhere = tempfile::tempdir().unwrap();
        let linked_work_unit = WorkUnitKey {
            repository: work_unit.repository.clone(),
            number: 7,
        };
        let work_unit_behind_link = WorkUnitKey {
            repository: "b-222222".to_owned(),
            number: 2,
        };
        let work_unit_elsewhere = elsewhere.path().join("work_unit");
        let repository_elsewhere = elsewhere.path().join("repository");
        fs::create_dir(&work_unit_elsewhere).unwrap();
        fs::create_dir_all(repository_elsewhere.join("work_units").join("0002")).unwrap();
        symlink(&work_unit_elsewhere, work_units.join("0007")).unwrap();
        symlink(&repository_elsewhere, data.join("repos").join("b-222222")).unwrap();
        // A link to nothing is passed over, also where it has the name of a
        // unit's folder.
        let gone = elsewhere.path().join("gone");
        symlink(&gone, work_units.join("0005")).unwrap();
        symlink(&gone, data.join("repos").join("d-444444")).unwrap();

        assert_eq!(
            list_work_units(data).unwrap(),
            [work_unit, linked_work_unit, work_unit_behind_link]
        );
    }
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

/// Returns the names of the entries of `folder`, sorted.
fn sorted_names(folder: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    names
}

#[test]
fn lock_for_edit_and_write_atomic_replace_a_file_and_leave_no_stray_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("settings");
    let path = folder.join("config.yaml");

    // `lock_for_edit` makes the folder of its path. The first change finds
    // no file there.
    let locked = lock_for_edit(&path).unwrap();
    assert_eq!(locked.bytes(), None);
    assert!(folder.is_dir());
    locked.replace(b"first").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"first");

    // The next holder gets the bytes that were read under its lock. It
    // decides to write nothing and drops the value, so the file stays.
    let locked = lock_for_edit(&path).unwrap();
    assert_eq!(locked.bytes(), Some(b"first".as_slice()));
    drop(locked);
    assert_eq!(fs::read(&path).unwrap(), b"first");

    // A change replaces the file that is there. Only the lock file stays
    // beside the path, and no temporary file.
    lock_for_edit(&path).unwrap().replace(b"second").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"second");
    assert_eq!(sorted_names(&folder), ["config.yaml", "config.yaml.lock"]);

    // A write without a lock, as that of a unit's summary, replaces the
    // file too. It leaves nothing beside the file, so no lock file either.
    let summaries = tmp.path().join("summaries");
    make_folder(&summaries).unwrap();
    let summary = summaries.join("summary.json");
    write_atomic(&summary, b"first").unwrap();
    write_atomic(&summary, b"second").unwrap();
    assert_eq!(fs::read(&summary).unwrap(), b"second");
    assert_eq!(sorted_names(&summaries), ["summary.json"]);

    // Such a write to a link puts a file in the link's place, and the file
    // that the link named keeps its bytes.
    #[cfg(unix)]
    {
        let link = summaries.join("link.json");
        std::os::unix::fs::symlink(&summary, &link).unwrap();
        write_atomic(&link, b"third").unwrap();
        assert!(!fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&link).unwrap(), b"third");
        assert_eq!(fs::read(&summary).unwrap(), b"second");
    }

    // `make_folder` made `summaries` above. Below a plain file it can make
    // no folder.
    assert!(matches!(
        make_folder(&summary.join("b")),
        Err(FoldersError::FolderNotMade { .. })
    ));
}
