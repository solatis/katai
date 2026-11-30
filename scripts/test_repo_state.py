"""Tests of repo_state.py, with temporary repositories and a stand-in for gh."""

import datetime
import itertools
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state as rs  # noqa: E402

# The environment of every git command of a test, so that the user's own git
# configuration and global ignore file change nothing, such as a rewrite of
# github.com addresses or a line that ignores `.katai/`. git reads that ignore
# file under XDG_CONFIG_HOME, and no file lies under the null device.
ISOLATED = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
            "XDG_CONFIG_HOME": os.devnull,
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com"}
# Any fixed date: the window of history counts back from it.
TODAY = datetime.date(2026, 11, 29)
# The three merge styles that merge_style of repo_state.py tells apart.
STYLES = ("squash", "fast-forward", "merge commit")


def git_in(repo, *args):
    """Run git in `repo` without the user's configuration and return its stripped stdout."""
    return subprocess.run(["git"] + list(args), cwd=repo, env=dict(os.environ, **ISOLATED),
                          check=True, capture_output=True, text=True).stdout.strip()


def ssh_stand_in(served):
    """Return an ssh command that runs git's command in `served` and ignores the host.

    git calls it as `<command> <host> "git-upload-pack '<owner>/<repo>.git'"`,
    so a bare repository at `served/<owner>/<repo>.git` answers every GitHub
    address that names that path, on any host. The command runs as
    `git upload-pack`, which needs no `git-upload-pack` on PATH.
    """
    return "sh -c 'cd \"$0\" && eval \"git ${2#git-}\"' '%s'" % served


