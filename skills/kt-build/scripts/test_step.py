"""Tests of step.py, with States that the tests build."""

import contextlib
import io
import itertools
import os
import shlex
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from state import State, Stop  # noqa: E402

TOP = "/r"


def a_state(plans=(), branches=(), pulls=(), ci="none", sync="0 0"):
    """Return a State with the values that the steps decide on, and others as
    the read gives them."""
    by_label = {"checkout": [TOP + " (main)"], "github": ["owner/repo"], "owner": ["own"],
                "plans": ["/h/plans"], "lessons": ["/h/lessons"], "base": ["main"],
                "base vs origin": [sync], "tracked changes": ["0"], "ci": [ci],
                "records": ["none"]}
    return State(by_label, list(plans), list(branches), list(pulls))


def plan(name, base="main", status="approved", unit="u", steps="CI none", style="squash"):
    p = {"file": name + "-plan.md", "Status": status, "Item": "none", "Unit": unit,
         "Branch": name, "Base": base, "PR title": "feat(x): " + name,
         "Steps": "tracker none, pull requests kt-github, %s, merge kt-github" % steps}
    return {**p, "Merge style": style} if style else p


def branch(name, state="no pull request", number=None, worktree=None, local=True):
    return {"name": name, "state": state, "number": number, "worktree": worktree,
            "commits": None, "local": local}


def pull(number, head, checks="SUCCESS"):
    return {"number": number, "head": head, "base": "main", "sha": "abc", "checks": checks,
            "merge": "CLEAN", "review": "none", "threads": 0, "comments": 0}


def next_commands(text):
    """Return the command of each outcome that a printed step names, by its words."""
    commands = {}
    for line in text.split("## Next", 1)[-1].splitlines():
        if line.startswith("- "):
            words, _, command = line[2:].partition(": `")
            commands[words] = command.rstrip("`")
    return commands


def argv_of(command):
    """Return the arguments of a printed command, each placeholder as "x"."""
    return ["x" if w.startswith("<") else w for w in shlex.split(command)[2:]]


# Each row holds a situation by name: its State and its facts.
SITUATIONS = {
    "a plan on the base": (a_state(plans=[plan("a")]), {"issue": "a"}),
    "a stacked plan": (a_state(plans=[plan("a"), plan("b", base="a")]), {"issue": "b"}),
    "a skill for CI": (a_state(plans=[plan("a", steps="CI ci-skill")]), {"issue": "a"}),
    "a CI the repository shows": (a_state(plans=[plan("a")], ci="github-actions (ci.yml)"),
                                  {"issue": "a"}),
    "no CI": (a_state(plans=[plan("a")]), {"issue": "a"}),
    "a CI that could not be read": (a_state(plans=[plan("a")], ci="unknown (gh: timeout)"),
                                    {"issue": "a"}),
    "two units": (a_state(plans=[plan("a"), plan("b", unit="w")]), {"issue": "a"}),
    "a plan without a merge style": (a_state(plans=[plan("a", style=None)]), {"issue": "a"}),
}


class StepsTest(unittest.TestCase):
    def test_every_outcome_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for o in s.outcomes:
                with self.subTest(step=name, outcome=o.words):
                    self.assertIn(o.step, list(step.STEPS) + ["open"])
                    options = [opt._replace(value="x") for opt in o.options]
                    argv = argv_of(step.command("s.py", o.step, options))
                    if o.step != "open":
                        self.assertEqual(step.parse_args(argv)[0], o.step)

    def test_each_parts_function_returns_the_parts_of_its_situation(self):
        cases = {
            "a plan on the base": (step.branch_parts, ["branch-base"]),
            "a stacked plan": (step.branch_parts, ["branch-stacked"]),
            "a skill for CI": (step.ci_parts, ["ci-skill", "ci"]),
            "a CI the repository shows": (step.ci_parts, ["ci-watch", "ci"]),
            "no CI": (step.ci_parts, ["ci-local", "ci"]),
            "a CI that could not be read": (step.ci_parts, ["ci-unknown", "ci"]),
            "two units": (step.issues_parts, ["issues", "issues-units"]),
        }
        for name, (parts, expected) in cases.items():
            with self.subTest(name):
                state, facts = SITUATIONS[name]
                self.assertEqual(parts(state, {**facts, "issues": "all"}), expected)


