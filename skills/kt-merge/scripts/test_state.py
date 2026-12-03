"""Tests of state.py, with temporary repositories and a stand-in for gh."""

import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import state  # noqa: E402

# The environment of every git command of a test, so that the user's own git
# configuration and global ignore file change nothing. git reads that ignore
# file under XDG_CONFIG_HOME, and no file lies under the null device.
ISOLATED = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
            "XDG_CONFIG_HOME": os.devnull,
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com"}
ADDRESS = "git@github.com:owner/repo.git"


def git_in(repo, *args):
    """Run git in `repo` without the user's configuration and return its stripped stdout."""
    return subprocess.run(["git"] + list(args), cwd=repo, env=dict(os.environ, **ISOLATED),
                          check=True, capture_output=True, text=True).stdout.strip()


def ssh_stand_in(served):
    """Return an ssh command that runs git's command in `served` and ignores the host.

    git calls it as `<command> <host> "git-upload-pack '<owner>/<repo>.git'"`,
    so a bare repository at `served/<owner>/<repo>.git` answers the GitHub
    address that names that path.
    """
    return "sh -c 'cd \"$0\" && eval \"git ${2#git-}\"' '%s'" % served


def isolated(args, cwd, seconds, env):
    """Run a command as `state.run` does, with the user's git configuration left out."""
    return state.run(args, cwd, seconds, dict(env or {}, **ISOLATED))


def commit_file(repo, path, text, message):
    with open(os.path.join(repo, path), "w") as f:
        f.write(text)
    git_in(repo, "add", path)
    git_in(repo, "commit", "-q", "-m", message)


class FakeGh:
    """Answers the gh calls of the read from fixed data: a login, no merged
    pull request, no milestone, the owner's pull requests that `prs` holds and
    no open pull request.

    Every other command runs for real, with the user's git configuration left
    out.
    """

    def __init__(self, prs=()):
        self.prs = list(prs)

    def answer(self, args):
        if args[:2] == ["api", "user"]:
            return 0, "someone\n", ""
        if args[:1] == ["api"] and args[1].endswith("/milestones"):
            return 0, "0\n", ""
        if args[:2] == ["api", "graphql"]:
            query = next(a for a in args if a.startswith("query="))
            if "viewer" in query:
                data = {"viewer": {"login": "someone"}, "open": {"nodes": []}}
            else:
                data = {"repository": {"pullRequests": {"nodes": []}}}
            return 0, json.dumps({"data": data}), ""
        if args[:2] == ["pr", "list"]:
            return 0, json.dumps(self.prs), ""
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            return self.answer(args[1:])
        return isolated(args, cwd, seconds, env)


