//! The tests of the reader of a worktree, on scratch repositories that the
//! real `git` makes.

use super::*;
use proptest::prelude::*;
use std::fs;

/// The settings of every git command that makes a scratch repository, so
/// that it needs none of the account's. The last one lets git add a submodule
/// from a folder.
const SCRATCH_SETTINGS: &[&str] = &[
    "-c",
    "user.name=scratch",
    "-c",
    "user.email=scratch@example.invalid",
    "-c",
    "commit.gpgsign=false",
    "-c",
    "protocol.file.allow=always",
];

/// Runs git in `folder` to build a scratch repository.
pub(crate) fn run_git(git: &Git, folder: &Path, arguments: &[&str]) {
    let all = [SCRATCH_SETTINGS, arguments].concat();
    git.run(folder, &all).unwrap();
}

/// Runs git in `folder` as `run_git` does, for a command that has to stop with an
/// error, such as a merge with a conflict.
pub(crate) fn fail_git(git: &Git, folder: &Path, arguments: &[&str]) {
    let all = [SCRATCH_SETTINGS, arguments].concat();
    git.run(folder, &all).unwrap_err();
}

/// Makes an empty commit. `git worktree add` needs one to check out.
fn commit(git: &Git, repository: &Path) {
    let arguments = ["commit", "-q", "--allow-empty", "-m", "first"];
    run_git(git, repository, &arguments);
}

/// Makes a repository with one commit in the new folder `folder`.
pub(crate) fn make_repository(git: &Git, folder: &Path) {
    fs::create_dir(folder).unwrap();
    run_git(git, folder, &["init", "-q"]);
    commit(git, folder);
}

