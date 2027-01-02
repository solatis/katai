//! The tests of `katai work-item push`. Each runs on a scratch repository of the real `git`,
//! whose `origin` is a bare repository, and against a katai server that the test starts. Only the
//! pull requests are handed in, because each run would otherwise open, merge and close some on a
//! real host.
//!
//! Most rows begin with `start_stack`. It makes the work item `a` with the branch `low`, which
//! has two commits, and on it `b` with the branch `up`, which has one. It returns the commits of
//! `low`, and leaves `up` checked out in the worktree.

use super::*;
use crate::check_command::tests::{CHECKS_OF_TESTS, Scene, SceneRow, commit_file, run_rows};
use crate::code_host::PullRequestReadError;
use crate::command_context::read_work_items_and_plans;
use crate::event::{CheckFindingCounts, WorkItemStatus};
use crate::git_queries::find_commit;
use crate::repository_location::tests::{fail_git, run_git, write_file};
use crate::repository_state::{ChecksState, PullRequest};
use crate::stage_calls::tests::log_lines;
use crate::work_item_command::read_report_input;
use crate::work_item_command::tests::{
    branch, expect_in, merged_pull_request, open_pull_request, slug, write_hook,
};
use std::cell::RefCell;

/// What the host answers where somebody asks it for a pull request.
enum HostAnswer<'a> {
    /// It has these pull requests, each with its branch.
    PullRequests(&'a [(&'a str, PullRequest)]),
    /// katai cannot ask it.
    Unreadable,
    /// The repository of `origin` is a fork.
    Fork,
}

impl HostAnswer<'_> {
    fn read(&self, branch: &BranchName) -> Result<Option<PullRequest>, PullRequestReadError> {
        match self {
            Self::PullRequests(all) => {
                let found = all.iter().find(|(name, _)| *name == branch.to_string());
                Ok(found.map(|(_, p)| p.clone()))
            }
            Self::Unreadable => Err(PullRequestReadError::NoRemoteRepository),
            Self::Fork => Err(PullRequestReadError::OriginIsFork {
                full_name: "octocat/hello-world".to_owned(),
            }),
        }
    }
}

/// Returns what a push gives where the pull request goes into `base` and is not there yet.
fn open_into(base: &str) -> PullRequestAction {
    PullRequestAction::Open { base: branch(base) }
}

/// Returns what a push gives where the open pull request needs the base `base` and keeps its
/// text.
fn move_to(base: &str) -> PullRequestAction {
    PullRequestAction::Update {
        base: Some(branch(base)),
        body_file: None,
    }
}

/// Checks that `action` asks the session for the pull request into `base`, and that the reason
/// has `words`.
fn expect_request(action: &PullRequestAction, expected_base: &str, words: &str) {
    let PullRequestAction::AskSession { base, reason } = action else {
        panic!("{action:?}");
    };
    assert_eq!(*base, branch(expected_base));
    expect_in(reason, &[words]);
}

/// The host has no pull request.
const NO_PULL_REQUEST: HostAnswer = HostAnswer::PullRequests(&[]);

impl Scene {
    fn push_call(&self, slug: &str) -> PushWorkItemCall {
        PushWorkItemCall {
            work_unit_number: self.unit.number,
            work_item: Slug::parse(slug).unwrap(),
            body_file: None,
            are_commits_confirmed: false,
        }
    }

    /// Pushes the work item of `c` as the session that holds the unit, where the host answers
    /// with `host`.
    fn push_as_called(
        &self,
        c: &PushWorkItemCall,
        host: &HostAnswer,
        report_line: impl Fn(&str),
    ) -> Result<BranchPushOutcome, PushWorkItemError> {
        let i = self.input_of("s1");
        let cx = load_command_context(&i).unwrap();
        let data_folder = self.paths.data_folder();
        let read = |branch: &BranchName, _opened_since| host.read(branch);
        let number = self.unit.number;
        let input = read_report_input(&cx, data_folder, CHECKS_OF_TESTS, number, read).unwrap();
        let (w, h) = find_work_item_and_plan(&input, number, &c.work_item).unwrap();
        check_and_push_branch(&cx, i.folder, &input, (&w, &h), c, report_line)
    }

