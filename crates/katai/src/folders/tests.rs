//! The tests of the folders.

use super::*;
use proptest::strategy::Strategy;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// What a row of a table expects of `katai_folders`.
enum Expected {
    Folders(&'static str, &'static str),
    NoUserHomeFolder,
    SettingsInsideData,
}

fn system(data: &str, settings: &str) -> SystemFolders {
    SystemFolders {
        data_folder: PathBuf::from(data),
        settings_folder: PathBuf::from(settings),
    }
}

fn assert_katai_folders(name: &str, got: Result<KataiFolders, FoldersError>, expected: &Expected) {
    match (got, expected) {
        (Ok(f), Expected::Folders(data, settings)) => {
            assert_eq!(f.data_folder(), &PathBuf::from(data), "{name}");
            assert_eq!(f.settings_file(), &PathBuf::from(settings), "{name}");
        }
        (Err(FoldersError::NoUserHomeFolder), Expected::NoUserHomeFolder)
        | (Err(FoldersError::SettingsInsideData { .. }), Expected::SettingsInsideData) => {}
        (got, _) => panic!("{name}: got {got:?}"),
    }
}

fn overrides(home: Option<&str>, settings_file: Option<&str>) -> Overrides {
    Overrides {
        home: home.map(PathBuf::from),
        settings_file: settings_file.map(PathBuf::from),
    }
}

fn given(home: Option<&str>, settings_file: Option<&str>) -> GivenPaths {
    GivenPaths {
        home: home.map(PathBuf::from),
        settings_file: settings_file.map(PathBuf::from),
    }
}

#[test]
fn katai_folders_place_data_and_settings_by_home_config_and_system() {
    let sys = || Some(system("/sys/data", "/sys/prefs"));
    let rows = [
        (
            "system folders only",
            overrides(None, None),
            sys(),
            Expected::Folders("/sys/data/katai", "/sys/prefs/katai/config.yaml"),
        ),
        (
            "home only",
            overrides(Some("/h"), None),
            sys(),
            Expected::Folders("/h/data", "/h/config.yaml"),
        ),
        (
            "config only",
            overrides(None, Some("/c/k.yaml")),
            sys(),
            Expected::Folders("/sys/data/katai", "/c/k.yaml"),
        ),
        (
            "home and config",
            overrides(Some("/h"), Some("/c/k.yaml")),
            sys(),
            Expected::Folders("/h/data", "/c/k.yaml"),
        ),
        (
            "home only without system folders",
            overrides(Some("/h"), None),
            None,
            Expected::Folders("/h/data", "/h/config.yaml"),
        ),
        (
            "home and config without system folders",
            overrides(Some("/h"), Some("/c/k.yaml")),
            None,
            Expected::Folders("/h/data", "/c/k.yaml"),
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
        assert_katai_folders(name, katai_folders(&o, s.as_ref()), &expected);
    }
}

#[test]
fn combine_prefers_each_option_over_its_variable_and_home_over_katai_config() {
    let rows = [
        (
            "options only",
            given(Some("/oh"), Some("/oc")),
            given(None, None),
            given(Some("/oh"), Some("/oc")),
        ),
        (
            "variables only",
            given(None, None),
            given(Some("/vh"), Some("/vc")),
            given(Some("/vh"), Some("/vc")),
        ),
        (
            "--home with KATAI_HOME",
            given(Some("/oh"), None),
            given(Some("/vh"), None),
            given(Some("/oh"), None),
        ),
        (
            "--config with KATAI_CONFIG",
            given(None, Some("/oc")),
            given(None, Some("/vc")),
            given(None, Some("/oc")),
        ),
        // The user's shell exports KATAI_CONFIG, and a build from a
        // clone must not read that file.
        (
            "--home with KATAI_CONFIG",
            given(Some("/oh"), None),
            given(None, Some("/vc")),
            given(Some("/oh"), None),
        ),
        (
            "--config with KATAI_HOME",
            given(None, Some("/oc")),
            given(Some("/vh"), None),
            given(Some("/vh"), Some("/oc")),
        ),
        (
            "KATAI_HOME with KATAI_CONFIG",
            given(None, None),
            given(Some("/vh"), Some("/vc")),
            given(Some("/vh"), Some("/vc")),
        ),
        (
            "an empty variable",
            given(None, None),
            given(Some(""), Some("")),
            given(None, None),
        ),
        // An empty `--home` is unset, so it lets `KATAI_CONFIG` count.
        (
            "an empty option",
            given(Some(""), Some("")),
            given(Some("/vh"), Some("/vc")),
            given(Some("/vh"), Some("/vc")),
        ),
    ];
    for (name, options, variables, expected) in rows {
        let got = combine(options, variables);
        assert_eq!(
            (got.home, got.settings_file),
            (expected.home, expected.settings_file),
            "{name}"
        );
    }
}

#[cfg(unix)]
#[test]
fn checkout_path_from_refuses_a_path_not_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let p = Path::new(OsStr::from_bytes(b"/a/\xff"));
    assert!(matches!(
        checkout_path_from(p),
        Err(FoldersError::PathNotUtf8 { .. })
    ));
}

#[test]
fn repository_folder_name_of_known_paths() {
    // Each hash is the start of `printf '<path>' | shasum -a 256`.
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
        let c = checkout_path_from(Path::new(path)).unwrap();
        assert_eq!(repository_folder_name(&c), expected, "{name}");
    }
}

