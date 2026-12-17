"""Tests of step.py, with RepoStates that the tests build."""

import contextlib
import datetime
import io
import itertools
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import repo_state as reader  # noqa: E402
import step  # noqa: E402
from repo_state import FAILURE, RepoState, Stop, failure  # noqa: E402
from test_repo_state import git_in  # noqa: E402

TOP = "/r"
# The date that a waiting record of `MainTest` carries.
TODAY = datetime.date(2026, 12, 3)


def a_repo_state(plans=(), branches=(), pulls=(), ci="none", sync="0 0", tools=None):
    """Return a RepoState with the values that the steps decide on, and others
    as the read gives them. tools maps an agent to its handover tool, and by
    default no agent has one."""
    by_label = {"checkout": [TOP + " (main)"], "github": ["owner/repo"], "owner": ["own"],
                "units": ["/h/units"], "base": ["main"],
                "base vs origin": [sync], "tracked changes": ["0"], "ci": [ci],
                "records": ["none"], "worktrees": ["/h/worktrees"]}
    return RepoState(by_label, list(plans), list(branches), list(pulls), tools or {})


def plan(name, base="main", status="approved", unit="u", steps="CI none", style="squash",
         units="/h/units"):
    """Return a plan of the unit, which lies in the unit's folder in units,
    the folder of number 1."""
    p = {"unit": unit, "file": name + "-plan.md",
         "path": os.path.join(units, "0001-" + unit, name + "-plan.md"),
         "Status": status, "Ticket": "none",
         "Branch": name, "Base": base, "PR title": "feat(x): " + name,
         "Steps": "tracker none, pull requests kt-github, %s, merge kt-github" % steps}
    return {**p, "Merge style": style} if style else p


def branch(name, state="no pull request", number=None, worktree=None, local=True):
    return {"name": name, "state": state, "number": number, "worktree": worktree,
            "local": local}


def pull(number, head, checks="SUCCESS"):
    return {"number": number, "head": head, "base": "main", "sha": "abc", "checks": checks,
            "merge": "CLEAN", "review": "none", "threads": 0, "comments": 0}


def next_commands(text):
    """Return the command of each transition that a printed step names, by its
    label."""
    commands = {}
    for line in text.split("## Next", 1)[-1].splitlines():
        if line.startswith("- "):
            label, _, command = line[2:].partition(": `")
            commands[label] = command.rstrip("`")
    return commands


def argv_of(command):
    """Return the arguments of a printed command, each placeholder as "x"."""
    return ["x" if w.startswith("<") else w for w in shlex.split(command)[2:]]


# Each row holds a context by name: its RepoState and its run state.
CONTEXTS = {
    "a plan on the base": (a_repo_state(plans=[plan("a")]), {"work_item": "a"}),
    "a stacked plan": (a_repo_state(plans=[plan("a"), plan("b", base="a")]), {"work_item": "b"}),
    "a skill for CI": (a_repo_state(plans=[plan("a", steps="CI ci-skill")]), {"work_item": "a"}),
    "a CI the repository shows": (a_repo_state(plans=[plan("a")], ci="github-actions (ci.yml)"),
                                  {"work_item": "a"}),
    "no CI": (a_repo_state(plans=[plan("a")]), {"work_item": "a"}),
    "a CI that could not be read": (a_repo_state(plans=[plan("a")], ci="unknown (gh: timeout)"),
                                    {"work_item": "a"}),
    "two units": (a_repo_state(plans=[plan("a"), plan("b", unit="w")]), {"work_item": "a"}),
    "a plan without a merge style": (a_repo_state(plans=[plan("a", style=None)]),
                                     {"work_item": "a"}),
    "a reviewed plan": (a_repo_state(plans=[plan("a", status="reviewed"), plan("b", base="a")]),
                        {"work_item": "b"}),
    "a handover tool recorded": (a_repo_state(plans=[plan("a")], tools={"claude": "tool-h"}),
                                 {"work_item": "a"}),
    # The step `message` found the unit's record reading `recorded`, so the
    # postmortem already ran.
    "a recorded unit": (a_repo_state(plans=[plan("a", status="reviewed")]),
                        {"work_item": "a", "recorded": "yes"}),
}


class StepsTest(unittest.TestCase):
    def test_every_transition_names_a_step_and_its_command_is_taken(self):
        for name, s in step.STEPS.items():
            for o in s.transitions:
                with self.subTest(step=name, transition=o.label):
                    self.assertIn(o.to, list(step.STEPS) + ["open"])
                    # `transition_lines` adds the run's unit to the command of
                    # every transition that leads to a step of a work item.
                    unit = [] if o.to == "open" else [step.UNIT]
                    options = [opt._replace(value="x") for opt in list(o.options) + unit]
                    argv = argv_of(step.command("s.py", o.to, options))
                    # The transition that leads back to `open` writes its
                    # optional words in brackets, as a hint for the session,
                    # which the parser does not take as they stand.
                    if o.to != "open":
                        self.assertEqual(step.parse_args(argv)[0], o.to)

    def test_each_templates_function_returns_the_templates_of_its_context(self):
        cases = {
            "a skill for CI": (step.ci_templates, ["where", "ci-skill", "ci", "handing"]),
            "a CI the repository shows": (step.ci_templates, ["where", "ci-watch", "ci"]),
            "no CI": (step.ci_templates, ["where", "ci-local", "ci"]),
            "a CI that could not be read": (step.ci_templates, ["where", "ci-unknown", "ci"]),
            "two units": (step.work_items_templates, ["work-items", "work-items-units"]),
            "a handover tool recorded": (step.handover_templates,
                                         ["handover", "handover-marked", "handover-tool",
                                          "handover-here"]),
            "a plan on the base": (step.handover_templates,
                                   ["handover", "handover-marked", "handover-here"]),
            "a recorded unit": (step.handover_templates,
                                ["handover", "handover-recorded", "handover-here"]),
        }
        for name, (templates, expected) in cases.items():
            with self.subTest(name):
                repo_state, run_state = CONTEXTS[name]
                # `all` takes every plan of a context, also one of another
                # unit, which only the row "two units" holds.
                self.assertEqual(templates(repo_state, {**run_state, "selection": "all"}),
                                 expected)