    /// Pushes `slug`, checks that nothing went wrong and that the call names exactly the commits
    /// `gone` as gone, and returns what happened.
    fn push_without(&self, slug: &str, host: &HostAnswer, gone: &[&CommitId]) -> BranchPushOutcome {
        let lines = RefCell::new(Vec::new());
        let report_line = |line: &str| lines.borrow_mut().push(line.to_owned());
        let o = self
            .push_as_called(&self.push_call(slug), host, report_line)
            .unwrap();
        assert_eq!(o.warnings, Vec::<String>::new());
        let lines = lines.into_inner();
        let named: Vec<&String> = lines.iter().filter(|l| l.contains("no longer")).collect();
        if gone.is_empty() {
            assert_eq!(named, Vec::<&String>::new());
        } else {
            let gone: Vec<&str> = gone.iter().map(|c| c.abbreviated()).collect();
            let end = format!("no longer has these commits: {}. ", gone.join(", "));
            assert_eq!(named.len(), 1);
            expect_in(named[0], &[&end]);
        }
        o
    }

    /// Pushes `slug`, checks that nothing went wrong and that the call names no commit as gone,
    /// and returns what happened.
    fn push(&self, slug: &str, host: &HostAnswer) -> BranchPushOutcome {
        self.push_without(slug, host, &[])
    }

    fn origin_folder(&self) -> PathBuf {
        self.main.with_file_name("origin.git")
    }

    /// Returns the commit of `branch` on the remote itself, or `None` where it has none.
    fn find_remote_commit(&self, branch: &str) -> Option<CommitId> {
        let reference = format!("refs/heads/{branch}");
        find_commit(&self.git, &self.origin_folder(), &reference).unwrap()
    }

    /// Returns what a push that is refused must leave as it is: the branches of the remote with
    /// their commits, and the log of the unit.
    fn read_all_that_push_changes(&self) -> (String, Vec<String>) {
        let list = ["for-each-ref", "refs/heads"];
        let branches = self.git.read_text(&self.origin_folder(), &list).unwrap();
        (branches, log_lines(self.paths.data_folder(), &self.unit))
    }

    /// Makes the call `c`, checks that it fails and changes nothing, and returns its error.
    fn fail_push(&self, c: &PushWorkItemCall, host: &HostAnswer) -> PushWorkItemError {
        let before = self.read_all_that_push_changes();
        let e = self.push_as_called(c, host, |_| ()).unwrap_err();
        assert_eq!(self.read_all_that_push_changes(), before);
        e
    }

    /// Checks that a push of `slug` is refused for `expected`.
    fn expect_push_refusal(&self, slug: &str, host: &HostAnswer, expected: &PushWorkItemRefusal) {
        match self.fail_push(&self.push_call(slug), host) {
            PushWorkItemError::Refused(r) => assert_eq!(r, *expected),
            e => panic!("{e:?}"),
        }
    }

    /// Makes the whole call of the command as the session `session`, checks that it fails and
    /// changes nothing, and returns its error. A folder as `origin` names no repository on a
    /// host, so the call reads no pull request.
    fn fail_command(&self, session: &str, slug: &str) -> PushWorkItemError {
        let before = self.read_all_that_push_changes();
        let i = self.input_of(session);
        let e = push_work_item(&i, CHECKS_OF_TESTS, &self.push_call(slug), |_| ()).unwrap_err();
        assert_eq!(self.read_all_that_push_changes(), before);
        e
    }

    /// Checks that a push of `a` fails with the words of a hook, which are `a reason` and
    /// `one more`.
    fn expect_words_of_hook(&self) {
        let e = self.fail_push(&self.push_call("a"), &NO_PULL_REQUEST);
        assert!(matches!(e, PushWorkItemError::Push { .. }), "{e:?}");
        expect_in(&e.to_string(), &["a reason; ", "one more"]);
        assert!(!e.to_string().contains("step 1"), "{e}");
        assert_eq!(e.to_string().lines().count(), 1);
    }
}

/// The shell commands of a hook that refuses a push. It prints more lines than the error has.
const REFUSING_HOOK: &str = "for n in 1 2 3 4 5 6; do echo \"step $n\" >&2; done\n\
    echo 'a reason' >&2\necho 'one more' >&2\nexit 1";

