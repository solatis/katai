"""Tests of step.py, with repository states that the tests build."""

import contextlib
import io
import itertools
import json
import os
import random
import re
import shlex
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import step  # noqa: E402
from repo_state import RepoState, Stop  # noqa: E402

HEAD = "a" * 40


def a_repo_state(plans=(), branches=None, pulls=(), ci="none", checks=None, milestones="0 open",
                 tracked="0", sync="0 0", worktrees=("/r",)):
    """Return a RepoState with the values that the steps decide on, and others
    as the read gives them. Where no branches are given, each plan gets a local
    branch at HEAD.
    worktrees holds the folders that git lists, the main checkout `/r` alone
    where the test names no other. Each unit of a plan gets the folder
    `/h/units/0001-<unit>`."""
    folders = {u: "/h/units/0001-" + u for u in {p["unit"] for p in plans}}
    by_label = {"checkout": ["/r (main)"], "github": ["owner/repo"], "owner": ["own"],
                "units": ["/h/units"], "base": ["main"],
                "base vs origin": [sync], "tracked changes": [tracked], "ci": [ci],
                "milestones": [milestones], "worktrees": ["/h/worktrees"]}
    if branches is None:
        branches = [branch(p["Branch"]) for p in plans]
    checks = checks if checks is not None else {
        str(p["number"]): "check_steps: 0 findings in 3 files at abc" for p in pulls}
    return RepoState(by_label, plans, list(branches), list(pulls), checks, list(worktrees),
                     folders)


def plan(name, base="main", unit="u", style="squash", ticket="none", lands="main",
         steps="tracker none, pull requests kt-github, CI none, merge kt-github",
         reviewer=None, status="reviewed"):
    p = {"unit": unit, "file": name + "-plan.md",
         "path": "/h/units/0001-%s/%s-plan.md" % (unit, name), "Status": status, "Ticket": ticket,
         "Branch": name, "Base": base, "PR title": "feat(x): " + name, "Lands on": lands,
         "Steps": steps}
    lines = {"Merge style": style, "Reviewer": reviewer}
    return {**p, **{k: v for k, v in lines.items() if v}}


def branch(name, state="open", number=None, head=HEAD, local=True):
    return {"name": name, "state": state, "number": number, "worktree": None,
            "local": local, "head": head}


def pull(number, head, base="main", checks="SUCCESS", merge=None, review="APPROVED",
         full_sha=HEAD, change_requesters=(), threads=0):
    """Return an open pull request as the read gives it. Where the test names
    no merge state, it is the one GitHub reports where the base requires its
    checks: BLOCKED for a failed or running check, else CLEAN."""
    merge = merge or ("BLOCKED" if checks in ("FAILURE", "PENDING") else "CLEAN")
    return {"number": number, "head": head, "base": base, "sha": full_sha[:12],
            "full_sha": full_sha, "checks": checks, "merge": merge, "review": review,
            "threads": threads, "comments": 0, "change_requesters": list(change_requesters)}


def next_commands(text):
    commands = {}
    for line in text.split("## Next", 1)[-1].splitlines():
        if line.startswith("- "):
            label, _, command = line[2:].partition(": `")
            commands[label] = command.rstrip("`")
    return commands


def argv_of(command):
    return ["x" if w.startswith("<") else w for w in shlex.split(command)[2:]]


# The run state of a call on work item `a` whose failed check the owner overruled.
OVERRULED_A = step.with_overrules({"work_item": "a", "overrule": "a:checks:" + HEAD[:12]})