class StartOfTest(unittest.TestCase):
    def test_each_case_of_the_entry_check_gives_its_start(self):
        a = plan("a")
        here, there = TOP, "/elsewhere"
        cases = {
            "a reviewed plan": (a_repo_state(plans=[plan("a", status="reviewed")]), step.PAST),
            "a reviewed plan whose head ended red": (
                a_repo_state(plans=[plan("a", status="reviewed")],
                             branches=[branch("a", "open", 4)],
                             pulls=[pull(4, "a", "FAILURE")]), step.CI),
            "a reviewed plan whose runs still go": (
                a_repo_state(plans=[plan("a", status="reviewed")],
                             branches=[branch("a", "open", 4)],
                             pulls=[pull(4, "a", "PENDING")]), step.PAST),
            "a draft plan": (a_repo_state(plans=[plan("a", status="draft")]), step.HALTED),
            "no branch and no pull request": (a_repo_state(plans=[a]), step.BRANCH),
            "no local branch and a merged pull request": (
                a_repo_state(plans=[a], branches=[branch("a", "merged", 4, local=False)]),
                step.MERGED),
            "an open pull request whose checks passed": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4)], pulls=[pull(4, "a")]),
                step.REVIEW),
            "an open pull request whose checks failed": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "FAILURE")]), step.CI),
            "an open pull request whose checks are pending": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "PENDING")]), step.CI),
            "an open pull request without checks, with a CI": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "none")], ci="buildkite"), step.HALTED),
            "an open pull request without checks, without a CI": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a", "none")]), step.REVIEW),
            "a branch without a pull request": (
                a_repo_state(plans=[a], branches=[branch("a")]), step.HALTED),
            "a merged one": (a_repo_state(plans=[a], branches=[branch("a", "merged", 4)]),
                             step.MERGED),
            "a closed one": (a_repo_state(plans=[a], branches=[branch("a", "closed", 4)]),
                             step.HALTED),
            "a branch in another worktree": (
                a_repo_state(plans=[a], branches=[branch("a", worktree=there)]), step.HALTED),
            "a branch in this worktree": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4, worktree=here)],
                        pulls=[pull(4, "a")]), step.REVIEW),
            "a branch that two plans name": (
                a_repo_state(plans=[a, {**plan("b"), "Branch": "a"}]), step.HALTED),
            "an open pull request that the read of open pull requests missed": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4)]), step.HALTED),
            "a branch stacked on a branch that is not in this clone": (
                a_repo_state(plans=[plan("b", base="gone")]), step.HALTED),
            # The rows where two cases meet: the answer shows which was tested
            # first.
            "a draft plan whose branch has an open pull request": (
                a_repo_state(plans=[plan("a", status="draft")], branches=[branch("a", "open", 4)],
                        pulls=[pull(4, "a")]), step.HALTED),
            "a branch that two plans name, with an open pull request": (
                a_repo_state(plans=[a, {**plan("b"), "Branch": "a"}],
                        branches=[branch("a", "open", 4)], pulls=[pull(4, "a")]),
                step.HALTED),
            "a branch in another worktree, with an open pull request": (
                a_repo_state(plans=[a], branches=[branch("a", "open", 4, worktree=there)],
                        pulls=[pull(4, "a")]), step.HALTED),
            # The status is tested before the branch, so another worktree that
            # holds the branch of a reviewed plan stops nothing.
            "a reviewed plan whose branch another worktree holds": (
                a_repo_state(plans=[plan("a", status="reviewed")],
                        branches=[branch("a", "open", 4, worktree=there)],
                        pulls=[pull(4, "a")]), step.PAST),
        }
        for name, (repo_state, at) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.start_of(repo_state.plans[0], repo_state, TOP).at, at)


class StatusTest(unittest.TestCase):
    def test_each_call_sets_the_status_of_its_case(self):
        # Each row holds the step of the call, its run state, the status of
        # plan a, and the status that the call sets on each plan that it
        # changes.
        # Plan b reads approved in every row.
        cases = {
            "the approval of a": ("how-it-works", {"work_item": "b", "reviewed": "a"}, "approved",
                                  {"a": "reviewed"}),
            "the approval of the last work item": ("message", {"work_item": "a", "reviewed": "a"},
                                               "approved", {"a": "reviewed"}),
            "a review of a reviewed plan": ("review", {"work_item": "a"}, "reviewed",
                                            {"a": "approved"}),
            "How it works of a reviewed plan": ("how-it-works", {"work_item": "a"}, "reviewed",
                                                {"a": "approved"}),
            "a review of an approved plan": ("review", {"work_item": "a"}, "approved", {}),
            "the approval of a plan that is not approved": (
                "how-it-works", {"work_item": "b", "reviewed": "a"}, "draft", {}),
            # A redirect of b leads to b's review, which leaves a reviewed.
            "a review of another work item beside a reviewed plan": (
                "review", {"work_item": "b"}, "reviewed", {}),
            "a step that sets nothing": ("ci", {"work_item": "a"}, "reviewed", {}),
        }
        for name, (at, run_state, status, expected) in cases.items():
            with self.subTest(name):
                plans = [plan("a", status=status), plan("b", base="a")]
                changes = {step.slug_of(p): step.status_change(at, p, run_state) for p in plans}
                self.assertEqual({k: v for k, v in changes.items() if v}, expected)

    def test_the_status_line_of_the_header_changes_and_no_other(self):
        text = "Status: approved\nTicket: none\n\n# 4. Design\n\nStatus: draft | approved\n"
        self.assertEqual(step.with_status(text, "reviewed"),
                         "Status: reviewed\nTicket: none\n\n# 4. Design\n\nStatus: draft | approved\n")

    def test_a_status_change_writes_the_plan_at_its_path(self):
        root = tempfile.mkdtemp(prefix="kt-build-status-")
        self.addCleanup(shutil.rmtree, root)
        p = plan("x", units=root)
        os.makedirs(os.path.dirname(p["path"]))
        with open(p["path"], "w") as f:
            f.write("Status: approved\n")
        self.assertEqual(step.write_status(p, "reviewed")["Status"], "reviewed")
        with open(p["path"]) as f:
            self.assertEqual(f.read(), "Status: reviewed\n")


