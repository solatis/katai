"""Tests of state.py, with temporary repositories and a stand-in for gh."""

import datetime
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
            # The base of every test is unprotected on GitHub: it has no
            # classic protection rule and no ruleset.
            elif "branchProtectionRules" in query:
                data = {"repository": {"branchProtectionRules": {"nodes": []}}}
            else:
                data = {"repository": {"milestones": {"totalCount": 0}},
                        "opened": {"issueCount": 0}, "closed": {"issueCount": 0},
                        "both": {"issueCount": 0}}
            return 0, json.dumps({"data": data}), ""
        if args[:2] == ["pr", "list"]:
            return 0, "[]", ""
        if args[:2] == ["api", "repos/owner/repo/rules/branches/main"]:
            return 0, "[]", ""
        return 1, "", "fake gh: no answer for %s\n" % " ".join(args)

    def execute(self, args, cwd, seconds, env):
        if args[0] == "gh":
            return self.answer(args[1:])
        return state.run(args, cwd, seconds, dict(env, **ISOLATED))


@unittest.skipUnless(shutil.which("git"), "git is not on PATH")
class ReadStateTest(unittest.TestCase):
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
        return state.state_or_stop(cwd, self.home, TODAY, FakeGh().execute)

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
                             "repo", "plans")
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

    def test_the_read_carries_the_host_rule(self):
        s = self.read(self.work)
        self.assertEqual(s.by_label["host rule"], ["nothing required"])

    def test_a_folder_that_is_no_repository_gives_a_stop(self):
        s = self.read(self.home)
        self.assertEqual(s, state.Stop(state.NO_REPOSITORY))