# Each row holds a context by name: its RepoState and its run state, the
# values that the run file keeps for a call, such as its work item. A row with
# `ci="buildkite"` gives the repository CI, so that a head without any check
# may still get one. A check makes a pull request wait only where the host
# blocks the merge for it, under the merge state BLOCKED.
CONTEXTS = {
    "a squash": (a_repo_state([plan("a")], pulls=[pull(1, "a")]), {"work_item": "a"}),
    "a fast-forward": (a_repo_state([plan("a", style="fast-forward")], pulls=[pull(1, "a")]),
                       {"work_item": "a"}),
    "a merge commit": (a_repo_state([plan("a", style="merge commit")], pulls=[pull(1, "a")]),
                       {"work_item": "a"}),
    "no merge style": (a_repo_state([plan("a", style=None)], pulls=[pull(1, "a")]),
                       {"work_item": "a"}),
    "a style the owner answered": (a_repo_state([plan("a", style=None)], pulls=[pull(1, "a")]),
                                   {"work_item": "a", "merge_style_a": "fast-forward"}),
    "a skill for the tracker": (
        a_repo_state([plan("a", ticket="AB-1", steps="tracker ab-skill, merge kt-github")],
                     pulls=[pull(1, "a")]), {"work_item": "a"}),
    "a GitHub issue": (a_repo_state([plan("a", ticket="#4")], pulls=[pull(1, "a")]),
                       {"work_item": "a"}),
    "a ticket of another tracker": (a_repo_state([plan("a", ticket="AB-1")], pulls=[pull(1, "a")]),
                                   {"work_item": "a"}),
    "an unknown merge style": (a_repo_state([plan("a", style="rebase")], pulls=[pull(1, "a")]),
                               {"work_item": "a"}),
    "release lines and a milestone": (
        a_repo_state([plan("a", lands="main, release-1")], pulls=[pull(1, "a")],
                     milestones="1 open"), {"work_item": "a"}),
    "a completed unit": (a_repo_state([plan("a")], pulls=[pull(1, "a")]),
                         {"work_item": "a", "unit": "u", "cleaned": "a"}),
    "a completed unit with its worktree": (
        a_repo_state([plan("a")], pulls=[pull(1, "a")], worktrees=("/r", "/h/worktrees/unit-u")),
        {"work_item": "a", "unit": "u", "cleaned": "a"}),
    "a recorded completed unit": (a_repo_state([plan("a")], pulls=[pull(1, "a")]),
                                  {"work_item": "a", "unit": "u", "cleaned": "a",
                                   "units_completed": "u"}),
    "a waiting pull request": (
        a_repo_state([plan("a"), plan("b", "a")],
                     pulls=[pull(1, "a", checks="PENDING", merge="BLOCKED"),
                            pull(2, "b", base="a")],
                     ci="buildkite"), {"work_item": "a"}),
    "a waiting pull request with a CI skill": (
        a_repo_state([plan("a", steps="tracker none, pull requests kt-github, CI ci-skill, "
                                      "merge kt-github")],
                     pulls=[pull(1, "a", checks="PENDING", merge="BLOCKED")], ci="buildkite"),
        {"work_item": "a"}),
    "a pull request that waits for a review": (
        a_repo_state([plan("a")], pulls=[pull(1, "a", review="REVIEW_REQUIRED")]),
        {"work_item": "a"}),
    "an overruled work item": (
        a_repo_state([plan("a")], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                     ci="buildkite"), OVERRULED_A),
    "an overruled work item under a fast-forward": (
        a_repo_state([plan("a", style="fast-forward")],
                     pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")], ci="buildkite"),
        OVERRULED_A),
    # The checks passed and the host still blocks the merge, for a protection
    # that the read does not name.
    "an overruled check whose re-run passed, with another block": (
        a_repo_state([plan("a")], pulls=[pull(1, "a", checks="SUCCESS", merge="BLOCKED")],
                     ci="buildkite"), OVERRULED_A),
    "an overruled check whose re-run still runs": (
        a_repo_state([plan("a")], pulls=[pull(1, "a", checks="PENDING", merge="BLOCKED")],
                     ci="buildkite"), OVERRULED_A),
    "an overruled check that the host does not block on": (
        a_repo_state([plan("a")], pulls=[pull(1, "a", checks="FAILURE", merge="UNSTABLE")],
                     ci="buildkite"), OVERRULED_A),
}


class StepsTest(unittest.TestCase):
    def test_every_transition_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for o in s.transitions:
                with self.subTest(step=name, transition=o.label):
                    self.assertIn(o.to, list(step.STEPS) + ["open"])
                    options = [opt._replace(value="x") for opt in o.options]
                    argv = argv_of(step.command("s.py", o.to, options))
                    if o.to != "open":
                        self.assertEqual(step.parse_args(argv)[0], o.to)

    def test_the_owner_s_pick_of_the_pull_requests_is_asked_for_in_the_command(self):
        repo_state, _ = CONTEXTS["a squash"]
        texts = step.read_texts(step.STEPS_FOLDER)
        # The run was opened without the owner's selection.
        text = step.render_step("pulls", repo_state, {}, texts, "s.py")
        command = next_commands(text)["the owner picked which pull requests to merge"]
        self.assertIn("--selection <selection>", command)

    def test_a_new_overrule_keeps_the_overrules_that_the_run_holds(self):
        repo_state, run_state = CONTEXTS["an overruled work item"]
        # The overrule is the one transition of `closing`.
        closing = step.STEPS["closing"]
        command = step.transition_lines(closing, repo_state, run_state, "s.py")[0]
        self.assertIn("--overrule 'a:checks:%s,<overrule>'" % HEAD[:12], command)
        fresh = step.transition_lines(closing, repo_state, {"work_item": "a"}, "s.py")[0]
        self.assertIn("--overrule <overrule>", fresh)

    def test_only_a_last_step_has_no_transition(self):
        last = {n for n, s in step.STEPS.items() if not s.transitions}
        self.assertEqual(last, {"stop"})

    def test_each_templates_function_returns_the_templates_of_its_context(self):
        cases = {
            "a squash": (step.land_templates, ["land-squash", "handing"]),
            "a fast-forward": (step.land_templates, ["land-fast-forward", "handing"]),
            "a merge commit": (step.land_templates, ["land-merge-commit", "handing"]),
            "a style the owner answered": (step.land_templates, ["land-fast-forward", "handing"]),
            "an unknown merge style": (step.land_templates, ["land-unknown", "handing"]),
            "a skill for the tracker": (step.ticket_templates, ["ticket-skill"]),
            "a GitHub issue": (step.ticket_templates, ["ticket-github"]),
            "a ticket of another tracker": (step.ticket_templates, ["ticket-other"]),
            "an overruled work item": (
                step.land_templates, ["land-squash", "land-overrule", "handing"]),
            "an overruled work item under a fast-forward": (
                step.land_templates, ["land-fast-forward", "land-overrule", "handing"]),
            # The host merges an UNSTABLE pull request by the plain merge
            # command. Only a pull request that the host blocks needs the
            # admin override, the host's merge past its own protection.
            "an overruled check that the host does not block on": (
                step.land_templates, ["land-squash", "handing"]),
            # The template of the admin override prints only where the
            # overruled failed check is what blocks the merge. In these two
            # rows the check passed or still runs.
            "an overruled check whose re-run passed, with another block": (
                step.land_templates, ["land-squash", "handing"]),
            "an overruled check whose re-run still runs": (
                step.land_templates, ["land-squash", "handing"]),
        }
        for name, (templates, expected) in cases.items():
            with self.subTest(name):
                repo_state, run_state = CONTEXTS[name]
                self.assertEqual(templates(repo_state, run_state), expected)


# The head that an overrule names by default is the 12 characters of the
# head that `pull_line` prints for a pull request, a prefix of its commit.
def overrule(word, head=HEAD[:12]):
    """Return the owner's Overrule of the condition that word names, on the
    work item `a` and the head given."""
    return step.Overrule("a", step.OVERRULABLE[word], head)


class WaitTest(unittest.TestCase):
    def test_each_waiting_pull_request_names_its_watch(self):
        # Each row holds the waiting pull requests of a context: the slug,
        # the condition it waits on, and what watches it.
        cases = {
            "a waiting pull request": [("a", step.CHECKS, ("checks", "kt-github")),
                                       # b waits for its parent, whose
                                       # watch reports b too.
                                       ("b", step.PARENT_WAITS, None)],
            "a waiting pull request with a CI skill": [("a", step.CHECKS,
                                                        ("checks", "ci-skill"))],
            "a pull request that waits for a review": [("a", step.REVIEW,
                                                        ("reviews", "kt-github"))],
        }
        for name, expected in cases.items():
            with self.subTest(name):
                repo_state, run_state = CONTEXTS[name]
                found = []
                for slug in step.waiting_work_items(repo_state, run_state):
                    waiting = next(p for p in repo_state.plans if step.slug_of(p) == slug)
                    answer = step.work_item_answer(repo_state, {**run_state, "work_item": slug})
                    found.append((slug, answer.condition, step.watch_of(waiting, answer)))
                self.assertEqual(found, expected)


class ReadyOrReasonTest(unittest.TestCase):
    def test_each_failing_condition_answers_its_wait_or_stop(self):
        a = plan("a")
        wait, stop = step.Waiting, step.Stopped
        cases = {
            "ready": (a_repo_state([a], pulls=[pull(1, "a")]), None),
            "a plan without an open pull request": (a_repo_state([a]), (stop, step.NO_PLAN)),
            # The fresh read, made again before `land`, shows b's pull
            # request retargeted to the base after a's squash, while b's plan
            # still names a as its base.
            "a child whose head a squash moved, judged from the fresh read": (
                a_repo_state([plan("b", base="a")], branches=[branch("b", head="c" * 40)],
                             pulls=[pull(2, "b", base="main", full_sha="c" * 40)]), None),
            "a head that differs from the local branch": (
                a_repo_state([a], branches=[branch("a", head="b" * 40)], pulls=[pull(1, "a")]),
                (stop, step.HEAD_DIFFERS)),
            # The host's merge rule decides whether a check counts. GitHub
            # shows a check that the host does not require as the merge state
            # UNSTABLE, under which it merges.
            "checks failed that the host does not require": (
                a_repo_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="UNSTABLE")],
                             ci="buildkite"), None),
            "checks running that the host does not require": (
                a_repo_state([a], pulls=[pull(1, "a", checks="PENDING", merge="UNSTABLE")],
                             ci="buildkite"), None),
            "no check and no CI": (a_repo_state([a], pulls=[pull(1, "a", checks="none")]), None),
            "a review that is required": (
                a_repo_state([a], pulls=[pull(1, "a", review="REVIEW_REQUIRED")]),
                (wait, step.REVIEW)),
            "a change request under a review decision of none": (
                a_repo_state([a], pulls=[pull(1, "a", review="none", change_requesters=["x"])]),
                (stop, step.CHANGES)),
            # Threads stop a pull request only where the host requires them
            # resolved, and then GitHub shows the merge state BLOCKED.
            "threads that the host does not require resolved": (
                a_repo_state([a], pulls=[pull(1, "a", threads=2)]), None),
            "BEHIND under a squash": (a_repo_state([a], pulls=[pull(1, "a", merge="BEHIND")]),
                                      (stop, step.MERGE_STATE)),
            # Where the plan names no style, the step `merge-style` asks the
            # owner before `land`, and `land` judges the pull request again
            # with the answer.
            "BEHIND where no style is known yet": (
                a_repo_state([plan("a", style=None)], pulls=[pull(1, "a", merge="BEHIND")]),
                None),
            "BEHIND under a fast-forward": (
                a_repo_state([plan("a", style="fast-forward")],
                             pulls=[pull(1, "a", merge="BEHIND")]), None),
            "UNKNOWN": (a_repo_state([a], pulls=[pull(1, "a", merge="UNKNOWN")]),
                        (stop, step.MERGE_STATE)),
            "BLOCKED with checks running": (
                a_repo_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="PENDING")]),
                (wait, step.CHECKS)),
            "BLOCKED with a review required": (
                a_repo_state([a], pulls=[pull(1, "a", merge="BLOCKED", review="REVIEW_REQUIRED")]),
                (wait, step.REVIEW)),
            "BLOCKED with a failed check": (
                a_repo_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="FAILURE")]),
                (stop, step.CHECKS)),
            "BLOCKED with no check and no CI": (
                a_repo_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="none")]),
                (stop, step.BLOCKED)),
            "BLOCKED with no check yet and CI": (
                a_repo_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="none")],
                             ci="buildkite"),
                (wait, step.CHECKS)),
            # The pull request of the row has passed checks and no missing
            # review, so nothing that the read shows explains the block.
            "BLOCKED with nothing behind it": (
                a_repo_state([a], pulls=[pull(1, "a", merge="BLOCKED")]), (stop, step.BLOCKED)),
            "findings of the step check": (
                a_repo_state([a], pulls=[pull(1, "a")], checks={"1": "check_steps: 2 findings"}),
                (stop, step.STEP_CHECK)),
            "no line of the step check": (a_repo_state([a], pulls=[pull(1, "a")], checks={}),
                                          (stop, step.STEP_CHECK)),
            "a base that lands nowhere before it": (
                a_repo_state([plan("b", base="x")], pulls=[pull(2, "b", base="x")]),
                (stop, step.BASE)),
            # A conflict stops the pull request, also where no check has
            # reported yet in a repository with CI.
            "no check yet and a conflict": (
                a_repo_state([a], pulls=[pull(1, "a", checks="none", merge="DIRTY")],
                             ci="buildkite"), (stop, step.MERGE_STATE)),
            "checks running and findings of the step check": (
                a_repo_state([a], pulls=[pull(1, "a", checks="PENDING", merge="BLOCKED")],
                             ci="buildkite",
                             checks={"1": "check_steps: 2 findings"}), (stop, step.STEP_CHECK)),
            # The rows below carry the owner's overrule as a third column.
            "an overruled failed check that the host blocks on": (
                a_repo_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                             ci="buildkite"), None, overrule("checks")),
            "an overruled check and a required review": (
                a_repo_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED",
                                              review="REVIEW_REQUIRED")], ci="buildkite"),
                (wait, step.REVIEW), overrule("checks")),
            "an overruled check and a change request": (
                a_repo_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED",
                                              change_requesters=["x"])],
                             ci="buildkite"), (stop, step.CHANGES), overrule("checks")),
            "an overruled check and a conflict": (
                a_repo_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="DIRTY")],
                             ci="buildkite"), (stop, step.MERGE_STATE), overrule("checks")),
            "an overruled check and a head that differs": (
                a_repo_state([a], branches=[branch("a", head="b" * 40)],
                             pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                             ci="buildkite"),
                (stop, step.HEAD_DIFFERS), overrule("checks")),
            "an overrule of another head": (
                a_repo_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                             ci="buildkite"), (stop, step.CHECKS), overrule("checks", "b" * 12)),
            "a plan that is approved and not reviewed": (
                a_repo_state([plan("a", status="approved")], pulls=[pull(1, "a")]),
                (stop, step.NOT_REVIEWED)),
            # The overruled check fails too, so the row shows that the status
            # stops the pull request where an overrule passes the check.
            "an approved plan under an overrule": (
                a_repo_state([plan("a", status="approved")],
                             pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                             ci="buildkite"), (stop, step.NOT_REVIEWED), overrule("checks")),
        }
        # A row of two columns gives no overrule, and a row of three gives
        # one. No branch lands before the pull request, and the base counts
        # as landing in `ready_or_reason` itself.
        for name, (repo_state, expected, *overrules) in cases.items():
            with self.subTest(name):
                answer = step.ready_or_reason(repo_state.plans[0], repo_state, [],
                                              overrules=overrules)
                self.assertEqual((type(answer), answer.condition) if answer else None, expected)

    def test_a_child_of_a_landed_work_item_whose_slug_is_not_its_branch_may_merge(self):
        # The run records the slugs it landed, and a child's base names the
        # parent's branch.
        parent = {**plan("feature-a"), "file": "a-plan.md"}
        repo_state = a_repo_state([parent, plan("b", base="feature-a")],
                                  pulls=[pull(2, "b", base="feature-a")])
        values = step.work_item_values(repo_state, {"work_item": "b", "landed": "a"})
        self.assertEqual(values["ready"], "ready")

    def test_a_stop_or_a_wait_reaches_exactly_what_is_stacked_on_it(self):
        # Every permutation of a chain of four and of a tree of four pull
        # requests, with each stopped by a failed check or waiting on a
        # running one in turn: exactly the ones above it stop or wait too,
        # each for its parent.
        # Each shape maps a branch to its base. Its second map gives for each
        # marked branch the branches that stop or wait, the marked one
        # included, as a string of one-letter branch names.
        shapes = {"chain": ({"a": "main", "b": "a", "c": "b", "d": "c"},
                            {"a": "abcd", "b": "bcd", "c": "cd", "d": "d"}),
                  "tree": ({"a": "main", "b": "a", "c": "a", "d": "b"},
                           {"a": "abcd", "b": "bd", "c": "c", "d": "d"})}
        kinds = {"FAILURE": step.PARENT_STOPPED, "PENDING": step.PARENT_WAITS}
        for shape, expected in shapes.values():
            for marked in shape:
                for checks, parent in kinds.items():
                    for order in itertools.permutations(shape):
                        with self.subTest(shape=shape, marked=marked, checks=checks,
                                          order=order):
                            plans = [plan(n, base=shape[n]) for n in order]
                            pulls = [pull(i, n, base=shape[n],
                                          checks=checks if n == marked else "SUCCESS")
                                     for i, n in enumerate(order, 1)]
                            repo_state = a_repo_state(plans, pulls=pulls, ci="buildkite")
                            out = {p["Branch"]: a for p, a in step.judged(repo_state, {}) if a}
                            above = set(expected[marked])
                            self.assertEqual(set(out), above)
                            self.assertEqual({n for n, a in out.items()
                                              if a.condition == parent}, above - {marked})

    def test_a_stop_reaches_a_stack_of_three(self):
        repo_state = a_repo_state([plan("a"), plan("b", "a"), plan("c", "b")],
                                  pulls=[pull(1, "a", checks="FAILURE"), pull(2, "b", base="a"),
                                         pull(3, "c", base="b")], ci="buildkite")
        conditions = [a.condition for _, a in step.judged(repo_state, {})]
        self.assertEqual(conditions, [step.CHECKS, step.PARENT_STOPPED, step.PARENT_STOPPED])