class Served:
    """A bare repository that answers the GitHub address, and its clones."""

    def __init__(self, root):
        self.root = root
        self.served = os.path.join(root, "served")
        bare = os.path.join(self.served, "owner", "repo.git")
        os.makedirs(bare)
        git_in(bare, "init", "-q", "--bare", "-b", "main")

    def clone(self, name):
        ssh = ssh_stand_in(self.served)
        git_in(self.root, "-c", "core.sshCommand=" + ssh, "-c", "ssh.variant=simple",
               "clone", "-q", ADDRESS, name)
        work = os.path.join(self.root, name)
        git_in(work, "config", "core.sshCommand", ssh)
        git_in(work, "config", "ssh.variant", "simple")
        return work


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class ReadStateTest(unittest.TestCase):
    # git runs for real in repositories that the test creates and removes,
    # behind an origin that a local bare repository serves.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="state-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.work = Served(self.root).clone("work")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(self.work, "push", "-q", "origin", "HEAD:main")
        git_in(self.work, "remote", "set-head", "origin", "main")
        plans = state.plans_dir(self.home, "github.com", "owner/repo")
        os.makedirs(plans)
        for name in ("landed", "never"):
            with open(os.path.join(plans, name + "-plan.md"), "w") as f:
                f.write("Status: approved\nBranch: %s\nBase: main\nMerge style: squash\n"
                        "Lands on: main, release-1\nReviewer: rev\n"
                        "Merge when: host rule, approved by reviewer\n" % name)

    def test_a_plan_whose_pull_request_merged_is_told_from_one_never_pushed(self):
        prs = [{"number": 7, "headRefName": "landed", "state": "MERGED"}]
        s = state.state_or_stop(self.work, self.home, FakeGh(prs).execute)
        by_name = {b["name"]: (b["state"], b["number"]) for b in s.branches}
        self.assertEqual(by_name["landed"], ("merged", 7))
        self.assertEqual(by_name["never"], ("no pull request", None))

    def test_an_origin_on_no_github_host_is_a_stop(self):
        git_in(self.work, "remote", "set-url", "origin", "git@gitlab.example:owner/repo.git")
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s, state.Stop(state.NO_GITHUB))

    def test_a_plan_keeps_the_header_lines_the_merge_acts_on(self):
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        plan = next(p for p in s.plans if p["Branch"] == "landed")
        self.assertEqual((plan["Merge style"], plan["Lands on"]), ("squash", "main, release-1"))
        self.assertEqual((plan["Reviewer"], plan["Merge when"]),
                         ("rev", "host rule, approved by reviewer"))
        self.assertEqual(plan["rule"], ["host rule", "approved by reviewer"])

    def write_manifest(self, text):
        """Write the manifest of the install below the home folder and return its path."""
        path = os.path.join(self.home, ".local", "state", "katai", "install.json")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)
        return path

    def test_the_read_holds_the_handover_tools_of_the_manifest(self):
        # The manifest has the shape that the installer writes. The read takes
        # only `handover_tool` of each agent, and the test writes the other
        # fields so that the manifest is one that an install leaves.
        self.write_manifest(json.dumps({"files": {}, "agents": {
            "claude": {"handover_tool": "tool-h", "allow": []}}}))
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s.handover_tools, {"claude": "tool-h"})

    def test_a_manifest_of_another_shape_stops_the_stage_with_its_path(self):
        # The agent's entry lacks `handover_tool`, which every entry of an
        # install's manifest holds.
        path = self.write_manifest('{"agents": {"claude": {}}}')
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertIsInstance(s, state.Stop)
        self.assertIn(path, s.reason)


class WithRuleTest(unittest.TestCase):
    def test_each_merge_when_line_gives_its_rule_or_its_refusal(self):
        reviewed = {"Reviewer": "rev"}
        rows = {
            # The two spaces show that a word loses the spaces around it.
            "the words of the line": ({"Merge when": "host rule, checks passed,  approved"},
                                      "none", ["host rule", "checks passed", "approved"]),
            "no line and no CI": ({}, "none", ["host rule"]),
            # An empty line asks for `host rule` alone, and CI adds nothing,
            # because only a plan without the line gets the default.
            "an empty line": ({"Merge when": ""}, "buildkite", ["host rule"]),
            "a line without `host rule`, with a word twice": (
                {"Merge when": "approved, approved"}, "none", ["host rule", "approved"]),
            "no line with CI": ({}, "buildkite", ["host rule", "checks passed"]),
            # A CI that could not be read counts as CI, so that no check is
            # left out.
            "no line and an unknown CI": ({}, "unknown (gh: x)", ["host rule", "checks passed"]),
            "the plan's reviewer": ({**reviewed, "Merge when": "host rule, approved by reviewer"},
                                    "none", ["host rule", "approved by reviewer"]),
            "a word katai does not know": ({"Merge when": "host rule, green"}, "none", None),
            "a reviewer the plan lacks": ({"Merge when": "host rule, approved by reviewer"},
                                          "none", None),
        }
        for name, (header, ci, expected) in rows.items():
            with self.subTest(name):
                plan = state.with_rule({"file": "a-plan.md", **header}, ci)
                self.assertEqual(plan.get("rule"), expected)
                self.assertEqual("rule error" in plan, expected is None)


class PullRequestTest(unittest.TestCase):
    def test_only_an_approval_of_the_head_counts_and_every_change_request_does(self):
        head = "a" * 40

        def review(login, state, oid=head):
            return {"state": state, "commit": {"oid": oid}, "author": {"login": login}}
        # GitHub keeps the latest review of each reviewer that approves or
        # requests changes. Here they are an approval of the head, an
        # approval of an older commit, a change request, and a change request
        # that replaced an earlier approval of the head.
        pr = {"number": 1,
              # The head comes in upper case to show that the commits compare
              # without regard to case.
              "headRefOid": head.upper(), "reviewDecision": None,
              "latestOpinionatedReviews": {"nodes": [
                  review("now", "APPROVED"),
                  # This approval of an older commit may have replaced a
                  # change request of the same reviewer.
                  review("old", "APPROVED", "b" * 40),
                  review("asks", "CHANGES_REQUESTED", "b" * 40),
                  review("turned", "CHANGES_REQUESTED")]}}
        found = state.pull_request(pr, "someone")
        self.assertEqual(found["review"], "none")
        self.assertEqual(found["approvers"], ["now"])
        self.assertEqual(found["change_requesters"], ["asks", "turned"])


