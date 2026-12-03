"""Tests of step.py, with States that the tests build."""

import contextlib
import datetime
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
from state import State, Stop, with_rule  # noqa: E402

HEAD = "a" * 40
# The date that a call of `main` passes for the handed file.
TODAY = datetime.date(2026, 12, 3)


def a_state(plans=(), branches=None, pulls=(), ci="none", checks=None, milestones="0 open",
            tracked="0", sync="0 0", worktrees=("/r",), lessons="/h/lessons", tools=None):
    """Return a State with the values that the steps decide on, and others as
    the read gives them. Where no branches are given, each plan gets a local
    branch at HEAD. Each plan gets its merge rule as the read parses it.
    worktrees holds the folders that git lists, the main checkout `/r` alone
    where the test names no other. lessons is the lessons folder, which a
    test that writes a handed file places in its own folder. tools maps an
    agent to its handover tool, and by default no agent has one."""
    by_label = {"checkout": ["/r (main)"], "github": ["owner/repo"], "owner": ["own"],
                "plans": ["/h/plans"], "lessons": [lessons], "base": ["main"],
                "base vs origin": [sync], "tracked changes": [tracked], "ci": [ci],
                "milestones": [milestones], "worktrees": ["/h/worktrees"]}
    if branches is None:
        branches = [branch(p["Branch"]) for p in plans]
    checks = checks if checks is not None else {
        str(p["number"]): "check_steps: 0 findings in 3 files at abc" for p in pulls}
    plans = [with_rule(p, ci) for p in plans]
    return State(by_label, plans, list(branches), list(pulls), checks, list(worktrees),
                 dict(tools or {}))


def plan(name, base="main", unit="u", style="squash", item="none", lands="main",
         steps="tracker none, pull requests kt-github, CI none, merge kt-github",
         when=None, reviewer=None, status="reviewed"):
    p = {"file": name + "-plan.md", "Status": status, "Item": item, "Unit": unit,
         "Branch": name, "Base": base, "PR title": "feat(x): " + name, "Lands on": lands,
         "Steps": steps}
    lines = {"Merge style": style, "Merge when": when, "Reviewer": reviewer}
    return {**p, **{k: v for k, v in lines.items() if v}}


def branch(name, state="open", number=None, head=HEAD, local=True):
    return {"name": name, "state": state, "number": number, "worktree": None,
            "local": local, "head": head}


def pull(number, head, base="main", checks="SUCCESS", merge=None, review="APPROVED",
         full_sha=HEAD, approvers=(), change_requesters=(), threads=0):
    """Return an open pull request as the read gives it. Where the test names
    no merge state, it is the one GitHub reports where the base requires
    nothing: UNSTABLE for a failed or running check, else CLEAN."""
    merge = merge or ("UNSTABLE" if checks in ("FAILURE", "PENDING") else "CLEAN")
    return {"number": number, "head": head, "base": base, "sha": full_sha[:12],
            "full_sha": full_sha, "checks": checks, "merge": merge, "review": review,
            "threads": threads, "comments": 0, "approvers": list(approvers),
            "change_requesters": list(change_requesters)}


def next_commands(text):
    commands = {}
    for line in text.split("## Next", 1)[-1].splitlines():
        if line.startswith("- "):
            words, _, command = line[2:].partition(": `")
            commands[words] = command.rstrip("`")
    return commands


def argv_of(command):
    return ["x" if w.startswith("<") else w for w in shlex.split(command)[2:]]


# The facts of a call on issue `a` whose failed check the owner overruled.
OVERRULED_A = step.with_overrules({"issue": "a", "overrule": "a:checks:" + HEAD[:12]})