/// Writes `text` into the file `path` below `folder`, and makes the folders above it.
pub(crate) fn write_file(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Adds the linked worktree `to`, a path from the folder `repository`.
pub(crate) fn add_worktree(git: &Git, repository: &Path, to: &str) {
    run_git(git, repository, &["worktree", "add", "-q", to]);
}

/// Renames the folder of a linked worktree, and tells git its new path.
#[cfg(unix)]
fn rename_worktree(git: &Git, worktree: &Path, name: &std::ffi::OsStr) {
    let renamed = worktree.with_file_name(name);
    fs::rename(worktree, &renamed).unwrap();
    run_git(git, &renamed, &["worktree", "repair"]);
}

/// The origin of `main` and of the submodule of the layouts. The scheme and
/// the host are made up, so that no rule in the account's own settings matches
/// them.
const ORIGIN: &str = "scratch://host.invalid/feed";
/// The name of the folder of a main worktree of the layouts, with a space
/// and an accent. git prints a path as it is, and does not quote or escape
/// it.
const SPACED: &str = "caf\u{e9} feed";

/// Makes a repository of each layout in the folder `root`. A layout is where
/// the git folder, the main worktree and the linked worktrees lie.
fn make_layouts(git: &Git, root: &Path) {
    let main = root.join("main");
    make_repository(git, &main);
    fs::create_dir(main.join("sub")).unwrap();
    add_worktree(git, &main, "../linked");
    run_git(git, &main, &["remote", "add", "origin", ORIGIN]);
    // With this rule git reads a URL that starts with `scratch://host.invalid/`
    // as one that starts with `scratch://other.invalid/`.
    let rule = "url.scratch://other.invalid/.insteadOf";
    run_git(git, &main, &["config", rule, "scratch://host.invalid/"]);

    let parent = root.join("parent");
    make_repository(git, &parent);
    let url = main.to_str().unwrap();
    run_git(
        git,
        &parent,
        &["submodule", "--quiet", "add", url, "module"],
    );
    let module = parent.join("module");
    add_worktree(git, &module, "../../module-linked");
    // git added the submodule from the path of `main`, which differs in each
    // run, so its origin becomes a URL that a row can name.
    run_git(git, &module, &["remote", "set-url", "origin", ORIGIN]);

    let spaced = root.join(SPACED);
    make_repository(git, &spaced);
    add_worktree(git, &spaced, "../spaced-linked");
    // git marks a linked worktree whose folder is gone as prunable in its
    // list.
    add_worktree(git, &spaced, "../spaced-gone");
    fs::remove_dir_all(root.join("spaced-gone")).unwrap();

    let split = root.join("split");
    fs::create_dir(&split).unwrap();
    let init = ["init", "-q", "--separate-git-dir", "../split-git"];
    run_git(git, &split, &init);
    commit(git, &split);
    add_worktree(git, &split, "../split-linked");

    run_git(git, root, &["clone", "-q", "--bare", "main", "bare"]);
    add_worktree(git, &root.join("bare"), "../bare-linked");
    // For a bare clone named `.git`, git's list names the folder around it,
    // as it does for a main worktree.
    run_git(git, root, &["clone", "-q", "--bare", "main", "dotted/.git"]);
    add_worktree(git, &root.join("dotted"), "../dotted-linked");
}

/// Makes in the folder `root` a plain folder, which lies in no repository,
/// and repositories that git cannot read.
fn make_unreadable_folders(git: &Git, root: &Path) {
    let at = |name: &str| root.join(name);
    fs::create_dir_all(at("plain/sub")).unwrap();

    make_repository(git, &at("moved"));
    add_worktree(git, &at("moved"), "../moved-linked");
    fs::rename(at("moved"), at("moved-away")).unwrap();

    make_repository(git, &at("settings"));
    fs::write(at("settings/.git/config"), "[broken").unwrap();

    // Only `git remote` fails on a key `url` without a value.
    make_repository(git, &at("origin"));
    fs::write(at("origin/.git/config"), "[remote \"origin\"]\n\turl\n").unwrap();

    make_repository(git, &at("format"));
    let later_format = ["config", "core.repositoryFormatVersion", "99"];
    run_git(git, &at("format"), &later_format);

    fs::create_dir(at("link")).unwrap();
    fs::write(at("link/.git"), "gitdir: ../missing\n").unwrap();
}

/// Makes in the folder `root` the repository `entries` with the linked
/// worktree `entries-linked`, and two more linked worktrees whose paths katai
/// cannot read from git's list.
#[cfg(unix)]
fn make_unreadable_entries(git: &Git, root: &Path) {
    let entries = root.join("entries");
    make_repository(git, &entries);
    add_worktree(git, &entries, "../entries-linked");
    // An empty line ends an entry of git's list, so this name splits its own
    // entry in two.
    add_worktree(git, &entries, "../entries-empty");
    rename_worktree(git, &root.join("entries-empty"), "empty\n\nline".as_ref());
    // macOS allows no name that is not UTF-8, so the byte goes into the path
    // that git recorded for the worktree, which git prints in its list.
    add_worktree(git, &entries, "../entries-bytes");
    let record = entries.join(".git/worktrees/entries-bytes/gitdir");
    let recorded = fs::read(&record).unwrap();
    let path = recorded.strip_suffix(b"/.git\n").unwrap();
    fs::write(&record, [path, b"\xff/.git\n"].concat()).unwrap();
}

/// What the read of a layout gives. The paths start at the folder that holds
/// the layouts.
enum Expected {
    NoRepository,
    RepositoryLocation {
        worktree: &'static str,
        main_worktree: &'static str,
        common_git_folder: &'static str,
        /// The host of the remote repository, and its full name.
        remote_repository: Option<(&'static str, &'static str)>,
    },
    NoMainWorktree,
    InsideGitFolder,
    #[cfg(unix)]
    UnexpectedOutput,
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "two tables hold a case per layout, on one set of scratch repositories"
)]
fn each_layout_gives_its_worktree_with_its_remote_repository_and_default_branch_if_any_or_its_refusal()
 {
    // One set of scratch repositories serves every case, because making them
    // takes most of the time of the test. The steps change it in turn.
    //
    // 1. We make every layout and read each.
    // 2. We change the origin of `main` again and again, and read it after
    //    each change. The rows of step 1 need its first origin.
    // 3. We set the default branch of `main`. No origin has a part in that
    //    read, so the state that step 2 left does not matter.
    // 4. We read the folders in which git ends with an error. For one of them
    //    we remove the submodule, which step 1 reads.

    // 1. make the layouts, read each
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    make_layouts(&git, tmp.path());
    make_unreadable_folders(&git, tmp.path());

    let location = |worktree, main_worktree, common_git_folder, remote_repository| {
        Expected::RepositoryLocation {
            worktree,
            main_worktree,
            common_git_folder,
            remote_repository,
        }
    };
    let of_main = |path| location(path, "main", "main/.git", Some(("other.invalid", "feed")));
    let of_module = |path| {
        location(
            path,
            "parent/module",
            "parent/.git/modules/module",
            Some(("host.invalid", "feed")),
        )
    };
    #[cfg_attr(windows, expect(unused_mut))]
    let mut rows = vec![
        // Each worktree of a repository has the remote repository of that
        // repository. A rule in the settings of `main` rewrites the host of its
        // origin, and none rewrites that of the submodule.
        ("a main worktree", at("main"), of_main("main")),
        ("a subfolder", at("main/sub"), of_main("main")),
        ("a linked worktree", at("linked"), of_main("linked")),
        (
            "a submodule",
            at("parent/module"),
            of_module("parent/module"),
        ),
        (
            "a linked worktree of a submodule",
            at("module-linked"),
            of_module("module-linked"),
        ),
        // `split` has no remote, and so no remote repository.
        (
            "a main worktree whose git folder was split off",
            at("split"),
            location("split", "split", "split-git", None),
        ),
        // The main worktree of a linked worktree is read from the first entry
        // of git's list. Here its path has a space and an accent, and a later
        // entry is prunable. The repository has no remote.
        (
            "a linked worktree whose main worktree has a space and an accent in its name, beside a prunable worktree",
            at("spaced-linked"),
            location("spaced-linked", SPACED, "caf\u{e9} feed/.git", None),
        ),
        // git names no main worktree for a git folder that was split off, and
        // a bare clone has none.
        (
            "a linked worktree of a split off git folder",
            at("split-linked"),
            Expected::NoMainWorktree,
        ),
        ("a bare clone", at("bare"), Expected::NoMainWorktree),
        (
            "a linked worktree of a bare clone",
            at("bare-linked"),
            Expected::NoMainWorktree,
        ),
        (
            "a linked worktree of a bare clone in a folder `.git`",
            at("dotted-linked"),
            Expected::NoMainWorktree,
        ),
        // A git folder lies in no worktree, and a plain folder in no
        // repository, which is no refusal.
        ("a git folder", at("main/.git"), Expected::InsideGitFolder),
        ("a plain folder", at("plain"), Expected::NoRepository),
        ("a subfolder of it", at("plain/sub"), Expected::NoRepository),
    ];
    // Windows allows no line end in a name.
    #[cfg(unix)]
    {
        let folder = at("line\nend");
        make_repository(&git, &folder);
        rows.push(("a name with a line end", folder, Expected::UnexpectedOutput));
    }
    // A later entry of git's list that katai cannot read does not stop the
    // read of the first one.
    #[cfg(unix)]
    {
        make_unreadable_entries(&git, tmp.path());
        rows.push((
            "a linked worktree beside one named with an empty line and one whose path is not UTF-8",
            at("entries-linked"),
            location("entries-linked", "entries", "entries/.git", None),
        ));
    }
    // macOS and Windows allow only a name that is Unicode.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let folder = tmp.path().join(std::ffi::OsStr::from_bytes(b"bytes-\xff"));
        make_repository(&git, &folder);
        rows.push((
            "a name that is not UTF-8",
            folder,
            Expected::UnexpectedOutput,
        ));
    }

    for (name, folder, expected) in rows {
        let got = read_repository_location(&git, &folder);
        // A failing command prints one line, which has to say which folder it
        // refuses.
        if let Err(e) = &got {
            let text = e.to_string();
            let shown = folder.file_name().unwrap().display().to_string();
            assert_eq!(text.lines().count(), 1, "{name}: {text}");
            assert!(text.contains(&shown.replace('\n', r"\n")), "{name}: {text}");
        }
        // katai knows a folder of no repository by git's message. With a git
        // that words the message in another way, the read gives an error
        // here in place of `None`, and the check fails.
        match (got, expected) {
            (
                Ok(Some(c)),
                Expected::RepositoryLocation {
                    worktree,
                    main_worktree,
                    common_git_folder,
                    remote_repository,
                },
            ) => {
                let resolve = |p| resolve_folder(&at(p)).unwrap();
                assert_eq!(c.worktree, resolve(worktree), "{name}");
                let main_worktree = MainWorktreePath::from_resolved(resolve(main_worktree));
                assert_eq!(c.main_worktree, main_worktree, "{name}");
                assert_eq!(c.common_git_folder, resolve(common_git_folder), "{name}");
                let got = c.remote_repository.as_ref();
                let got = got.map(|r| (r.host().as_str(), r.full_name()));
                assert_eq!(got, remote_repository, "{name}");
            }
            (Ok(None), Expected::NoRepository)
            | (Err(RepositoryLocationError::NoMainWorktree { .. }), Expected::NoMainWorktree)
            | (Err(RepositoryLocationError::InsideGitFolder { .. }), Expected::InsideGitFolder) => {
            }
            #[cfg(unix)]
            (
                Err(RepositoryLocationError::Query(GitQueryError::UnexpectedOutput { .. })),
                Expected::UnexpectedOutput,
            ) => {}
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }

    // 2. change the origin of `main`
    let main = at("main");
    let remote_repository_of = |folder| {
        read_repository_location(&git, &at(folder))
            .unwrap()
            .unwrap()
            .remote_repository
    };
    let assert_display_name = |expected: &str| {
        for folder in ["main", "linked"] {
            let c = read_repository_location(&git, &at(folder))
                .unwrap()
                .unwrap();
            assert_eq!(c.repository_display_name(), expected, "{folder}");
        }
    };
    assert_display_name("feed");
    // Without its remote `main` has no remote repository, and its linked
    // worktree reads the same. The name for a session is then that of the main
    // worktree's folder.
    run_git(&git, &main, &["remote", "remove", "origin"]);
    assert_eq!(remote_repository_of("main"), None);
    assert_eq!(remote_repository_of("linked"), None);
    assert_display_name("main");
    // git prints the name `origin` for a remote that has a key and no URL.
    run_git(&git, &main, &["config", "remote.origin.prune", "true"]);
    assert_eq!(remote_repository_of("main"), None);
    let source = at("split");
    let refused_urls = [
        // A clone of a folder has the path of that folder as its origin.
        ("a folder", source.to_str().unwrap()),
        (
            "a folder that reads like ssh's short form",
            "../a@host.invalid:feed",
        ),
        ("a folder on a drive of Windows", "C:/feed"),
        ("a folder as a URL with a host", "file://host/a"),
        ("the remote helper `hg`", "hg::/srv/feed"),
        // This one leads to a repository, and katai does not read the form.
        ("an IPv6 address in the short form", "git@[::1]:a/b"),
    ];
    for (name, url) in refused_urls {
        run_git(&git, &main, &["config", "remote.origin.url", url]);
        assert_eq!(remote_repository_of("main"), None, "{name}");
    }
    // A URL that is not UTF-8 stops no read, and no error prints its password.
    // `Git::run` takes its arguments as text, so the test writes these bytes
    // into the settings file itself. git reads the first URL of a remote, so
    // the test removes the old remote before it adds this one.
    run_git(&git, &main, &["remote", "remove", "origin"]);
    let settings = main.join(".git/config");
    let origin = b"[remote \"origin\"]\n\turl = https://user:secret@host.invalid/\xff\n";
    let text = [&fs::read(&settings).unwrap(), &origin[..]].concat();
    fs::write(&settings, text).unwrap();
    assert_eq!(remote_repository_of("main"), None);

    // 3. set the default branch of `main`
    //
    // `main` was made by `git init`, which records no default branch. A clone
    // records one as the symbolic reference that is set here.
    let default_branch_of = |folder| read_default_branch(&git, &at(folder));
    assert_eq!(default_branch_of("main").unwrap(), None);
    let point_at = |reference| {
        let arguments = ["symbolic-ref", "refs/remotes/origin/HEAD", reference];
        run_git(&git, &main, &arguments);
    };
    point_at("refs/remotes/origin/release/2.x");
    for folder in ["main", "linked"] {
        let got = default_branch_of(folder).unwrap();
        assert_eq!(got.as_deref(), Some("release/2.x"), "{folder}");
    }
    point_at("refs/heads/feed");
    let got = default_branch_of("main");
    let is_refused = matches!(got, Err(GitQueryError::UnexpectedOutput { .. }));
    assert!(is_refused, "got {got:?}");
    // A folder in no repository is an error, and not a missing default branch.
    let got = default_branch_of("plain");
    assert!(matches!(got, Err(GitQueryError::Git(_))), "got {got:?}");

    // 4. read the folders in which git ends with an error
    fs::remove_dir_all(at("parent/module")).unwrap();
    let failing = [
        ("a worktree whose main worktree moved", "moved-linked"),
        ("a worktree whose submodule is gone", "module-linked"),
        ("settings that git cannot parse", "settings"),
        ("an origin whose URL has no value", "origin"),
        ("a later format of a repository", "format"),
        ("a link to a missing git folder", "link"),
    ];
    for (name, folder) in failing {
        let got = read_repository_location(&git, &at(folder));
        let is_git_error = matches!(
            got,
            Err(RepositoryLocationError::Query(GitQueryError::Git(
                ProgramExecutionError::UnsuccessfulExit { .. }
            )))
        );
        assert!(is_git_error, "{name}: got {got:?}");
    }
}

