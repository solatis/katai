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
# configuration changes nothing.
ISOLATED = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
ADDRESS = "git@github.com:owner/repo.git"


def git_in(repo, *args):
    """Run git in `repo` without the user's configuration and return its stripped stdout."""
    return subprocess.run(["git"] + list(args), cwd=repo, env=dict(os.environ, **ISOLATED),
                          check=True, capture_output=True, text=True).stdout.strip()


def isolated(args, cwd, seconds, env):
    """Run a command as `state.run` does, with the user's git configuration left out.
    The read under test runs its commands through an execute function of
    `state.run`'s form, which returns git's failure as a value, and FakeGh
    passes git to this one. The setup runs `git_in` instead, which raises
    where git fails, so that a broken setup fails the test at its line."""
    return state.run(args, cwd, seconds, dict(env or {}, **ISOLATED))


class FakeGh:
    """Answers the gh calls of `state_or_stop`, the read under test, from
    fixed data: a login and the owner's open pull requests that `prs` holds.

    Every other command runs for real, with the user's git configuration left
    out.
    """

    def __init__(self, prs=()):
        self.prs = list(prs)

    def answer(self, args):
        # The login is the owner part of ADDRESS, so the read gives
        # `owner: own`.
        if args[:2] == ["api", "user"]:
            return 0, "owner\n", ""
        if args[:2] == ["pr", "list"]:
            return 0, json.dumps(self.prs), ""
        # `gh config get` for a host other than github.com reaches this
        # answer, so such a host has no login, as an origin on GitLab has.
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            return self.answer(args[1:])
        return isolated(args, cwd, seconds, env)


class ReadCheckoutTest(unittest.TestCase):
    def test_a_git_that_cannot_start_is_a_failed_read_and_no_missing_repository(self):
        # The folder on PATH holds a file `git` that may not run, so the
        # command fails to start.
        folder = tempfile.mkdtemp(prefix="nogit-")
        self.addCleanup(shutil.rmtree, folder)
        with open(os.path.join(folder, "git"), "w") as f:
            f.write("")
        os.chmod(os.path.join(folder, "git"), 0o600)

        def call(*args):
            return state.run(list(args), folder, 5, {"PATH": folder})

        checkout, stop = state.read_checkout(call, "/nonexistent-home")
        self.assertIsNone(checkout)
        self.assertNotEqual(stop, state.NO_REPOSITORY)


class LessonsTest(unittest.TestCase):
    def test_the_lessons_folder_names_the_waiting_units_and_their_answers(self):
        # Each row holds the files of the lessons folder, the units that wait
        # and the state of each candidates file. The candidates files hold
        # the reader's lessons, such as `- L1. Place: x`, which the read does
        # not parse, and the owner's answer below its heading.
        answer = "Unit: %s\n- L1. Place: x\n\n## Owner's answer\n\n2026-12-03\nPicked: %s\n"
        rows = {
            "a handed file": ({"a-handed.md": "Unit: a\n"}, ["a"], {}),
            # The record of the unit `x-handed` names that unit and not `x`.
            "the record of a unit x-handed": ({"x-handed.md": "Unit: x-handed\n"}, [], {}),
            # The record of the unit `y-candidates` is no candidates file of y.
            "the record of a unit y-candidates": (
                {"y-candidates.md": "Unit: y-candidates\n"}, [], {}),
            "candidates that pick lessons": (
                {"a-handed.md": "Unit: a\n", "a-candidates.md": answer % ("a", "L1")},
                ["a"], {"a": "picked"}),
            "candidates without an answer": (
                {"b-handed.md": "Unit: b\n", "b-candidates.md": "Unit: b\n- L1. Place: x\n"},
                ["b"], {"b": "unanswered"}),
            "candidates that pick none": (
                {"c-handed.md": "Unit: c\n", "c-candidates.md": answer % ("c", "none")},
                ["c"], {"c": "picked none"}),
            # The record of the unit a ends in neither suffix.
            "a record": ({"a.md": "Unit: a\n"}, [], {}),
            "a Unit line below the first line": ({"d-handed.md": "Date: 2026-12-03\nUnit: d\n"},
                                                 [], {}),
            # A lesson that quotes the heading inside its own line holds no
            # answer of the owner.
            "the heading inside a lesson": (
                {"e-handed.md": "Unit: e\n",
                 "e-candidates.md": "Unit: e\n- L1. Place: a line of `## Owner's answer`\n"},
                ["e"], {"e": "unanswered"}),
            "two handed files": ({"b-handed.md": "Unit: b\n", "a-handed.md": "Unit: a\n"},
                                 ["a", "b"], {}),
        }
        for name, (files, waiting, candidates) in rows.items():
            with self.subTest(name):
                self.assertEqual(state.waiting_and_candidates(sorted(files), files.get),
                                 (waiting, candidates))

    def test_the_plans_folder_gives_the_statuses_of_each_unit(self):
        # Each row holds the files of the plans folder and the statuses of
        # each unit that they give.
        rows = {
            "two plans of one unit": (
                {"a-plan.md": "Status: reviewed\nUnit: u\n",
                 "b-plan.md": "Status: approved\nUnit: u\n"}, {"u": ["reviewed", "approved"]}),
            # The build takes the slug of a plan without a `Unit:` line, or
            # with an empty one, as its unit.
            "a plan without a unit": ({"solo-plan.md": "Status: reviewed\n"},
                                      {"solo": ["reviewed"]}),
            "a plan with an empty unit": ({"solo-plan.md": "Status: reviewed\nUnit:\n"},
                                          {"solo": ["reviewed"]}),
            "a seed report and a check file": (
                {"u-seed.md": "Unit: u\n", "a-audit.md": "Status: x\n"}, {}),
        }
        for name, (files, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(state.unit_statuses_of(sorted(files), files.get), expected)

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
        self.assertEqual(s.by_label["plans"], [os.path.join(os.path.dirname(lessons), "plans")])
        self.assertEqual(s.by_label["checkout"], [os.path.realpath(self.work) + " (main)"])
        self.assertEqual(s.by_label["main"], [os.path.realpath(self.work)])
        self.assertEqual((s.waiting, s.rule_pulls), ([], ["#3 (rules-steps)"]))

    def test_the_read_holds_the_statuses_of_the_plans(self):
        plans = os.path.join(self.home, ".local", "state", "katai", "github.com", "owner",
                             "repo", "plans")
        os.makedirs(plans)
        with open(os.path.join(plans, "a-plan.md"), "w") as f:
            f.write("Status: reviewed\nUnit: u\n")
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s.unit_statuses, {"u": ["reviewed"]})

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
            "claude": {"handover_tool": "tool-h", "written_keys": []}}}))
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s.handover_tools, {"claude": "tool-h"})

    def test_a_manifest_of_another_shape_stops_the_stage_with_its_path(self):
        # The agent's entry lacks `handover_tool`, which every entry of an
        # install's manifest holds.
        path = self.write_manifest('{"agents": {"claude": {}}}')
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertIsInstance(s, state.Stop)
        self.assertIn(path, s.reason)

    def test_an_origin_on_no_github_host_is_a_stop(self):
        # gh has no login for the host, as FakeGh answers.
        git_in(self.work, "remote", "set-url", "origin", "git@gitlab.example:owner/repo.git")
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s, state.Stop(state.NO_GITHUB))


if __name__ == "__main__":
    unittest.main()