class MergeTest(unittest.TestCase):
    def test_the_unit_to_mark_is_the_one_whose_plans_all_read_reviewed(self):
        # Each row holds the statuses of plans a and b, whether b's pull
        # request merged outside the stages, the status of the unit's record
        # or None where it has none, and whether the unit is marked. The
        # heads play no part.
        rows = {
            "every plan reviewed": (("reviewed", "reviewed"), False, None, True),
            "a plan approved": (("reviewed", "approved"), False, None, False),
            "a plan without a status": (("reviewed", None), False, None, False),
            # The merge lands no plan whose pull request merged outside.
            "an approved plan that merged outside": (("reviewed", "approved"), True, None,
                                                     True),
            "a waiting record": (("reviewed", "reviewed"), False, "waiting", False),
            "a recorded record": (("reviewed", "reviewed"), False, "recorded", False),
        }
        for name, ((status_a, status_b), merged, recorded, marked) in rows.items():
            with self.subTest(name):
                b = plan("b", "a", status=status_b)
                if status_b is None:
                    b.pop("Status")
                repo_state = a_repo_state(plans=[plan("a", status=status_a), b],
                                branches=[branch("b", "merged", 2)] if merged else [])
                self.assertEqual(step.unit_to_mark(repo_state, {"unit": "u"}, recorded) == "u",
                                 marked)

    def test_the_status_of_a_record(self):
        # Each row holds a record's text, None for no file, and its status,
        # or StepError where the call stops.
        rows = {
            "no file": (None, None),
            "waiting": ("Status: waiting\nUnit: u\n", "waiting"),
            "recorded": ("Status: recorded\nUnit: u\n", "recorded"),
            # A record written before records had a status holds a finished
            # postmortem.
            "no status": ("Unit: u\n", "recorded"),
            "another status": ("Status: done\n", step.StepError),
        }
        for name, (text, expected) in rows.items():
            with self.subTest(name):
                if expected is step.StepError:
                    with self.assertRaises(step.StepError):
                        step.record_status(text)
                else:
                    self.assertEqual(step.record_status(text), expected)

    def test_the_unit_is_ready_for_the_merge_only_when_every_head_is_reviewed_and_green(self):
        # Each row holds the plans, the branches and the open pull requests of
        # unit u, the repository's CI, and the work item that the transition to
        # the step `handover` names for a call of work item a, or None where the
        # unit is not ready.
        a, b = plan("a", status="reviewed"), plan("b", base="a", status="reviewed")
        green = [pull(1, "a"), pull(2, "b")]
        cases = {
            "every plan reviewed, heads green": ([a, b], [], green, "none", "a"),
            "one plan still approved": ([a, plan("b", base="a")], [], green, "none", None),
            "a reviewed plan whose head went red": (
                [a, b], [], [pull(1, "a"), pull(2, "b", "FAILURE")], "none", None),
            "a reviewed plan whose runs still go": (
                [a, b], [], [pull(1, "a"), pull(2, "b", "PENDING")], "none", None),
            "a reviewed plan without an open pull request": ([a, b], [], [pull(1, "a")],
                                                             "none", None),
            "a plan merged outside the stages beside a reviewed green one": (
                [a, plan("b", base="a")], [branch("b", "merged", 2, local=False)],
                [pull(1, "a")], "none", "a"),
            "no checks where the repository has no CI": (
                [a, b], [], [pull(1, "a", "none"), pull(2, "b", "none")], "none", "a"),
            "no checks where the repository has CI": (
                [a, b], [], [pull(1, "a", "none"), pull(2, "b", "none")], "buildkite", None),
            "no plan left to merge": (
                [plan("a")], [branch("a", "merged", 1, local=False)], [], "none", None),
        }
        for name, (plans, branches, pulls, ci, work_item) in cases.items():
            with self.subTest(name):
                repo_state = a_repo_state(plans=plans, branches=branches, pulls=pulls, ci=ci)
                self.assertEqual(
                    step.work_item_when_unit_ready(repo_state, {"work_item": "a", "unit": "u"}),
                    work_item)

    def test_a_run_whose_work_items_are_all_past_or_merged_goes_to_the_message(self):
        # Each row holds, for plans a and b, the status of each plan and
        # whether its pull request merged outside the stages, and the work item
        # that the transition to the message names, None where the list of
        # work items does not lead to it.
        cases = {"every work item past": ((("reviewed", False), ("reviewed", False)), "a"),
                 "one work item still to review": ((("reviewed", False), ("approved", False)),
                                                   None),
                 "one work item merged outside the stages and one past": (
                     (("approved", True), ("reviewed", False)), "b"),
                 "every work item merged outside the stages": (
                     (("approved", True), ("approved", True)), None)}
        for name, (work_items, work_item) in cases.items():
            with self.subTest(name):
                plans, branches, pulls = [], [], []
                for n, (slug, (status, merged)) in enumerate(zip("ab", work_items), 1):
                    plans.append(plan(slug, status=status))
                    # A merged pull request is no open one, and its branch is
                    # gone from the clone.
                    branches.append(branch(slug, "merged" if merged else "open", n,
                                           local=not merged))
                    pulls += [] if merged else [pull(n, slug)]
                repo_state = a_repo_state(plans=plans, branches=branches, pulls=pulls)
                self.assertEqual(
                    step.first_past_work_item_when_all_past_or_merged(repo_state, {"unit": "u"}),
                    work_item)

    def test_the_handover_names_the_resolved_postmortem_script(self):
        # The build's script runs by a path with `..` in it, as the plan
        # stage runs it, and the postmortem's path keeps that prefix.
        script = "/s/kt-plan/../kt-build/scripts/step.py"
        cases = {"a tool recorded": ({"claude": "tool-h"}, True), "no tool": ({}, False)}
        texts = step.read_texts(step.STEPS_FOLDER)
        for name, (tools, with_tool) in cases.items():
            with self.subTest(name):
                repo_state = a_repo_state(plans=[plan("a", status="reviewed")],
                                          pulls=[pull(1, "a")], tools=tools)
                text = step.render_step("handover", repo_state, {"work_item": "a", "unit": "u"},
                                        texts, script)
                # The texts of the step add `open --unit` and the unit after
                # each path of the postmortem's script.
                here = 'python3 "/s/kt-plan/../kt-build/../kt-postmortem/scripts/step.py" ' \
                       'open --unit u'
                self.assertIn(here, text)
                self.assertEqual('python3 "/s/kt-postmortem/scripts/step.py" open --unit u'
                                 in text, with_tool)
                self.assertEqual("tool-h" in text, with_tool)


class UnitTest(unittest.TestCase):
    def test_each_run_takes_its_unit(self):
        # Each row holds the plans, the run state of the call and the unit of
        # the run, None where the run has to ask which unit. `plan` gives each
        # plan the unit u, unless the row names another.
        cases = {
            "one unit": ([plan("a"), plan("b", "a")], {}, "u"),
            "two units": ([plan("a"), plan("c", unit="w")], {}, None),
            "two units, and the call names one": (
                [plan("a"), plan("c", unit="w")], {"unit": "w"}, "w"),
        }
        for name, (plans, run_state, unit) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.unit_of_run(a_repo_state(plans=plans), run_state), unit)

    def test_the_run_file_follows_the_main_checkout_and_the_unit(self):
        self.assertNotEqual(step.run_path("/r", "u", "/h"), step.run_path("/r", "w", "/h"))
        self.assertNotEqual(step.run_path("/r", "u", "/h"), step.run_path("/s", "u", "/h"))
        self.assertEqual(step.run_path("/r", "u", "/h"), step.run_path("/r", "u", "/h"))

    def test_a_linked_worktree_finds_the_main_checkout(self):
        root = tempfile.mkdtemp(prefix="kt-build-main-")
        self.addCleanup(shutil.rmtree, root)
        main = os.path.join(root, "main")
        os.makedirs(main)
        git_in(main, "init", "-q", "-b", "main")
        git_in(main, "commit", "-q", "--allow-empty", "-m", "first")
        linked = os.path.join(root, "linked")
        git_in(main, "worktree", "add", "-q", "-b", "other", linked)
        self.assertEqual(os.path.realpath(step.main_checkout_at(step.runner, linked)),
                         os.path.realpath(main))


