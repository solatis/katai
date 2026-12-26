//! The tests of the reader of a checkout, on scratch repositories that the
//! real `git` makes. The tests of `src/running.rs` use the helpers that make
//! a scratch repository too.

use super::*;
use proptest::prelude::*;
use std::fs;

/// The settings of every git command that makes a scratch repository, so
/// that it needs none of the user's. The last one lets git add a submodule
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

/// How long one git command that makes a scratch repository may take. The
/// limit only ends a git that hangs. `READ_TIMEOUT` is too short for
/// `git submodule add`, which starts more than ten processes and takes longer
/// than that on a machine under heavy load.
const SCRATCH_TIMEOUT: Duration = Duration::from_secs(300);

/// Runs git in `folder` to build a scratch repository.
pub(crate) fn run_git(git: &Git, folder: &Path, arguments: &[&str]) {
    let all = [SCRATCH_SETTINGS, arguments].concat();
    git.run(folder, &all, SCRATCH_TIMEOUT).unwrap();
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
/// the host are made up, so that no rule in the user's own settings matches
/// them.
const ORIGIN: &str = "scratch://host.invalid/feed";
/// The URL that git uses for `ORIGIN` in `main`, by a rule in its settings.
const REWRITTEN_ORIGIN: &str = "scratch://other.invalid/feed";
/// The name of the folder of a main checkout of the layouts, with a space
/// and an accent. git prints a path as it is, and does not quote or escape
/// it.
const SPACED: &str = "caf\u{e9} feed";

/// Makes a repository of each layout in the folder `root`. A layout is where
/// the git folder, the main checkout and the linked worktrees lie.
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
    // as it does for a main checkout.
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

/// What the read of a layout gives. The two paths start at the folder that
/// holds the layouts.
enum Expected {
    NoRepository,
    Checkout {
        path: &'static str,
        main_checkout: &'static str,
        remote: Option<&'static str>,
    },
    NoMainCheckout,
    InsideGitFolder,
    #[cfg(unix)]
    UnexpectedOutput,
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "two tables hold a case per layout, on one set of scratch repositories"
)]
fn each_layout_gives_its_checkout_with_the_origin_that_git_uses_if_any_or_its_refusal() {
    let git = Git::find().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let at = |name: &str| tmp.path().join(name);
    make_layouts(&git, tmp.path());
    make_unreadable_folders(&git, tmp.path());

    let checkout = |path, main_checkout, remote| Expected::Checkout {
        path,
        main_checkout,
        remote,
    };
    let of_main = |path| checkout(path, "main", Some(REWRITTEN_ORIGIN));
    let of_module = |path| checkout(path, "parent/module", Some(ORIGIN));
    #[cfg_attr(windows, expect(unused_mut))]
    let mut rows = vec![
        // Each checkout of a repository has the origin of that repository. A
        // rule rewrites the origin of `main`, and none that of the submodule.
        ("a main checkout", at("main"), of_main("main")),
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
        // `split` has no remote, and so no origin.
        (
            "a main checkout whose git folder was split off",
            at("split"),
            checkout("split", "split", None),
        ),
        // The main checkout of a linked worktree is read from the first entry
        // of git's list. Here its path has a space and an accent, and a later
        // entry is prunable. The repository has no remote.
        (
            "a linked worktree whose main checkout has a space and an accent in its name, beside a prunable worktree",
            at("spaced-linked"),
            checkout("spaced-linked", SPACED, None),
        ),
        // git names no main checkout for a git folder that was split off, and
        // a bare clone has none.
        (
            "a linked worktree of a split off git folder",
            at("split-linked"),
            Expected::NoMainCheckout,
        ),
        ("a bare clone", at("bare"), Expected::NoMainCheckout),
        (
            "a linked worktree of a bare clone",
            at("bare-linked"),
            Expected::NoMainCheckout,
        ),
        (
            "a linked worktree of a bare clone in a folder `.git`",
            at("dotted-linked"),
            Expected::NoMainCheckout,
        ),
        // A git folder lies in no checkout, and a plain folder in no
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
    // read of the first one. Windows allows no line end in a name.
    #[cfg(unix)]
    {
        make_unreadable_entries(&git, tmp.path());
        rows.push((
            "a linked worktree beside one named with an empty line and one whose path is not UTF-8",
            at("entries-linked"),
            checkout("entries-linked", "entries", None),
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
        let got = read_checkout(&git, &folder);
        // A failing command prints one line, which has to say which folder it
        // refuses.
        if let Err(e) = &got {
            let text = e.to_string();
            let shown = folder.file_name().unwrap().display().to_string();
            assert_eq!(text.lines().count(), 1, "{name}: {text}");
            assert!(text.contains(&shown.replace('\n', r"\n")), "{name}: {text}");
        }
        // The check compares no text of git, so it fails with a git that
        // words its message for a folder of no repository in another way.
        match (got, expected) {
            (
                Ok(Some(c)),
                Expected::Checkout {
                    path,
                    main_checkout,
                    remote,
                },
            ) => {
                let resolve = |p| resolve_folder(&at(p)).unwrap();
                assert_eq!(c.path, resolve(path), "{name}");
                let main_checkout = MainCheckoutPath::from_resolved(resolve(main_checkout));
                assert_eq!(c.main_checkout, main_checkout, "{name}");
                assert_eq!(c.remote.as_deref(), remote, "{name}");
            }
            (Ok(None), Expected::NoRepository)
            | (Err(CheckoutError::NoMainCheckout { .. }), Expected::NoMainCheckout)
            | (Err(CheckoutError::InsideGitFolder { .. }), Expected::InsideGitFolder) => {}
            #[cfg(unix)]
            (Err(CheckoutError::UnexpectedOutput { .. }), Expected::UnexpectedOutput) => {}
            (got, _) => panic!("{name}: got {got:?}"),
        }
    }

    let main = at("main");
    let origin_of = |folder| read_checkout(&git, &at(folder)).unwrap().unwrap().remote;
    // Without its remote `main` has no origin, and its linked worktree reads
    // the same.
    run_git(&git, &main, &["remote", "remove", "origin"]);
    assert_eq!((origin_of("main"), origin_of("linked")), (None, None));
    // git prints the name `origin` for a remote that has a key and no URL,
    // which is no origin either.
    run_git(&git, &main, &["config", "remote.origin.prune", "true"]);
    assert_eq!((origin_of("main"), origin_of("linked")), (None, None));
    // A clone of a folder has the path of that folder as its origin. `main`
    // and the submodule read such an origin as it is set, and so do their
    // linked worktrees.
    let source = at("split");
    let path = source.to_str().unwrap();
    let set = ["config", "remote.origin.url", path];
    let origin = Some(path.to_owned());
    for (repository, linked) in [("main", "linked"), ("parent/module", "module-linked")] {
        run_git(&git, &at(repository), &set);
        let got = (origin_of(repository), origin_of(linked));
        assert_eq!(got, (origin.clone(), origin.clone()), "{repository}");
    }

    // git ends with an error in each folder of these rows. The rows above read
    // the submodule, so it goes only after them.
    fs::remove_dir_all(at("parent/module")).unwrap();
    let failing = [
        ("a worktree whose main checkout moved", "moved-linked"),
        ("a worktree whose submodule is gone", "module-linked"),
        ("settings that git cannot parse", "settings"),
        ("an origin whose URL has no value", "origin"),
        ("a later format of a repository", "format"),
        ("a link to a missing git folder", "link"),
    ];
    for (name, folder) in failing {
        let got = read_checkout(&git, &at(folder));
        let is_git_error = matches!(got, Err(CheckoutError::Git(ProgramError::Exited { .. })));
        assert!(is_git_error, "{name}: got {got:?}");
    }
}

#[test]
fn each_linked_worktree_is_listed_unless_it_is_gone_or_its_path_cannot_be_read() {
    /// Brings the linked worktree at the given path to the state of a row.
    type Change = fn(&Git, &Path);

    let delete: Change = |_, w| fs::remove_dir_all(w).unwrap();
    let replace: Change = |_, w| {
        fs::remove_dir_all(w).unwrap();
        fs::create_dir(w).unwrap();
    };
    // git never marks a locked worktree as `prunable`, so only the path that
    // does not resolve shows that it is gone.
    let lock_and_delete: Change = |git, w| {
        run_git(git, w, &["worktree", "lock", "."]);
        fs::remove_dir_all(w).unwrap();
    };
    #[cfg_attr(windows, expect(unused_mut))]
    let mut rows = vec![
        ("deleted", delete),
        ("replaced by a plain folder", replace),
        ("locked and deleted", lock_and_delete),
    ];
    // An empty line ends an entry of git's list, so this name splits its own
    // entry in two. Windows allows no line end in a name.
    #[cfg(unix)]
    rows.push(("a name with an empty line", |git, w| {
        rename_worktree(git, w, "gone\n\nend".as_ref());
    }));
    // macOS and Windows allow only a name that is Unicode.
    #[cfg(target_os = "linux")]
    rows.push(("a name that is not UTF-8", |git, w| {
        use std::os::unix::ffi::OsStrExt as _;
        rename_worktree(git, w, std::ffi::OsStr::from_bytes(b"gone-\xff"));
    }));

    let git = Git::find().unwrap();
    for (name, change) in rows {
        let tmp = tempfile::tempdir().unwrap();
        let [main, live, gone] = ["main", "live", "gone"].map(|f| tmp.path().join(f));
        make_repository(&git, &main);
        add_worktree(&git, &main, "../live");
        add_worktree(&git, &main, "../gone");
        let both = [&live, &gone].map(|w| resolve_folder(w).unwrap());
        let before = read_checkout(&git, &main).unwrap().unwrap();
        assert_eq!(before.linked_worktrees.len(), both.len(), "{name}");
        for w in &both {
            assert!(before.linked_worktrees.contains(w), "{name}: {w:?}");
        }

        // Each change makes only `gone` drop out, so `live` stays alone.
        change(&git, &gone);
        for folder in [&main, &live] {
            let after = read_checkout(&git, folder).unwrap().unwrap();
            assert_eq!(after.linked_worktrees, both[..1], "{name}, from {folder:?}");
        }
    }
}

/// Draws an entry of `git worktree list --porcelain`, and the text in which
/// git prints it. A path may hold an accent, a space or a quote, because git
/// prints each as it is and does not quote or escape the path.
fn drawn_entry() -> impl Strategy<Value = (WorktreeEntry, String)> {
    let states = [
        "bare\n",
        "HEAD e69de29b\nbranch refs/heads/feed\n",
        "HEAD e69de29b\ndetached\n",
    ];
    (
        "/[a-z\u{e9} '\"]{1,12}(/[a-z\u{e9} '\"]{1,12}){0,2}",
        prop::sample::select(states.to_vec()),
        prop::option::of("[a-z ]{1,12}"),
    )
        .prop_map(|(path, state, reason)| {
            let prunable = reason.is_some();
            let mark = reason.map_or(String::new(), |r| format!("prunable {r}\n"));
            let text = format!("worktree {path}\n{state}{mark}\n");
            (WorktreeEntry { path, prunable }, text)
        })
}

proptest! {
    #[test]
    fn a_printed_worktree_list_reads_back(
        (first, first_text) in drawn_entry(),
        linked in prop::collection::vec(drawn_entry(), 0..4),
    ) {
        let (linked, texts): (Vec<_>, Vec<_>) = linked.into_iter().unzip();
        let text = first_text + &texts.concat();
        prop_assert_eq!(parse_worktree_list(&text), Some(WorktreeList { first, linked }));
    }
}