class HostRuleTest(unittest.TestCase):
    def test_the_line_names_each_requirement_of_the_base(self):
        classic = {"pattern": "ma*", "requiresStatusChecks": True,
                   "requiredStatusCheckContexts": ["ci"], "requiresApprovingReviews": True,
                   "requiredApprovingReviewCount": 1, "requiresConversationResolution": True}
        review = {"type": "pull_request",
                  "parameters": {"required_approving_review_count": 1,
                                 "require_code_owner_review": True}}
        # Each row gives the classic rules and the rulesets as
        # `format_host_rule` takes them, each a pair of the data and the
        # reason its call failed, then the line after `host rule: `.
        rows = {
            "no rule and no ruleset": (([], None), ([], None), "nothing required"),
            "a rule of another branch": (([{**classic, "pattern": "release/*"}], None),
                                         ([], None), "nothing required"),
            "rules that guard only the branch": (
                ([], None), ([{"type": "deletion"}, {"type": "non_fast_forward"}], None),
                "nothing required"),
            "a classic rule by its pattern": (
                ([classic], None), ([], None),
                "checks passed (ci), approved (1), threads resolved"),
            # The approval that both sources ask for shows once.
            "both sources": (([classic], None), ([review, {"type": "required_signatures"}], None),
                             "checks passed (ci), approved (1), threads resolved,"
                             " code owner review, signed commits"),
            # GitHub's `*` does not cross a `/`.
            "a pattern of one level": (([{**classic, "pattern": "*"}], None), ([], None),
                                       "checks passed (ci), approved (1), threads resolved"),
            "an exact name over a wildcard": (
                ([{**classic, "pattern": "*"}, {"pattern": "main", "requiresLinearHistory": True}],
                 None), ([], None), "linear history"),
            # GitHub applies the wildcard rule created first, whatever the
            # order of the list. GitHub numbers its records in the order it
            # creates them, so the rule of `databaseId` 4 is the older one.
            "the older of two wildcards": (
                ([{"pattern": "ma*", "databaseId": 9, "requiresCommitSignatures": True},
                  {"pattern": "m*", "databaseId": 4, "requiresLinearHistory": True}], None),
                ([], None), "linear history"),
            # A rule may require checks without naming one, and a pull
            # request with no approval, a count of 0, which needs no phrase.
            "checks without names and no approval": (
                ([{"pattern": "main", "requiresStatusChecks": True,
                   "requiresApprovingReviews": True, "requiredApprovingReviewCount": 0}], None),
                ([], None), "checks passed"),
            "a class of characters": (
                ([{"pattern": "[lm]ain", "requiresLinearHistory": True}], None), ([], None),
                "linear history"),
            # `merge_queue` stands for any type of rule that katai does not
            # map to a phrase.
            "a rule katai does not know": (([], None), ([{"type": "merge_queue"}], None),
                                           "rule merge_queue"),
            "the classic rules unread": (
                (None, "gh: forbidden"), ([review], None),
                "approved (1), code owner review, classic rules unknown (gh: forbidden)"),
            "both unread": ((None, "gh: a"), (None, "gh: b"),
                            "classic rules unknown (gh: a), rulesets unknown (gh: b)"),
        }
        for name, (protection_rules, rulesets, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(state.format_host_rule(protection_rules, rulesets, "main"),
                                 "host rule: " + expected)
        # GitHub's `*` matches no `/`, so `release/*` names `release/1` and
        # no branch below it, such as `release/1/x`. The rule `*` names
        # neither branch, because both hold a `/`.
        nested = ([{**classic, "pattern": "release/*"}, {**classic, "pattern": "*"}], None)
        self.assertEqual(state.format_host_rule(nested, ([], None), "release/1/x"),
                         "host rule: nothing required")
        self.assertEqual(state.format_host_rule(nested, ([], None), "release/1"),
                         "host rule: checks passed (ci), approved (1), threads resolved")


class ReadHostRuleTest(unittest.TestCase):
    def test_an_answer_without_the_rules_is_unknown_and_not_nothing_required(self):
        # gh answers the GraphQL query with data that holds no repository,
        # and the rulesets with an empty list.
        def call(*args):
            return (0, json.dumps({"data": {}}), "") if "graphql" in args else (0, "[]", "")
        self.assertEqual(state.read_host_rule(call, "owner/repo", "main"),
                         "host rule: classic rules unknown (gh returned no protection rules)")


class LessonsTest(unittest.TestCase):
    def test_the_handed_files_name_the_units_that_wait_for_their_postmortem(self):
        # Each row holds the files of the lessons folder and the units that
        # wait.
        rows = {
            "a handed file": ({"a-handed.md": "Unit: a\nDate: 2026-12-03\nBranch: a\n"},
                              ["a"]),
            # The record of the unit `x-handed` names that unit and not `x`.
            "the record of a unit x-handed": ({"x-handed.md": "Unit: x-handed\n"}, []),
            "a Unit line below the first line": ({"d-handed.md": "Date: x\nUnit: d\n"}, []),
            "a record and candidates": ({"a.md": "Unit: a\n", "a-candidates.md": "Unit: a\n"},
                                        []),
            "two handed files": ({"b-handed.md": "Unit: b\n", "a-handed.md": "Unit: a\n"},
                                 ["a", "b"]),
        }
        for name, (files, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(state.waiting_units(sorted(files), files.get), expected)

    def test_a_lessons_folder_on_disk_gives_its_waiting_units(self):
        # Rows: a folder with a handed file, and a folder that does not
        # exist, as before the first unit's build review.
        root = tempfile.mkdtemp(prefix="lessons-")
        self.addCleanup(shutil.rmtree, root)
        with open(os.path.join(root, "a-handed.md"), "w") as f:
            f.write("Unit: a\n")
        rows = {"a folder with a handed file": (root, ["a"]),
                "a folder that does not exist": (os.path.join(root, "missing"), [])}
        for name, (folder, expected) in rows.items():
            with self.subTest(name):
                self.assertEqual(state.read_waiting(folder), (expected, None))

    def test_a_lessons_folder_that_cannot_be_read_gives_its_reason(self):
        # A file stands where the folder goes, so listing it fails.
        root = tempfile.mkdtemp(prefix="lessons-")
        self.addCleanup(shutil.rmtree, root)
        path = os.path.join(root, "lessons")
        open(path, "w").close()
        units, reason = state.read_waiting(path)
        self.assertIsNone(units)
        self.assertIn(path, reason)


class LabelValuesTest(unittest.TestCase):
    def test_a_value_keeps_a_colon(self):
        values = state.label_values(["recent: #3 fix \"feat(x): y\"", "recent: #2 a", "ci: none"])
        self.assertEqual(values, {"recent": ["#3 fix \"feat(x): y\"", "#2 a"], "ci": ["none"]})


if __name__ == "__main__":
    unittest.main()