/// The rows on a push that goes through.
const PUSH_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "a first push, a second call and a new commit",
        run: |s| {
            let [_, low] = s.start_stack();
            let o = s.push("a", &NO_PULL_REQUEST);
            assert!(o.was_pushed);
            assert_eq!(o.pull_request, open_into("main"));
            assert_eq!(s.find_remote_commit("low"), Some(low.clone()));
            // No check was prepared, so there are no findings to count.
            let pushed = |commit| WorkItemActivity::Pushed {
                commit,
                findings: None,
            };
            assert_eq!(s.activities(), [pushed(low.clone())]);

            let lines = RefCell::new(Vec::new());
            let o = s
                .push_as_called(&s.push_call("a"), &NO_PULL_REQUEST, |line| {
                    lines.borrow_mut().push(line.to_owned());
                })
                .unwrap();
            assert!(!o.was_pushed);
            assert_eq!(s.activities(), [pushed(low.clone())]);
            let [line] = &lines.into_inner()[..] else {
                panic!("the call waits once, for the fetch");
            };
            expect_in(line, &["git fetches `low`"]);

            s.git_in_worktree(&["switch", "-q", "low"]);
            let next = commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            let host = [("low", open_pull_request("main", ChecksState::Passed))];
            let o = s.push("a", &HostAnswer::PullRequests(&host));
            assert!(o.was_pushed);
            assert_eq!(o.pull_request, PullRequestAction::Keep);
            assert_eq!(s.find_remote_commit("low"), Some(next.clone()));
            assert_eq!(s.activities(), [pushed(low), pushed(next)]);
        },
    },
    SceneRow {
        name: "the pull request of the upper one goes into the branch of the lower one",
        run: |s| {
            s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            let o = s.push("b", &NO_PULL_REQUEST);
            assert_eq!(o.pull_request, open_into("low"));
            assert!(!o.has_conflict);

            write_file(&s.main, "body.md", "the text\n");
            let body_file = Some(s.main.join("body.md"));
            let call = PushWorkItemCall {
                body_file: body_file.clone(),
                ..s.push_call("b")
            };
            let host = [("up", open_pull_request("low", ChecksState::Passed))];
            let host = HostAnswer::PullRequests(&host);
            let o = s.push_as_called(&call, &host, |_| ()).unwrap();
            assert!(!o.was_pushed);
            let base = None;
            let expected = PullRequestAction::Update { base, body_file };
            assert_eq!(o.pull_request, expected);
        },
    },
    SceneRow {
        name: "the branch conflicts with the one below",
        run: |s| {
            s.start_stack();
            commit_file(&s.git, &s.worktree, "shared.rs", "fn up() {}\n");
            s.git_in_worktree(&["switch", "-q", "low"]);
            commit_file(&s.git, &s.worktree, "shared.rs", "fn low() {}\n");
            s.push("a", &NO_PULL_REQUEST);
            let o = s.push("b", &NO_PULL_REQUEST);
            assert!(o.has_conflict);
        },
    },
    SceneRow {
        name: "`origin` is a fork",
        run: |s| {
            s.start_stack();
            // The lower one is not pushed, and nothing there depends on it.
            let o = s.push("b", &HostAnswer::Fork);
            expect_request(&o.pull_request, "main", "octocat/hello-world");
        },
    },
    SceneRow {
        name: "gh would take the name of the branch for the number of a pull request",
        run: |s| {
            s.set_status("a", WorkItemStatus::Approved);
            for name in ["412", "#412"] {
                s.git_in_worktree(&["switch", "-q", "-c", name, "origin/main"]);
                commit_file(&s.git, &s.worktree, "low.rs", "fn low() {}\n");
                s.write_plan_with_needs("a", name, "main", "none");
                // gh opens a pull request with an option that takes only a branch. It looks for
                // an open one by a word that can also be a number.
                let o = s.push("a", &NO_PULL_REQUEST);
                assert_eq!(o.pull_request, open_into("main"));
                let host = [(name, open_pull_request("main", ChecksState::Passed))];
                let o = s.push("a", &HostAnswer::PullRequests(&host));
                expect_request(&o.pull_request, "main", name);
            }
        },
    },
    SceneRow {
        name: "the command asks the session for a pull request that katai cannot read",
        run: |s| {
            s.start_stack();
            s.set_setting("pull_request_body_format: one sentence");
            write_file(&s.main, "body.md", "the text\n");
            let body_file = s.main.join("body.md");
            let i = s.input_of("s1");
            let push = |c: &PushWorkItemCall| {
                let o = push_work_item(&i, CHECKS_OF_TESTS, c, |_| ()).unwrap();
                assert_eq!(o.pull_request_error, None);
                o.text
            };
            let text = push(&s.push_call("a"));
            expect_in(
                &text,
                &[
                    "the branch `low`, the base `main` and the title \"a title\". Ask no reviewer.",
                    "The repository asks for this: one sentence",
                ],
            );
            assert!(!text.contains("First see"), "{text}");
            let with_text = PushWorkItemCall {
                body_file: Some(body_file.clone()),
                ..s.push_call("b")
            };
            let text = push(&with_text);
            let file = format!("the text in {}", body_file.display());
            let lower = "First see that the pull request of `a` goes into `main`.";
            expect_in(&text, &[lower, "the base `low`", &file]);
            assert!(!text.contains("one sentence"), "{text}");
        },
    },
    SceneRow {
        name: "a reviewed work item is rebased and pushed",
        run: |s| {
            s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            // `up` keeps the old copies of the commits, and they are no reason for a refusal.
            s.set_status("a", WorkItemStatus::Reviewed);
            s.push_to_main("other.rs", "low");
            s.git_in_worktree(&["rebase", "-q", "origin/main"]);
            let host = [("low", open_pull_request("main", ChecksState::Passed))];
            assert!(s.push("a", &HostAnswer::PullRequests(&host)).was_pushed);
            assert_eq!(s.find_remote_commit("low"), Some(s.head_of("low")));
            let cx = load_command_context(&s.input_of("s1")).unwrap();
            let (unit, _) = read_work_items_and_plans(&cx, s.unit.number).unwrap();
            let status = unit.work_items.iter().find(|w| w.slug == slug("a"));
            assert_eq!(status.unwrap().status, Some(WorkItemStatus::Reviewed));
        },
    },
    SceneRow {
        name: "the session took a pushed commit back",
        run: |s| {
            let [first, second] = s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["reset", "-q", "--hard", "low~1"]);
            s.push_without("a", &NO_PULL_REQUEST, &[&second]);
            assert_eq!(s.find_remote_commit("low"), Some(first));
        },
    },
    SceneRow {
        name: "a rebase lost one commit and edited another",
        run: |s| {
            let [lost, _] = s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.push_to_main("other.rs", "low");
            s.git_in_worktree(&["rebase", "-q", "--onto", "origin/main", lost.as_str()]);
            write_file(&s.worktree, "low-2.rs", "fn lower() {}\n");
            s.git_in_worktree(&["commit", "-q", "-a", "--amend", "-m", "once more"]);
            s.push_without("a", &NO_PULL_REQUEST, &[&lost]);
        },
    },
    SceneRow {
        name: "nothing was pushed, and a commit that a reader was asked to read is gone",
        run: |s| {
            let [_, second] = s.start_stack();
            s.prepare_as("s1", "a", &["code-read"]).unwrap();
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["reset", "-q", "--hard", "low~1"]);
            s.push_without("a", &NO_PULL_REQUEST, &[&second]);
            // The log counts the findings of the checks that were prepared.
            let findings = Some(CheckFindingCounts::from_open_and_closed(0, 0));
            let commit = s.head_of("low");
            let pushed = WorkItemActivity::Pushed { commit, findings };
            assert_eq!(s.activities().last(), Some(&pushed));
        },
    },
    SceneRow {
        name: "the one below was merged by squash, and the branch was rebased after that",
        run: |s| {
            let [_, low] = s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.push("b", &NO_PULL_REQUEST);
            s.merge_low_by_squash();
            let merged = merged_pull_request("main", &s.head_of("origin/main"), 1);
            let host = [
                ("low", merged),
                ("up", open_pull_request("low", ChecksState::Passed)),
            ];
            s.git_in_worktree(&["rebase", "-q", "--onto", "origin/main", low.as_str()]);
            // The branch no longer has the commits of `a`, and `push` checks that none of them
            // is named as gone.
            s.push("b", &HostAnswer::PullRequests(&host));
        },
    },
    SceneRow {
        name: "somebody deleted the branch on the remote, and the host cannot be asked",
        run: |s| {
            let [_, low] = s.start_stack();
            s.push("a", &HostAnswer::Unreadable);
            run_git(&s.git, &s.origin_folder(), &["branch", "-D", "low"]);
            let o = s.push("a", &HostAnswer::Unreadable);
            assert!(o.was_pushed);
            let PullRequestAction::AskSession { base, .. } = &o.pull_request else {
                panic!("{:?}", o.pull_request);
            };
            assert_eq!(*base, branch("main"));
            assert_eq!(s.find_remote_commit("low"), Some(low));
        },
    },
    SceneRow {
        name: "a call is refused after somebody deleted the branch, and the next one names what is gone",
        run: |s| {
            let [first, second] = s.start_stack();
            s.push("a", &HostAnswer::Unreadable);
            run_git(&s.git, &s.origin_folder(), &["branch", "-D", "low"]);
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["reset", "-q", "--hard", "origin/main"]);
            let refusal = PushWorkItemRefusal::NoOwnCommits {
                branch: branch("low"),
                base: branch("main"),
            };
            s.expect_push_refusal("a", &HostAnswer::Unreadable, &refusal);
            commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            s.push_without("a", &HostAnswer::Unreadable, &[&first, &second]);
        },
    },
    SceneRow {
        name: "somebody commits to the branch while git pushes it",
        run: |s| {
            let [_, low] = s.start_stack();
            s.git_in_worktree(&["switch", "-q", "low"]);
            let report_line = |line: &str| {
                if line.contains("git pushes") {
                    commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
                }
            };
            let o = s
                .push_as_called(&s.push_call("a"), &NO_PULL_REQUEST, report_line)
                .unwrap();
            assert_eq!(o.commit, low);
            assert_eq!(s.find_remote_commit("low"), Some(low));
        },
    },
    SceneRow {
        name: "the session puts its own commit on one of somebody else and rebases both",
        run: |s| {
            s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "--detach", "low"]);
            commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            s.git_in_worktree(&["push", "-q", "origin", "HEAD:refs/heads/low"]);
            s.git_in_worktree(&["switch", "-q", "low"]);
            commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            // The branch moves only when the rebase ends. So its reflog names a commit on top of
            // the one of somebody else, and never that one itself.
            s.git_in_worktree(&["rebase", "-q", "origin/low"]);
            s.push_to_main("other.rs", "low");
            s.git_in_worktree(&["rebase", "-q", "origin/main"]);
            s.push("a", &NO_PULL_REQUEST);
            assert_eq!(s.find_remote_commit("low"), Some(s.head_of("low")));
        },
    },
    SceneRow {
        name: "a clone of one branch pushes twice",
        run: |s| {
            s.start_stack();
            // With this setting of `git clone --single-branch`, git does not move `origin/low`
            // by itself after the first push, and would refuse the second one.
            let setting = "+refs/heads/main:refs/remotes/origin/main";
            run_git(&s.git, &s.main, &["config", "remote.origin.fetch", setting]);
            s.push("a", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["commit", "-q", "--amend", "-m", "once more"]);
            s.push("a", &NO_PULL_REQUEST);
            assert_eq!(s.find_remote_commit("low"), Some(s.head_of("low")));
        },
    },
];