class StartOfTest(unittest.TestCase):
    def test_each_case_of_the_entry_check_gives_its_start(self):
        a = plan("a")
        here, there = TOP, "/elsewhere"
        cases = {
            "a draft plan": (a_state(plans=[plan("a", status="draft")]), step.HALTED),
            "no branch and no pull request": (a_state(plans=[a]), step.BRANCH),
            "no local branch and a merged pull request": (
                a_state(plans=[a], branches=[branch("a", "merged", 4, local=False)]),
                step.MERGED),
            "an open pull request whose checks passed": (
                a_state(plans=[a], branches=[branch("a", "open", 4)], pulls=[pull(4, "a")]),
                step.REVIEW),
            "an open pull request whose checks failed": (
                a_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "FAILURE")]), step.CI),
            "an open pull request whose checks are pending": (
                a_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "PENDING")]), step.CI),
            "an open pull request without checks, with a CI": (
                a_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "none")], ci="buildkite"), step.HALTED),
            "an open pull request without checks, without a CI": (
                a_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "none")]), step.REVIEW),
            "a branch without a pull request": (
                a_state(plans=[a], branches=[branch("a")]), step.HALTED),
            "a merged one": (a_state(plans=[a], branches=[branch("a", "merged", 4)]),
                             step.MERGED),
            "a closed one": (a_state(plans=[a], branches=[branch("a", "closed", 4)]),
                             step.HALTED),
            "a branch in another worktree": (
                a_state(plans=[a], branches=[branch("a", worktree=there)]), step.HALTED),
            "a branch in this worktree": (
                a_state(plans=[a], branches=[branch("a", "open", 4, worktree=here)],
                        pulls=[pull(4, "a")]), step.REVIEW),
            "a branch that two plans name": (
                a_state(plans=[a, {**plan("b"), "Branch": "a"}]), step.HALTED),
            # The rows where two cases meet: the answer shows which was tested
            # first.
            "a draft plan whose branch has an open pull request": (
                a_state(plans=[plan("a", status="draft")], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a")]), step.HALTED),
            "a branch that two plans name, with an open pull request": (
                a_state(plans=[a, {**plan("b"), "Branch": "a"}],
                        branches=[branch("a", "open", 4)], pulls=[pull(4, "a")]),
                step.HALTED),
            "a branch in another worktree, with an open pull request": (
                a_state(plans=[a], branches=[branch("a", "open", 4, worktree=there)],
                        pulls=[pull(4, "a")]), step.HALTED),
        }
        for name, (state, at) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.start_of(state.plans[0], state, TOP).at, at)


class LandingOrderTest(unittest.TestCase):
    def test_each_plan_follows_its_base(self):
        # Every permutation of a chain of four plans and of a tree of four
        # plans, so that a failing run names the order it was given.
        chain = [plan("a"), plan("b", "a"), plan("c", "b"), plan("d", "c")]
        tree = [plan("a"), plan("b", "a"), plan("c", "a"), plan("d", "b")]
        for plans in (chain, tree):
            for order in itertools.permutations(plans):
                with self.subTest([p["Branch"] for p in order]):
                    ordered, left = step.landing_order(list(order))
                    seen = [p["Branch"] for p in ordered]
                    self.assertEqual(left, [])
                    for p in ordered:
                        if p["Base"] in seen:
                            self.assertLess(seen.index(p["Base"]), seen.index(p["Branch"]))

    def test_a_base_outside_the_run_counts_as_landed(self):
        ordered, left = step.landing_order([plan("b", "pushed-elsewhere")])
        self.assertEqual(([p["Branch"] for p in ordered], left), (["b"], []))

    def test_a_cycle_of_bases_is_left_out_and_returned(self):
        ring = [plan("a", "b"), plan("b", "a"), plan("c", "c"), plan("d")]
        ordered, left = step.landing_order(ring)
        self.assertEqual([p["Branch"] for p in ordered], ["d"])
        self.assertEqual(sorted(p["Branch"] for p in left), ["a", "b", "c"])


