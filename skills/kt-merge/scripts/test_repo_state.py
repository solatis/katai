"""Tests of repo_state.py, with temporary repositories and a stand-in for gh."""

import concurrent.futures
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
    """Run a command as `repo_state.run` does, with the user's git configuration left out."""
    return repo_state.run(args, cwd, seconds, dict(env or {}, **ISOLATED))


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
class ReadRepoStateTest(unittest.TestCase):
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
        plans = os.path.join(repo_state.units_dir(self.home, "github.com", "owner/repo"), "0001-u")
        os.makedirs(plans)
        for name in ("landed", "never"):
            with open(os.path.join(plans, name + "-plan.md"), "w") as f:
                f.write("Status: approved\nBranch: %s\nBase: main\nMerge style: squash\n"
                        "Lands on: main, release-1\nReviewer: rev\n"
                        "Merge when: host rule, approved by reviewer\n" % name)

    def test_a_plan_whose_pull_request_merged_is_told_from_one_never_pushed(self):
        prs = [{"number": 7, "headRefName": "landed", "state": "MERGED"}]
        s = repo_state.repo_state_or_stop(self.work, self.home, FakeGh(prs).execute)
        by_name = {b["name"]: (b["state"], b["number"]) for b in s.branches}
        self.assertEqual(by_name["landed"], ("merged", 7))
        self.assertEqual(by_name["never"], ("no pull request", None))

    def test_an_origin_on_no_github_host_is_a_stop(self):
        git_in(self.work, "remote", "set-url", "origin", "git@gitlab.example:owner/repo.git")
        s = repo_state.repo_state_or_stop(self.work, self.home, FakeGh().execute)
        self.assertEqual(s, repo_state.Stop(repo_state.NO_GITHUB))

    def test_a_plan_keeps_the_header_lines_the_merge_acts_on(self):
        s = repo_state.repo_state_or_stop(self.work, self.home, FakeGh().execute)
        plan = next(p for p in s.plans if p["Branch"] == "landed")
        self.assertEqual((plan["Merge style"], plan["Lands on"]), ("squash", "main, release-1"))
        self.assertEqual(plan["Reviewer"], "rev")
        # A plan written while the merge judged its own rule holds a
        # `Merge when:` line, which the merge no longer reads.
        self.assertNotIn("Merge when", plan)


def make_units(root, units, statuses=None):
    """Create a units folder in root with one folder per name of units, each
    holding the files of its list, and return the units folder. A name that
    opens with `checks/` lands in the unit's checks folder. statuses maps a
    file's name to its `Status:`, which is `approved` for any other file.
    Each file's name is also its `Branch:`, so that no two plans share a
    branch."""
    folder = os.path.join(root, "units")
    for name, files in units.items():
        os.makedirs(os.path.join(folder, name, repo_state.CHECKS_FOLDER))
        for f in files:
            with open(os.path.join(folder, name, f), "w") as out:
                out.write("Status: %s\nBranch: %s\n" % ((statuses or {}).get(f, "approved"),
                                                         f.rpartition("/")[2]))
    return folder


class UnitFoldersTest(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="units-")
        self.addCleanup(shutil.rmtree, self.root)

    def test_the_units_folder_gives_each_plan_its_unit_and_path(self):
        units = make_units(self.root, {"0001-a": ["seed.md", "x-plan.md", "checks/x-audit.md"],
                                       "0002-b": ["y-plan.md"]})
        folders, names, reason = repo_state.read_units(units)
        self.assertIsNone(reason)
        plans = repo_state.read_plans(folders, names)
        self.assertEqual([(p["unit"], p["path"]) for p in plans],
                         [("a", os.path.join(units, "0001-a", "x-plan.md")),
                          ("b", os.path.join(units, "0002-b", "y-plan.md"))])
        # The names are those at the top of the unit's folder, so the audit
        # in `checks/` is not among them.
        self.assertEqual(names["a"], ["seed.md", "x-plan.md"])

    def test_a_merged_plan_in_a_unit_folder_is_read_as_gone(self):
        units = make_units(self.root, {"0001-u": ["x-plan.md", "y-plan.md"]},
                           {"x-plan.md": "merged", "y-plan.md": "reviewed"})
        folders, names, _ = repo_state.read_units(units)
        self.assertEqual([p["file"] for p in repo_state.read_plans(folders, names)], ["y-plan.md"])

    def test_a_merged_plan_is_not_in_flight(self):
        # Each row: its name, the plan's status, and whether the plan is in
        # flight.
        rows = [("merged", "merged", False), ("reviewed", "reviewed", True),
                ("approved", "approved", True), ("draft", "draft", True)]
        for name, status, kept in rows:
            with self.subTest(name):
                plans = [{"file": "x-plan.md", "Status": status}]
                self.assertEqual(repo_state.in_flight_plans(plans), plans if kept else [])

    def test_a_missing_units_folder_holds_no_unit(self):
        self.assertEqual(repo_state.read_units(os.path.join(self.root, "units")), ({}, {}, None))

    def test_a_slug_names_its_latest_folder(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        for _ in range(300):
            # Each drawn unit folder has a number and a slug of a few, so
            # that slugs come back; the other names are no unit folder.
            drawn = [(rng.randrange(1, 60), rng.choice(["a", "b", "a-b", "c-1"]))
                     for _ in range(rng.randrange(8))]
            names = ["%04d-%s" % d for d in drawn] + rng.sample(
                ["notes", "1-a", "00001-a", "abcd-a", "0001-"], rng.randrange(3))
            expected = {}
            for number, slug in drawn:
                expected[slug] = max(expected.get(slug, 0), number)
            self.assertEqual(repo_state.latest_folders(names),
                             {s: "%04d-%s" % (n, s) for s, n in expected.items()},
                             "seed %d" % seed)


class PullRequestTest(unittest.TestCase):
    def test_every_change_request_counts_until_its_reviewer_approves(self):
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
        found = repo_state.pull_request(pr, "someone")
        self.assertEqual(found["review"], "none")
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
        call = repo_state.runner(self.work, execute=isolated)
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            return repo_state.run_step_checks(call, pool, list(pulls), None, False)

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
        self.assertEqual(repo_state.parse_tips(listing, {"main", "other"}), {"main": "a" * 40})


if __name__ == "__main__":
    unittest.main()