# Each row holds a situation by name: its State and its facts, the values
# that the run file keeps for a call, such as its issue. A row with
# `ci="buildkite"` gives the repository CI, so that a plan without a
# `Merge when:` line gets the rule `host rule, checks passed`.
SITUATIONS = {
    "a squash": (a_state([plan("a")], pulls=[pull(1, "a")]), {"issue": "a"}),
    "a fast-forward": (a_state([plan("a", style="fast-forward")], pulls=[pull(1, "a")]),
                       {"issue": "a"}),
    "a merge commit": (a_state([plan("a", style="merge commit")], pulls=[pull(1, "a")]),
                       {"issue": "a"}),
    "no merge style": (a_state([plan("a", style=None)], pulls=[pull(1, "a")]), {"issue": "a"}),
    "a style the owner answered": (a_state([plan("a", style=None)], pulls=[pull(1, "a")]),
                                   {"issue": "a", "merge_style_a": "fast-forward"}),
    "a skill for the tracker": (
        a_state([plan("a", item="AB-1", steps="tracker ab-skill, merge kt-github")],
                pulls=[pull(1, "a")]), {"issue": "a"}),
    "a GitHub issue": (a_state([plan("a", item="#4")], pulls=[pull(1, "a")]), {"issue": "a"}),
    "an item of another tracker": (a_state([plan("a", item="AB-1")], pulls=[pull(1, "a")]),
                                   {"issue": "a"}),
    "an unknown merge style": (a_state([plan("a", style="rebase")], pulls=[pull(1, "a")]),
                               {"issue": "a"}),
    "release lines and a milestone": (
        a_state([plan("a", lands="main, release-1")], pulls=[pull(1, "a")],
                milestones="1 open"), {"issue": "a"}),
    "a completed unit": (a_state([plan("a")], pulls=[pull(1, "a")]),
                         {"issue": "a", "unit": "u", "cleaned": "a"}),
    "a completed unit with its worktree": (
        a_state([plan("a")], pulls=[pull(1, "a")], worktrees=("/r", "/h/worktrees/unit-u")),
        {"issue": "a", "unit": "u", "cleaned": "a"}),
    "a handed unit": (a_state([plan("a")], pulls=[pull(1, "a")]),
                      {"issue": "a", "unit": "u", "cleaned": "a", "handed": "u"}),
    "a handed unit with a handover tool": (
        a_state([plan("a")], pulls=[pull(1, "a")], tools={"claude": "tool-h"}),
        {"issue": "a", "unit": "u", "cleaned": "a", "handed": "u"}),
    "a waiting pull request": (
        a_state([plan("a"), plan("b", "a")],
                pulls=[pull(1, "a", checks="PENDING"), pull(2, "b", base="a")],
                ci="buildkite"), {"issue": "a"}),
    "a waiting pull request with a CI skill": (
        a_state([plan("a", steps="tracker none, pull requests kt-github, CI ci-skill, "
                                 "merge kt-github")],
                pulls=[pull(1, "a", checks="PENDING")], ci="buildkite"), {"issue": "a"}),
    "a pull request that waits for a review": (
        a_state([plan("a")], pulls=[pull(1, "a", review="REVIEW_REQUIRED")]), {"issue": "a"}),
    "an overruled issue": (
        a_state([plan("a")], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                ci="buildkite"), OVERRULED_A),
    "an overruled issue under a fast-forward": (
        a_state([plan("a", style="fast-forward")],
                pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")], ci="buildkite"),
        OVERRULED_A),
    # The checks passed and the host still blocks the merge, for a protection
    # that the read does not name.
    "an overruled check whose re-run passed, with another block": (
        a_state([plan("a")], pulls=[pull(1, "a", checks="SUCCESS", merge="BLOCKED")],
                ci="buildkite"), OVERRULED_A),
    "an overruled check whose re-run still runs": (
        a_state([plan("a")], pulls=[pull(1, "a", checks="PENDING", merge="BLOCKED")],
                ci="buildkite"), OVERRULED_A),
    "an overruled check that the host does not block on": (
        a_state([plan("a")], pulls=[pull(1, "a", checks="FAILURE", merge="UNSTABLE")],
                ci="buildkite"), OVERRULED_A),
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

    def test_the_owner_s_pick_of_the_pull_requests_is_asked_for_in_the_command(self):
        state, _ = SITUATIONS["a squash"]
        # The run was opened without the owner's words for the issues.
        text = step.render_step("pulls", state, {}, step.read_texts(step.STEPS_FOLDER), "s.py")
        command = next_commands(text)["the owner picked which pull requests to merge"]
        self.assertIn("--issues <issues>", command)

    def test_a_new_overrule_keeps_the_overrules_that_the_run_holds(self):
        state, facts = SITUATIONS["an overruled issue"]
        # The overrule is the first outcome of `closing`, and the run handed
        # no unit, so its line comes first.
        command = step.outcome_lines(step.STEPS["closing"], state, facts, "s.py")[0]
        self.assertIn("--overrule 'a:checks:%s,<overrule>'" % HEAD[:12], command)
        fresh = step.outcome_lines(step.STEPS["closing"], state, {"issue": "a"}, "s.py")[0]
        self.assertIn("--overrule <overrule>", fresh)

    def test_only_a_last_step_has_no_outcome(self):
        last = {n for n, s in step.STEPS.items() if not s.outcomes}
        self.assertEqual(last, {"stop", "handover"})

    def test_each_parts_function_returns_the_parts_of_its_situation(self):
        cases = {
            "a squash": (step.land_parts, ["land-squash", "handing"]),
            "a fast-forward": (step.land_parts, ["land-fast-forward", "handing"]),
            "a merge commit": (step.land_parts, ["land-merge-commit", "handing"]),
            "a style the owner answered": (step.land_parts, ["land-fast-forward", "handing"]),
            "an unknown merge style": (step.land_parts, ["land-unknown", "handing"]),
            "a skill for the tracker": (step.item_parts, ["item-skill"]),
            "a GitHub issue": (step.item_parts, ["item-github"]),
            "an item of another tracker": (step.item_parts, ["item-other"]),
            "an overruled issue": (step.land_parts, ["land-squash", "land-overrule", "handing"]),
            "an overruled issue under a fast-forward": (
                step.land_parts, ["land-fast-forward", "land-overrule", "handing"]),
            # The host merges an UNSTABLE pull request by the plain merge
            # command. Only a pull request that the host blocks needs the
            # admin override, the host's merge past its own protection.
            "an overruled check that the host does not block on": (
                step.land_parts, ["land-squash", "handing"]),
            # The part of the admin override prints only where the overruled
            # failed check is what blocks the merge. In these two rows the
            # check passed or still runs.
            "an overruled check whose re-run passed, with another block": (
                step.land_parts, ["land-squash", "handing"]),
            "an overruled check whose re-run still runs": (
                step.land_parts, ["land-squash", "handing"]),
            "a handed unit": (step.handover_parts, ["handover", "handover-here"]),
            "a handed unit with a handover tool": (
                step.handover_parts, ["handover", "handover-tool", "handover-here"]),
        }
        for name, (parts, expected) in cases.items():
            with self.subTest(name):
                state, facts = SITUATIONS[name]
                self.assertEqual(parts(state, facts), expected)


# The head that an overrule names by default is the 12 characters of the
# head that `pull_line` prints for a pull request, a prefix of its commit.
def overrule(word, head=HEAD[:12]):
    """Return the owner's Overrule of the condition that word names, on the
    issue `a` and the head given."""
    return step.Overrule("a", step.OVERRULABLE[word], head)


class WaitTest(unittest.TestCase):
    def test_each_waiting_pull_request_names_its_watch(self):
        # Each row holds the waiting pull requests of a situation: the slug,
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
                state, facts = SITUATIONS[name]
                found = []
                for slug in step.waiting_issues(state, facts):
                    waiting = next(p for p in state.plans if step.slug_of(p) == slug)
                    answer = step.issue_answer(state, {**facts, "issue": slug})
                    found.append((slug, answer.condition, step.watch_of(waiting, answer)))
                self.assertEqual(found, expected)


class ReadyOrReasonTest(unittest.TestCase):
    def test_each_failing_condition_answers_its_wait_or_stop(self):
        a = plan("a")
        wait, stop = step.Waiting, step.Stopped
        cases = {
            "ready": (a_state([a], pulls=[pull(1, "a")]), None),
            "a plan without an open pull request": (a_state([a]), (stop, step.NO_PLAN)),
            # The fresh read, made again before `land`, shows b's pull
            # request retargeted to the base after a's squash, while b's plan
            # still names a as its base.
            "a child whose head a squash moved, judged from the fresh read": (
                a_state([plan("b", base="a")], branches=[branch("b", head="c" * 40)],
                        pulls=[pull(2, "b", base="main", full_sha="c" * 40)]), None),
            "a head that differs from the local branch": (
                a_state([a], branches=[branch("a", head="b" * 40)], pulls=[pull(1, "a")]),
                (stop, step.HEAD_DIFFERS)),
            "checks running": (a_state([a], pulls=[pull(1, "a", checks="PENDING")], ci="buildkite"),
                               (wait, step.CHECKS)),
            "checks failed": (a_state([a], pulls=[pull(1, "a", checks="FAILURE")], ci="buildkite"),
                              (stop, step.CHECKS)),
            "checks absent with CI": (a_state([a], pulls=[pull(1, "a", checks="none")],
                                              ci="buildkite"), (wait, step.CHECKS)),
            "no CI": (a_state([a], pulls=[pull(1, "a", checks="none")]), None),
            "`checks passed` and no CI": (
                a_state([plan("a", when="host rule, checks passed")],
                        pulls=[pull(1, "a", checks="none")]), (stop, step.NO_CHECKS)),
            # The rule `host rule` leaves the checks to the host, and GitHub
            # shows a check that the host does not require as the merge
            # state UNSTABLE.
            "checks failed outside the rule": (
                a_state([plan("a", when="host rule")],
                        pulls=[pull(1, "a", checks="FAILURE", merge="UNSTABLE")],
                        ci="buildkite"), None),
            "checks running outside the rule": (
                a_state([plan("a", when="host rule")],
                        pulls=[pull(1, "a", checks="PENDING", merge="UNSTABLE")],
                        ci="buildkite"), None),
            "a review that is required": (
                a_state([a], pulls=[pull(1, "a", review="REVIEW_REQUIRED")]), (wait, step.REVIEW)),
            "a change request under a review decision of none": (
                a_state([a], pulls=[pull(1, "a", review="none", change_requesters=["x"])]),
                (stop, step.CHANGES)),
            # `pull_request` of state.py leaves an approval of an older head
            # out of the approvers, as `PullRequestTest` there shows, so this
            # row holds no approver.
            "an approval of an older head under `approved`": (
                a_state([plan("a", when="host rule, approved")],
                        pulls=[pull(1, "a", review="none")]), (wait, step.APPROVAL)),
            "an approval of the head under `approved`": (
                a_state([plan("a", when="host rule, approved")],
                        pulls=[pull(1, "a", review="none", approvers=["x"])]), None),
            "another approver under `approved by reviewer`": (
                a_state([plan("a", when="host rule, approved by reviewer", reviewer="Rev")],
                        pulls=[pull(1, "a", review="none", approvers=["x"])]),
                (wait, step.REVIEWER)),
            # GitHub compares logins without regard to case.
            "the reviewer's approval under `approved by reviewer`": (
                a_state([plan("a", when="host rule, approved by reviewer", reviewer="Rev")],
                        pulls=[pull(1, "a", review="none", approvers=["rev"])]), None),
            "a word the merge rule does not know": (
                a_state([plan("a", when="host rule, green")], pulls=[pull(1, "a")]),
                (stop, step.RULE_ERROR)),
            "threads under `threads resolved`": (
                a_state([plan("a", when="host rule, threads resolved")],
                        pulls=[pull(1, "a", threads=2)]), (stop, step.THREADS)),
            "threads outside the rule": (a_state([a], pulls=[pull(1, "a", threads=2)]), None),
            "BEHIND under a squash": (a_state([a], pulls=[pull(1, "a", merge="BEHIND")]),
                                      (stop, step.MERGE_STATE)),
            # Where the plan names no style, the step `merge-style` asks the
            # owner before `land`, and `land` judges the pull request again
            # with the answer.
            "BEHIND where no style is known yet": (
                a_state([plan("a", style=None)], pulls=[pull(1, "a", merge="BEHIND")]), None),
            "BEHIND under a fast-forward": (
                a_state([plan("a", style="fast-forward")], pulls=[pull(1, "a", merge="BEHIND")]),
                None),
            "UNKNOWN": (a_state([a], pulls=[pull(1, "a", merge="UNKNOWN")]),
                        (stop, step.MERGE_STATE)),
            "UNSTABLE with a failed check under `checks passed`": (
                a_state([a], pulls=[pull(1, "a", merge="UNSTABLE", checks="FAILURE")],
                        ci="buildkite"), (stop, step.CHECKS)),
            "UNSTABLE with checks running under `checks passed`": (
                a_state([a], pulls=[pull(1, "a", merge="UNSTABLE", checks="PENDING")],
                        ci="buildkite"), (wait, step.CHECKS)),
            # Without CI the default rule is `host rule` alone, so a check
            # counts only through the merge state.
            "BLOCKED with checks running": (
                a_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="PENDING")]),
                (wait, step.CHECKS)),
            "BLOCKED with a review required": (
                a_state([a], pulls=[pull(1, "a", merge="BLOCKED", review="REVIEW_REQUIRED")]),
                (wait, step.REVIEW)),
            "BLOCKED with a failed check": (
                a_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="FAILURE")]),
                (stop, step.CHECKS)),
            "BLOCKED with no check and no CI": (
                a_state([a], pulls=[pull(1, "a", merge="BLOCKED", checks="none")]),
                (stop, step.BLOCKED)),
            # With CI the default rule adds `checks passed`, which would give
            # the same wait from the checks. The row names `host rule` alone,
            # so that the wait comes from the merge state.
            "BLOCKED with no check yet and CI": (
                a_state([plan("a", when="host rule")],
                        pulls=[pull(1, "a", merge="BLOCKED", checks="none")], ci="buildkite"),
                (wait, step.CHECKS)),
            # The pull request of the row has passed checks and no missing
            # review, so nothing that the read shows explains the block.
            "BLOCKED with nothing behind it": (
                a_state([a], pulls=[pull(1, "a", merge="BLOCKED")]), (stop, step.BLOCKED)),
            "findings of the step check": (
                a_state([a], pulls=[pull(1, "a")], checks={"1": "check_steps: 2 findings"}),
                (stop, step.STEP_CHECK)),
            "no line of the step check": (a_state([a], pulls=[pull(1, "a")], checks={}),
                                          (stop, step.STEP_CHECK)),
            "a base that lands nowhere before it": (
                a_state([plan("b", base="x")], pulls=[pull(2, "b", base="x")]),
                (stop, step.BASE)),
            # A stop wins over a wait, also where the wait's condition is
            # judged first.
            "no check yet and a conflict": (
                a_state([a], pulls=[pull(1, "a", checks="none", merge="DIRTY")],
                        ci="buildkite"), (stop, step.MERGE_STATE)),
            "checks running and findings of the step check": (
                a_state([a], pulls=[pull(1, "a", checks="PENDING")], ci="buildkite",
                        checks={"1": "check_steps: 2 findings"}), (stop, step.STEP_CHECK)),
            # The rows below carry the owner's overrule as a third column.
            "an overruled failed check": (
                a_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="UNSTABLE")],
                        ci="buildkite"), None, overrule("checks")),
            "an overruled failed check that the host blocks on": (
                a_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED")],
                        ci="buildkite"), None, overrule("checks")),
            "overruled threads": (
                a_state([plan("a", when="host rule, threads resolved")],
                        pulls=[pull(1, "a", threads=2)]), None, overrule("threads")),
            "an overruled check and a required review": (
                a_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="BLOCKED",
                                         review="REVIEW_REQUIRED")], ci="buildkite"),
                (wait, step.REVIEW), overrule("checks")),
            "an overruled check and a change request": (
                a_state([a], pulls=[pull(1, "a", checks="FAILURE", change_requesters=["x"])],
                        ci="buildkite"), (stop, step.CHANGES), overrule("checks")),
            "an overruled check and a conflict": (
                a_state([a], pulls=[pull(1, "a", checks="FAILURE", merge="DIRTY")],
                        ci="buildkite"), (stop, step.MERGE_STATE), overrule("checks")),
            "an overruled check and a head that differs": (
                a_state([a], branches=[branch("a", head="b" * 40)],
                        pulls=[pull(1, "a", checks="FAILURE")], ci="buildkite"),
                (stop, step.HEAD_DIFFERS), overrule("checks")),
            # A head without checks in a repository without CI has no failed
            # check to overrule.
            "an overrule of checks that no CI runs": (
                a_state([plan("a", when="host rule, checks passed")],
                        pulls=[pull(1, "a", checks="none")]), (stop, step.NO_CHECKS),
                overrule("checks")),
            "an overrule of another head": (
                a_state([a], pulls=[pull(1, "a", checks="FAILURE")], ci="buildkite"),
                (stop, step.CHECKS), overrule("checks", "b" * 12)),
            "a plan that is approved and not reviewed": (
                a_state([plan("a", status="approved")], pulls=[pull(1, "a")]),
                (stop, step.NOT_REVIEWED)),
            # The overruled check fails too, so the row shows that the status
            # stops the pull request where an overrule passes the check.
            "an approved plan under an overrule": (
                a_state([plan("a", status="approved")],
                        pulls=[pull(1, "a", checks="FAILURE")],
                        ci="buildkite"), (stop, step.NOT_REVIEWED), overrule("checks")),
        }
        # A row of two columns gives no overrule, and a row of three gives
        # one. No branch lands before the pull request, and the base counts
        # as landing in `ready_or_reason` itself.
        for name, (state, expected, *overrules) in cases.items():
            with self.subTest(name):
                answer = step.ready_or_reason(state.plans[0], state, [], overrules=overrules)
                self.assertEqual((type(answer), answer.condition) if answer else None, expected)

    def test_a_child_of_a_landed_issue_whose_slug_is_not_its_branch_may_merge(self):
        # The run records the slugs it landed, and a child's base names the
        # parent's branch.
        parent = {**plan("feature-a"), "file": "a-plan.md"}
        state = a_state([parent, plan("b", base="feature-a")],
                        pulls=[pull(2, "b", base="feature-a")])
        values = step.issue_values(state, {"issue": "b", "landed": "a"})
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
                            state = a_state(plans, pulls=pulls, ci="buildkite")
                            out = {p["Branch"]: a for p, a in step.judged(state, {}) if a}
                            above = set(expected[marked])
                            self.assertEqual(set(out), above)
                            self.assertEqual({n for n, a in out.items()
                                              if a.condition == parent}, above - {marked})

    def test_a_stop_reaches_a_stack_of_three(self):
        state = a_state([plan("a"), plan("b", "a"), plan("c", "b")],
                        pulls=[pull(1, "a", checks="FAILURE"), pull(2, "b", base="a"),
                               pull(3, "c", base="b")], ci="buildkite")
        conditions = [a.condition for _, a in step.judged(state, {})]
        self.assertEqual(conditions, [step.CHECKS, step.PARENT_STOPPED, step.PARENT_STOPPED])