class WorktreeTest(unittest.TestCase):
    def test_each_unit_is_built_in_its_worktree(self):
        a, b, c = plan("a"), plan("b", "a"), plan("c")
        # Each row holds the branches of the repository state, the run state
        # of the call and the unit's worktree. `a_repo_state` names the folder
        # of worktrees `/h/worktrees`, and the build names a unit's folder in
        # it `unit-<slug>`. The pull request of a branch plays no part.
        cases = {
            "no checkout holds a branch of the unit": ([], {}, "/h/worktrees/unit-u"),
            "a checkout holds a branch of the unit": (
                [branch("a", "open", 1, worktree="/main")], {}, "/main"),
            "a checkout holds a branch of another unit": (
                [branch("x", worktree="/main")], {}, "/h/worktrees/unit-u"),
            "two checkouts hold branches of the unit": (
                [branch("a", worktree="/main"), branch("b", worktree="/other")], {}, None),
            "the owner's words leave out the plan whose branch a checkout holds": (
                [branch("c", worktree="/main")], {"selection": "a"}, "/main"),
        }
        for name, (branches, run_state, worktree) in cases.items():
            with self.subTest(name):
                repo_state = a_repo_state(plans=[a, b, c], branches=branches)
                self.assertEqual(step.worktree_of(repo_state, run_state), worktree)

    def test_each_worktree_gets_its_entry_action(self):
        # Each row holds whether the worktree exists, its branch, its changes
        # and the action, for the work item's branch `b`. Changes on the work
        # item's own branch are that work item's work and stay where they are.
        cases = {
            "no worktree": (False, None, None, step.ADD),
            "the worktree on the branch": (True, "b", "", step.NOTHING),
            "the worktree on the branch, with changes": (True, "b", " M f", step.NOTHING),
            "another branch, with a changed file": (True, "a", " M f", step.REFUSE),
            "another branch, with an untracked file": (True, "a", "?? f", step.REFUSE),
            "another branch, clean": (True, "a", "", step.SWITCH),
        }
        for name, (exists, head, changes, action) in cases.items():
            with self.subTest(name):
                self.assertEqual(step.entry_action(exists, head, changes, "b"), action)

    def test_enter_work_item_moves_the_units_worktree_from_branch_to_branch(self):
        # The test builds a clone whose origin holds a branch p that the clone
        # has no local branch of, as after a push from another clone. The
        # clone pushes p itself, which leaves origin's ref of p in the clone,
        # and then resets. Then the unit's worktree goes through a build:
        # 1. A new branch tracks nothing.
        # 2. A stacked branch is cut from its parent, and the worktree goes
        #    back to the parent.
        # 3. An untracked file refuses a switch.
        # 4. A removed worktree comes back on a branch that exists.
        # 5. A branch that only origin holds keeps its commit.
        root = tempfile.mkdtemp(prefix="kt-build-enter-")
        self.addCleanup(shutil.rmtree, root)
        origin, main = os.path.join(root, "origin.git"), os.path.join(root, "main")
        git_in(root, "init", "-q", "--bare", "-b", "main", origin)
        git_in(root, "clone", "-q", origin, main)
        git_in(main, "commit", "-q", "--allow-empty", "-m", "first")
        git_in(main, "push", "-q", "origin", "HEAD:main")
        git_in(main, "commit", "-q", "--allow-empty", "-m", "on p")
        git_in(main, "push", "-q", "origin", "HEAD:p")
        git_in(main, "reset", "-q", "--hard", "origin/main")
        worktree = os.path.join(root, "worktrees", "unit-u")

        def head():
            return git_in(worktree, "rev-parse", "--abbrev-ref", "HEAD")

        # 1. a new branch from origin's base
        self.assertIsNone(step.enter_work_item(step.runner, main, worktree, "a", "origin/main"))
        self.assertEqual(head(), "a")
        upstream = subprocess.run(["git", "rev-parse", "--abbrev-ref", "a@{upstream}"],
                                  cwd=worktree, capture_output=True)
        self.assertNotEqual(upstream.returncode, 0)
        git_in(worktree, "commit", "-q", "--allow-empty", "-m", "on a")

        # 2. a stacked branch, and back
        self.assertIsNone(step.enter_work_item(step.runner, main, worktree, "b", "a"))
        self.assertEqual(head(), "b")
        self.assertIsNone(step.enter_work_item(step.runner, main, worktree, "a", "origin/main"))
        self.assertEqual(head(), "a")

        # 3. a change stops the switch
        with open(os.path.join(worktree, "new.txt"), "w") as f:
            f.write("x\n")
        self.assertIn("new.txt", step.enter_work_item(step.runner, main, worktree, "b", "a"))
        self.assertEqual(head(), "a")

        # 4. the worktree again, on an existing branch
        git_in(main, "worktree", "remove", "--force", worktree)
        self.assertIsNone(step.enter_work_item(step.runner, main, worktree, "b", "a"))
        self.assertEqual(head(), "b")

        # 5. a branch that only origin holds
        self.assertIsNone(step.enter_work_item(step.runner, main, worktree, "p", "origin/main"))
        self.assertEqual(git_in(worktree, "log", "-1", "--format=%s"), "on p")


class LandingOrderTest(unittest.TestCase):
    def test_each_plan_follows_its_base(self):
        # The test takes every permutation of a chain of four plans and of a
        # tree of four plans, so that a failing run names the order it was
        # given.
        chain = [plan("a"), plan("b", "a"), plan("c", "b"), plan("d", "c")]
        tree = [plan("a"), plan("b", "a"), plan("c", "a"), plan("d", "b")]
        for plans in (chain, tree):
            for order in itertools.permutations(plans):
                with self.subTest([p["Branch"] for p in order]):
                    ordered, left = step.landing_order(list(order))
                    seen = [p["Branch"] for p in ordered]
                    self.assertEqual(left, [])
                    self.assertEqual(sorted(seen), sorted(p["Branch"] for p in plans))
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


class FirstEnabledTest(unittest.TestCase):
    def test_the_merge_style_is_asked_only_where_the_plan_lacks_it(self):
        lacking, run_state = CONTEXTS["a plan without a merge style"]
        self.assertEqual(step.first_enabled("merge-style", lacking, run_state), "merge-style")
        answered = {**run_state, step.merge_style_key("a"): "squash"}
        self.assertEqual(step.first_enabled("merge-style", lacking, answered), "branch")
        # The answer for one work item is no answer for another.
        self.assertEqual(step.first_enabled("merge-style", lacking,
                                            {**run_state, step.merge_style_key("b"): "squash"}),
                         "merge-style")
        named, run_state = CONTEXTS["a plan on the base"]
        self.assertEqual(step.first_enabled("merge-style", named, run_state), "branch")


