"""Tests of repo_state.py, with temporary repositories and a stand-in for gh."""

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
    """Answers the gh calls of the read from fixed data with nothing in flight.

    Every other command runs for real, with the user's git configuration left
    out.
    """

    def answer(self, args):
        if args[:2] == ["api", "user"]:
            return 0, "someone\n", ""
        if args[:2] == ["api", "graphql"]:
            query = next(a for a in args if a.startswith("query="))
            if "viewer" in query:
                data = {"viewer": {"login": "someone"}, "open": {"nodes": []},
                        "merged": {"nodes": []}}
            elif "states: MERGED" in query:
                data = {"repository": {"pullRequests": {"nodes": []}}}
            else:
                data = {"repository": {"milestones": {"totalCount": 0}},
                        "opened": {"issueCount": 0}, "closed": {"issueCount": 0},
                        "both": {"issueCount": 0}}
            return 0, json.dumps({"data": data}), ""
        if args[:2] == ["pr", "list"]:
            return 0, "[]", ""
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            return self.answer(args[1:])
        return repo_state.run(args, cwd, seconds, dict(env, **ISOLATED))


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class ReadRepoStateTest(unittest.TestCase):
    # git runs for real. Each test gets a bare repository that answers the
    # GitHub address, a clone of it with one commit on `main`, and a home
    # folder of its own.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="state-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.served = os.path.join(self.root, "served")
        bare = os.path.join(self.served, "owner", "repo.git")
        os.makedirs(bare)
        git_in(bare, "init", "-q", "--bare", "-b", "main")
        self.work = self.clone("work")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(self.work, "push", "-q", "origin", "HEAD:main")
        git_in(self.work, "remote", "set-head", "origin", "main")

    def clone(self, name):
        ssh = ssh_stand_in(self.served)
        git_in(self.root, "-c", "core.sshCommand=" + ssh, "-c", "ssh.variant=simple",
               "clone", "-q", ADDRESS, name)
        work = os.path.join(self.root, name)
        git_in(work, "config", "core.sshCommand", ssh)
        git_in(work, "config", "ssh.variant", "simple")
        return work

    def write(self, path, text):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)

    def read(self, cwd):
        return repo_state.repo_state_or_stop(cwd, self.home, TODAY, FakeGh().execute)

    def test_the_note_of_a_linked_worktree_is_the_main_checkout_s(self):
        self.write(os.path.join(self.work, ".katai", "AGENTS.md"), "a note\n")
        linked = os.path.join(self.root, "linked")
        git_in(self.work, "worktree", "add", "-q", "-b", "other", linked)
        s = self.read(linked)
        self.assertEqual(os.path.realpath(s.note.path),
                         os.path.realpath(os.path.join(self.work, ".katai", "AGENTS.md")))
        self.assertEqual(s.note.text, "a note\n")

    def test_a_note_at_the_earlier_place_is_marked_earlier(self):
        self.write(os.path.join(self.work, ".claude", "AGENTS.md"), "an old note\n")
        s = self.read(self.work)
        self.assertIsNone(s.note.text)
        self.assertEqual(s.note.earlier_text, "an old note\n")

    def test_a_stacked_branch_counts_against_its_parent(self):
        git_in(self.work, "switch", "-q", "-c", "a")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "a")
        git_in(self.work, "switch", "-q", "-c", "b")
        git_in(self.work, "commit", "-q", "--allow-empty", "-m", "b")
        plans = os.path.join(self.home, ".local", "state", "katai", "github.com", "owner",
                             "repo", "units", "0001-u")
        self.write(os.path.join(plans, "a-plan.md"), "Status: approved\nBranch: a\nBase: main\n")
        self.write(os.path.join(plans, "b-plan.md"), "Status: approved\nBranch: b\nBase: a\n")
        s = self.read(self.work)
        counts = {b["name"]: b["commits"] for b in s.branches if b["name"] in ("a", "b")}
        # Over origin's base, b holds two commits, and over its parent one.
        self.assertEqual(counts, {"a": 1, "b": 1})

    def test_the_models_of_the_scouts_come_from_the_files_of_the_home(self):
        folder = os.path.join(self.home, ".local", "state", "katai")
        self.write(os.path.join(folder, "install.json"), json.dumps({
            "files": {"/x": {"sha256": "0", "agents": ["pi"]}},
            "installs": {"pi": {"judge": "session"}}}))
        self.write(os.path.join(folder, "models.json"), '{"pi": {"trace": "p/mid"}}')
        s = self.read(self.work)
        self.assertEqual(sorted(s.model_lines), ["explore", "trace"])
        self.assertIn("p/mid", s.model_lines["trace"])
        self.assertEqual(s.roles_without_model, {"pi": ["explore"]})

    def test_a_folder_that_is_no_repository_gives_a_stop(self):
        s = self.read(self.home)
        self.assertEqual(s, repo_state.Stop(repo_state.NO_REPOSITORY))