#[cfg(windows)]
#[test]
fn checkout_path_from_spells_a_windows_path_with_forward_slashes() {
    let c = checkout_path_from(Path::new(r"C:\work\feed")).unwrap();
    assert_eq!(c, CheckoutPath("C:/work/feed".to_owned()));
    // The start of `printf 'C:/work/feed' | shasum -a 256`.
    assert_eq!(repository_folder_name(&c), "feed-15f489");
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
        let c = checkout_path_from(Path::new(&path)).unwrap();
        let folder = repository_folder_name(&c);
        let (name, hash) = folder.rsplit_once('-').unwrap();
        proptest::prop_assert_eq!(name, components.last().unwrap().as_str());
        proptest::prop_assert!(
            hash.len() == 6 && hash.chars().all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
        );
    }
}

#[test]
fn resolve_checkout_gives_one_path_for_two_spellings_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let feed = tmp.path().join("feed");
    fs::create_dir(&feed).unwrap();
    let other = tmp.path().join("feed").join("..").join("feed");
    assert_eq!(
        resolve_checkout(&other).unwrap(),
        resolve_checkout(&feed).unwrap()
    );
}

#[cfg(unix)]
#[test]
fn resolve_checkout_follows_a_link_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let feed = tmp.path().join("feed");
    fs::create_dir(&feed).unwrap();
    let alias = tmp.path().join("alias");
    std::os::unix::fs::symlink(&feed, &alias).unwrap();
    assert_eq!(
        resolve_checkout(&alias).unwrap(),
        resolve_checkout(&feed).unwrap()
    );
}

proptest::proptest! {
    #[test]
    fn thread_folder_names_below_10000_sort_as_their_numbers(a in 0u32..10000, b in 0u32..10000) {
        let (na, nb) = (thread_folder_name(a), thread_folder_name(b));
        proptest::prop_assert_eq!(na.cmp(&nb), a.cmp(&b));
        proptest::prop_assert_eq!(na.parse::<u32>().unwrap(), a);
    }
}

#[test]
fn thread_folder_name_of_10000_has_five_digits() {
    assert_eq!(thread_folder_name(10000), "10000");
}

#[test]
fn claim_thread_folder_makes_threads_and_skips_a_taken_number_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let threads = tmp.path().join("threads");
    let (n, folder) = claim_thread_folder(&threads, 1).unwrap();
    assert_eq!((n, folder.clone()), (1, threads.join("0001")));
    assert!(folder.is_dir());
    // Thread 1 is taken now, so a claim from 1 takes 2.
    let (n, folder) = claim_thread_folder(&threads, 1).unwrap();
    assert_eq!((n, folder), (2, threads.join("0002")));
}

#[test]
fn claim_thread_folder_fails_when_no_number_is_left_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let threads = tmp.path().join("threads");
    fs::create_dir_all(threads.join(thread_folder_name(u32::MAX))).unwrap();
    assert!(matches!(
        claim_thread_folder(&threads, u32::MAX),
        Err(FoldersError::NoThreadNumberLeft { .. })
    ));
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
fn write_whole_replaces_a_link_by_a_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("target.json");
    fs::write(&target, b"old").unwrap();
    let place = tmp.path().join("summary.json");
    std::os::unix::fs::symlink(&target, &place).unwrap();
    write_whole(&place, b"new").unwrap();
    assert!(!fs::symlink_metadata(&place).unwrap().is_symlink());
    assert_eq!(fs::read(&place).unwrap(), b"new");
    // The file that the link named keeps its bytes.
    assert_eq!(fs::read(&target).unwrap(), b"old");
}

#[test]
fn write_whole_replaces_the_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let place = tmp.path().join("summary.json");
    fs::write(&place, b"old").unwrap();
    write_whole(&place, b"new").unwrap();
    assert_eq!(fs::read(&place).unwrap(), b"new");
    // No temporary file stays beside the place.
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn write_whole_fails_cleanly_when_the_place_is_held_on_disk() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let place = tmp.path().join("summary.json");
    fs::write(&place, b"old").unwrap();
    // Opening the file with a share mode of 0 keeps every other handle
    // from deleting or replacing it while this one is open, as another
    // program on Windows can hold a file.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&place)
        .unwrap();
    assert!(matches!(
        write_whole(&place, b"new"),
        Err(FoldersError::Write { .. })
    ));
    drop(held);
    assert_eq!(fs::read(&place).unwrap(), b"old");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[test]
fn read_whole_gives_the_bytes_or_none() {
    let tmp = tempfile::tempdir().unwrap();
    let rows: [(&str, Option<&[u8]>); 2] = [("a file", Some(b"kept")), ("a missing file", None)];
    for (name, bytes) in rows {
        let place = tmp.path().join(name);
        if let Some(b) = bytes {
            fs::write(&place, b).unwrap();
        }
        assert_eq!(read_whole(&place).unwrap().as_deref(), bytes, "{name}");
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
    let place = folder.join("config.yaml");

    // The first change finds no folder and no file.
    let locked = lock_for_edit(&place).unwrap();
    assert_eq!(locked.bytes(), None);
    assert!(folder.is_dir());
    locked.replace(b"a").unwrap();
    assert_eq!(fs::read(&place).unwrap(), b"a");

    // A holder that decides to write nothing drops the value.
    let locked = lock_for_edit(&place).unwrap();
    assert_eq!(locked.bytes(), Some(b"a".as_slice()));
    drop(locked);
    assert_eq!(fs::read(&place).unwrap(), b"a");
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
    let place = tmp.path().join("config.yaml");
    fs::write(&place, b"a").unwrap();

    // 1. take the lock
    let first = lock_for_edit(&place).unwrap();

    // 2. start the second holder
    let (sent, received) = mpsc::channel();
    let second = thread::spawn({
        let place = place.clone();
        move || {
            let locked = lock_for_edit(&place).unwrap();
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
