"""Tests of state.py, with temporary repositories and a stand-in for gh."""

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
            "XDG_CONFIG_HOME": os.devnull}
ADDRESS = "git@github.com:owner/repo.git"


def git_in(repo, *args):
    """Run git in `repo` without the user's configuration and return its stripped stdout."""
    return subprocess.run(["git"] + list(args), cwd=repo, env=dict(os.environ, **ISOLATED),
                          check=True, capture_output=True, text=True).stdout.strip()


def isolated(args, cwd, seconds, env):
    """Run a command as `state.run` does, with the user's git configuration left out."""
    return state.run(args, cwd, seconds, dict(env or {}, **ISOLATED))


class FakeGh:
    """Answers the gh calls of the read from fixed data: a login and the
    owner's open pull requests that `prs` holds.

    Every other command runs for real, with the user's git configuration left
    out.
    """

    def __init__(self, prs=()):
        self.prs = list(prs)

    def answer(self, args):
        if args[:2] == ["api", "user"]:
            return 0, "owner\n", ""
        if args[:2] == ["pr", "list"]:
            return 0, json.dumps(self.prs), ""
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            return self.answer(args[1:])
        return isolated(args, cwd, seconds, env)


class LessonsTest(unittest.TestCase):
    def test_the_lessons_folder_names_the_waiting_units(self):
        files = {
            "a-handed.md": "Unit: a\nDate: 2026-12-03\n",
            # The record of the unit `x-handed`, whose `Unit:` line names
            # that unit and not `x`.
            "x-handed.md": "Unit: x-handed\nPicked: none\n",
            # The record of the unit `y-candidates`, which is no candidates
            # file of `y`.
            "y-candidates.md": "Unit: y-candidates\nPicked: none\n",
            "b-handed.md": "Unit: b\n",
            "a-candidates.md": "Unit: a\n- L1. Place: x\n\n## Owner's answer\n\n2026-12-03\n"
                               "Picked: L1\n",
            "b-candidates.md": "Unit: b\n- L1. Place: x\n",
            "c-handed.md": "Unit: c\n",
            "c-candidates.md": "Unit: c\n- L1. Place: x\n\n## Owner's answer\n\n2026-12-03\n"
                               "Picked: none\n",
            "a.md": "Unit: a\n",
        }
        waiting, candidates = state.waiting_and_candidates(files, files.get)
        self.assertEqual(waiting, ["a", "b", "c"])
        self.assertEqual(candidates, {"a": "picked", "b": "unanswered", "c": "picked none"})

    def test_only_the_rules_pull_requests_are_kept(self):
        prs = [{"number": 3, "headRefName": "rules-steps"}, {"number": 4, "headRefName": "fix-x"},
               {"number": 5, "headRefName": "my-rules-x"}]
        self.assertEqual(state.rule_pulls_of(prs), ["#3 (rules-steps)"])


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class ReadStateTest(unittest.TestCase):
    # git runs for real in a repository that the test creates and removes,
    # whose origin names a GitHub address that no command reaches.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="state-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.work = os.path.join(self.root, "work")
        os.makedirs(self.work)
        git_in(self.work, "init", "-q", "-b", "main")
        git_in(self.work, "remote", "add", "origin", ADDRESS)

    def test_the_read_gives_the_lines_of_the_repository(self):
        prs = [{"number": 3, "headRefName": "rules-steps"}]
        s = state.state_or_stop(self.work, self.home, FakeGh(prs).execute)
        lessons = os.path.join(self.home, ".local", "state", "katai", "github.com", "owner",
                               "repo", "lessons")
        self.assertEqual(s.by_label["github"], ["owner/repo"])
        self.assertEqual(s.by_label["owner"], ["own"])
        self.assertEqual(s.by_label["lessons"], [lessons])
        self.assertTrue(s.by_label["checkout"][0].endswith("(main)"))
        self.assertEqual((s.waiting, s.rule_pulls), ([], ["#3 (rules-steps)"]))

    def test_an_origin_on_no_github_host_is_a_stop(self):
        git_in(self.work, "remote", "set-url", "origin", "git@gitlab.example:owner/repo.git")
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s, state.Stop(state.NO_GITHUB))


if __name__ == "__main__":
    unittest.main()