/// Checks that a change of the order brings both branches of `start_stack` to the remote, each
/// after its rebase. Each work item has two commits, so that a rebase also moves one that is not
/// the head of its branch.
fn push_after_swap(s: &Scene) {
    // 1. We push both, and then `b` goes below `a`.
    // 2. No branch has moved yet, so each push is refused: `b` still has the commits of `a`, and
    //    `a` needs the new base of the pull request of `b` first.
    // 3. We rebase and push from the bottom up, first `b` and then `a`. Each pull request gets
    //    its new base.

    // 1. push both and change the order
    s.start_stack();
    commit_file(&s.git, &s.worktree, "up-2.rs", "fn up() {}\n");
    let old_low = s.head_of("low");
    s.push("a", &NO_PULL_REQUEST);
    s.push("b", &NO_PULL_REQUEST);
    s.swap_order();

    // 2. push before the rebase
    let host = [
        ("low", open_pull_request("main", ChecksState::Passed)),
        ("up", open_pull_request("low", ChecksState::Passed)),
    ];
    let host = HostAnswer::PullRequests(&host);
    let refusal = PushWorkItemRefusal::OtherWorkItemInBranch { other: slug("a") };
    s.expect_push_refusal("b", &host, &refusal);
    // git's record proves whose the commits are, so the word of the caller changes nothing.
    let confirmed = PushWorkItemCall {
        are_commits_confirmed: true,
        ..s.push_call("b")
    };
    let e = s.fail_push(&confirmed, &host);
    assert!(
        matches!(&e, PushWorkItemError::Refused(r) if *r == refusal),
        "{e:?}"
    );
    let refusal = PushWorkItemRefusal::LowerPullRequestHasOldBase {
        lower: slug("b"),
        base: branch("main"),
    };
    s.expect_push_refusal("a", &host, &refusal);

    // 3. rebase and push from the bottom up
    s.git_in_worktree(&["rebase", "-q", "--onto", "origin/main", old_low.as_str()]);
    assert_eq!(s.push("b", &host).pull_request, move_to("main"));
    assert_eq!(s.find_remote_commit("up"), Some(s.head_of("up")));
    let worktree = s.add_worktree_of_low();
    // `low` was cut from this commit, and `origin/main` still is at it.
    let base = s.base.as_str();
    run_git(&s.git, &worktree, &["rebase", "-q", "--onto", "up", base]);
    let host = [
        ("low", open_pull_request("main", ChecksState::Passed)),
        ("up", open_pull_request("main", ChecksState::Passed)),
    ];
    let o = s.push("a", &HostAnswer::PullRequests(&host));
    assert_eq!(o.pull_request, move_to("up"));
    assert_eq!(s.find_remote_commit("low"), Some(s.head_of("low")));
}