class BackToTest(unittest.TestCase):
    def test_each_work_item_goes_back_to_the_review_it_showed_last(self):
        # Each row holds the run state for work item a, which starts at its
        # reviews, and the step whose transition names a. A work item that the
        # run showed no review goes to How it works first, and a value of the
        # run state for another work item does not count for a.
        rows = {"no review shown": ({}, "how-it-works"),
                "How it works shown last": ({"last_review_a": "how-it-works"}, "how-it-works"),
                "the guide shown last": ({"last_review_a": "review"}, "review"),
                "the guide of another work item shown last": ({"last_review_b": "review"},
                                                          "how-it-works")}
        repo_state = a_repo_state(plans=[plan("a")])
        # review_after_ci names the work item for the transitions of the step
        # `ci`, and current for those of the step `rule-change`. Both go back
        # to the review that the work item showed last.
        for name_work_item in (step.review_after_ci, step.current):
            for name, (shown, expected) in rows.items():
                with self.subTest(name_work_item=name_work_item.__name__, row=name):
                    run_state = {"work_item": "a", "starts": "a:review", **shown}
                    named = {review: step.back_to(review, name_work_item)(repo_state, run_state)
                             for review in ("how-it-works", "review")}
                    self.assertEqual({k: v for k, v in named.items() if v}, {expected: "a"})

    def test_the_ci_of_a_redirected_work_item_goes_back_to_that_work_item(self):
        # a and b wait for their reviews, b stacked on a. The run showed both
        # their guides, and the owner asked for changes to b's guide. The CI
        # of b names b, though a is the first work item to review.
        run_state = {"work_item": "b", "starts": "a:review,b:review",
                     "last_review_a": "review", "last_review_b": "review"}
        repo_state = a_repo_state(plans=[plan("a"), plan("b", base="a")])
        self.assertEqual(step.review_after_ci(repo_state, run_state), "b")


