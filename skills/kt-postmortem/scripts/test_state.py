"""Tests of state.py, with temporary repositories and a stand-in for gh."""

import json
import os
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import state  # noqa: E402
import step  # noqa: E402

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


def draw_names(rng):
    """Return (the names of the entries of a units folder, the folder of each
    slug with its highest number), drawn from rng. The names hold unit
    folders of a few slugs, a slug that comes back under several numbers, and
    names that are no unit folder, in a drawn order."""
    # A slug may hold a hyphen and digits, as `x-0001` does.
    slugs = ["a", "b", "a-b", "x-0001"]
    drawn = {(rng.randrange(1, 30), rng.choice(slugs)) for _ in range(rng.randrange(0, 12))}
    latest = {}
    for number, slug in sorted(drawn):
        latest[slug] = "%04d-%s" % (number, slug)
    # Names without a number of four digits, a hyphen and a slug, such as a
    # folder that the owner copied there.
    others = rng.sample(["notes", "001-a", "0001", "0001-", "12345-a", "abcd-a"],
                        rng.randrange(0, 3))
    names = ["%04d-%s" % d for d in drawn] + others
    rng.shuffle(names)
    return names, latest


class LatestFoldersTest(unittest.TestCase):
    def test_a_slug_names_its_latest_folder(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        for _ in range(500):
            names, latest = draw_names(rng)
            self.assertEqual(state.latest_folders(names), latest, "seed %d" % seed)


class LessonsTest(unittest.TestCase):
    def test_the_waiting_records_and_the_candidates_name_the_waiting_units_and_their_answers(
            self):
        # Each row holds the files of each unit's folder, the units that wait
        # and the state of each candidates file. The candidates files hold
        # the reader's lessons, such as `- L1. Place: x`, which the read does
        # not parse, and the owner's answer below its heading.
        answer = "Unit: %s\n- L1. Place: x\n\n## Owner's answer\n\n2026-12-03\nPicked: %s\n"
        waits = "Status: waiting\nUnit: %s\nDate: 2026-12-03\n"
        rows = {
            "a waiting record": ({"a": {"postmortem.md": waits % "a"}}, ["a"], {}),
            "candidates that pick lessons": (
                {"a": {"postmortem.md": waits % "a", "candidates.md": answer % ("a", "L1")}},
                ["a"], {"a": "picked"}),
            "candidates without an answer": (
                {"b": {"postmortem.md": waits % "b",
                       "candidates.md": "Unit: b\n- L1. Place: x\n"}},
                ["b"], {"b": "unanswered"}),
            "candidates that pick none": (
                {"c": {"postmortem.md": waits % "c", "candidates.md": answer % ("c", "none")}},
                ["c"], {"c": "picked none"}),
            "a recorded record": ({"a": {"postmortem.md": "Status: recorded\nUnit: a\n"}}, [], {}),
            # A record written before records had a status holds a finished
            # postmortem.
            "a record without a status": ({"a": {"postmortem.md": "Unit: a\n"}}, [], {}),
            # A record that cannot be read gives no status, as one that is
            # missing.
            "an unread record": ({"a": {"postmortem.md": None}}, [], {}),
            # A lesson that quotes the heading inside its own line holds no
            # answer of the owner.
            "the heading inside a lesson": (
                {"e": {"postmortem.md": waits % "e",
                       "candidates.md": "Unit: e\n- L1. Place: a line of `## Owner's answer`\n"}},
                ["e"], {"e": "unanswered"}),
            # The waiting units keep the order of files, which the read
            # builds in the order of the folders' numbers. The row puts b
            # first, so a result sorted by slug would fail.
            "two waiting records": (
                {"b": {"postmortem.md": waits % "b"}, "a": {"postmortem.md": waits % "a"}},
                ["b", "a"], {}),
        }
        for name, (units, waiting, candidates) in rows.items():
            with self.subTest(name):
                files = {u: sorted(texts) for u, texts in units.items()}
                read = lambda u, n: units[u].get(n)  # noqa: E731
                self.assertEqual(state.lessons_of(files, read), (waiting, candidates))

    def test_the_statuses_of_the_plans_are_keyed_by_their_unit(self):
        # Each row holds the files of each unit's folder and the statuses of
        # each unit that they give.
        rows = {
            "two plans of one unit": (
                {"u": {"a-plan.md": "Status: reviewed\n", "b-plan.md": "Status: approved\n"}},
                {"u": ["reviewed", "approved"]}),
            "plans of two units": (
                {"u": {"x-plan.md": "Status: reviewed\n"},
                 "v": {"z-plan.md": "Status: approved\n", "seed.md": "Status: x\n"}},
                {"u": ["reviewed"], "v": ["approved"]}),
            # The first `Status:` line gives the status, as in the build.
            "a status named twice": ({"u": {"a-plan.md": "Status: reviewed\nStatus: x\n"}},
                                     {"u": ["reviewed"]}),
            "a plan without a status": ({"u": {"a-plan.md": "Base: main\n"}}, {"u": [None]}),
            "a seed report and a record": (
                {"u": {"seed.md": "Status: x\n", "postmortem.md": "Status: waiting\n"}}, {}),
            # A merged plan stays on disk, and the unit is judged by its other
            # plans, as if the merge had deleted it.
            "a merged plan beside a reviewed one": (
                {"u": {"a-plan.md": "Status: merged\n", "b-plan.md": "Status: reviewed\n"}},
                {"u": ["reviewed"]}),
            "only merged plans": ({"u": {"a-plan.md": "Status: merged\n"}}, {}),
        }
        for name, (units, expected) in rows.items():
            with self.subTest(name):
                files = {u: sorted(texts) for u, texts in units.items()}
                read = lambda u, n: units[u].get(n)  # noqa: E731
                self.assertEqual(state.statuses_by_unit(files, read), expected)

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

    def units(self):
        """Return the units folder of the repository below the home folder."""
        return os.path.join(self.home, ".local", "state", "katai", "github.com", "owner",
                            "repo", "units")

    def make_units(self, folders):
        """Create the unit folders that folders names, each with the files it
        maps to, and give each file its text, or `Status: reviewed` where
        folders names the files in a list."""
        for folder, files in folders.items():
            os.makedirs(os.path.join(self.units(), folder, "checks"))
            texts = files if isinstance(files, dict) else dict.fromkeys(files, "Status: reviewed\n")
            for name, text in texts.items():
                with open(os.path.join(self.units(), folder, name), "w") as f:
                    f.write(text)

    def test_the_read_gives_the_lines_of_the_repository(self):
        prs = [{"number": 3, "headRefName": "rules-steps"}]
        s = state.state_or_stop(self.work, self.home, FakeGh(prs).execute)
        self.assertEqual(s.by_label["github"], ["owner/repo"])
        self.assertEqual(s.by_label["owner"], ["own"])
        self.assertEqual(s.by_label["units"], [self.units()])
        self.assertEqual(s.by_label["checkout"], [os.path.realpath(self.work) + " (main)"])
        self.assertEqual(s.by_label["main"], [os.path.realpath(self.work)])
        self.assertEqual((s.waiting, s.rule_pulls), ([], ["#3 (rules-steps)"]))

    def test_the_read_holds_the_statuses_of_the_plans(self):
        self.make_units({"0001-u": ["a-plan.md"]})
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s.unit_statuses, {"u": ["reviewed"]})

    def test_the_read_finds_the_saved_drafts_in_the_checks_folder(self):
        # The unit a saved a draft of its record, and b saved a one-line
        # answer, which the next run replaces by asking the reader again.
        self.make_units({"0001-a": {"checks/postmortem-draft.md": "Unit: a\nPicked: L1\n"},
                         "0002-b": {"checks/postmortem-draft.md": "no draft\n"}})
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s.drafts_saved, ["a"])

    def test_the_postmortem_takes_the_unit_folder_from_its_read(self):
        # The unit a came back: its finished unit has its record in 0001-a,
        # and the later unit, whose plans the merge marked merged, waits in
        # 0003-a. The read leaves out a merged plan, so a has no status.
        self.make_units({"0001-a": {"postmortem.md": "Status: recorded\n"},
                         "0003-a": {"postmortem.md": "Status: waiting\n",
                                    "x-plan.md": "Status: merged\n"}})
        s = state.state_or_stop(self.work, self.home, FakeGh().execute)
        values = step.unit_values(s, {"unit": "a", "script": "s.py"})
        self.assertEqual(s.waiting, ["a"])
        self.assertEqual(s.unit_statuses, {})
        self.assertEqual(values["unit_folder"], os.path.join(self.units(), "0003-a"))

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