class FirstEnabledTest(unittest.TestCase):
    def test_a_step_is_left_out_where_its_plan_has_no_use_for_it(self):
        bare, run_state = CONTEXTS["a squash"]
        self.assertEqual(step.first_enabled("release-lines", bare, run_state), "builds")
        self.assertEqual(step.first_enabled("ticket", bare, run_state), "cleanup")
        self.assertEqual(step.first_enabled("milestone", bare, run_state), "after")
        full, run_state = CONTEXTS["release lines and a milestone"]
        self.assertEqual(step.first_enabled("release-lines", full, run_state), "release-lines")
        self.assertEqual(step.first_enabled("milestone", full, run_state), "milestone")

    def test_each_stop_of_the_stage_gives_its_reason(self):
        cases = {
            "a Stop of the read": Stop("no GitHub origin"),
            "tracked changes": a_repo_state([plan("a")], pulls=[pull(1, "a")], tracked="2"),
            "a failed fetch": a_repo_state([plan("a")], pulls=[pull(1, "a")],
                                           sync="0 0 (fetch failed: x)"),
            "a local base ahead of origin": a_repo_state([plan("a")], pulls=[pull(1, "a")],
                                                         sync="2 0"),
            "nothing to merge": a_repo_state([plan("a")], branches=[]),
        }
        for name, repo_state in cases.items():
            with self.subTest(name):
                self.assertTrue(step.stop_reason(repo_state, {}))
        self.assertIsNone(step.stop_reason(CONTEXTS["a squash"][0], {}))

    def test_each_pull_request_follows_the_one_it_stacks_on(self):
        for order in itertools.permutations(["a", "b", "c"]):
            with self.subTest(order):
                bases = {"a": "main", "b": "a", "c": "b"}
                plans = [plan(n, base=bases[n]) for n in order]
                self.assertEqual([p["Branch"] for p in step.landing_order(plans)],
                                 ["a", "b", "c"])

    def test_what_follows_the_last_work_item(self):
        repo_state, run_state = CONTEXTS["a completed unit"]
        run_state = {**run_state, "order": "a:ready"}
        self.assertEqual(step.to_unit(repo_state, run_state), {"unit": "u"})
        # The unit is still to be recorded as completed, until the value
        # `units_completed` of the run state names it.
        self.assertIsNone(step.nothing_left(step.NONE_WAIT)(repo_state, run_state))
        done = {**run_state, "units_completed": "u"}
        self.assertIsNone(step.to_unit(repo_state, done))
        self.assertEqual(step.nothing_left(step.NONE_WAIT)(repo_state, done), {})
        self.assertIsNone(step.nothing_left(step.SOME_WAIT)(repo_state, done))
        # A pull request that waits, recorded by `open` or by `land`, leads
        # the end of the last work item to the wait and not to the closing
        # lines.
        for waits in ({"order": "a:ready,b:waiting"}, {"waiting": "b"}):
            with self.subTest(waits):
                waiting = {**done, **waits}
                self.assertEqual(step.nothing_left(step.SOME_WAIT)(repo_state, waiting), {})
                self.assertIsNone(step.nothing_left(step.NONE_WAIT)(repo_state, waiting))
        # `pulls` with nothing ready leads to the wait where a pull request
        # waits, and to the closing lines where none does.
        pending, _ = CONTEXTS["a waiting pull request"]
        self.assertEqual(step.none_ready(step.SOME_WAIT)(pending, {}), {})
        self.assertIsNone(step.none_ready(step.NONE_WAIT)(pending, {}))
        # `repo_state` is still the completed unit's RepoState, here with a
        # stopped work item in the order.
        stopped = {"order": "a:stopped"}
        self.assertIsNone(step.none_ready(step.SOME_WAIT)(repo_state, stopped))
        self.assertEqual(step.none_ready(step.NONE_WAIT)(repo_state, stopped), {})
        # Two units: the second is recorded after the first.
        two = a_repo_state([plan("a"), plan("c", unit="w")],
                           pulls=[pull(1, "a"), pull(3, "c")])
        run_state = {"order": "a:ready,c:ready", "work_item": "c", "cleaned": "a,c",
                     "units_completed": "u"}
        self.assertEqual(step.to_unit(two, run_state), {"unit": "w"})
        # Where the run landed nothing and its one work item is stopped, no
        # work item and no completed unit is left and no pull request waits,
        # so the transition to the step `closing` is offered.
        self.assertEqual(step.nothing_left(step.NONE_WAIT)(repo_state, {"order": "a:stopped",
                                                                        "work_item": "a"}), {})
        # A completed unit passes the removal of its worktree, where git lists
        # one at `<worktrees>/unit-<slug>`, and goes to the step that records
        # it as completed where it lists none.
        # `first_enabled` starts at the step that a transition names and gives
        # the first one whose guard passes.
        with_tree, run_state = CONTEXTS["a completed unit with its worktree"]
        self.assertEqual(step.first_enabled("worktree", with_tree, run_state), "worktree")
        self.assertEqual(step.first_enabled("worktree", repo_state, run_state),
                         "unit-completed")
        # The command of that transition carries the unit.
        self.assertEqual(step.parse_args(["worktree", "--unit", "u"]),
                         ("worktree", {"unit": "u"}))

    def test_a_kept_worktree_is_named_at_the_close(self):
        repo_state, run_state = CONTEXTS["a completed unit with its worktree"]
        # The transition "git refused" of `worktree` leads to `unit-completed`
        # with the value `kept_worktree` of the run state, which the run file
        # keeps among `kept_worktrees`.
        recorded = step.run_state_to_record(
            "unit-completed", {**run_state, "kept_worktree": "/h/worktrees/unit-u"})
        self.assertNotIn("kept_worktree", recorded)
        self.assertEqual(step.closing_values(repo_state, recorded)["kept_worktrees"],
                         "/h/worktrees/unit-u")

    def test_a_land_that_finds_its_pull_request_waiting_records_it(self):
        repo_state, run_state = CONTEXTS["a waiting pull request"]
        self.assertEqual(step.with_found_wait(repo_state, run_state, "land")["waiting"], "a")
        ready, run_state = CONTEXTS["a squash"]
        self.assertNotIn("waiting", step.with_found_wait(ready, run_state, "land"))
        # The child of the waiting work item waits with it, although `open`
        # recorded it as ready.
        child = {"order": "a:ready,b:ready", "work_item": "b", "waiting": "a"}
        self.assertEqual(step.work_item_answer(repo_state, child).condition, step.PARENT_WAITS)

    def test_a_pull_request_is_named_by_its_number(self):
        repo_state = a_repo_state([plan("a"), plan("b", "a")],
                                  pulls=[pull(1, "a"), pull(2, "b", base="a")])
        self.assertEqual(step.order_of(repo_state, {"selection": "#1"}), [("a", "ready")])

    def test_a_merged_plan_that_nobody_named_is_no_work_item_of_the_run(self):
        repo_state = a_repo_state(
            [plan("a"), plan("m")],
            branches=[branch("a", number=1), branch("m", "merged", 5, None, False)],
            pulls=[pull(1, "a")])
        self.assertEqual(step.order_of(repo_state, {}), [("a", "ready")])

    def test_an_answer_that_names_no_style_is_refused(self):
        with self.assertRaises(step.StepError):
            step.with_call_run_state({}, {"work_item": "a", "merge_style": "rebase"}, "land")

    def test_an_overrule_of_another_condition_is_refused(self):
        # A missing review waits, and the owner may overrule no other
        # condition than a failed check and unresolved threads. The last two
        # values name `checks` with no head and with a head that is no
        # commit, which the form of the option refuses.
        for text in ("a:review:" + HEAD, "a:changes:" + HEAD, "a:checks:", "a:checks:main"):
            with self.subTest(text):
                with self.assertRaises(step.StepError):
                    step.parse_overrule(text)
        with self.assertRaises(step.StepError):
            step.with_overrules({"overrule": "a:review:" + HEAD})


