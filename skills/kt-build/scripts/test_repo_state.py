"""Tests of repo_state.py, with temporary repositories and a stand-in for gh."""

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
ADDRESS = "git@github.com:owner/repo.git"
# A plan with every header line that the build acts on.
PLAN = """Status: approved
Ticket: none
Branch: gone
Base: main
PR title: feat(x): add y
Lands on: main
Reviewer: someone
Merge style: squash
Commit checks: make test
PR body: the template
Invoked: none
Steps: tracker none, pull requests kt-github, CI none, merge kt-github

# 1. Outcome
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
    """Answers the gh calls of the read from fixed data: a login, no open and
    no merged pull request, and the owner's pull requests that `prs` holds.

    Every other command runs for real, with the user's git configuration left
    out.
    """

    def __init__(self, prs):
        self.prs = prs

    def answer(self, args):
        if args[:2] == ["api", "user"]:
            return 0, "someone\n", ""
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
        return repo_state.run(args, cwd, seconds, dict(env, **ISOLATED))


class UnitFoldersTest(unittest.TestCase):
    def test_a_slug_names_its_latest_folder(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        # Names that are no unit folder: no number, a number of three digits,
        # and a number without a slug.
        others = ["notes", "123-a", "0001-", "README.md"]
        for _ in range(300):
            # Each slug draws the numbers of its folders, so that a slug that
            # came back in a later unit has several, and its folder is the one
            # of the highest number drawn. The slug `0002-c` reads like a
            # folder name itself, so `0005-0002-c` must give the slug
            # `0002-c` and not the number 2.
            numbers = {s: rng.sample(range(1, 40), rng.randint(1, 3))
                       for s in rng.sample(["a", "b", "a-b", "0002-c"], rng.randint(0, 4))}
            names = ["%04d-%s" % (n, s) for s, ns in numbers.items() for n in ns]
            names += rng.sample(others, rng.randint(0, len(others)))
            rng.shuffle(names)
            expected = {s: "%04d-%s" % (max(ns), s) for s, ns in numbers.items()}
            self.assertEqual(repo_state.latest_folders(names), expected, "seed %d" % seed)

    def test_the_units_folder_gives_each_plan_its_unit_and_path(self):
        root = tempfile.mkdtemp(prefix="kt-build-units-")
        self.addCleanup(shutil.rmtree, root)
        # The unit a came back as unit 3, and its earlier folder 1 holds a
        # finished unit, whose plan is no plan in flight. The record beside
        # the plan of b is no plan, although its first line is a status.
        files = {"0001-a": ["old-plan.md"], "0003-a": ["seed.md", "x-plan.md"],
                 "0002-b": ["y-plan.md", "postmortem.md"]}
        for folder, names in files.items():
            os.makedirs(os.path.join(root, folder, "checks"))
            for n in names:
                with open(os.path.join(root, folder, n), "w") as f:
                    f.write("Status: approved\n")
        plans, reason = repo_state.read_plans(root)
        self.assertIsNone(reason)
        self.assertEqual(sorted((p["unit"], p["file"], p["path"]) for p in plans),
                         [("a", "x-plan.md", os.path.join(root, "0003-a", "x-plan.md")),
                          ("b", "y-plan.md", os.path.join(root, "0002-b", "y-plan.md"))])

    def test_a_merged_plan_is_not_in_flight(self):
        # Each row holds a plan's status, None for no `Status:` line, and
        # whether the plan is in flight.
        rows = {"merged": ("merged", False), "reviewed": ("reviewed", True),
                "approved": ("approved", True), "draft": ("draft", True),
                "no status": (None, True)}
        for name, (status, expected) in rows.items():
            with self.subTest(name):
                plan = {"file": "x-plan.md"} if status is None else \
                    {"file": "x-plan.md", "Status": status}
                self.assertEqual(repo_state.in_flight_plans([plan]) == [plan], expected)

    def test_a_merged_plan_in_a_unit_folder_is_read_as_gone(self):
        root = tempfile.mkdtemp(prefix="kt-build-units-")
        self.addCleanup(shutil.rmtree, root)
        os.makedirs(os.path.join(root, "0001-u"))
        for name, status in (("x-plan.md", "merged"), ("y-plan.md", "reviewed")):
            with open(os.path.join(root, "0001-u", name), "w") as f:
                f.write("Status: %s\n" % status)
        plans, reason = repo_state.read_plans(root)
        self.assertIsNone(reason)
        self.assertEqual([p["file"] for p in plans], ["y-plan.md"])

    def test_a_missing_units_folder_holds_no_plan(self):
        # A repository whose first unit has no seed report yet has no units
        # folder.
        root = tempfile.mkdtemp(prefix="kt-build-units-")
        self.addCleanup(shutil.rmtree, root)
        self.assertEqual(repo_state.read_plans(os.path.join(root, "units")), ([], None))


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
        served = os.path.join(self.root, "served")
        bare = os.path.join(served, "owner", "repo.git")
        os.makedirs(bare)
        git_in(bare, "init", "-q", "--bare", "-b", "main")
        ssh = ssh_stand_in(served)
        git_in(self.root, "-c", "core.sshCommand=" + ssh, "-c", "ssh.variant=simple",
               "clone", "-q", ADDRESS, "work")
        self.work = os.path.join(self.root, "work")
        git_in(self.work, "config", "core.sshCommand", ssh)
        git_in(self.work, "config", "ssh.variant", "simple")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(self.work, "push", "-q", "origin", "HEAD:main")
        git_in(self.work, "remote", "set-head", "origin", "main")
        units = repo_state.units_dir(self.home, "github.com", "owner/repo")
        os.makedirs(os.path.join(units, "0001-u"))
        with open(os.path.join(units, "0001-u", "gone-plan.md"), "w") as f:
            f.write(PLAN)

    def read(self, prs):
        return repo_state.repo_state_or_stop(self.work, self.home, FakeGh(prs).execute)

    def test_a_plan_keeps_every_header_line_the_build_acts_on(self):
        plan = self.read([]).plans[0]
        self.assertEqual(set(plan) - {"unit", "file", "path"}, set(repo_state.PLAN_KEYS))
        self.assertEqual(plan["Commit checks"], "make test")

    def test_the_read_holds_the_handover_tools_of_the_manifest(self):
        # The manifest has the shape that the installer writes, in which
        # `written_keys` holds the records of the keys that an agent's
        # install wrote into its settings file.
        manifest = os.path.join(self.home, ".local", "state", "katai", "install.json")
        os.makedirs(os.path.dirname(manifest), exist_ok=True)
        with open(manifest, "w") as f:
            f.write(json.dumps({"files": {}, "agents": {
                "claude": {"handover_tool": "tool-h", "written_keys": []}}}))
        self.assertEqual(self.read([]).handover_tools, {"claude": "tool-h"})

    def test_a_plan_branch_that_is_no_local_branch_gets_the_state_of_its_pull_request(self):
        s = self.read([{"number": 7, "headRefName": "gone", "state": "MERGED"}])
        gone = next(b for b in s.branches if b["name"] == "gone")
        self.assertEqual((gone["state"], gone["number"], gone["local"]), ("merged", 7, False))


if __name__ == "__main__":
    unittest.main()