def make_units(root, folders):
    """Create a units folder in root with folders, a mapping from each unit
    folder's name to its files, and return the units folder's path. Each file
    holds the text that folders gives it, or a header line where folders
    lists its name alone."""
    units = os.path.join(root, "units")
    for folder, files in folders.items():
        os.makedirs(os.path.join(units, folder), exist_ok=True)
        named = files if isinstance(files, dict) else {n: "Status: approved\n" for n in files}
        for name, text in named.items():
            with open(os.path.join(units, folder, name), "w") as f:
                f.write(text)
    return units


def draw_names(rng):
    """Return (names of a units folder, the unit folders among them as
    (number, slug)). A few slugs each get one or more folders under drawn
    numbers, as a slug that came back in a later unit does, and names that
    are no unit folder join them."""
    # A slug may itself look like a folder's name, as `0001-a` does.
    slugs = ["a", "b", "a-b", "0001-a"]
    drawn = {(rng.randrange(1, 30), rng.choice(slugs)) for _ in range(rng.randrange(0, 8))}
    others = rng.sample(["notes", "1-a", "00001", "x-0002-a"], rng.randrange(0, 3))
    return sorted(["%04d-%s" % d for d in drawn] + others), drawn


class UnitFoldersTest(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="units-")
        self.addCleanup(shutil.rmtree, self.root)

    def test_a_slug_names_its_latest_folder_and_a_new_unit_the_next_number(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        for _ in range(500):
            names, drawn = draw_names(rng)
            latest = repo_state.latest_folders(names)
            self.assertEqual(set(latest), {s for _, s in drawn}, "seed %d" % seed)
            for slug, folder in latest.items():
                self.assertEqual(int(folder[:4]), max(n for n, s in drawn if s == slug),
                                 "seed %d" % seed)
            self.assertEqual(repo_state.next_number(names),
                             max([n for n, _ in drawn], default=0) + 1, "seed %d" % seed)

    def test_the_first_unit_of_a_repository_is_number_one(self):
        self.assertEqual(repo_state.next_number([]), 1)

    def test_the_units_folder_gives_each_plan_its_unit_and_path(self):
        units = make_units(self.root, {
            "0001-a": {"seed.md": "# Work items\n\n1. X   (new)\n     slug: x   branch: x\n",
                       "x-plan.md": "Status: approved\n"},
            "0002-b": ["y-plan.md"]})
        plans, reports, reason = repo_state.read_plans(units)
        self.assertIsNone(reason)
        self.assertEqual([(p["unit"], p["file"], p["path"]) for p in plans],
                         [("a", "x-plan.md", os.path.join(units, "0001-a", "x-plan.md")),
                          ("b", "y-plan.md", os.path.join(units, "0002-b", "y-plan.md"))])
        self.assertEqual(reports, [{"unit": "a", "Status": None, "work_items": ["x"]}])

    def test_a_merged_plan_in_a_unit_folder_is_read_as_gone(self):
        units = make_units(self.root, {"0001-u": {"x-plan.md": "Status: merged\n",
                                                  "y-plan.md": "Status: reviewed\n"}})
        plans, _, _ = repo_state.read_plans(units)
        self.assertEqual([p["file"] for p in plans], ["y-plan.md"])

    def test_a_planned_seed_report_on_disk_is_not_in_flight(self):
        # Each row holds the report's first lines and whether it is in flight.
        rows = {"planned": ("Status: planned\nSeeded: 2026-12-07\n", False),
                "seeded": ("Status: seeded\nSeeded: 2026-12-07\n", True)}
        for name, (text, in_flight) in rows.items():
            with self.subTest(name):
                units = make_units(os.path.join(self.root, name), {"0001-u": {"seed.md": text}})
                _, reports, _ = repo_state.read_plans(units)
                self.assertEqual([r["unit"] for r in reports], ["u"] if in_flight else [])

    def test_a_merged_plan_and_a_planned_seed_report_are_not_in_flight(self):
        # Each row holds a plan's or a seed report's status, whether it is a
        # seed report, and whether it stays in flight.
        rows = {"merged plan": ("merged", False, False), "reviewed plan": ("reviewed", False, True),
                "approved plan": ("approved", False, True), "draft plan": ("draft", False, True),
                "planned seed": ("planned", True, False), "seeded seed": ("seeded", True, True)}
        for name, (status, is_report, in_flight) in rows.items():
            with self.subTest(name):
                files = [{"Status": status}]
                plans, reports = repo_state.in_flight_files([] if is_report else files,
                                                       files if is_report else [])
                self.assertEqual(plans + reports, files if in_flight else [])

    def test_a_record_that_reads_waiting_marks_its_unit(self):
        # Each row holds a record's text, None for no record, and whether
        # its unit waits. A record without a status was written before
        # records had one, after a postmortem that ran.
        rows = {"waiting": ("Status: waiting\nUnit: u\n", True),
                "recorded": ("Status: recorded\nUnit: u\n", False),
                "no status": ("Unit: u\n", False), "none": (None, False)}
        for name, (text, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(repo_state.waits(text), expected)

    def test_the_unit_folders_whose_record_waits_wait_for_their_postmortem(self):
        # Each row holds the unit folders with their files, and the units
        # that wait. None stands for a units folder that does not exist, as
        # before the first unit's seed report.
        waiting = {"postmortem.md": "Status: waiting\n"}
        rows = {
            "no units folder": (None, []),
            "one": ({"0001-u": waiting}, ["u"]),
            # The units come in the order of their folders' numbers, so a
            # read in the order the row lists them would fail.
            "two waiting records": ({"0002-b": waiting, "0001-a": waiting}, ["a", "b"]),
            "other files": ({"0001-u": ["seed.md"]}, []),
        }
        for name, (folders, expected) in rows.items():
            with self.subTest(name):
                root = os.path.join(self.root, name)
                units = make_units(root, folders) if folders else os.path.join(root, "units")
                self.assertEqual(repo_state.read_waiting(units), (expected, None))

    def test_a_units_folder_that_cannot_be_read_gives_its_reason(self):
        # A file stands where the folder goes, so listing it fails.
        path = os.path.join(self.root, "units")
        open(path, "w").close()
        units, reason = repo_state.read_waiting(path)
        self.assertIsNone(units)
        self.assertIn(path, reason)


class LabelValuesTest(unittest.TestCase):
    def test_a_value_keeps_a_colon(self):
        values = repo_state.label_values(
            ["recent: #3 fix \"feat(x): y\"", "recent: #2 a", "ci: none"])
        self.assertEqual(values, {"recent": ["#3 fix \"feat(x): y\"", "#2 a"], "ci": ["none"]})


if __name__ == "__main__":
    unittest.main()