/// The rows on what a pull request would show, and on the work item below.
const STACK_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the order changed, and each work item is pushed before and after it moves",
        run: push_after_swap,
    },
    SceneRow {
        name: "the order changed, the passed one was rebased, and git lost its record",
        run: |s| {
            let [first, second] = s.start_stack();
            s.rebase_low_and_lose_record();
            s.swap_order();
            let refusal = PushWorkItemRefusal::PossibleOtherWorkItemCommits {
                commits: vec![(first, slug("a")), (second, slug("a"))],
            };
            s.expect_push_refusal("b", &NO_PULL_REQUEST, &refusal);
            let confirmed = PushWorkItemCall {
                are_commits_confirmed: true,
                ..s.push_call("b")
            };
            s.push_as_called(&confirmed, &NO_PULL_REQUEST, |_| ())
                .unwrap();
            assert_eq!(s.find_remote_commit("up"), Some(s.head_of("up")));
        },
    },
    SceneRow {
        name: "the one below was merged by squash, and the branch still has its commits",
        run: |s| {
            let [_, low] = s.start_stack();
            s.merge_low_by_squash();
            let merged = merged_pull_request("main", &s.head_of("origin/main"), 1);
            let host = [("low", merged)];
            let host = HostAnswer::PullRequests(&host);
            let refusal = PushWorkItemRefusal::OtherWorkItemInBranch { other: slug("a") };
            s.expect_push_refusal("b", &host, &refusal);
            s.git_in_worktree(&["rebase", "-q", "--onto", "origin/main", low.as_str()]);
            s.push("b", &host);
        },
    },
    SceneRow {
        name: "the host names a merge that the clone does not have",
        run: |s| {
            s.start_stack();
            let missing = CommitId::try_from("1".repeat(40)).unwrap();
            let host = [("low", merged_pull_request("main", &missing, 1))];
            let refusal = PushWorkItemRefusal::BaseNotFetched {
                base: branch("main"),
            };
            s.expect_push_refusal("b", &HostAnswer::PullRequests(&host), &refusal);
        },
    },
    SceneRow {
        name: "the only commit was taken back, and a new work item has none",
        run: |s| {
            s.start_stack();
            let refusal = |name: &str, base: &str| PushWorkItemRefusal::NoOwnCommits {
                branch: branch(name),
                base: branch(base),
            };
            s.push("a", &NO_PULL_REQUEST);
            s.push("b", &NO_PULL_REQUEST);
            s.git_in_worktree(&["reset", "-q", "--hard", "low"]);
            s.expect_push_refusal("b", &NO_PULL_REQUEST, &refusal("up", "low"));
            s.git_in_worktree(&["branch", "-q", "fresh", "origin/main"]);
            s.write_plan_with_needs("a", "fresh", "main", "none");
            s.expect_push_refusal("a", &NO_PULL_REQUEST, &refusal("fresh", "main"));
        },
    },
    SceneRow {
        name: "the one below is not pushed, or has a commit that is not pushed",
        run: |s| {
            s.start_stack();
            let refusal = PushWorkItemRefusal::LowerWorkItemNotPushed { lower: slug("a") };
            s.expect_push_refusal("b", &NO_PULL_REQUEST, &refusal);
            s.push("a", &NO_PULL_REQUEST);
            s.push("b", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "low"]);
            commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            // The branch does not have the new commit yet, so this push brings nothing of it.
            s.push("b", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "up"]);
            s.git_in_worktree(&["rebase", "-q", "low"]);
            s.expect_push_refusal("b", &NO_PULL_REQUEST, &refusal);
        },
    },
    SceneRow {
        name: "a work item above was started at a commit that a rebase made, and has none",
        run: |s| {
            s.start_stack();
            s.push_to_main("other.rs", "low");
            s.git_in_worktree(&["rebase", "-q", "origin/main"]);
            // `up` has no commit of its own, and `low` has one on top of it.
            s.git_in_worktree(&["branch", "-q", "--force", "up", "low~1"]);
            s.push("a", &NO_PULL_REQUEST);
        },
    },
    SceneRow {
        name: "a work item above was started at a commit that the host added, and has none",
        run: |s| {
            s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "--detach", "low"]);
            let of_host = commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            s.git_in_worktree(&["push", "-q", "origin", "HEAD:refs/heads/low"]);
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["merge", "-q", "--ff-only", "origin/low"]);
            s.git_in_worktree(&["branch", "-q", "--force", "up", "low"]);
            commit_file(&s.git, &s.worktree, "low-3.rs", "fn low() {}\n");
            // Nothing says on which of the two branches the commit belongs, so the agent looks.
            let refusal = PushWorkItemRefusal::PossibleOtherWorkItemCommits {
                commits: vec![(of_host, slug("b"))],
            };
            s.expect_push_refusal("a", &NO_PULL_REQUEST, &refusal);
            let confirmed = PushWorkItemCall {
                are_commits_confirmed: true,
                ..s.push_call("a")
            };
            s.push_as_called(&confirmed, &NO_PULL_REQUEST, |_| ())
                .unwrap();
            assert_eq!(s.find_remote_commit("low"), Some(s.head_of("low")));
        },
    },
];

