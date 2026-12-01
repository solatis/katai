"""Tests of step.py, with States that the tests build."""

import os
import shlex
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from state import Note, State, Stop  # noqa: E402

NOTE = Note("/r/.katai/AGENTS.md", "a note\n", "yes", "/r/.claude/AGENTS.md", None)


def a_state(note=NOTE, milestones="0 open", plans=(), seed_reports=(), branches=(), pulls=(),
            tracked="0", sync="0 0"):
    """Return a State with the values that the steps decide on, and others as the read gives them."""
    by_label = {"checkout": ["/r (main)"], "github": ["owner/repo"], "owner": ["own"],
                "plans": ["/h/plans"], "lessons": ["/h/lessons"], "milestones": [milestones],
                "tracked changes": [tracked], "base vs origin": [sync], "merge style": ["squash"]}
    return State(by_label, list(plans), list(seed_reports), list(branches), list(pulls), note)


def plan(name, status="approved", branch=None, base="main", unit="u", item="none"):
    return {"file": name + "-plan.md", "Status": status, "Item": item, "Unit": unit,
            "Branch": branch or name, "Base": base}


def branch(name, state="no pull request", number=None, commits=0, worktree=None):
    return {"name": name, "state": state, "number": number, "worktree": worktree,
            "commits": commits}


def pull(number, head):
    return {"number": number, "head": head, "base": "main", "sha": "abc", "checks": "SUCCESS",
            "merge": "CLEAN", "review": "none", "threads": 0, "comments": 0}


# Each row holds a situation by name: its State and its facts.
SITUATIONS = {
    "a note that git ignores": (a_state(), {}),
    "a note that git does not ignore": (a_state(note=NOTE._replace(excluded="no")), {}),
    "a note at the earlier place": (
        a_state(note=NOTE._replace(text=None, earlier_text="old\n")), {}),
    "no note": (a_state(note=NOTE._replace(text=None)), {}),
    "items reported": (a_state(), {"unit_kind": "items"}),
    "a description reported": (a_state(), {"unit_kind": "description"}),
    "an open milestone": (a_state(milestones="1 open"), {}),
    "no open milestone": (a_state(), {}),
}


class StepsTest(unittest.TestCase):
    def test_every_outcome_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for o in s.outcomes:
                with self.subTest(step=name, outcome=o.words):
                    self.assertIn(o.step, step.STEPS)
                    words = shlex.split(step.command("s.py", o.step, o.options))[2:]
                    # An option that the session fills in gets a value that
                    # its fact takes, and an optional one is left out.
                    argv, skip = [], False
                    for w in words:
                        if w.startswith("["):
                            skip = not w.endswith("]")
                            continue
                        if skip:
                            skip = not w.endswith("]")
                            continue
                        argv.append("x" if w.startswith("<") else w)
                    self.assertEqual(step.parse_args(argv)[0], o.step)

    def test_each_parts_function_returns_the_parts_of_its_situation(self):
        cases = {
            ("project_parts", "a note that git ignores"):
                ["project", "asked-once", "how-to-ask"],
            ("project_parts", "a note that git does not ignore"):
                ["project", "project-exclude", "asked-once", "how-to-ask"],
            ("context_parts", "items reported"): ["context-items", "context", "tracker"],
            ("context_parts", "a description reported"): ["context", "tracker"],
            ("context_parts", "a note at the earlier place"):
                ["move-note", "context", "tracker"],
            ("candidates_parts", "an open milestone"): ["candidates-milestones", "tracker"],
            ("candidates_parts", "no open milestone"): ["candidates-items", "tracker"],
            ("candidates_parts", "a note at the earlier place"):
                ["move-note", "candidates-items", "tracker"],
            ("triage_parts", "an open milestone"): ["check-and-cut"],
            ("triage_parts", "no open milestone"): ["triage"],
        }
        for (function, situation), expected in cases.items():
            with self.subTest(function=function, situation=situation):
                self.assertEqual(getattr(step, function)(*SITUATIONS[situation]), expected)

    def test_a_step_that_only_reports_holds_no_move_of_the_note(self):
        s, facts = SITUATIONS["a note at the earlier place"]
        for name in ("argument", "resume"):
            with self.subTest(name):
                self.assertNotIn("move-note", step.STEPS[name].parts(s, facts))

    def test_a_call_that_no_step_prints_is_refused(self):
        cases = {
            "a step that STEPS does not hold": ["plan"],
            "an option that no outcome leading to the step carries": ["shape", "--unit", "x"],
            "a kind of unit outside its cases": ["context", "--unit-kind", "bugs"],
            "an option without a value": ["challenge", "--unit"],
        }
        for name, argv in cases.items():
            with self.subTest(name):
                with self.assertRaises(step.StepError):
                    step.parse_args(argv)