class NextStepTest(unittest.TestCase):
    def test_the_merge_style_is_asked_only_where_the_plan_lacks_it(self):
        lacking, facts = SITUATIONS["a plan without a merge style"]
        self.assertEqual(step.next_step("merge-style", lacking, facts), "merge-style")
        self.assertEqual(step.next_step("merge-style", lacking, {**facts, "merge_style": "squash"}),
                         "branch")
        named, facts = SITUATIONS["a plan on the base"]
        self.assertEqual(step.next_step("merge-style", named, facts), "branch")


class MainTest(unittest.TestCase):
    # A State that the test built stands for the read of the repository, a
    # list of pull requests that the test holds stands for the fresh read, and
    # the run file lies in a home folder of the test.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-build-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.state = a_state(plans=[plan("a"), plan("b", "a")])
        self.fresh = ([], None)

    def call(self, *argv):
        """Run main with argv and return the status, stdout and stderr."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home,
                               read=lambda cwd, home: self.state,
                               fresh=lambda cwd, home: self.fresh)
        return status, out.getvalue(), err.getvalue()

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        path = ["the first issue that starts at the commits", "the branch is cut",
                "the plan's last commit landed", "every check ran and each finding is closed",
                "the pull request is open", "the next issue starts at the commits",
                "the branch is cut", "the plan's last commit landed",
                "every check ran and each finding is closed", "the pull request is open",
                "no issue is left to build, and the first pull request waits for its review",
                "the owner answered the review",
                "approved, and the next pull request waits for its review",
                "the owner answered the review",
                "approved, and no pull request waits for its review"]
        status, out, _ = self.call("open")
        for words in path:
            self.assertEqual(status, 0, out)
            status, out, _ = self.call(*argv_of(next_commands(out)[words]))
        self.assertEqual(status, 0)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["message"].title), out)
        self.assertNotIn("## Next", out)

    def test_a_later_call_reads_what_an_earlier_one_reported(self):
        self.call("open", "--issues", "b")
        # The repository changes after `open`, and the later call still holds
        # the issues that `open` was given.
        self.state = a_state()
        status, _, err = self.call("branch", "--issue", "a")
        self.assertEqual(status, 2)
        self.assertIn("no issue a", err)
        status, out, _ = self.call("branch", "--issue", "b")
        self.assertEqual(status, 0)
        self.assertIn("git switch -c b a", out)

    def test_a_call_for_an_issue_of_no_run_is_refused(self):
        self.call("open")
        status, _, err = self.call("branch", "--issue", "other")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_a_call_without_open_names_open(self):
        status, out, err = self.call("branch", "--issue", "a")
        self.assertEqual(status, 2)
        self.assertIn("open", err)
        self.assertEqual(out, "")

    def test_an_unwritable_run_file_gives_one_line(self):
        # The home folder is a file, so the folder of the run files cannot
        # be made.
        shutil.rmtree(self.home)
        open(self.home, "w").close()
        status, out, err = self.call("open")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)

    def test_the_frame_prints_above_the_first_step_and_not_above_a_stop(self):
        frame = step.read_texts(step.STEPS_FOLDER)["frame"].splitlines()[0]
        _, out, _ = self.call("open")
        self.assertTrue(out.startswith(frame))
        _, out, _ = self.call("branch", "--issue", "a")
        self.assertNotIn(frame, out)
        self.state = Stop("no GitHub origin")
        _, out, _ = self.call("open")
        self.assertNotIn(frame, out)

    def test_a_review_prints_the_pull_requests_of_the_fresh_read(self):
        self.call("open")
        self.fresh = ([pull(9, "a", "PENDING")], None)
        _, out, _ = self.call("review", "--issue", "a")
        self.assertIn("#9, head abc, checks PENDING", out)

    def test_a_fresh_read_that_fails_gives_one_line(self):
        self.call("open")
        self.fresh = (None, "gh: timeout")
        status, out, err = self.call("review", "--issue", "a")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)
        self.assertIn("gh: timeout", err)


if __name__ == "__main__":
    unittest.main()