class MainTest(unittest.TestCase):
    # A RepoState that the test built stands for the read of the repository,
    # and the pair `self.fresh` stands for the fresh read: the open pull
    # requests and the local heads, then the reason of a failed read, here
    # None. The run file lies in a folder of the test.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-merge-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.repo_state = a_repo_state([plan("a"), plan("b", "a")],
                                       pulls=[pull(1, "a"), pull(2, "b", base="a")])
        self.fresh = ((self.repo_state.pulls, {"a": HEAD, "b": HEAD}), None)

    def call(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home,
                               read=lambda cwd, home: self.repo_state,
                               fresh=lambda cwd, home: self.fresh)
        return status, out.getvalue(), err.getvalue()

    def test_a_merge_call_by_work_item_keeps_the_versions_of_its_unit(self):
        # `open` names no unit, so the call that lands work item a finds the unit
        # u by a's plan, and keeps the plan in u's folder.
        units = os.path.join(self.root, "units")
        folder = os.path.join(units, "0001-u")
        os.makedirs(folder)
        with open(os.path.join(folder, "a-plan.md"), "w") as f:
            f.write("Status: reviewed\n")
        self.repo_state = self.repo_state._replace(unit_folders={"u": folder})
        _, out, _ = self.call("open")
        status, _, err = self.call(*argv_of(next_commands(out)["the first pull request lands"]))
        self.assertEqual(status, 0, err)
        self.assertTrue(os.listdir(os.path.join(units, "0001-u", "versions")))

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        # Work items a and b of the unit u, which `plan` gives each plan, land in
        # order, the unit is recorded as completed, and the closing lines end
        # the run. Each entry is the label of a transition, as the step's
        # `## Next` prints them. "no unit is left" ends the step
        # `unit-completed` where no other completed unit waits.
        path = ["the first pull request lands", "the pull request landed",
                "the builds run", "the plan reads merged",
                "the work item is done, and the next pull request lands",
                "the pull request landed", "the builds run", "the plan reads merged",
                "the work item is done, and the run completed a unit", "no unit is left"]
        status, out, _ = self.call("open")
        for label in path:
            self.assertEqual(status, 0, out)
            status, out, _ = self.call(*argv_of(next_commands(out)[label]))
        self.assertEqual(status, 0)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["closing"].title), out)
        # The only transition of the closing lines is the owner's overrule of a
        # stop, so the run hands nothing over.
        self.assertEqual(list(next_commands(out)), ["the owner overruled a stop"])

    def test_a_plan_that_cleanup_kept_completes_no_unit(self):
        self.repo_state = a_repo_state([plan("a")], pulls=[pull(1, "a")])
        self.call("open")
        _, out, _ = self.call("cleanup", "--work-item", "a")
        command = next_commands(out)[
            "the plan keeps `reviewed`, with its rows listed to the owner"]
        _, out, _ = self.call(*argv_of(command))
        steps = [argv_of(c)[0] for c in next_commands(out).values()]
        self.assertNotIn("unit-completed", steps)
        self.assertIn("closing", steps)

    def test_a_later_call_reads_what_an_earlier_one_reported(self):
        self.call("open", "--selection", "b")
        self.repo_state = a_repo_state()
        status, _, _ = self.call("land", "--work-item", "a")
        self.assertEqual(status, 2)
        status, out, _ = self.call("land", "--work-item", "b")
        self.assertEqual(status, 0)

    def test_the_question_which_unit_keeps_the_owner_s_words(self):
        seed = random.randrange(1 << 32)
        rng = random.Random(seed)
        # The plans a and c lie in two units and have no pull request. The
        # owner's words take a plan by its slug without one, and words that
        # name both make the step ask which unit.
        self.repo_state = a_repo_state([plan("a"), plan("c", unit="w")])
        # The pool holds words that name no plan, and a comma, an apostrophe
        # and quotes, so that the run splits the words as the owner's and the
        # command has to quote them as one word.
        pool = ["please", "merge,", "it's", '"now"', "then", "both"]
        for _ in range(200):
            parts = rng.sample(pool, rng.randint(0, len(pool))) + ["a", "c"]
            rng.shuffle(parts)
            words = " ".join(parts)
            # The subtest names the seed and the words of a draw that fails,
            # so that the draw can be run again.
            with self.subTest(seed=seed, words=words):
                _, out, _ = self.call("open", "--selection", words)
                argv = argv_of(next_commands(out)["the owner named the unit"])
                self.assertEqual(argv[argv.index("--selection") + 1], words)

    def test_each_option_of_the_skill_s_command_is_taken_by_open(self):
        # This is an example of a fixed defect and not a drawn property: a
        # SKILL.md that keeps an option's old name after the step script
        # renamed it, which no drawn input reaches.
        with open(os.path.join(step.SKILL, "SKILL.md")) as f:
            text = f.read()
        for name in sorted(set(re.findall(r"--([a-z][a-z-]*)", text))):
            with self.subTest(name):
                # `main` returns 2 for an option that `open` does not take and
                # names it on stderr, which the message of the assertion shows.
                status, _, err = self.call("open", "--" + name, "x")
                self.assertEqual(status, 0, err)

    def test_a_call_for_another_unit_is_refused(self):
        self.call("open")
        status, _, err = self.call("unit-completed", "--unit", "other")
        self.assertEqual(status, 2)
        # The refusal tells the session to run `open`, which starts a run of
        # the unit it names.
        self.assertIn("open", err)

    def test_a_call_without_open_names_open(self):
        status, out, err = self.call("land", "--work-item", "a")
        self.assertEqual(status, 2)
        self.assertIn("open", err)
        self.assertEqual(out, "")

    def test_a_run_file_of_the_earlier_version_names_open(self):
        self.call("open")
        path = step.run_path(step.checkout_top(self.root), self.home)
        with open(path) as f:
            run = json.load(f)
        # The file holds what `open` wrote, under the keys `state` and `facts`
        # of the earlier version.
        with open(path, "w") as f:
            json.dump({"state": run["repo_state"], "facts": run["run_state"]}, f)
        # On the run file as `open` wrote it, the same call prints its step
        # and exits 0, so the exit status 2 of this test comes from the keys
        # alone.
        status, _, err = self.call("merge-style", "--work-item", "a")
        self.assertEqual((status, len(err.splitlines())), (2, 1))
        self.assertIn("open", err)

    def test_an_unwritable_run_file_gives_one_line(self):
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
        _, out, _ = self.call("land", "--work-item", "a")
        self.assertNotIn(frame, out)
        self.repo_state = Stop("no GitHub origin")
        _, out, _ = self.call("open")
        self.assertNotIn(frame, out)

    def test_an_overrule_of_a_parent_lands_its_stack(self):
        # The parent's check failed, so its child stops with it, until the
        # owner overrules the check on the parent's head.
        self.repo_state = a_repo_state(
            [plan("a"), plan("b", "a")],
            pulls=[pull(1, "a", checks="FAILURE"), pull(2, "b", base="a")], ci="buildkite")
        _, out, _ = self.call("open")
        # With a and b stopped, no pull request lands first.
        self.assertNotIn("the first pull request lands", next_commands(out))
        # An overrule names the full head or a prefix of it.
        status, out, err = self.call("open", "--overrule", "a:checks:" + HEAD)
        self.assertEqual(status, 0, err)
        # The run file holds the repository state and the run state. The value
        # `order` of the run state gives each slug of the run with what `open`
        # judged it.
        _, run_state = step.read_run(step.run_path(step.checkout_top(self.root), self.home))
        self.assertEqual(run_state["order"], "a:ready,b:ready")
        # The step and the work item are the words that decide the command.
        self.assertEqual(argv_of(next_commands(out)["the first pull request lands"])[:3],
                         ["land", "--work-item", "a"])

    def test_a_land_of_the_last_work_item_that_waits_leads_to_the_wait(self):
        self.repo_state = a_repo_state([plan("a")], pulls=[pull(1, "a")], ci="buildkite")
        self.call("open")
        # The fresh read gives the open pull requests and the heads of the
        # local branches by name.
        self.fresh = (([pull(1, "a", checks="PENDING")], {"a": HEAD}), None)
        _, out, _ = self.call("land", "--work-item", "a")
        commands = next_commands(out)
        label = "the fresh read stopped this pull request or found it waiting, and "
        self.assertIn(label + "only pull requests that wait are left", commands)
        self.assertNotIn(label + "nothing is left", commands)
        status, out, _ = self.call(*argv_of(commands[label + "only pull requests that wait "
                                                             "are left"]))
        self.assertEqual(status, 0)
        self.assertIn("- a: waits on checks PENDING", out)

    def test_a_land_judges_the_pull_requests_of_the_fresh_read(self):
        # The first `open` writes a run file on the RepoState of `setUp`. The
        # second one replaces it with a RepoState of a repository with CI, so
        # nothing that the first `open` recorded decides the `land` call. The
        # fresh read of `land` shows a failed check on a's pull request, for
        # which the host blocks the merge, and a's is the only pull request
        # that `land` judges.
        self.call("open")
        self.fresh = (([pull(1, "a", checks="FAILURE")], {"a": HEAD}), None)
        self.repo_state = a_repo_state(
            [plan("a"), plan("b", "a")],
            pulls=[pull(1, "a"), pull(2, "b", base="a")], ci="buildkite")
        self.call("open")
        _, out, _ = self.call("land", "--work-item", "a")
        self.assertIn("stopped: checks FAILURE", out)


if __name__ == "__main__":
    unittest.main()