class FirstStepTest(unittest.TestCase):
    def test_each_state_opens_with_its_step(self):
        cases = {
            "a Stop": (Stop("no GitHub origin"), {}, "stop"),
            "no note": (SITUATIONS["no note"][0], {}, "project"),
            "a note in place": (a_state(), {}, "argument"),
            "a note at the earlier place": (SITUATIONS["a note at the earlier place"][0], {},
                                            "argument"),
            "no note, opened by kt-start-next": (SITUATIONS["no note"][0], {"next": "yes"},
                                                 "project"),
            "a note in place, opened by kt-start-next": (a_state(), {"next": "yes"},
                                                         "candidates"),
            "a note at the earlier place, opened by kt-start-next": (
                SITUATIONS["a note at the earlier place"][0], {"next": "yes"}, "candidates"),
        }
        for name, (s, facts, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.first_step(s, facts), expected)


class StageOfTest(unittest.TestCase):
    def test_each_row_of_the_table_gives_its_stage_and_command(self):
        cases = {
            "a draft plan": (plan("a", status="draft"), [], [], "plan, review not approved"),
            "an approved plan without a branch": (plan("a"), [], [], "build waits"),
            "a branch with commits and no pull request": (
                plan("a"), [branch("a", commits=2)], [], "build, partly landed"),
            "an open pull request": (
                plan("a"), [branch("a", "open", 5, 2)], [pull(5, "a")],
                "build, checks and review"),
            "a merged pull request and the plan still present": (
                plan("a"), [branch("a", "merged", 5, 2)], [], "merged outside the stages"),
        }
        for name, (p, branches, pulls, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.stage_of(p, branches, pulls)[0], expected)

    def test_the_command_names_the_item_or_the_slug(self):
        self.assertEqual(step.stage_of(plan("a", item="#12 existing"), [], [])[1], "kt-build #12")
        self.assertEqual(step.stage_of(plan("a"), [], [])[1], "kt-build a")


class InFlightAndLeftoversTest(unittest.TestCase):
    def test_each_row_is_in_flight_a_leftover_or_neither(self):
        s = a_state(plans=[plan("a", unit="u")], seed_reports=["u-seed.md", "v-seed.md"],
                    branches=[branch("rules-x", "open", 7), branch("rules-y", "merged", 8),
                              branch("old", "closed", 9)],
                    pulls=[pull(3, "a"), pull(4, "other"), pull(7, "rules-x")])
        names = [e[0] for e in step.in_flight(s)]
        # The seed report of a unit that a plan names is no entry of its own,
        # and neither is the pull request of a plan's branch.
        self.assertEqual(names, ["a-plan.md", "v-seed.md", "pull request #4 (other)",
                                 "pull request #7 (rules-x)"])
        self.assertEqual(step.leftovers(s), ["branch merged: 1 (rules-y #8)",
                                             "branch closed: 1 (old #9)"])

    def test_untracked_files_are_no_leftover_and_tracked_changes_are(self):
        s = a_state(tracked="2")
        s.by_label["untracked"] = ["5"]
        self.assertEqual(step.leftovers(s), ["tracked changes: 2"])


if __name__ == "__main__":
    unittest.main()