/// A form in which git takes the URL of a remote.
#[derive(Clone, Copy, Debug)]
enum UrlForm {
    Scheme(&'static str),
    /// ssh's short form, `git@host:path`.
    Short,
}

/// Who the URL of a remote names in front of the host.
#[derive(Clone, Debug)]
enum UrlUser {
    None,
    Name(String),
    NameAndPassword(String, String),
    /// The password holds a `/`, a `?` or a `#`, which ends the host of a URL.
    /// The text before the password then reads as the host, the digits in
    /// front of the sign as its port, and the rest as the path.
    NameAndCutPassword(String, String),
}

fn drawn_url_user() -> impl Strategy<Value = UrlUser> {
    prop_oneof![
        Just(UrlUser::None),
        "[a-z]{1,8}".prop_map(UrlUser::Name),
        ("[a-z]{1,8}", "[A-Z0-9]{1,8}").prop_map(|(n, p)| UrlUser::NameAndPassword(n, p)),
        // In the short form, a password that starts with `//` would make the
        // text a URL whose scheme is the user, as `user://3@host:/feed`.
        (
            "[a-z]{1,8}",
            "[0-9]{0,3}[/?#][0-9/?#]{0,4}".prop_filter("starts a URL", |p| !p.starts_with("//"))
        )
            .prop_map(|(n, p)| UrlUser::NameAndCutPassword(n, p)),
    ]
}

proptest! {
    // Through `read_repository_location` each case would need a repository on disk and
    // three runs of git, so the drawn URLs go to the parser itself.
    #[test]
    fn the_remote_repository_comes_back_from_every_form_of_the_url_without_its_password(
        form in prop::sample::select(vec![
            UrlForm::Scheme("https"), UrlForm::Scheme("ssh"), UrlForm::Scheme("git"), UrlForm::Short,
        ]),
        user in drawn_url_user(),
        // A host of one letter reads as a drive in the short form, and a name
        // of digits alone reads as an IP address.
        host in "[a-zA-Z][a-zA-Z0-9]{1,8}(\\.[a-zA-Z]{2,5}){0,2}",
        port in prop::option::of(any::<u16>()),
        // No drawn name ends in `.git`, which the parse would drop. A URL
        // without a part names a host alone.
        parts in prop::collection::vec("[a-zA-Z0-9_-]{1,8}(\\.[a-f]{1,3})?", 0..=4),
        short_form_starts_with_slash in any::<bool>(),
        ending in prop::sample::select(vec!["", "/", ".git", ".git/", "/.git"]),
    ) {
        let full_name = parts.join("/");
        let user_text = match &user {
            UrlUser::None => String::new(),
            UrlUser::Name(n) => format!("{n}@"),
            UrlUser::NameAndPassword(n, p) | UrlUser::NameAndCutPassword(n, p) => {
                format!("{n}:{p}@")
            }
        };
        let url = match form {
            UrlForm::Scheme(scheme) => {
                let port = port.map_or(String::new(), |p| format!(":{p}"));
                format!("{scheme}://{user_text}{host}{port}/{full_name}{ending}")
            }
            // The short form has no place for a port.
            UrlForm::Short => {
                let slash = if short_form_starts_with_slash { "/" } else { "" };
                format!("{user_text}{host}:{slash}{full_name}{ending}")
            }
        };
        // git splits the short form at its first colon, so it takes no password
        // there. A cut password leaves its rest and the `@` in the path, or
        // text that is no port behind the colon, and the parse refuses both.
        let is_refused = parts.is_empty()
            || matches!(
                (form, &user),
                (UrlForm::Short, UrlUser::NameAndPassword(..)) | (_, UrlUser::NameAndCutPassword(..))
            );
        // The host is lowered here too, so that the test fails where
        // `parse_url_host` keeps the case.
        let expected = (!is_refused).then(|| RemoteRepository {
            host: parse_url_host(&host.to_lowercase()).unwrap(),
            full_name,
        });
        prop_assert_eq!(RemoteRepository::parse(&url), expected, "{}", url);
    }
}

/// The lines that git prints below the path of a worktree, and the head and the branch
/// that these lines name.
type DrawnState = (&'static str, Option<&'static str>, Option<&'static str>);

/// Draws the path of an entry of `git worktree list --porcelain`, its state and
/// whether it is prunable. A path may hold an accent, a space or a quote,
/// because git prints each as it is and does not quote or escape the path.
fn drawn_entry() -> impl Strategy<Value = (String, DrawnState, bool)> {
    let states: [DrawnState; 3] = [
        ("bare\n", None, None),
        (
            "HEAD e69de29b\nbranch refs/heads/feed\n",
            Some("e69de29b"),
            Some("refs/heads/feed"),
        ),
        ("HEAD e69de29b\ndetached\n", Some("e69de29b"), None),
    ];
    (
        "/[a-z\u{e9} '\"]{1,12}(/[a-z\u{e9} '\"]{1,12}){0,2}",
        prop::sample::select(states.to_vec()),
        any::<bool>(),
    )
}

proptest! {
    #[test]
    fn a_printed_worktree_list_reads_back(
        entries in prop::collection::vec(drawn_entry(), 1..=4),
    ) {
        let text: String = entries
            .iter()
            .flat_map(|(path, (state, ..), is_prunable)| {
                let mark = if *is_prunable { "prunable gitdir file points to nothing\n" } else { "" };
                ["worktree ", path, "\n", state, mark, "\n"]
            })
            .collect();
        let expected: Vec<WorktreeEntry> = entries
            .iter()
            .map(|(path, (_, head, branch), is_prunable)| WorktreeEntry {
                path,
                head: *head,
                branch: *branch,
                is_prunable: *is_prunable,
            })
            .collect();
        prop_assert_eq!(parse_worktree_list(&text), expected);
    }
}