class NextStepTest(unittest.TestCase):
    def test_a_step_is_left_out_where_its_plan_has_no_use_for_it(self):
        bare, facts = SITUATIONS["a squash"]
        self.assertEqual(step.next_step("release-lines", bare, facts), "builds")
        self.assertEqual(step.next_step("item", bare, facts), "cleanup")
        self.assertEqual(step.next_step("milestone", bare, facts), "after")
        full, facts = SITUATIONS["release lines and a milestone"]
        self.assertEqual(step.next_step("release-lines", full, facts), "release-lines")
        self.assertEqual(step.next_step("milestone", full, facts), "milestone")

    def test_each_stop_of_the_stage_gives_its_reason(self):
        cases = {
            "a Stop of the read": Stop("no GitHub origin"),
            "tracked changes": a_state([plan("a")], pulls=[pull(1, "a")], tracked="2"),
            "a failed fetch": a_state([plan("a")], pulls=[pull(1, "a")],
                                      sync="0 0 (fetch failed: x)"),
            "a local base ahead of origin": a_state([plan("a")], pulls=[pull(1, "a")],
                                                    sync="2 0"),
            "nothing to merge": a_state([plan("a")], branches=[]),
        }
        for name, state in cases.items():
            with self.subTest(name):
                self.assertTrue(step.stop_reason(state, {}))
        self.assertIsNone(step.stop_reason(SITUATIONS["a squash"][0], {}))

    def test_each_pull_request_follows_the_one_it_stacks_on(self):
        for order in itertools.permutations(["a", "b", "c"]):
            with self.subTest(order):
                bases = {"a": "main", "b": "a", "c": "b"}
                plans = [plan(n, base=bases[n]) for n in order]
                self.assertEqual([p["Branch"] for p in step.landing_order(plans)],
                                 ["a", "b", "c"])

    def test_what_follows_the_last_issue(self):
        state, facts = SITUATIONS["a completed unit"]
        facts = {**facts, "order": "a:ready"}
        self.assertEqual(step.to_unit(state, facts), {"unit": "u"})
        # The unit is still to be handed to the postmortem stage, until the
        # fact `handed` names it.
        self.assertIsNone(step.nothing_left(step.NONE_WAIT)(state, facts))
        done = {**facts, "handed": "u"}
        self.assertIsNone(step.to_unit(state, done))
        self.assertEqual(step.nothing_left(step.NONE_WAIT)(state, done), {})
        self.assertIsNone(step.nothing_left(step.SOME_WAIT)(state, done))
        # A pull request that waits, recorded by `open` or by `land`, leads
        # the end of the last issue to the wait and not to the closing lines.
        for waits in ({"order": "a:ready,b:waiting"}, {"waiting": "b"}):
            with self.subTest(waits):
                waiting = {**done, **waits}
                self.assertEqual(step.nothing_left(step.SOME_WAIT)(state, waiting), {})
                self.assertIsNone(step.nothing_left(step.NONE_WAIT)(state, waiting))
        # `pulls` with nothing ready leads to the wait where a pull request
        # waits, and to the closing lines where none does.
        pending, _ = SITUATIONS["a waiting pull request"]
        self.assertEqual(step.none_ready(step.SOME_WAIT)(pending, {}), {})
        self.assertIsNone(step.none_ready(step.NONE_WAIT)(pending, {}))
        # `state` is still the completed unit's State, here with a stopped
        # issue in the order.
        stopped = {"order": "a:stopped"}
        self.assertIsNone(step.none_ready(step.SOME_WAIT)(state, stopped))
        self.assertEqual(step.none_ready(step.NONE_WAIT)(state, stopped), {})
        # Two units: the second is handed after the first.
        two = a_state([plan("a"), plan("c", unit="w")], pulls=[pull(1, "a"), pull(3, "c")])
        facts = {"order": "a:ready,c:ready", "issue": "c", "cleaned": "a,c", "unit": "u"}
        self.assertEqual(step.to_unit(two, {**facts, "handed": "u"}), {"unit": "w"})
        # In a run that landed nothing, the pick of the outcome that leads to
        # the step `closing` applies.
        self.assertEqual(step.nothing_left(step.NONE_WAIT)(state, {"order": "a:stopped",
                                                                  "issue": "a"}), {})
        # A completed unit passes the removal of its worktree, where git lists
        # one at `<worktrees>/unit-<slug>`, and goes to the step that hands it
        # to the postmortem stage where it lists none.
        # `next_step` starts at the step that an outcome names and gives the
        # first that applies.
        with_tree, facts = SITUATIONS["a completed unit with its worktree"]
        self.assertEqual(step.next_step("worktree", with_tree, facts), "worktree")
        self.assertEqual(step.next_step("worktree", state, facts), "hand-unit")
        # The command of that outcome carries the unit.
        self.assertEqual(step.parse_args(["worktree", "--unit", "u"]),
                         ("worktree", {"unit": "u"}))

    def test_the_closing_leads_to_the_handover_only_where_a_unit_was_handed(self):
        for name, expected in (("a completed unit", False), ("a handed unit", True)):
            with self.subTest(name):
                state, facts = SITUATIONS[name]
                text = step.render_step("closing", state, facts,
                                        step.read_texts(step.STEPS_FOLDER), "s.py")
                steps = [argv_of(c)[0] for c in next_commands(text).values()]
                self.assertEqual("handover" in steps, expected)

    def test_the_handover_names_the_tool_only_where_one_is_recorded(self):
        texts = step.read_texts(step.STEPS_FOLDER)
        for name, with_tool in (("a handed unit", False),
                                ("a handed unit with a handover tool", True)):
            with self.subTest(name):
                state, facts = SITUATIONS[name]
                text = step.render_step("handover", state, facts, texts, "/s/kt-merge/scripts/s.py")
                self.assertEqual("tool-h" in text, with_tool)
                # `handover-here.md`, the part that goes on in this session,
                # prints the postmortem's command with `open --unit` and the
                # first handed unit in either case.
                self.assertIn('python3 "/s/kt-merge/../kt-postmortem/scripts/step.py" '
                              'open --unit u', text)

    def test_the_postmortem_script_keeps_the_prefix(self):
        # The merge's script runs by a path with `..` in it, as the build
        # stage runs it, and the postmortem's path keeps that prefix.
        merge = "/s/kt-build/../kt-merge/scripts/step.py"
        self.assertEqual(step.postmortem_script(merge),
                         "/s/kt-build/../kt-merge/../kt-postmortem/scripts/step.py")
        state, facts = SITUATIONS["a handed unit"]
        values = step.handover_values(state, {**facts, "script": merge})
        self.assertEqual(values["resolved_postmortem_script"], "/s/kt-postmortem/scripts/step.py")

    def test_a_kept_worktree_is_named_at_the_close(self):
        state, facts = SITUATIONS["a completed unit with its worktree"]
        # The outcome "git refused" of `worktree` leads to `hand-unit` with
        # the fact `kept_worktree`, which the run file keeps among
        # `kept_worktrees`.
        recorded = step.facts_to_record("hand-unit",
                                        {**facts, "kept_worktree": "/h/worktrees/unit-u"})
        self.assertNotIn("kept_worktree", recorded)
        self.assertEqual(step.closing_values(state, recorded)["kept_worktrees"],
                         "/h/worktrees/unit-u")

    def test_a_land_that_finds_its_pull_request_waiting_records_it(self):
        state, facts = SITUATIONS["a waiting pull request"]
        self.assertEqual(step.with_found_wait(state, facts, "land")["waiting"], "a")
        ready, facts = SITUATIONS["a squash"]
        self.assertNotIn("waiting", step.with_found_wait(ready, facts, "land"))
        # The child of the waiting issue waits with it, although `open`
        # recorded it as ready.
        child = {"order": "a:ready,b:ready", "issue": "b", "waiting": "a"}
        self.assertEqual(step.issue_answer(state, child).condition, step.PARENT_WAITS)

    def test_a_plan_without_a_unit_completes_as_a_unit_of_its_slug(self):
        state = a_state([{**plan("solo"), "Unit": None}], pulls=[pull(1, "solo")])
        facts = {"order": "solo:ready", "issue": "solo", "cleaned": "solo"}
        self.assertEqual(step.completed_units(state, facts), ["solo"])
        # The run of `--unit solo` holds the plan, as the run of the build
        # does, and the plan counts as a unit beside the unit u.
        beside = a_state([{**plan("solo"), "Unit": None}, plan("a")],
                         pulls=[pull(1, "solo"), pull(2, "a")])
        self.assertEqual([step.slug_of(p) for p in step.run_plans(beside, {"unit": "solo"})],
                         ["solo"])
        self.assertTrue(step.spans_units(beside, {}))

    def test_a_pull_request_is_named_by_its_number(self):
        state = a_state([plan("a"), plan("b", "a")], pulls=[pull(1, "a"), pull(2, "b", base="a")])
        self.assertEqual(step.order_of(state, {"issues": "#1"}), [("a", "ready")])

    def test_a_merged_plan_that_nobody_named_is_no_issue_of_the_run(self):
        state = a_state([plan("a"), plan("m")],
                        branches=[branch("a", number=1), branch("m", "merged", 5, None, False)],
                        pulls=[pull(1, "a")])
        self.assertEqual(step.order_of(state, {}), [("a", "ready")])

    def test_an_answer_that_names_no_style_is_refused(self):
        with self.assertRaises(step.StepError):
            step.with_call_facts({}, {"issue": "a", "merge_style": "rebase"}, "land")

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