/// The rows on a push that fails.
const PUSH_FAILURE_ROWS: &[SceneRow] = &[
    SceneRow {
        name: "the plan is not approved, with and without a skill for pull requests",
        run: |s| {
            s.start_stack();
            s.set_status("a", WorkItemStatus::Draft);
            let expected = PlanNotApproved {
                work_item: slug("a"),
                status: Some(WorkItemStatus::Draft),
            };
            for skill in ["none", "open-it"] {
                s.set_setting(&format!("pull_request_skill: {skill}"));
                match s.fail_command("s1", "a") {
                    PushWorkItemError::Refused(PushWorkItemRefusal::PlanNotApproved(e)) => {
                        assert_eq!(e, expected);
                    }
                    e => panic!("{e:?}"),
                }
            }

            // The loop left the skill `open-it` in the settings.
            s.set_status("a", WorkItemStatus::Approved);
            let i = s.input_of("s1");
            let before = s.read_all_that_push_changes();
            let output = push_work_item(&i, CHECKS_OF_TESTS, &s.push_call("a"), |_| ()).unwrap();
            let values = "the branch `low`, the base `main` and the title \"a title\".";
            expect_in(&output.text, &["the skill `open-it`", values]);
            assert_eq!(s.read_all_that_push_changes(), before);
            // The skill gets no work item that katai would refuse before the fetch.
            s.set_status("a", WorkItemStatus::Merged);
            match s.fail_command("s1", "a") {
                PushWorkItemError::Refused(PushWorkItemRefusal::WorkItemMerged { work_item }) => {
                    assert_eq!(work_item, slug("a"));
                }
                e => panic!("{e:?}"),
            }
            s.set_status("a", WorkItemStatus::Approved);

            s.set_setting("pull_request_skill: none");
            push_work_item(&i, CHECKS_OF_TESTS, &s.push_call("a"), |_| ()).unwrap();
            assert_eq!(s.find_remote_commit("low"), Some(s.head_of("low")));
        },
    },
    SceneRow {
        name: "another session holds the unit, or the file of the text or the branch is not there",
        run: |s| {
            s.plan_stack();
            let file = s.main.join("body.md");
            let call = PushWorkItemCall {
                body_file: Some(file.clone()),
                ..s.push_call("a")
            };
            match s.fail_push(&call, &NO_PULL_REQUEST) {
                PushWorkItemError::Refused(r) => {
                    assert_eq!(r, PushWorkItemRefusal::MissingBodyFile { file });
                }
                e => panic!("{e:?}"),
            }
            let e = s.fail_command("s2", "a");
            assert!(matches!(e, PushWorkItemError::Other(_)), "{e:?}");
            expect_in(&e.to_string(), &["s1"]);
            let refusal = PushWorkItemRefusal::NoBranch {
                branch: branch("low"),
            };
            s.expect_push_refusal("a", &NO_PULL_REQUEST, &refusal);
        },
    },
    SceneRow {
        name: "the pull request is merged or closed, or the status says that it is merged",
        run: |s| {
            s.start_stack();
            let merged = PushWorkItemRefusal::WorkItemMerged {
                work_item: slug("a"),
            };
            // Only the state of the pull request matters here, so any commit of the base will do.
            let host = [("low", merged_pull_request("main", &s.base, 1))];
            s.expect_push_refusal("a", &HostAnswer::PullRequests(&host), &merged);
            let closed = PullRequest {
                state: PullRequestState::Closed,
                ..open_pull_request("main", ChecksState::Passed)
            };
            let refusal = PushWorkItemRefusal::PullRequestClosed {
                branch: branch("low"),
            };
            let host = [("low", closed)];
            s.expect_push_refusal("a", &HostAnswer::PullRequests(&host), &refusal);
            s.set_status("a", WorkItemStatus::Merged);
            s.expect_push_refusal("a", &NO_PULL_REQUEST, &merged);
        },
    },
    SceneRow {
        name: "the plan names a base that the unit does not have",
        run: |s| {
            s.start_stack();
            s.write_plan_with_needs("b", "up", "lwo", "a");
            let refusal = PushWorkItemRefusal::UnknownBase {
                work_item: slug("b"),
                base: branch("lwo"),
            };
            s.expect_push_refusal("b", &NO_PULL_REQUEST, &refusal);
        },
    },
    SceneRow {
        name: "a rebase is open",
        run: |s| {
            s.write_plan_with_needs("a", "feed-a", "main", "none");
            s.set_status("a", WorkItemStatus::Approved);
            fail_git(&s.git, &s.worktree, &["rebase", "origin/feed-b"]);
            let e = s.fail_push(&s.push_call("a"), &NO_PULL_REQUEST);
            let PushWorkItemError::Refused(PushWorkItemRefusal::OperationInProgress {
                operation,
                ..
            }) = e
            else {
                panic!("{e:?}");
            };
            assert_eq!(operation, OperationInProgress::Rebase);
        },
    },
    SceneRow {
        name: "somebody else pushed a commit, and the session rewrote the branch",
        run: |s| {
            s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "--detach", "low"]);
            let other = commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            // git does not move `origin/low` for a push that names the folder.
            let url = s.origin_folder();
            s.git_in_worktree(&["push", "-q", url.to_str().unwrap(), "HEAD:refs/heads/low"]);
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["commit", "-q", "--amend", "-m", "once more"]);
            let refusal = PushWorkItemRefusal::UnknownRemoteCommits {
                branch: branch("low"),
                commits: vec![other],
            };
            s.expect_push_refusal("a", &NO_PULL_REQUEST, &refusal);
            // The first call fetched the commit, so `origin/low` is at it now. The second call
            // has to refuse the push all the same.
            s.expect_push_refusal("a", &NO_PULL_REQUEST, &refusal);
        },
    },
    SceneRow {
        name: "a hook on this machine refuses",
        run: |s| {
            s.start_stack();
            // The hook goes into `hooks` beside `.git`, where git finds it only by the setting.
            write_hook(&s.main, "pre-push", REFUSING_HOOK);
            let folder = s.main.join("hooks");
            let folder = folder.to_str().unwrap();
            run_git(&s.git, &s.main, &["config", "core.hooksPath", folder]);
            s.expect_words_of_hook();
        },
    },
    SceneRow {
        name: "a hook of the remote refuses",
        run: |s| {
            s.start_stack();
            write_hook(&s.origin_folder(), "pre-receive", REFUSING_HOOK);
            s.expect_words_of_hook();
        },
    },
    SceneRow {
        name: "somebody else pushes while the command waits for its own push",
        run: |s| {
            s.start_stack();
            s.git_in_worktree(&["switch", "-q", "--detach", "low"]);
            let other = commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            // git does not move `origin/low` for a push that names the folder, as it does not
            // where somebody else pushes from another machine.
            let url = s.origin_folder();
            let url = url.to_str().unwrap();
            // The command prints this line after its checks, directly before its own push.
            let report_line = |line: &str| {
                if line.contains("git pushes") {
                    let refspec = format!("{}:refs/heads/low", other.as_str());
                    run_git(&s.git, &s.worktree, &["push", "-q", url, &refspec]);
                }
            };
            let e = s
                .push_as_called(&s.push_call("a"), &NO_PULL_REQUEST, report_line)
                .unwrap_err();
            assert!(matches!(e, PushWorkItemError::Push { .. }), "{e:?}");
            assert_eq!(s.find_remote_commit("low"), Some(other));
            assert_eq!(s.activities(), []);
        },
    },
    SceneRow {
        name: "somebody else pushes during the call, and another worktree fetches it",
        run: |s| {
            s.start_stack();
            s.push("a", &NO_PULL_REQUEST);
            s.git_in_worktree(&["switch", "-q", "--detach", "low"]);
            let other = commit_file(&s.git, &s.worktree, "host.rs", "fn host() {}\n");
            s.git_in_worktree(&["switch", "-q", "low"]);
            s.git_in_worktree(&["commit", "-q", "--amend", "-m", "once more"]);
            let report_line = |line: &str| {
                if line.contains("git pushes") {
                    // This push moves `origin/low` too, as a fetch would.
                    let refspec = format!("{}:refs/heads/low", other.as_str());
                    run_git(&s.git, &s.worktree, &["push", "-q", "origin", &refspec]);
                }
            };
            let e = s
                .push_as_called(&s.push_call("a"), &NO_PULL_REQUEST, report_line)
                .unwrap_err();
            assert!(matches!(e, PushWorkItemError::Push { .. }), "{e:?}");
            assert_eq!(s.find_remote_commit("low"), Some(other));
        },
    },
];

#[test]
fn a_push_brings_the_branch_to_the_remote_or_changes_nothing() {
    run_rows(&[PUSH_ROWS, STACK_ROWS, PUSH_FAILURE_ROWS]);
}
