"""Tests of step_check_prs.py, with temporary repositories and the stand-in for gh."""

import os
import shutil
import sys
import tempfile
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state as rs  # noqa: E402
import step_check_prs as sc  # noqa: E402
from test_repo_state import FakeGh, Served, git_in  # noqa: E402


def commit_file(repo, path, text, message):
    with open(os.path.join(repo, path), "w") as f:
        f.write(text)
    git_in(repo, "add", path)
    git_in(repo, "commit", "-q", "-m", message)


@unittest.skipUnless(shutil.which("git") and shutil.which("sh"), "git or sh is not on PATH")
class OpenPullRequest(unittest.TestCase):
    """A pull request whose head another clone moved after this clone last fetched."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = os.path.realpath(self.tmp.name)
        self.home = os.path.join(root, "home")
        os.makedirs(self.home)
        served = Served(root, "git@github.com:owner/repo.git")
        self.work = served.clone("work")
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

    def tearDown(self):
        self.tmp.cleanup()

    def pr(self, **fields):
        return dict({"number": 7, "headRefName": "feature", "baseRefName": "main",
                     "headRefOid": self.head}, **fields)

    def lines(self, *prs):
        return sc.report_or_failure(self.work, self.home, time.monotonic() + rs.SCRIPT_SECONDS,
                                    FakeGh(open_prs=prs).execute)

    def test_the_check_runs_on_the_head_that_github_names(self):
        lines = self.lines(self.pr())
        self.assertNotEqual(self.tracked, self.head)
        self.assertEqual(len(lines), 1, lines)
        self.assertTrue(lines[0].startswith("#7 feature: check_steps: "), lines)
        self.assertTrue(lines[0].endswith(" at " + git_in(self.work, "rev-parse", "--short",
                                                          self.head)), lines)

    def test_no_ref_moves(self):
        self.lines(self.pr())
        self.assertEqual(git_in(self.work, "rev-parse", "refs/remotes/origin/feature"),
                         self.tracked)
        self.assertFalse(os.path.exists(self.fetch_head))

    def test_the_same_lines_before_and_after_a_fetch_of_origin(self):
        before = self.lines(self.pr())
        git_in(self.work, "fetch", "--quiet", "origin")
        self.assertEqual(self.lines(self.pr()), before)

    def test_a_base_that_origin_does_not_hold(self):
        lines = self.lines(self.pr(baseRefName="gone"))
        self.assertEqual(len(lines), 1, lines)
        self.assertTrue(lines[0].startswith("#7 feature: step check: unknown ("), lines)

    def test_a_head_that_origin_does_not_hold(self):
        lines = self.lines(self.pr(headRefOid="%040x" % 1))
        self.assertEqual(len(lines), 1, lines)
        self.assertTrue(lines[0].startswith("#7 feature: step check: unknown ("), lines)

    def test_a_head_that_is_no_commit_name_reaches_no_git_command(self):
        # The value would make git run a command of its own if it reached a
        # fetch as an option, and that command would leave the file behind.
        lines = self.lines(self.pr(headRefOid="--upload-pack=touch made"))
        self.assertTrue(lines[0].startswith("#7 feature: step check: unknown ("), lines)
        self.assertFalse(os.path.exists(os.path.join(self.work, "made")))

    def test_one_pull_request_that_cannot_run_leaves_the_others(self):
        lines = self.lines(self.pr(), self.pr(number=8, baseRefName="gone"))
        self.assertTrue(lines[0].startswith("#7 feature: check_steps: "), lines)
        self.assertTrue(lines[1].startswith("#8 feature: step check: unknown ("), lines)

    def test_no_open_pull_request(self):
        self.assertEqual(self.lines(), ["step check: no open pull request of yours"])

    def test_a_stop_line_of_repo_state(self):
        git_in(self.work, "remote", "set-url", "origin", "git@gitlab.com:owner/repo.git")
        self.assertEqual(self.lines(self.pr()), [rs.NO_GITHUB])


class Tips(unittest.TestCase):
    def test_only_the_exact_names(self):
        listing = "%s\trefs/heads/main\n%s\trefs/heads/x/main\n%s\trefs/tags/main\n" % (
            "a" * 40, "b" * 40, "c" * 40)
        self.assertEqual(sc.parse_tips(listing, {"main", "other"}), {"main": "a" * 40})


if __name__ == "__main__":
    unittest.main()
