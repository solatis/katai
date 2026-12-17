"""Tests of repo_state.py: the parse of a seed report and of a markdown section,
and the read, with temporary repositories and a stand-in for gh."""

import datetime
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state  # noqa: E402

# The environment of every git command of a test, so that the user's own git
# configuration and global ignore file change nothing. git reads that ignore
# file under XDG_CONFIG_HOME, and no file lies under the null device.
ISOLATED = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
            "XDG_CONFIG_HOME": os.devnull,
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.com"}
# Any fixed date: the window of history counts back from it.
TODAY = datetime.date(2026, 11, 29)
ADDRESS = "git@github.com:owner/repo.git"

# A seed report in the form that the report text of `kt-start` gives it.
REPORT = """# Where

unit: upload-retries
invoked: none -- kt-start names no way of working
steps: tracker kt-tracker-skill, pull requests kt-github, CI none, merge kt-github

# Brief

Retries.

# Orientation

- the uploads live in `src/upload/`

# Proposed commits

upload-retries:

1. chore(git): ignore .katai/ in .gitignore
2. feat(upload): retry a failed upload
"""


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


class FakeGh:
    """Answers the gh calls of the read from fixed data: a login, no
    milestone, no issue and no merged pull request.

    Every other command runs for real, with the user's git configuration left
    out.
    """

    def answer(self, args):
        if args[:2] == ["api", "user"]:
            return 0, "someone\n", ""
        if args[:2] == ["api", "graphql"]:
            query = next(a for a in args if a.startswith("query="))
            if "states: APPROVED" in query:
                data = {"merged": {"nodes": []}}
            elif "states: MERGED" in query:
                data = {"repository": {"pullRequests": {"nodes": []}}}
            else:
                data = {"repository": {"milestones": {"totalCount": 0}},
                        "opened": {"issueCount": 0}, "closed": {"issueCount": 0},
                        "both": {"issueCount": 0}}
            return 0, json.dumps({"data": data}), ""
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            return self.answer(args[1:])
        return repo_state.run(args, cwd, seconds, dict(env, **ISOLATED))