class MainTest(unittest.TestCase):
    # A RepoState that the test built stands for the read of the repository, a
    # list of pull requests that the test holds stands for the fresh read, and
    # the run file lies in a home folder of the test. `main` keys the run by
    # the scratch folder, which is no checkout.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-build-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.units = os.path.join(self.root, "units")
        # The folder of the unit u, which holds its plans and where a call
        # writes the unit's waiting record.
        self.plans = os.path.join(self.units, "0001-u")
        os.makedirs(self.plans)
        self.repo_state = self.on_disk(a_repo_state(plans=[plan("a"), plan("b", "a")]))
        # The fresh read gives the pull requests and the reason of a failed
        # read, which is None where it read them.
        self.fresh = ([], None)
        # The scratch folder is no repository, so `enter` of `main` is the
        # stand-in `self.enter`. It records what main asks for, changes no
        # folder, and returns the reason of a refusal where a test sets one.
        self.refusal = None
        self.entered = []

    def on_disk(self, repo_state):
        """Write each plan of repo_state, all of the unit u, as a file of the
        unit's folder of the test, where a call writes the statuses, and
        return repo_state with the plans at those paths. Each file holds the
        plan's header lines alone, which is all that `plan_header` reads."""
        plans = [{**p, "path": os.path.join(self.plans, p["file"])} for p in repo_state.plans]
        for p in plans:
            with open(p["path"], "w") as f:
                f.write("".join("%s: %s\n" % (k, v) for k, v in p.items()
                                if k not in ("unit", "file", "path")))
        return repo_state._replace(plans=plans,
                                   by_label={**repo_state.by_label, "units": [self.units]})

    def record_on_disk(self):
        """Return the text of the unit u's record, or None where the unit's
        folder holds none."""
        path = os.path.join(self.plans, step.RECORD_FILE)
        if not os.path.exists(path):
            return None
        with open(path) as f:
            return f.read()

    def status_on_disk(self, name):
        """Return the `Status:` that the file of plan name holds."""
        with open(os.path.join(self.plans, name + "-plan.md")) as f:
            return reader.plan_header(f.read())["Status"]

    def call(self, *argv):
        """Run main with argv and return the status, stdout and stderr."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home,
                               read=lambda cwd, home: self.repo_state,
                               fresh=lambda cwd, home: self.fresh,
                               enter=self.enter, today=TODAY)
        return status, out.getvalue(), err.getvalue()

    def enter(self, run_in, main, worktree, branch, start):
        """Record the worktree, the branch and the start that main asks for."""
        self.entered.append((worktree, branch, start))
        return self.refusal

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        # Work items a and b, b stacked on a, go through their commits, checks,
        # push and CI. Then each pull request shows How it works and its
        # guide, each approved, in landing order, and the last step is the
        # message.
        path = ["the first work item to build starts at the commits", "the branch is cut",
                "the plan's last commit landed", "every check ran and each finding is closed",
                "the pull request is open", "the next work item to build starts at the commits",
                "the branch is cut", "the plan's last commit landed",
                "every check ran and each finding is closed", "the pull request is open",
                "no work item is left to build, and a pull request waits for How it works",
                "the owner answered How it works, now or in an earlier session", "approved",
                "the owner answered the review",
                "approved, and the next pull request waits for its review",
                "the owner answered How it works, now or in an earlier session", "approved",
                "the owner answered the review",
                "approved, and no pull request waits for its review"]
        status, out, _ = self.call("open")
        for label in path:
            self.assertEqual(status, 0, out)
            status, out, _ = self.call(*argv_of(next_commands(out)[label]))
        self.assertEqual(status, 0)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["message"].title), out)
        self.assertNotIn("## Next", out)

    def test_the_approvals_mark_the_plans_and_open_the_handover(self):
        # Plans a and b, b stacked on a, have open pull requests with green
        # heads, so `open` starts both at their reviews. The test runs the
        # printed command of each approval in landing order and reads the
        # plans' files after each.
        #
        # 1. The owner approves How it works of a, which marks nothing.
        # 2. The owner approves a's guide, which marks a reviewed.
        # 3. The owner approves both reviews of b. The approval of b's guide
        #    marks b and prints the message, which writes the unit's waiting
        #    record.
        # 4. The message leads to the step `handover`, and the call of that
        #    step prints it.
        self.repo_state = self.on_disk(a_repo_state(plans=[plan("a"), plan("b", "a")],
                                                    branches=[branch("a", "open", 1),
                                                              branch("b", "open", 2)],
                                                    pulls=[pull(1, "a"), pull(2, "b")]))
        self.fresh = ([pull(1, "a"), pull(2, "b")], None)
        _, out, _ = self.call("open")
        # 1. How it works of a
        out = self.follow(out, "no work item is to build, and an open pull request waits for its "
                               "review",
                          "the owner answered How it works, now or in an earlier session",
                          "approved")
        self.assertEqual((self.status_on_disk("a"), self.status_on_disk("b")),
                         ("approved", "approved"))
        # 2. the guide of a
        out = self.follow(out, "the owner answered the review",
                          "approved, and the next pull request waits for its review")
        self.assertEqual((self.status_on_disk("a"), self.status_on_disk("b")),
                         ("reviewed", "approved"))
        # 3. both reviews of b
        out = self.follow(out, "the owner answered How it works, now or in an earlier session",
                          "approved", "the owner answered the review",
                          "approved, and no pull request waits for its review")
        self.assertEqual((self.status_on_disk("a"), self.status_on_disk("b")),
                         ("reviewed", "reviewed"))
        self.assertEqual(self.record_on_disk(),
                         "Status: waiting\nUnit: u\nDate: 2026-12-03\nBranch: a\nBranch: b\n")
        # 4. the handover
        out = self.follow(out, "the message is written, and the unit is ready for its postmortem")
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["handover"].title), out)

    def test_the_build_keeps_the_plan_before_it_writes_its_status(self):
        # The approval of a's guide writes `reviewed` into a's plan. Had the
        # call kept the versions after that write, its version folder would
        # hold the plan as `reviewed`, so the newest copy shows the order.
        self.repo_state = self.on_disk(a_repo_state(plans=[plan("a"), plan("b", "a")],
                                                    branches=[branch("a", "open", 1),
                                                              branch("b", "open", 2)],
                                                    pulls=[pull(1, "a"), pull(2, "b")]))
        self.fresh = ([pull(1, "a"), pull(2, "b")], None)
        _, out, _ = self.call("open")
        self.follow(out, "no work item is to build, and an open pull request waits for its review",
                    "the owner answered How it works, now or in an earlier session",
                    "approved", "the owner answered the review",
                    "approved, and the next pull request waits for its review")
        self.assertEqual(self.status_on_disk("a"), "reviewed")
        versions = os.path.join(self.plans, "versions")
        newest = max(n for n in os.listdir(versions)
                     if os.path.exists(os.path.join(versions, n, "a-plan.md")))
        with open(os.path.join(versions, newest, "a-plan.md")) as f:
            self.assertIn("Status: approved", f.read())

    def follow(self, out, *path):
        """Run the printed command of each transition of path in turn, from the
        step that out holds, and return what the last call printed."""
        for label in path:
            status, out, err = self.call(*argv_of(next_commands(out)[label]))
            self.assertEqual(status, 0, err)
        return out

    def test_a_reviewed_plan_whose_head_ended_red_goes_back_to_how_it_works(self):
        # Plan a reads reviewed, and its head ended red after the approval.
        # `open` reads the red head and starts a at its CI. The new run has
        # shown a no review, so its CI leads to How it works, which reads the
        # pull requests again, after the fix went green, and sets a back to
        # approved on disk.
        red = [pull(1, "a", "FAILURE")]
        self.repo_state = self.on_disk(a_repo_state(plans=[plan("a", status="reviewed")],
                                                    branches=[branch("a", "open", 1)],
                                                    pulls=red))
        self.fresh = ([pull(1, "a")], None)
        _, out, _ = self.call("open")
        out = self.follow(out, "the first work item to build has an open pull request whose runs "
                               "are going or ended red",
                          "no work item is left to build, and a pull request waits for How it "
                          "works")
        self.assertEqual(self.status_on_disk("a"), "approved")
        # The checks that How it works shows are those of the fresh read, and
        # not the red ones that `open` read.
        self.assertIn("SUCCESS", out)
        self.assertNotIn("FAILURE", out)

    def test_a_review_shown_again_after_an_approval_sets_the_plan_back(self):
        # The command of a's approval shows How it works of b and marks a
        # reviewed, and the run file does not keep that option. A later
        # review of a in the same run, as after its head ended red, sets a
        # back to approved.
        self.call("open")
        status, _, err = self.call("how-it-works", "--work-item", "b", "--reviewed", "a",
                                   "--unit", "u")
        self.assertEqual(status, 0, err)
        self.assertEqual(self.status_on_disk("a"), "reviewed")
        status, _, err = self.call("review", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 0, err)
        self.assertEqual(self.status_on_disk("a"), "approved")

    def test_an_unwritable_plan_gives_one_line(self):
        self.call("open")
        path = step.run_path(self.root, "u", self.home)
        with open(path) as f:
            before = f.read()
        # The unit's folder is a file, so the plan's file cannot be opened.
        # The call writes the status before the run file, so the run file
        # stays as it was.
        shutil.rmtree(self.plans)
        open(self.plans, "w").close()
        status, out, err = self.call("how-it-works", "--work-item", "b", "--reviewed", "a",
                                     "--unit", "u")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)
        with open(path) as f:
            self.assertEqual(f.read(), before)

    def test_a_plan_without_a_merge_style_is_asked_it_before_its_branch(self):
        self.repo_state = a_repo_state(plans=[plan("a", style=None)])
        _, out, _ = self.call("open")
        command = next_commands(out)["the first work item to build starts at the commits"]
        self.assertEqual(argv_of(command)[:3], ["merge-style", "--work-item", "a"])
        _, out, _ = self.call("merge-style", "--work-item", "a", "--unit", "u")
        command = next_commands(out)["the owner answered the merge style"]
        # The one placeholder of the command is `<merge-style>`, which
        # `argv_of` turns into "x".
        status, out, _ = self.call(*[w if w != "x" else "squash" for w in argv_of(command)])
        self.assertEqual(status, 0)
        _, run_state = step.read_run(step.run_path(self.root, "u", self.home))
        self.assertEqual(run_state[step.merge_style_key("a")], "squash")

    def test_a_redirect_of_one_guide_does_not_show_the_guide_of_the_next_work_item(self):
        # Work item a waits for its reviews and b, stacked on a, is still at its
        # CI, whose runs are going. The test checks that b's CI goes back to
        # a's guide, because b has shown no review and b's guide goes out
        # only after b's How it works.
        #
        # 1. The run shows How it works of a, and the owner approves it.
        # 2. The run shows a's guide, and the owner asks for changes.
        # 3. The redirect leads through a's CI to b's CI.
        # 4. The transitions of b's CI name a's guide and no How it works.
        self.repo_state = a_repo_state(plans=[plan("a"), plan("b", "a")],
                                       branches=[branch("a", "open", 1), branch("b", "open", 2)],
                                       pulls=[pull(1, "a"), pull(2, "b", "PENDING")])
        self.fresh = (self.repo_state.pulls, None)
        _, out, _ = self.call("open")
        # 1. How it works of a
        self.call("how-it-works", "--work-item", "a", "--unit", "u")
        _, out, _ = self.call("how-it-works-answer", "--work-item", "a", "--unit", "u")
        # Each label is the label of a transition of the step that the call
        # before printed, and "approved" is the approval of How it works.
        out = self.follow(out, "approved")
        # 2. the guide of a
        out = self.follow(out, "the owner answered the review", "the owner asked for changes")
        # 3. the CI of a and of b
        out = self.follow(out, "the changes are pushed",
                          "the next work item to build has an open pull request whose runs are "
                          "going or ended red")
        # 4. the transitions of b's CI
        commands = next_commands(out)
        self.assertNotIn("no work item is left to build, and a pull request waits for How it "
                         "works", commands)
        command = commands["no work item is left to build, and a pull request waits for its "
                           "guided review"]
        self.assertEqual(argv_of(command)[:3], ["review", "--work-item", "a"])

    def test_a_redirect_after_the_run_built_every_work_item_goes_back_to_its_review(self):
        # Work items a and b, b stacked on a, are built in this run, so `open`
        # records both at `branch`, the start of a work item whose branch is not
        # cut yet.
        #
        # 1. The run builds a and b, and reaches the CI of each.
        # 2. The owner approves How it works of a and asks for changes to
        #    a's guide.
        # 3. The redirect leads to a's CI, whose transitions name a's guide and
        #    no step that builds b again.
        _, out, _ = self.call("open")
        # 1. build a and b
        out = self.follow(out, "the first work item to build starts at the commits",
                          "the branch is cut", "the plan's last commit landed",
                          "every check ran and each finding is closed", "the pull request is open",
                          "the next work item to build starts at the commits", "the branch is cut",
                          "the plan's last commit landed",
                          "every check ran and each finding is closed", "the pull request is open")
        # 2. approve How it works of a, redirect its guide
        out = self.follow(out, "no work item is left to build, and a pull request waits for How "
                               "it works",
                          "the owner answered How it works, now or in an earlier session",
                          "approved", "the owner answered the review", "the owner asked for changes")
        # 3. the CI of a
        out = self.follow(out, "the changes are pushed")
        commands = next_commands(out)
        self.assertEqual(list(commands), ["no work item is left to build, and a pull request "
                                          "waits for its guided review"])
        self.assertEqual(argv_of(commands[list(commands)[0]])[:3], ["review", "--work-item", "a"])

    def test_a_reply_on_the_text_of_how_it_works_shows_it_again(self):
        self.call("open")
        _, out, _ = self.call("how-it-works-answer", "--work-item", "b", "--unit", "u")
        command = next_commands(out)["the owner asked for changes to the text of How it works"]
        self.assertEqual(argv_of(command)[:3], ["how-it-works", "--work-item", "b"])

    def test_every_work_item_at_its_ci_gets_its_ci_step(self):
        self.repo_state = a_repo_state(plans=[plan("x"), plan("y")],
                                       branches=[branch("x", "open", 1), branch("y", "open", 2)],
                                       pulls=[pull(1, "x", "FAILURE"), pull(2, "y", "FAILURE")])
        _, out, _ = self.call("open")
        command = next_commands(out)["the first work item to build has an open pull request "
                                     "whose runs are going or ended red"]
        _, out, _ = self.call(*argv_of(command))
        command = next_commands(out)["the next work item to build has an open pull request whose "
                                     "runs are going or ended red"]
        self.assertEqual(argv_of(command)[:3], ["ci", "--work-item", "y"])

    def test_the_question_which_unit_keeps_the_owner_s_words(self):
        self.repo_state = a_repo_state(plans=[plan("a"), plan("c", unit="w")])
        _, out, _ = self.call("open", "--selection", "a c")
        self.assertIn('--selection "a c"', next_commands(out)["the owner named the unit"]
                      .replace("'", '"'))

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

    def test_an_open_that_asks_which_unit_records_no_run(self):
        self.repo_state = a_repo_state(plans=[plan("a"), plan("c", unit="w")])
        _, out, _ = self.call("open")
        self.assertEqual(list(next_commands(out)), ["the owner named the unit"])
        self.assertFalse(os.path.exists(os.path.join(self.home, *step.RUNS)))

    def test_each_step_of_a_work_item_enters_its_worktree_at_its_start(self):
        self.call("open")
        self.call("branch", "--work-item", "a", "--unit", "u")
        self.call("branch", "--work-item", "b", "--unit", "u")
        # a stacks on the base, which `base_ref` names as origin's, and b on a.
        self.assertEqual(self.entered, [("/h/worktrees/unit-u", "a", "origin/main"),
                                        ("/h/worktrees/unit-u", "b", "a")])

    def test_a_stop_removes_the_run_of_its_unit_and_no_other(self):
        self.repo_state = a_repo_state(plans=[plan("a"), plan("c", unit="w")])
        self.call("open", "--unit", "u")
        self.call("open", "--unit", "w")
        self.repo_state = Stop("no GitHub origin")
        self.call("open", "--unit", "u")
        self.assertFalse(os.path.exists(step.run_path(self.root, "u", self.home)))
        # The run of the other unit belongs to another session.
        self.assertTrue(os.path.exists(step.run_path(self.root, "w", self.home)))

    def test_a_refused_entry_leaves_the_run(self):
        self.call("open")
        path = step.run_path(self.root, "u", self.home)
        with open(path) as f:
            before = f.read()
        self.refusal = "the worktree holds changes"
        status, out, err = self.call("branch", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)
        with open(path) as f:
            self.assertEqual(f.read(), before)

    def test_a_handover_of_a_unit_that_is_not_ready_is_refused(self):
        # Plans a and b read approved, so the unit is not ready for the
        # merge, and a call of the step `handover` that no message printed
        # names the step `message`.
        self.call("open")
        status, out, err = self.call("handover", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertIn("message", err)
        self.assertIsNone(self.record_on_disk())

    def test_the_message_of_a_reviewed_unit_writes_its_waiting_record(self):
        # Each row holds the statuses of plans a and b and the record that
        # the message writes, or None. The heads of the pull requests are
        # still running, which holds no mark back. `unit_to_mark` holds the
        # other cases, which its own test lists.
        waiting = "Status: waiting\nUnit: u\nDate: 2026-12-03\nBranch: a\nBranch: b\n"
        rows = {
            "every plan reviewed": (("reviewed", "reviewed"), waiting),
            "a plan not reviewed": (("reviewed", "approved"), None),
        }
        running = [pull(1, "a", "PENDING"), pull(2, "b", "PENDING")]
        for name, ((status_a, status_b), expected) in rows.items():
            with self.subTest(name):
                with contextlib.suppress(FileNotFoundError):
                    os.remove(os.path.join(self.plans, step.RECORD_FILE))
                self.repo_state = self.on_disk(a_repo_state(
                    plans=[plan("a", status=status_a), plan("b", "a", status=status_b)],
                    branches=[branch("a", "open", 1), branch("b", "open", 2)], pulls=running))
                self.fresh = (running, None)
                self.call("open")
                status, _, err = self.call("message", "--work-item", "a", "--unit", "u")
                self.assertEqual(status, 0, err)
                self.assertEqual(self.record_on_disk(), expected)

    def test_the_status_of_a_record_picks_the_handover(self):
        # A head that ended red took the unit back through its review to the
        # message, after the build marked the unit or after its postmortem.
        # Each row holds the record before the message, None for none, and
        # whether the step `handover` says that the postmortem already ran,
        # as its template `handover-recorded` does. The message writes a waiting
        # record only where none exists, and only a record that reads
        # `recorded` says that the postmortem ran.
        ran = "The postmortem of the unit already ran."
        waiting = "Status: waiting\nUnit: u\nDate: 2026-12-01\nBranch: a\n"
        rows = {
            "none": (None, False),
            "waiting": (waiting, False),
            "recorded": ("Status: recorded\nUnit: u\n", True),
        }
        for name, (before, recorded) in rows.items():
            with self.subTest(name):
                record = os.path.join(self.plans, step.RECORD_FILE)
                with contextlib.suppress(FileNotFoundError):
                    os.remove(record)
                if before is not None:
                    with open(record, "w") as f:
                        f.write(before)
                self.repo_state = self.on_disk(
                    a_repo_state(plans=[plan("a", status="reviewed")],
                                 branches=[branch("a", "open", 1)], pulls=[pull(1, "a")]))
                self.fresh = ([pull(1, "a")], None)
                self.call("open")
                _, out, _ = self.call("message", "--work-item", "a", "--unit", "u")
                if before is not None:
                    self.assertEqual(self.record_on_disk(), before)
                status, out, err = self.call(
                    *argv_of(next_commands(out)["the message is written, and the unit is "
                                                "ready for its postmortem"]))
                self.assertEqual(status, 0, err)
                self.assertEqual(ran in out, recorded)

    @unittest.skipIf(os.geteuid() == 0, "root writes into a folder that permits no write")
    def test_a_waiting_record_that_cannot_be_written_leaves_the_run(self):
        # The unit's folder permits reads and no new file, so the read of the
        # record finds none, and the write of the waiting record fails. The
        # run file then holds what `open` wrote, and the same command can
        # write the record again. The folder turns read-only after `open`,
        # which kept the versions, so that the message has no file to copy.
        self.repo_state = self.on_disk(a_repo_state(plans=[plan("a", status="reviewed")],
                                                    branches=[branch("a", "open", 1)],
                                                    pulls=[pull(1, "a")]))
        self.fresh = ([pull(1, "a")], None)
        self.call("open")
        os.chmod(self.plans, 0o500)
        self.addCleanup(os.chmod, self.plans, 0o700)
        path = step.run_path(self.root, "u", self.home)
        with open(path) as f:
            before = f.read()
        status, out, err = self.call("message", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)
        # The line names the record's path. The read found no file, so the
        # write is what failed.
        self.assertIn(os.path.join(self.plans, step.RECORD_FILE), err)
        with open(path) as f:
            self.assertEqual(f.read(), before)

    def test_a_refused_entry_leaves_the_plans(self):
        # Every step of a work item enters the unit's worktree before it writes
        # a status, How it works too.
        self.call("open")
        self.refusal = "the worktree holds changes"
        status, _, _ = self.call("how-it-works", "--work-item", "b", "--reviewed", "a",
                                 "--unit", "u")
        self.assertEqual(status, 2)
        self.assertEqual(self.status_on_disk("a"), "approved")

    def test_every_step_of_a_work_item_names_its_worktree(self):
        texts = step.read_texts(step.STEPS_FOLDER)
        # A branch name that no text of the steps holds shows where the value
        # was filled in.
        repo_state = a_repo_state(plans=[plan("a"), plan("zq-branch", base="a")])
        run_state = {"work_item": "zq-branch", "unit": "u"}
        # A stop, the list of work items, the message and the handover are no
        # steps of one work item.
        for name, s in step.STEPS.items():
            if name in ("stop", "work-items", "message", "handover"):
                continue
            with self.subTest(name):
                text = step.render_step(name, repo_state, run_state, texts, "s.py")
                self.assertIn("/h/worktrees/unit-u", text)
                self.assertIn("zq-branch", text)

    def test_a_run_without_a_unit_counts_no_change(self):
        # The read of the repository gives no count of changes, so the test
        # removes the label. A run of two units has no unit, and so no
        # worktree to count in.
        repo_state = a_repo_state(plans=[plan("a"), plan("c", unit="w")])
        repo_state.by_label.pop("tracked changes")
        values = step.work_items_values(step.with_tree(repo_state, step.runner, None), {})
        self.assertEqual(values["tracked_changes"], "0")

    def test_a_later_call_reads_what_an_earlier_one_reported(self):
        self.call("open", "--selection", "b")
        # The repository changes after `open`, and the later call still holds
        # the work items that `open` was given.
        self.repo_state = a_repo_state()
        status, _, _ = self.call("branch", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 2)
        status, out, _ = self.call("branch", "--work-item", "b", "--unit", "u")
        self.assertEqual(status, 0)
        self.assertEqual(self.entered[-1][1:], ("b", "a"))

    def test_a_call_for_a_work_item_of_no_run_is_refused(self):
        self.call("open")
        status, _, err = self.call("branch", "--work-item", "other", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("open", err)

    def test_a_call_without_open_names_open(self):
        status, out, err = self.call("branch", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertIn("open", err)
        self.assertEqual(out, "")

    def test_a_run_file_of_the_earlier_version_names_open(self):
        # The file that the test writes back holds what `open` wrote, under
        # the keys `state` and `facts` of the earlier version. The same call
        # prints its step and exits 0 on the run file as `open` wrote it, so
        # the exit status 2 of this test comes from the keys alone.
        self.call("open", "--unit", "u")
        path = step.run_path(self.root, "u", self.home)
        with open(path) as f:
            run = json.load(f)
        with open(path, "w") as f:
            json.dump({"state": run["repo_state"], "facts": run["run_state"]}, f)
        status, _, err = self.call("commits", "--work-item", "a", "--unit", "u")
        self.assertEqual((status, len(err.splitlines())), (2, 1))
        self.assertIn("open", err)

    def test_the_stop_text_quotes_the_label_of_a_failed_read(self):
        # The stage's own `failure` builds the line that the read stops on
        # when it fails, so the label is the one of `FAILURE`.
        self.repo_state = Stop(failure("boom"))
        _, out, _ = self.call("open")
        self.assertIn("%s: unknown (boom)" % FAILURE, out)
        self.assertIn("`%s:" % FAILURE, out)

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
        _, out, _ = self.call("branch", "--work-item", "a", "--unit", "u")
        self.assertNotIn(frame, out)
        self.repo_state = Stop("no GitHub origin")
        _, out, _ = self.call("open")
        self.assertNotIn(frame, out)

    def test_a_review_prints_the_pull_requests_of_the_fresh_read(self):
        self.call("open")
        # Canned answers of gh stand for the fresh read, and of git for the
        # origin that it reads first.
        node = {"number": 9, "headRefName": "a", "baseRefName": "main",
                "headRefOid": "0123456789abcdef", "mergeStateStatus": "CLEAN",
                "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "PENDING"}}}]}}

        def execute(args, cwd, seconds, env):
            if args[:3] == ["git", "remote", "get-url"]:
                return 0, "git@github.com:owner/repo.git\n", ""
            data = {"viewer": {"login": "someone"}, "open": {"nodes": [node]}}
            return 0, json.dumps({"data": data}), ""

        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            step.main(["review", "--work-item", "a", "--unit", "u"], cwd=self.root, home=self.home,
                      read=None, fresh=lambda cwd, home: reader.fresh_pulls(cwd, home, execute),
                      enter=lambda *args: None)
        self.assertIn("#9, head 0123456789ab, checks PENDING", out.getvalue())

    def test_a_fresh_read_that_fails_gives_one_line(self):
        self.call("open")
        self.fresh = (None, "gh: timeout")
        status, out, err = self.call("review", "--work-item", "a", "--unit", "u")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        self.assertEqual(len(err.splitlines()), 1)
        self.assertIn("gh: timeout", err)


if __name__ == "__main__":
    unittest.main()