class IssueFilesTest(unittest.TestCase):
    def test_each_file_of_an_issue_is_taken_and_no_other(self):
        names = ["a-plan.md", "a-read-1.md", "a-read-2.md", "a-audit.md", "a-audit-code.md",
                 "a-audit-tests.md", "a-plan-attack.md", "a-build-attack.md",
                 "a-plan-attack-task.md", "a-read-1-task-3.md",
                 "ab-plan.md", "ab-read-1.md", "a-seed.md", "a.md"]
        # The last four belong to another slug or to no check.
        self.assertEqual(step.issue_files("a", names), sorted(names[:10]))

    def test_the_files_of_an_issue_whose_slug_ends_in_plan_are_its_own(self):
        names = ["retry-plan.md", "retry-plan-plan.md", "retry-plan-audit-code.md",
                 "retry-plan-audit-tests.md"]
        # The other three are the files of the issue `retry-plan`, whose plan
        # is in the folder.
        self.assertEqual(step.issue_files("retry", names), ["retry-plan.md"])


class MainTest(unittest.TestCase):
    # A State that the test built stands for the read of the repository, and
    # the pair `self.fresh` stands for the fresh read: the open pull requests
    # and the local heads, then the reason of a failed read, here None. The
    # run file and the lessons folder lie in folders of the test.
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="kt-merge-")
        self.addCleanup(shutil.rmtree, self.root)
        self.home = os.path.join(self.root, "home")
        os.makedirs(self.home)
        self.lessons = os.path.join(self.root, "lessons")
        self.state = a_state([plan("a"), plan("b", "a")],
                             pulls=[pull(1, "a"), pull(2, "b", base="a")], lessons=self.lessons)
        self.fresh = ((self.state.pulls, {"a": HEAD, "b": HEAD}), None)

    def call(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = step.main(list(argv), cwd=self.root, home=self.home,
                               read=lambda cwd, home: self.state,
                               fresh=lambda cwd, home: self.fresh, today=TODAY)
        return status, out.getvalue(), err.getvalue()

    def test_the_printed_commands_of_one_path_lead_to_its_last_step(self):
        # Issues a and b of the unit u, which `plan` gives each plan, land in
        # order, the unit is handed to the postmortem stage, and the closing
        # lines lead to the handover. Each entry is the words of an outcome,
        # as the step's `## Next` prints them. "no unit is left" ends the
        # step `hand-unit` where no other completed unit waits to be handed.
        path = ["the first pull request lands", "the pull request landed",
                "the builds run", "the plan is deleted",
                "the issue is done, and the next pull request lands",
                "the pull request landed", "the builds run", "the plan is deleted",
                "the issue is done, and the run completed a unit", "no unit is left",
                "the run handed a unit to the postmortem stage"]
        status, out, _ = self.call("open")
        for words in path:
            self.assertEqual(status, 0, out)
            status, out, _ = self.call(*argv_of(next_commands(out)[words]))
        self.assertEqual(status, 0)
        self.assertIn("# %s: %s" % (step.STAGE, step.STEPS["handover"].title), out)
        self.assertIn("open --unit u", out)
        with open(os.path.join(self.lessons, "u" + step.HANDED_SUFFIX)) as f:
            self.assertEqual(f.read(), "Unit: u\nDate: 2026-12-03\nBranch: a\nBranch: b\n")

    def test_a_plan_that_cleanup_kept_completes_no_unit(self):
        self.state = a_state([plan("a")], pulls=[pull(1, "a")], lessons=self.lessons)
        self.call("open")
        _, out, _ = self.call("cleanup", "--issue", "a")
        command = next_commands(out)["the plan stays, with its rows listed to the owner"]
        _, out, _ = self.call(*argv_of(command))
        steps = [argv_of(c)[0] for c in next_commands(out).values()]
        self.assertNotIn("hand-unit", steps)
        self.assertIn("closing", steps)
        # `cleanup` wrote the handed file, and the call of the outcome that
        # keeps the plan removed it, because the unit is not complete.
        self.assertFalse(os.path.exists(os.path.join(self.lessons, "u" + step.HANDED_SUFFIX)))

    def test_the_cleanup_of_the_last_plan_of_a_unit_writes_its_handed_file(self):
        # The file is there before the session deletes the last plan, so a
        # session cleared before `hand-unit` still leaves the unit to the
        # postmortem stage. The cleanup of a, whose unit still holds b, writes
        # none.
        handed = os.path.join(self.lessons, "u" + step.HANDED_SUFFIX)
        self.call("open")
        self.call("cleanup", "--issue", "a")
        self.assertFalse(os.path.exists(handed))
        # `after` records a as cleaned, so that b's plan is the unit's last.
        self.call("after", "--issue", "a")
        self.call("cleanup", "--issue", "b")
        self.assertTrue(os.path.exists(handed))

    def test_a_later_call_reads_what_an_earlier_one_reported(self):
        self.call("open", "--issues", "b")
        self.state = a_state()
        status, _, _ = self.call("land", "--issue", "a")
        self.assertEqual(status, 2)
        status, out, _ = self.call("land", "--issue", "b")
        self.assertEqual(status, 0)

    def test_a_call_for_another_unit_is_refused(self):
        self.call("open")
        status, _, err = self.call("hand-unit", "--unit", "other")
        self.assertEqual(status, 2)
        # The refusal tells the session to run `open`, which starts a run of
        # the unit it names.
        self.assertIn("open", err)

    def test_a_handover_of_a_run_that_handed_no_unit_is_refused(self):
        self.call("open")
        status, out, err = self.call("handover")
        self.assertEqual(status, 2)
        self.assertEqual(out, "")
        # The refusal tells the session to end the run at the closing lines.
        self.assertIn("closing", err)

    def test_a_call_without_open_names_open(self):
        status, out, err = self.call("land", "--issue", "a")
        self.assertEqual(status, 2)
        self.assertIn("open", err)
        self.assertEqual(out, "")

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
        _, out, _ = self.call("land", "--issue", "a")
        self.assertNotIn(frame, out)
        self.state = Stop("no GitHub origin")
        _, out, _ = self.call("open")
        self.assertNotIn(frame, out)

    def test_an_overrule_of_a_parent_lands_its_stack(self):
        # The parent's check failed, so its child stops with it, until the
        # owner overrules the check on the parent's head.
        self.state = a_state([plan("a"), plan("b", "a")],
                             pulls=[pull(1, "a", checks="FAILURE"), pull(2, "b", base="a")],
                             ci="buildkite")
        _, out, _ = self.call("open")
        # With a and b stopped, no pull request lands first.
        self.assertNotIn("the first pull request lands", next_commands(out))
        # An overrule names the full head or a prefix of it.
        status, out, err = self.call("open", "--overrule", "a:checks:" + HEAD)
        self.assertEqual(status, 0, err)
        # The run file holds the State and the facts. The fact `order` gives
        # each slug of the run with what `open` judged it.
        _, facts = step.read_run(step.run_path(step.checkout_top(self.root), self.home))
        self.assertEqual(facts["order"], "a:ready,b:ready")
        # The step and the issue are the words that decide the command.
        self.assertEqual(argv_of(next_commands(out)["the first pull request lands"])[:3],
                         ["land", "--issue", "a"])

    def test_a_land_of_the_last_issue_that_waits_leads_to_the_wait(self):
        self.state = a_state([plan("a")], pulls=[pull(1, "a")], ci="buildkite")
        self.call("open")
        # The fresh read gives the open pull requests and the heads of the
        # local branches by name.
        self.fresh = (([pull(1, "a", checks="PENDING")], {"a": HEAD}), None)
        _, out, _ = self.call("land", "--issue", "a")
        commands = next_commands(out)
        words = "the fresh read stopped this pull request or found it waiting, and "
        self.assertIn(words + "only pull requests that wait are left", commands)
        self.assertNotIn(words + "nothing is left", commands)
        status, out, _ = self.call(*argv_of(commands[words + "only pull requests that wait "
                                                          "are left"]))
        self.assertEqual(status, 0)
        self.assertIn("- a: waits on checks PENDING", out)

    def test_a_land_judges_the_pull_requests_of_the_fresh_read(self):
        # The first `open` writes a run file on the State of `setUp`. The
        # second one replaces it with a State whose rule asks for passed
        # checks, so nothing that the first `open` recorded decides the
        # `land` call. The fresh read of `land` shows a failed check on a's
        # pull request, which is the only one that `land` judges.
        self.call("open")
        self.fresh = (([pull(1, "a", checks="FAILURE")], {"a": HEAD}), None)
        # The read parses each plan's merge rule with the `ci:` value, so a
        # repository with CI asks for passed checks.
        self.state = a_state([plan("a"), plan("b", "a")],
                             pulls=[pull(1, "a"), pull(2, "b", base="a")], ci="buildkite")
        self.call("open")
        _, out, _ = self.call("land", "--issue", "a")
        self.assertIn("stopped: checks FAILURE", out)


if __name__ == "__main__":
    unittest.main()