class SectionLinesTest(unittest.TestCase):
    def test_each_form_of_heading_gives_its_section(self):
        text = ["# 1. Outcome", "the outcome", "## a part", "of it", "# 2. Rationale", "r"]
        fenced = ["# Outcome", "```", "# not a heading", "```", "after", "# Next"]
        cases = {
            "a numbered heading, with its subsections": (text, "Outcome",
                                                         ["the outcome", "## a part", "of it"]),
            "a plain heading at the end": (text, "Rationale", ["r"]),
            "a fenced line that opens with #": (fenced, "Outcome",
                                                ["```", "# not a heading", "```", "after"]),
            "a text without the heading": (text, "Design", None),
            "a heading with a period": (["## 1. Outcome.", "o", "## 2. Rationale."], "Outcome",
                                        ["o"]),
            "a number without a space": (["# 1.Outcome", "o"], "Outcome", ["o"]),
        }
        for name, (lines, title, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(repo_state.section_lines(lines, title), expected)


class SeedFeaturesTest(unittest.TestCase):
    def test_each_form_of_seed_report_gives_its_features(self):
        no_orientation = REPORT.replace("# Orientation\n\n- the uploads live in `src/upload/`\n\n",
                                        "")
        cases = {
            "both": (REPORT, {"orientation": True, "gitignore": True}),
            "a subject that opens with no type": (
                REPORT.replace("chore(git): ignore", "Ignore"),
                {"orientation": True, "gitignore": True}),
            "a first commit that names .gitignore for another folder": (
                REPORT.replace(".katai/", "build/"), {"orientation": True, "gitignore": False}),
            "a first commit of other work": (
                REPORT.replace("1. chore(git): ignore .katai/ in .gitignore\n2.", "1."),
                {"orientation": True, "gitignore": False}),
            "no orientation": (no_orientation, {"orientation": False, "gitignore": True}),
        }
        for name, (text, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(repo_state.seed_features(text), expected)


class LatestFoldersTest(unittest.TestCase):
    def test_a_slug_names_its_latest_folder(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        # The slug `0001-a` reads like a folder name itself, so `0005-0001-a`
        # must give the slug `0001-a` and not the number 1.
        slugs = ["a", "b", "a-b", "0001-a"]
        for _ in range(500):
            # Each drawn slug gets folders under distinct numbers, and the
            # highest number drawn for it is the folder the slug names.
            numbers = rng.sample(range(1, 30), rng.randrange(0, 8))
            drawn = [(n, rng.choice(slugs)) for n in numbers]
            expected = {}
            for n, slug in drawn:
                expected[slug] = max(expected.get(slug, 0), n)
            # Names that are no unit folder are mixed in, and none of them
            # names a slug.
            names = ["%04d-%s" % (n, slug) for n, slug in drawn] + ["notes", "12-a", "0003"]
            rng.shuffle(names)
            self.assertEqual(repo_state.latest_folders(names),
                             {slug: "%04d-%s" % (n, slug) for slug, n in expected.items()},
                             "seed %d" % seed)


class InFlightFilesTest(unittest.TestCase):
    def test_a_merged_plan_and_a_planned_seed_report_are_not_in_flight(self):
        # Each row holds whether the file is a plan or a seed report, its
        # status and whether it stays in flight.
        rows = {"merged plan": ("plan", "merged", False),
                "reviewed plan": ("plan", "reviewed", True),
                "approved plan": ("plan", "approved", True),
                "draft plan": ("plan", "draft", True),
                "planned seed": ("seed", "planned", False),
                "seeded seed": ("seed", "seeded", True)}
        for name, (kind, status, kept) in rows.items():
            with self.subTest(name):
                f = {"unit": "u", "Status": status}
                plans, reports = repo_state.in_flight_files([f] if kind == "plan" else [],
                                                       [f] if kind == "seed" else [])
                self.assertEqual(plans + reports, [f] if kept else [])


class ReadPlansTest(unittest.TestCase):
    def setUp(self):
        self.units = tempfile.mkdtemp(prefix="units-")
        self.addCleanup(shutil.rmtree, self.units)

    def make_units(self, folders):
        """Create each unit folder of folders with its files, each holding a
        draft status."""
        self.make_files({folder: [(n, "Status: draft\n") for n in names]
                         for folder, names in folders.items()})

    def make_files(self, folders):
        """Create each unit folder of folders with its files, given as
        (name, text)."""
        for folder, files in folders.items():
            os.makedirs(os.path.join(self.units, folder))
            for name, text in files:
                with open(os.path.join(self.units, folder, name), "w") as f:
                    f.write(text)

    def test_a_merged_plan_in_a_unit_folder_is_read_as_gone(self):
        self.make_files({"0001-u": [("x-plan.md", "Status: merged\n"),
                                    ("y-plan.md", "Status: reviewed\n")]})
        plans, _, reason = repo_state.read_plans(self.units)
        self.assertIsNone(reason)
        self.assertEqual([p["file"] for p in plans], ["y-plan.md"])

    def test_a_planned_seed_report_on_disk_is_not_in_flight(self):
        # The report of `a` reads planned, and the report of `b` still reads
        # seeded, so only `b` stays in flight, with its status read.
        self.make_files({"0001-a": [("seed.md", "Status: planned\nSeeded: 2026-12-07\n")],
                         "0002-b": [("seed.md", "Status: seeded\nSeeded: 2026-12-07\n")]})
        _, reports, reason = repo_state.read_plans(self.units)
        self.assertIsNone(reason)
        self.assertEqual([(r["unit"], r["Status"]) for r in reports], [("b", "seeded")])

    def test_the_units_folder_gives_each_plan_its_unit_and_path(self):
        self.make_units({"0001-a": ["seed.md", "x-plan.md"], "0002-b": ["y-plan.md"]})
        plans, reports, reason = repo_state.read_plans(self.units)
        a, b = os.path.join(self.units, "0001-a"), os.path.join(self.units, "0002-b")
        self.assertIsNone(reason)
        self.assertEqual(plans, [
            {"unit": "a", "file": "x-plan.md", "path": os.path.join(a, "x-plan.md"),
             "Status": "draft"},
            {"unit": "b", "file": "y-plan.md", "path": os.path.join(b, "y-plan.md"),
             "Status": "draft"}])
        self.assertEqual([(r["unit"], r["path"]) for r in reports],
                         [("a", os.path.join(a, "seed.md"))])


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class ReadRepoStateTest(unittest.TestCase):
    # git runs for real in repositories that the test creates and removes,
    # behind an origin that a local bare repository serves. Each test gets a
    # clone with one commit on `main`, and a home folder of its own.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="state-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.served = os.path.join(self.root, "served")
        bare = os.path.join(self.served, "owner", "repo.git")
        os.makedirs(bare)
        git_in(bare, "init", "-q", "--bare", "-b", "main")
        ssh = ssh_stand_in(self.served)
        git_in(self.root, "-c", "core.sshCommand=" + ssh, "-c", "ssh.variant=simple",
               "clone", "-q", ADDRESS, "work")
        self.work = os.path.join(self.root, "work")
        git_in(self.work, "config", "core.sshCommand", ssh)
        git_in(self.work, "config", "ssh.variant", "simple")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(self.work, "push", "-q", "origin", "HEAD:main")
        git_in(self.work, "remote", "set-head", "origin", "main")

    def write(self, path, text):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)

    def read(self):
        return repo_state.repo_state_or_stop(self.work, self.home, TODAY, FakeGh().execute)

    def test_the_read_holds_the_handover_tools_of_the_manifest(self):
        folder = os.path.join(self.home, ".local", "state", "katai")
        self.write(os.path.join(folder, "install.json"), json.dumps({
            "files": {}, "agents": {"claude": {"handover_tool": "tool-h", "written_keys": []}}}))
        self.assertEqual(self.read().handover_tools, {"claude": "tool-h"})

    def test_a_manifest_of_another_shape_stops_the_stage_with_its_path(self):
        path = os.path.join(self.home, ".local", "state", "katai", "install.json")
        self.write(path, '{"agents": {"claude": {}}}')
        s = self.read()
        self.assertIsInstance(s, repo_state.Stop)
        self.assertIn(path, s.reason)

    def test_a_seed_report_gives_its_unit_its_tracker_skill_and_its_features(self):
        units = repo_state.units_dir(self.home, "github.com", "owner/repo")
        folder = os.path.join(units, "0001-upload-retries")
        self.write(os.path.join(folder, "seed.md"), REPORT)
        s = self.read()
        self.assertEqual(s.seed_reports, [{
            "unit": "upload-retries", "path": os.path.join(folder, "seed.md"),
            "tracker_skill": "kt-tracker-skill", "orientation": True, "gitignore": True}])

    def test_the_note_line_says_whether_git_ignores_the_note(self):
        self.assertEqual(self.read().note.excluded, "no")
        self.write(os.path.join(self.work, ".git", "info", "exclude"), ".katai/\n")
        self.assertEqual(self.read().note.excluded, "yes")


if __name__ == "__main__":
    unittest.main()