@unittest.skipUnless(shutil.which("git") and shutil.which("sh"), "git or sh is not on PATH")
class StepCheckTest(unittest.TestCase):
    """A pull request whose head another clone moved after this clone last fetched."""

    def setUp(self):
        self.root = os.path.realpath(tempfile.mkdtemp(prefix="checks-"))
        self.addCleanup(shutil.rmtree, self.root)
        served = Served(self.root)
        self.work = served.clone("work")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(self.work, "push", "-q", "origin", "HEAD:main")
        git_in(self.work, "switch", "-q", "-c", "feature")
        commit_file(self.work, "one.py", "x = 1\n", "feat(x): add one")
        git_in(self.work, "push", "-q", "-u", "origin", "feature")
        other = served.clone("other")
        git_in(other, "switch", "-q", "feature")
        commit_file(other, "two.py", "y = 2\n", "feat(x): add two")
        git_in(other, "push", "-q", "origin", "feature")
        self.head = git_in(other, "rev-parse", "HEAD")
        self.tracked = git_in(self.work, "rev-parse", "refs/remotes/origin/feature")
        self.fetch_head = os.path.join(self.work, ".git", "FETCH_HEAD")
        if os.path.exists(self.fetch_head):
            os.remove(self.fetch_head)

    def pull(self, **fields):
        return dict({"number": 7, "head": "feature", "base": "main", "full_sha": self.head}, **fields)

    def lines(self, *pulls):
        call = state.runner(self.work, execute=isolated)
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            return state.run_step_checks(call, pool, list(pulls), None, False)

    def test_the_check_runs_on_the_head_that_github_names(self):
        lines = self.lines(self.pull())
        self.assertNotEqual(self.tracked, self.head)
        self.assertTrue(lines["7"].startswith("check_steps: "), lines)
        self.assertTrue(lines["7"].endswith(" at " + git_in(self.work, "rev-parse", "--short",
                                                            self.head)), lines)

    def test_no_ref_moves(self):
        self.lines(self.pull())
        self.assertEqual(git_in(self.work, "rev-parse", "refs/remotes/origin/feature"),
                         self.tracked)
        self.assertFalse(os.path.exists(self.fetch_head))

    def test_the_same_lines_before_and_after_a_fetch_of_origin(self):
        before = self.lines(self.pull())
        git_in(self.work, "fetch", "--quiet", "origin")
        self.assertEqual(self.lines(self.pull()), before)

    def test_a_base_that_origin_does_not_hold(self):
        lines = self.lines(self.pull(base="gone"))
        self.assertFalse(lines["7"].startswith("check_steps: "), lines)

    def test_a_head_that_origin_does_not_hold(self):
        lines = self.lines(self.pull(full_sha="%040x" % 1))
        self.assertFalse(lines["7"].startswith("check_steps: "), lines)

    def test_a_head_that_is_no_commit_name_reaches_no_git_command(self):
        # The value would make git run a command of its own if it reached a
        # fetch as an option, and that command would leave the file behind.
        lines = self.lines(self.pull(full_sha="--upload-pack=touch made"))
        self.assertFalse(lines["7"].startswith("check_steps: "), lines)
        self.assertFalse(os.path.exists(os.path.join(self.work, "made")))

    def test_one_pull_request_that_cannot_run_leaves_the_others(self):
        lines = self.lines(self.pull(), self.pull(number=8, base="gone"))
        self.assertTrue(lines["7"].startswith("check_steps: "), lines)
        self.assertFalse(lines["8"].startswith("check_steps: "), lines)

    def test_no_open_pull_request(self):
        self.assertEqual(self.lines(), {})


class TipsTest(unittest.TestCase):
    def test_only_the_exact_names(self):
        listing = "%s\trefs/heads/main\n%s\trefs/heads/x/main\n%s\trefs/tags/main\n" % (
            "a" * 40, "b" * 40, "c" * 40)
        self.assertEqual(state.parse_tips(listing, {"main", "other"}), {"main": "a" * 40})


if __name__ == "__main__":
    unittest.main()