class Served:
    """A bare repository that answers a GitHub address, and the clones that reach it there.

    The bare repository serves a commit by its name, as GitHub does.
    """

    def __init__(self, root, address, path="owner/repo"):
        self.root, self.address = root, address
        self.served = os.path.join(root, "served")
        bare = os.path.join(self.served, path + ".git")
        os.makedirs(bare)
        git_in(bare, "init", "-q", "--bare", "-b", "main")
        git_in(bare, "config", "uploadpack.allowAnySHA1InWant", "true")
        seed = self.clone("seed")
        git_in(seed, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(seed, "push", "-q", "origin", "HEAD:main")

    def clone(self, name):
        """Return a new clone of the address, which reaches the bare repository through ssh."""
        ssh = ssh_stand_in(self.served)
        git_in(self.root, "-c", "core.sshCommand=" + ssh, "-c", "ssh.variant=simple",
               "clone", "-q", self.address, name)
        work = os.path.join(self.root, name)
        git_in(work, "config", "core.sshCommand", ssh)
        git_in(work, "config", "ssh.variant", "simple")
        return work


def merged_pr(number, style, checks=True):
    """Return a merged pull request as the MERGED_QUERY of repo_state.py reads it."""
    head = "%040x" % number
    merge = {"squash": ("%040x" % (number + 1000), 1), "fast-forward": (head, 1),
             "merge commit": ("%040x" % (number + 2000), 2)}[style]
    return {"number": number, "title": "feat(x): change %d" % number,
            "headRefName": "change-%d" % number, "headRefOid": head,
            "mergeCommit": {"oid": merge[0], "parents": {"totalCount": merge[1]}},
            "commits": {"nodes": [{"commit": {"statusCheckRollup":
                                              {"state": "SUCCESS"} if checks else None}}]}}


class FakeGh:
    """Answers the gh calls of both scripts from fixed data, and records each with its GH_HOST.

    Every other command runs for real, with the user's git configuration left out.
    """

    def __init__(self, logged_in=(), merged=(), open_prs=()):
        self.logged_in, self.merged, self.open_prs = set(logged_in), list(merged), list(open_prs)
        self.calls = []

    def graphql(self, query):
        if "states: MERGED" in query:
            return {"repository": {"pullRequests": {"nodes": self.merged}}}
        if "viewer" in query:
            return {"viewer": {"login": "someone"}, "open": {"nodes": []},
                    "merged": {"nodes": []}}
        return {"repository": {"milestones": {"totalCount": 0}}, "opened": {"issueCount": 0},
                "closed": {"issueCount": 0}, "both": {"issueCount": 0}}

    def answer(self, args):
        if args[:2] == ["config", "get"]:
            if args[args.index("-h") + 1] in self.logged_in:
                return 0, "someone\n", ""
            return 1, "", 'could not find key "user"\n'
        if args[:2] == ["api", "user"]:
            return 0, "someone\n", ""
        if args[:2] == ["api", "graphql"]:
            query = next(a for a in args if a.startswith("query="))
            return 0, json.dumps({"data": self.graphql(query)}), ""
        if args[:2] == ["pr", "list"]:
            return 0, json.dumps(self.open_prs if "open" in args else []), ""
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            self.calls.append((args[1:], env.get("GH_HOST")))
            return self.answer(args[1:])
        return rs.run(args, cwd, seconds, dict(env, **ISOLATED))


def labels(lines):
    """Return the labels of the lines in order, each run of one label once."""
    return [k for k, _ in itertools.groupby(line.partition(":")[0] for line in lines)]


class OriginAddress(unittest.TestCase):
    def test_the_three_forms_of_github_com(self):
        for url in ("git@github.com:Owner/Repo.git", "https://github.com/owner/repo",
                    "ssh://git@github.com/owner/repo.git/", " https://GitHub.com/owner/repo.git\n"):
            self.assertEqual(rs.origin_address(url), ("github.com", "owner/repo"), url)

    def test_another_host_in_each_form(self):
        for url in ("git@ghe.example.com:owner/repo.git", "https://ghe.example.com/owner/repo",
                    "ssh://git@ghe.example.com:2222/owner/repo.git"):
            self.assertEqual(rs.origin_address(url), ("ghe.example.com", "owner/repo"), url)

    def test_addresses_outside_the_forms(self):
        for url in ("git@..:owner/repo", "https://../owner/repo", "git@host:owner",
                    "git@host:owner/repo/more", "https://host/owner/..", "file:///srv/owner/repo",
                    "/srv/owner/repo", "https://user@host/owner/repo", "git@host_1:owner/repo"):
            self.assertIsNone(rs.origin_address(url), url)


class StateFolders(unittest.TestCase):
    def test_one_folder_per_host(self):
        self.assertEqual(rs.state_lines("/h", "github.com", "owner/repo"), [
            "plans: /h/.local/state/katai/github.com/owner/repo/plans",
            "lessons: /h/.local/state/katai/github.com/owner/repo/lessons",
            "worktrees: /h/.local/state/katai/github.com/owner/repo/worktrees"])
        self.assertEqual(rs.state_lines("/h", "ghe.example.com", "owner/repo")[0],
                         "plans: /h/.local/state/katai/ghe.example.com/owner/repo/plans")


class MergeStyle(unittest.TestCase):
    def test_the_style_of_more_than_half(self):
        # Each draw gives one style more than half of the pull requests and
        # spreads the rest over the other styles, or spreads them all so that
        # no style has more than half.
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        for _ in range(200):
            n = rng.randint(1, 30)
            top = rng.choice(STYLES)
            if rng.random() < 0.5:
                k = rng.randint(n // 2 + 1, n)
                styles = [top] * k + [rng.choice([s for s in STYLES if s != top])
                                      for _ in range(n - k)]
                expected = "merge style: " + top
            else:
                styles = [STYLES[i % 3] for i in range(n)] if n > 2 else []
                expected = None
            rng.shuffle(styles)
            line = rs.format_merge_style([merged_pr(i, s) for i, s in enumerate(styles)])
            if expected:
                self.assertEqual(line, expected, "seed %d" % seed)
            else:
                self.assertTrue(line.startswith("merge style: unknown ("), "seed %d" % seed)

    def test_half_is_no_majority(self):
        prs = [merged_pr(1, "squash"), merged_pr(2, "fast-forward")]
        self.assertTrue(rs.format_merge_style(prs).startswith("merge style: unknown ("))

    def test_a_pull_request_without_a_merge_commit_is_not_counted(self):
        prs = [merged_pr(1, "fast-forward"), dict(merged_pr(2, "squash"), mergeCommit=None)]
        self.assertEqual(rs.format_merge_style(prs), "merge style: fast-forward")
        self.assertTrue(rs.format_merge_style([]).startswith("merge style: unknown ("))

    def test_the_counts_line_keeps_its_form(self):
        prs = [merged_pr(1, "squash"), merged_pr(2, "merge commit")]
        self.assertEqual(rs.format_merge(prs),
                         "merge: squash 1, fast-forward 0, merge commit 1 (of 2)")


class CiLine(unittest.TestCase):
    CHECKED = ([merged_pr(1, "squash"), merged_pr(2, "squash"),
                merged_pr(3, "squash", checks=False)], None)

    def test_the_files_name_the_ci(self):
        self.assertEqual(rs.format_ci(["ci.yml", "a.yaml"], True, self.CHECKED),
                         "ci: github-actions (a.yaml, ci.yml), buildkite")
        self.assertEqual(rs.format_ci([], True, (None, "gh: down")), "ci: buildkite")

    def test_checks_on_most_merged_pull_requests(self):
        self.assertEqual(rs.format_ci([], False, self.CHECKED),
                         "ci: pull request checks (2 of 3 merged)")

    def test_checks_on_half_or_fewer(self):
        prs = [merged_pr(1, "squash"), merged_pr(2, "squash", checks=False)]
        self.assertEqual(rs.format_ci([], False, (prs, None)), "ci: none")
        self.assertEqual(rs.format_ci([], False, ([], None)), "ci: none")

    def test_no_files_and_no_pull_requests_read(self):
        self.assertEqual(rs.format_ci([], False, (None, "gh: down")), "ci: unknown (gh: down)")


class ExcludeState(unittest.TestCase):
    def test_the_exit_status_of_check_ignore_decides(self):
        rows = {"ignored": ((0, "", ""), "yes"),
                "not ignored": ((1, "", ""), "no")}
        for name, (result, state) in rows.items():
            with self.subTest(name):
                self.assertEqual(rs.exclude_state(result), state)

    def test_a_failed_call_is_unknown(self):
        rows = {"git error": (128, "", "fatal: not a git repository\n"),
                "timeout": (None, "", "git timed out after 20 s")}
        for name, result in rows.items():
            with self.subTest(name):
                self.assertTrue(rs.exclude_state(result).startswith("unknown ("))


class Failure(unittest.TestCase):
    def test_the_reason_is_one_short_line(self):
        line = rs.failure("KeyError: 'a'\nsecond line" + "x" * 300)
        self.assertEqual(line.splitlines(), [line])
        self.assertTrue(line.startswith("repo_state: unknown (KeyError: 'a' second line"), line)
        self.assertLessEqual(len(line), len("repo_state: unknown ()") + rs.REASON_CHARS)


class Scratch(unittest.TestCase):
    """A temporary folder with a home folder of its own."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = os.path.realpath(self.tmp.name)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)

    def tearDown(self):
        self.tmp.cleanup()

    def report(self, cwd, gh, execute=None, with_note=False):
        return rs.report_or_failure(cwd, self.home, TODAY, time.monotonic() + rs.SCRIPT_SECONDS,
                                    execute or gh.execute, with_note)


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class StopLines(Scratch):
    """Each run that cannot print every line prints one line that the stage rules list."""

    def repository(self, name, origin=None):
        work = os.path.join(self.root, name)
        os.makedirs(work)
        git_in(work, "init", "-q", "-b", "main")
        # A fetch of origin fails at once and never reaches the network.
        git_in(work, "config", "core.sshCommand", "false")
        if origin:
            git_in(work, "remote", "add", "origin", origin)
        return work

    def test_no_repository(self):
        os.makedirs(os.path.join(self.root, "plain"))
        self.assertEqual(self.report(os.path.join(self.root, "plain"), FakeGh()),
                         [rs.NO_REPOSITORY])

    def test_the_home_folder_as_repository(self):
        git_in(self.home, "init", "-q")
        self.assertEqual(self.report(self.home, FakeGh()), [rs.NO_REPOSITORY])

    def test_a_bare_main_checkout(self):
        bare = os.path.join(self.root, "bare.git")
        os.makedirs(bare)
        git_in(bare, "init", "-q", "--bare")
        self.assertEqual(self.report(bare, FakeGh()), [rs.BARE_MAIN])

    def test_an_origin_on_no_github_host(self):
        for origin in (None, "https://gitlab.com/owner/repo.git", "/srv/owner/repo.git",
                       "git@ghe.example.com:owner/repo.git"):
            work = self.repository("w%d" % len(os.listdir(self.root)), origin)
            self.assertEqual(self.report(work, FakeGh(logged_in={"gitlab.org"})),
                             [rs.NO_GITHUB], origin)

    def test_git_that_cannot_run(self):
        work = self.repository("w")
        gh = FakeGh()

        def execute(args, cwd, seconds, env):
            if args[:2] == ["git", "worktree"]:
                return None, "", "git timed out after 20 s"
            return gh.execute(args, cwd, seconds, env)
        self.assertEqual(self.report(work, gh, execute),
                         ["repo_state: unknown (git timed out after 20 s)"])

    def test_an_error_of_the_script(self):
        work = self.repository("w", "git@github.com:owner/repo.git")

        def execute(args, cwd, seconds, env):
            if args[0] == "gh":
                raise ValueError("login\nmore")
            return rs.run(args, cwd, seconds, dict(env, **ISOLATED))
        self.assertEqual(self.report(work, FakeGh(), execute),
                         ["repo_state: unknown (ValueError: login more)"])


@unittest.skipUnless(shutil.which("git") and shutil.which("sh"), "git or sh is not on PATH")
class FullReport(Scratch):
    LABELS = ["checkout", "github", "host", "plans", "lessons", "worktrees", "owner", "base",
              "base vs origin", "tracked changes", "untracked", "merge", "merge style", "recent",
              "ci", "milestones", "issues", "item keys", "release candidates", "branch",
              "pull request", "approvals", "plan", "records", "root AGENTS.md", "submodules",
              "local note"]
    MERGED = [merged_pr(3, "squash"), merged_pr(2, "squash"), merged_pr(1, "fast-forward")]

    def test_github_com(self):
        work = Served(self.root, "git@github.com:owner/repo.git").clone("work")
        gh = FakeGh(merged=self.MERGED)
        lines = self.report(work, gh)
        self.assertEqual(labels(lines), self.LABELS, "\n".join(lines))
        state = os.path.join(self.home, ".local", "state", "katai", "github.com", "owner", "repo")
        for line in ("github: owner/repo", "host: github.com", "plans: " + state + "/plans",
                     "lessons: " + state + "/lessons", "worktrees: " + state + "/worktrees",
                     "base vs origin: 0 0", "merge style: squash",
                     "ci: pull request checks (3 of 3 merged)"):
            self.assertIn(line, lines)
        self.assertEqual({host for _, host in gh.calls}, {"github.com"})

    def test_another_github_host(self):
        work = Served(self.root, "git@ghe.example.com:owner/repo.git").clone("work")
        gh = FakeGh(logged_in={"ghe.example.com"}, merged=self.MERGED)
        lines = self.report(work, gh)
        self.assertEqual(labels(lines), self.LABELS, "\n".join(lines))
        self.assertIn("host: ghe.example.com", lines)
        self.assertIn("plans: " + os.path.join(self.home, ".local", "state", "katai",
                                               "ghe.example.com", "owner", "repo", "plans"), lines)
        # The question whether the host is GitHub names the host itself; every
        # other gh call runs with GH_HOST set to it.
        self.assertEqual(gh.calls[0], (["config", "get", "-h", "ghe.example.com", "user"], None))
        self.assertEqual({host for _, host in gh.calls[1:]}, {"ghe.example.com"})


@unittest.skipUnless(shutil.which("git") and shutil.which("sh"), "git or sh is not on PATH")
class LocalNote(Scratch):
    """Every stage gets the note's state, and only the seed's stages get its text."""

    TEXT = "The merge style is squash.\n`release-2.x` takes no merges.\n"

    def setUp(self):
        super().setUp()
        self.served = Served(self.root, "git@github.com:owner/repo.git")
        self.work = self.served.clone("work")

    def write(self, relative, text, checkout=None):
        path = os.path.join(checkout or self.work, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)
        return path

    def exclude(self, line, checkout=None):
        with open(os.path.join(checkout or self.work, ".git", "info", "exclude"), "a") as f:
            f.write(line + "\n")

    def test_only_the_seed_gets_the_project_seed_line_where_no_note_exists(self):
        lines = self.report(self.work, FakeGh())
        self.assertEqual(lines[-1], "local note: none", "\n".join(lines))
        lines = self.report(self.work, FakeGh(), with_note=True)
        self.assertEqual(lines[-2:], ["local note: none", rs.PROJECT_SEED_LINE], "\n".join(lines))

    def test_git_decides_whether_the_note_is_excluded(self):
        rows = {"folder line in the exclude file": (self.exclude, "yes"),
                "folder line in .gitignore": (
                    lambda line, c: self.write(".gitignore", line + "\n", c), "yes"),
                "no ignore line": (lambda line, c: None, "no")}
        for n, (name, (ignore, excluded)) in enumerate(rows.items()):
            with self.subTest(name):
                checkout = self.served.clone("row-%d" % n)
                path = self.write(os.path.join(".katai", "AGENTS.md"), self.TEXT, checkout)
                ignore(".katai/", checkout)
                lines = self.report(checkout, FakeGh())
                self.assertEqual(lines[-1], "local note: %s (excluded %s)" % (path, excluded))

    def test_a_linked_worktree_reads_the_ignore_lines_of_the_main_checkout(self):
        path = self.write(os.path.join(".katai", "AGENTS.md"), self.TEXT)
        # The `.gitignore` is untracked, so the branch of the linked worktree
        # has none, and only the main checkout's file can ignore the note.
        self.write(".gitignore", ".katai/\n")
        linked = os.path.join(self.root, "linked")
        git_in(self.work, "worktree", "add", "-q", "-b", "other", linked)
        lines = self.report(linked, FakeGh())
        self.assertEqual(lines[-1], "local note: %s (excluded yes)" % path)

    def test_a_stage_gets_the_state_and_not_the_text(self):
        path = self.write(os.path.join(".katai", "AGENTS.md"), self.TEXT)
        self.exclude(".katai/AGENTS.md")
        lines = self.report(self.work, FakeGh())
        self.assertEqual(lines[-1], "local note: %s (excluded yes)" % path)
        self.assertFalse([line for line in lines if "release-2.x" in line], "\n".join(lines))

    def test_the_seed_gets_the_text_last(self):
        path = self.write(os.path.join(".katai", "AGENTS.md"), self.TEXT)
        lines = self.report(self.work, FakeGh(), with_note=True)
        self.assertEqual(lines[-3:], ["local note: %s (excluded no)" % path,
                                      "local note text:", self.TEXT])

    def test_a_linked_worktree_reads_the_note_of_the_main_checkout(self):
        path = self.write(os.path.join(".katai", "AGENTS.md"), self.TEXT)
        self.exclude(".katai/AGENTS.md")
        linked = os.path.join(self.root, "linked")
        git_in(self.work, "worktree", "add", "-q", "-b", "other", linked)
        lines = self.report(linked, FakeGh(), with_note=True)
        self.assertEqual(lines[-3:], ["local note: %s (excluded yes)" % path,
                                      "local note text:", self.TEXT])

    def test_an_earlier_note_is_named_for_the_seed_to_move(self):
        earlier = self.write(os.path.join(".claude", "AGENTS.md"), self.TEXT)
        self.exclude(".claude/AGENTS.md")
        state = "local note: none (earlier note at %s)" % earlier
        self.assertEqual(self.report(self.work, FakeGh())[-1], state)
        self.assertEqual(self.report(self.work, FakeGh(), with_note=True)[-3:],
                         [state, "local note text:", self.TEXT])

    def test_the_current_note_wins_over_an_earlier_one(self):
        self.write(os.path.join(".claude", "AGENTS.md"), "old\n")
        path = self.write(os.path.join(".katai", "AGENTS.md"), self.TEXT)
        lines = self.report(self.work, FakeGh(), with_note=True)
        self.assertEqual(lines[-3:], ["local note: %s (excluded no)" % path,
                                      "local note text:", self.TEXT])


if __name__ == "__main__":
    unittest.main()
