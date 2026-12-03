#!/usr/bin/env python3
"""Print one step of the merge stage of katai per call.

    step.py open [--issues WORDS] [--unit SLUG]
    step.py <step> --issue SLUG [--merge-style STYLE] [--kept yes]
    step.py worktree | hand-unit --unit SLUG
    step.py wait | closing | handover

`open` reads the repository, keeps what it read in a run file and prints the
pull requests of the run in landing order, each ready, waiting or stopped
with its reason, or a stop. Every later call names the step that the last
one ended with and the issue or the unit it is for, and prints that step.
`wait`, `closing` and `handover` act on the whole run, the issues that
`open` recorded and the units that the run handed, so they take neither an
issue nor a unit. A step's text is put together from the part files in
`steps/`, and it ends with the command of each way the step can end. A step that the
issue has no use for, such as the release lines of a plan that lands on the
base alone, is left out, and the command names the next step that applies.

A call that cannot be printed, such as a step that no outcome leads to, exits
2 with one line `kt-merge: <reason>` on stderr and leaves the run file as it
was.
"""

import datetime
import hashlib
import json
import os
import re
import shlex
import sys
from collections import namedtuple

from state import (NOTE_PATH, PLAN_SUFFIX, STATE_FOLDER, Stop, from_json, git_out, read_fresh,
                   runner, state_or_stop, to_json)
# `state` puts the scripts folder of kt-standards on the path.
import handover_tools  # noqa: E402

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
SKILL = os.path.dirname(SCRIPTS)
STEPS_FOLDER = os.path.join(SKILL, "steps")
# The ending of the file in the lessons folder that marks a completed unit as
# waiting for its postmortem, `<unit>-handed.md`. The postmortem stage finds
# a unit by it, and a test of that stage pins its copy to this one.
HANDED_SUFFIX = "-handed.md"
# The first line of a handed file, which names its unit. The postmortem stage
# tells a handed file by it, and a test pins its copy to this one.
UNIT_LINE = "Unit: %s"
# The stage has the name of the skill's folder, which is the name the owner
# types.
STAGE = os.path.basename(SKILL)
# The run files of every repository lie in one folder of katai's state folder.
RUNS = STATE_FOLDER + ("runs",)
# Any text between two pairs of braces counts as a placeholder, so that a
# misspelled one is refused and not printed.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# The steps that print without the frame, because their reason is the whole
# output.
FRAMELESS = ("stop",)
# The steps that read GitHub and the local branches again before they print:
# `land` judges its pull request, and `wait` and `closing` show the open pull
# requests. A squash rebases each child and pushes it, so the state of `open`
# is stale once the first pull request landed.
FRESH_STEPS = ("land", "wait", "closing")
# The merge states under which GitHub merges the pull request as it is, with
# no block, no conflict and no rebase. UNSTABLE carries a failed or running
# check that the host does not require, which `checks_answer` judges where
# the rule names `checks passed`. `merge_state_answer` reads every other
# state.
MERGEABLE = ("CLEAN", "HAS_HOOKS", "UNSTABLE")
# What a plan's `Merge style:` line holds.
SQUASH, FAST_FORWARD, MERGE_COMMIT = "squash", "fast-forward", "merge commit"
STYLE_PARTS = {SQUASH: "land-squash", FAST_FORWARD: "land-fast-forward",
               MERGE_COMMIT: "land-merge-commit"}
# Why a pull request may not merge: the condition that failed, which a test
# compares, and the words that the step shows the owner.
Stopped = namedtuple("Stopped", "condition detail")
# Why a pull request cannot merge now but may later without anyone changing
# it, such as checks that still run. A watcher, a command of the skill that
# takes the step, reports when the checks or the reviews of a pull request
# change.
Waiting = namedtuple("Waiting", "condition detail")
# The conditions are distinct tags, and their values have no order.
# NOT_REVIEWED says that the plan's `Status:` is not `reviewed`, so the owner
# has not approved the build review of its pull request.
(NO_PLAN, HEAD_DIFFERS, CHECKS, REVIEW, MERGE_STATE, STEP_CHECK, BASE,
 PARENT_STOPPED, CHANGES, APPROVAL, REVIEWER, THREADS, RULE_ERROR, BLOCKED,
 PARENT_WAITS, NO_CHECKS, NOT_REVIEWED) = range(17)
# The plan's `Status:` once the owner approved the build review of its pull
# request, which the build stage writes.
REVIEWED_STATUS = "reviewed"
# The check states of GitHub's rollup that a watcher can still see pass.
# `none` is the word that `pull_request` of state.py gives a head where
# GitHub names no rollup, because no check has reported on it yet.
NOT_FINAL = ("PENDING", "EXPECTED", "none")
# The owner's overrule of one condition of one issue, on the head that the
# owner saw: the full commit or a prefix of it.
Overrule = namedtuple("Overrule", "slug condition head")
# The conditions that the owner may overrule in words, by the word that the
# option `--overrule` names each. The list is ADR-0023's: a missing review
# that the host requires waits for the review, and every other condition
# stops.
OVERRULABLE = {"checks": CHECKS, "threads": THREADS}
# The shortest prefix of a commit that an overrule may name, as git shortens
# a commit by default.
SHORT_HEAD = re.compile(r"[0-9a-f]{7,40}")
# A pick is the function of an outcome that decides whether the outcome
# applies. These values tell the picks of the end of a run, `none_ready` and
# `nothing_left`, whether they apply where a pull request waits or where
# none waits. They are words and not True and False, so that a call such as
# `none_ready(SOME_WAIT)` reads as the case it picks.
SOME_WAIT, NONE_WAIT = "some wait", "none waits"
# The skills that a plan's `Steps:` line names for the merge, for the
# tracker, for pull requests and for CI. The line reads, for example,
# `tracker none, pull requests kt-github, CI none, merge kt-github`.
MERGE_STEP = re.compile(r"\bmerge\s+([^,\s]+)")
TRACKER_STEP = re.compile(r"\btracker\s+([^,\s]+)")
PULLS_STEP = re.compile(r"\bpull requests\s+([^,\s]+)")
CI_STEP = re.compile(r"\bCI\s+([^,\s]+)")
# A GitHub issue on a plan's `Item:` line: `#<n>` or a bare number.
GITHUB_ITEM = re.compile(r"#?([0-9]+)")
# The stems of the files of the plans folder that belong to an issue: its plan
# and the answers of its checks.
ISSUE_FILE_STEMS = ("plan", "plan-attack", "plan-audit-code", "plan-audit-tests",
                    "build-attack", "read-1", "read-2", "audit", "audit-code", "audit-tests")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of an outcome. A value of None stands for one
# that the run fills in, and an optional option may be left out.
Option = namedtuple("Option", "name value optional")
# One way a step can end: the words the model matches, the step it leads to,
# the options its command takes, and the function that gives the values of
# those options, or None where the outcome does not apply.
Outcome = namedtuple("Outcome", "words step options pick")
# One step: its title, the function that gives the parts of its text in
# order, the function that gives the value of each placeholder in them, its
# outcomes, and the function that says whether the step is part of the run
# for the issue, or None for a step that always is.
Step = namedtuple("Step", "title parts placeholders outcomes applies")


def fill(text, placeholders):
    """Replace each `{{name}}` in text by its value.

    Raises StepError that names the placeholder when placeholders has no such
    name.
    """
    def value(m):
        if m.group(1) not in placeholders:
            raise StepError("no value for {{%s}}" % m.group(1))
        return placeholders[m.group(1)]

    return PLACEHOLDER.sub(value, text)


def labelled(state, label):
    """Return the first value of a label, or "unknown" where the read gave none."""
    return (state.by_label.get(label) or ["unknown"])[0]


def bullets(lines):
    """Return lines as a list of bullets, or "none" where there is no line."""
    return "\n".join("- " + line for line in lines) if lines else "none"


def slug_of(plan):
    return plan["file"][: -len(PLAN_SUFFIX)]


def listed(facts, key):
    """Return the slugs or units that a fact holds as a comma list."""
    return [w for w in facts.get(key, "").split(",") if w]


# ---------------------------------------------------------------------------
# The plans and the pull requests of the run
# ---------------------------------------------------------------------------

def item_of(plan):
    """Return the plan's item without the word `existing`, which marks an
    item the unit did not make, or None."""
    item = (plan.get("Item") or "none").replace(" existing", "")
    return None if item == "none" else item


def unit_of_plan(plan):
    """Return the plan's `Unit:`, or its slug where it has none."""
    # The build names a unit's worktree and its run by the same rule. A plan
    # without the line is then a unit of its own, which `completed_units`
    # completes once that plan is deleted.
    return plan.get("Unit") or slug_of(plan)


def named_by(plan, words, state):
    """Return whether one of the owner's words names the plan: its item, its
    branch, its slug, its unit or the number of its pull request."""
    pull = pull_of(plan, state)
    branch = branch_of(plan, state)
    number = pull["number"] if pull else branch["number"] if branch else None
    names = {item_of(plan), plan.get("Branch"), slug_of(plan), unit_of_plan(plan),
             str(number) if number else None} - {None}
    return any(w.lstrip("#") in {n.lstrip("#") for n in names} for w in words)


def pull_of(plan, state):
    """Return the open pull request whose head is the plan's branch, or None."""
    return next((p for p in state.pulls or [] if p["head"] == plan.get("Branch")), None)


def branch_of(plan, state):
    """Return the branch entry of the plan's branch, or None."""
    return next((b for b in state.branches or [] if b["name"] == plan.get("Branch")), None)


def merged_outside(plan, state):
    """Return whether the plan's pull request merged while the plan is still
    there."""
    branch = branch_of(plan, state)
    return bool(branch and branch["state"] == "merged")


def run_plans(state, facts):
    """Return the plans of the run: those the owner's words name, or every
    plan with an open pull request, and of these the ones of the named unit.
    A plan whose pull request merged outside the stages is of the run only
    where the owner's words name it, because what is left of it closes its
    item and deletes its plan."""
    words = [w for w in re.split(r"[\s,]+", facts.get("issues", "")) if w]
    plans = [p for p in state.plans
             if (named_by(p, words, state) if words and "all" not in words
                 else pull_of(p, state))]
    unit = facts.get("unit")
    return [p for p in plans if not unit or unit_of_plan(p) == unit]


def landing_order(plans):
    """Return the plans so that each comes after the plan whose branch its
    `Base:` names, a base outside the run counting as landed."""
    by_branch = {p.get("Branch"): p for p in plans}
    ordered = []
    while len(ordered) < len(plans):
        ready = [p for p in plans if p not in ordered and p.get("Base") != p.get("Branch")
                 and (p.get("Base") not in by_branch or by_branch[p.get("Base")] in ordered)]
        if not ready:
            # A ring of bases has no place, and a plan whose base is its own
            # branch is a ring of one. Their plans stop at the base condition,
            # so they are put last as they are.
            return ordered + [p for p in plans if p not in ordered]
        ordered += ready
    return ordered


def answer_kind(answer):
    """Return the word of an answer of `judged`: ready, outside, waiting or
    stopped."""
    if answer is None:
        return "ready"
    if answer == "outside":
        return "outside"
    return "waiting" if isinstance(answer, Waiting) else "stopped"


def checks_answer(pull, rule, has_ci):
    """Return None where the head's checks meet the rule, Waiting where
    they are not final, or the Stopped of a failed check or of a head that
    no CI will check. rule is the list of the words of the plan's merge
    rule, and has_ci says whether the repository has CI."""
    # Checks count here only under `checks passed`. The checks that the host
    # itself requires show in the merge state, which `merge_state_answer`
    # reads.
    if "checks passed" not in rule or pull["checks"] == "SUCCESS":
        return None
    # A head without any check stops where the repository has no CI. It has
    # no failed check, so the owner cannot overrule it as one, and the
    # plan's rule needs another line.
    if pull["checks"] == "none" and not has_ci:
        return Stopped(NO_CHECKS, "no check on the head, and the repository has no CI to "
                       "run one")
    # With CI, a head without any check waits, and the step `wait` tells the
    # owner where its watcher sees no check appear, as `wait.md` says.
    if pull["checks"] in NOT_FINAL:
        return Waiting(CHECKS, "checks %s on the head" % pull["checks"])
    return Stopped(CHECKS, "checks %s on the head" % pull["checks"])


def approves(login, pull):
    """Return whether login approved the pull request's head."""
    # GitHub compares logins without regard to case.
    return login.lstrip("@").lower() in {a.lower() for a in pull["approvers"]}


def review_answer(pull, plan, rule):
    """Return None where the reviews meet the rule, Waiting where a review
    is still missing, or the Stopped of a change request."""
    # The reviews are tested as a chain of cases, and the first that applies
    # returns. A change request comes first.
    #
    # No approval by another reviewer lifts a change request. The review
    # decision reads `none` where the host requires no review, so a change
    # request is read from the reviews too.
    if pull["change_requesters"] or pull["review"] == "CHANGES_REQUESTED":
        return Stopped(CHANGES, "changes requested by %s" % (
            ", ".join(pull["change_requesters"]) or "a reviewer"))
    # The host requires a review that nobody gave yet.
    if pull["review"] == "REVIEW_REQUIRED":
        return Waiting(REVIEW, "a review that the host requires")
    # The rule asks for an approval where the host requires none, and only an
    # approval of the head counts. rule is a list of words, so this tests the
    # word `approved` alone and not `approved by reviewer`.
    if "approved" in rule and not pull["approvers"]:
        return Waiting(APPROVAL, "an approval of the head")
    # `with_rule` of state.py, which parses the plan's line, refused this word
    # on a plan without a `Reviewer:` line. The line names one login, as the
    # plan stage's `write.md` gives it.
    if "approved by reviewer" in rule and not approves(plan["Reviewer"], pull):
        return Waiting(REVIEWER, "an approval of the head by %s" % plan["Reviewer"])
    return None


def merge_state_answer(pull, style, has_ci):
    """Return None where the host takes the merge, Waiting where its block
    is a check that is not final or a review that is missing, or the Stopped
    of its merge state. has_ci says whether the repository has CI."""
    # GitHub's merge state names no cause, so a block is read against the
    # checks and the review decision of the same read. The states are tested
    # as a chain of cases, and the first that applies returns. Under BLOCKED a
    # failed check comes first.
    if pull["merge"] in MERGEABLE:
        return None
    if pull["merge"] == "BLOCKED":
        # The merge state does not say whether the failed check is one that
        # the host requires, so the failed check stops the pull request even
        # where a missing review is what blocks it. A stop wins over a wait,
        # and the owner may overrule the check.
        if pull["checks"] not in NOT_FINAL + ("SUCCESS",):
            return Stopped(CHECKS, "checks %s on the head, and the host blocks the merge"
                           % pull["checks"])
        # A check that the host requires may still pass: one that runs, or,
        # in a repository with CI, one that has not started yet.
        if pull["checks"] in NOT_FINAL and (has_ci or pull["checks"] != "none"):
            return Waiting(CHECKS, "checks %s on the head, and the host blocks the merge"
                           % pull["checks"])
        if pull["review"] == "REVIEW_REQUIRED":
            return Waiting(REVIEW, "a review that the host requires")
        # Another protection of the base blocks, which GitHub's merge state
        # does not name.
        return Stopped(BLOCKED, "merge state BLOCKED, with no check or review behind it")
    # BEHIND passes under a fast-forward, which rebases, and where no style is
    # known yet, because the step that lands it asks the style first and
    # judges again.
    if pull["merge"] == "BEHIND" and style in (FAST_FORWARD, None):
        return None
    # Every other state stops, UNKNOWN too: no watcher reports a change of the
    # merge state, so a wait for it would not end.
    return Stopped(MERGE_STATE, "merge state %s" % pull["merge"])


def overruled(answer, pull, overrules):
    """Return whether one of the owner's overrules passes the Stopped answer
    on the pull request's head."""
    return isinstance(answer, Stopped) and any(
        o.condition == answer.condition and pull["full_sha"].startswith(o.head) for o in overrules)


def ready_or_reason(plan, state, landing, style=None, overrules=()):
    """Return None where the plan's pull request may merge, Waiting where it
    waits on a condition that time can meet, or the Stopped that says which
    condition failed.

    landing holds the branches of the pull requests that land before this one
    in the run, style the merge style the owner answered in this run where
    the plan names none, and overrules the owner's Overrules of this issue.
    """
    # Every condition of the plan's merge rule must hold, and the owner must
    # have approved the build review of the pull request.
    #
    # 1. We test the plan, its status, the rule and the head, each of which
    #    stops the pull request before any other condition is read, for the
    #    reason that the note at its test gives.
    # 2. We read what the other conditions need: the rule, the style, the
    #    CI, the threads and the line of the step check.
    # 3. We judge every other condition.
    # 4. We pick the first Stopped that the owner did not overrule on the
    #    pull request's head, else the first Waiting, so that a pull request
    #    never waits while another condition already stops it. An overrule
    #    binds the head, so a push after the owner's words asks again.

    # 1. test the plan, status, rule and head
    # A pull request without a plan is not this stage's, and nothing else is
    # read for it.
    pull = pull_of(plan, state) if plan else None
    if not plan or not pull:
        return Stopped(NO_PLAN, "no open pull request of a plan")
    # The status is the owner's yes on the code, which no rule and no
    # overrule stands in for, so it is tested before the rule is read.
    if plan.get("Status") != REVIEWED_STATUS:
        return Stopped(NOT_REVIEWED, "its plan reads `Status: %s`, and the owner approves its "
                       "build review in the build stage" % plan.get("Status"))
    # A rule that cannot be judged stops before any condition is read.
    if "rule error" in plan:
        return Stopped(RULE_ERROR, plan["rule error"])
    # The head is compared before the checks are read, because the checks of
    # another commit say nothing about the code that would land.
    branch = branch_of(plan, state)
    if not branch or not branch.get("head") or branch["head"] != pull["full_sha"]:
        return Stopped(HEAD_DIFFERS, "the head on GitHub, %s, is not the local branch's head"
                       % pull["sha"])
    # 2. read the inputs of the rule
    rule = plan["rule"]
    style = valid_style(plan.get("Merge style")) or style
    # The `ci:` line reads `none` where the repository has no CI. A line that
    # could not be read counts as CI, as `with_rule` of state.py counts it.
    has_ci = labelled(state, "ci") != "none"
    # `pull["threads"]` counts only other people's unresolved threads, as
    # `open_threads` of state.py reads them, and they stop the pull request
    # only under `threads resolved`.
    threads = pull["threads"] if "threads resolved" in rule else 0
    # The read ran the step check of the standards, `check_steps.py`, over
    # the change's comments, and kept its last line, such as
    # `check_steps: 0 findings in 3 files at abc1234`.
    check = (state.step_checks or {}).get(str(pull["number"]), "no line of the step check")

    # 3. judge every condition
    answers = (
        checks_answer(pull, rule, has_ci),
        review_answer(pull, plan, rule),
        merge_state_answer(pull, style, has_ci),
        Stopped(THREADS, "%d unresolved threads of other people" % threads) if threads else None,
        None if check.startswith("check_steps: 0 findings") else Stopped(STEP_CHECK, check),
        None if pull["base"] == labelled(state, "base") or pull["base"] in landing
        else Stopped(BASE, "its base %s is neither the base nor a branch that lands before it"
                     % pull["base"]),
    )
    # 4. pick the answer
    failed = [a for a in answers if a and not overruled(a, pull, overrules)]
    return next((a for a in failed if isinstance(a, Stopped)), None) or next(iter(failed), None)


def parse_overrule(text):
    """Return the Overrule that one value of the option `--overrule`,
    `<slug>:<condition>:<head>`, names.

    Raises StepError where the value has another form or its condition is
    not one of OVERRULABLE.
    """
    slug, _, rest = text.strip().partition(":")
    word, _, head = rest.partition(":")
    if not slug or not SHORT_HEAD.fullmatch(head.lower()):
        raise StepError("--overrule takes <slug>:<condition>:<head>, with the head's commit, "
                        "and no %s" % text)
    if word not in OVERRULABLE:
        raise StepError("the owner may overrule only %s, and no %s" % (
            " and ".join(OVERRULABLE), word))
    return Overrule(slug, OVERRULABLE[word], head.lower())


def with_overrules(facts):
    """Return the facts with the list `overrules`, which holds one Overrule
    for each value of the option `--overrule`. The facts keep those values
    as text, joined by commas, under `overrule`.

    Raises StepError where a value is not an overrule that the stage takes.
    """
    return {**facts, "overrules": [parse_overrule(t) for t in listed(facts, "overrule")]}


def overrules_of(facts, slug):
    """Return the owner's Overrules of the issue slug, from the facts that
    `with_overrules` parsed."""
    return [o for o in facts.get("overrules", []) if o.slug == slug]


def waits_with_parent(parent):
    """Return the Waiting of a plan stacked on the branch parent, whose pull
    request waits."""
    return Waiting(PARENT_WAITS, "it stacks on %s, which waits" % parent)


def judged(state, facts):
    """Return each plan of the run in landing order with None where it may
    merge, "outside" where it merged outside the stages, Waiting where it
    waits, or the Stopped that stops it. A stop reaches every plan stacked on
    a stopped one, and a wait every plan stacked on a waiting one."""
    ordered = landing_order(run_plans(state, facts))
    # `landing` starts empty, because the base condition of `ready_or_reason`
    # accepts the base branch itself.
    answers, landing, stopped, waiting = [], [], set(), set()
    for plan in ordered:
        if merged_outside(plan, state):
            answers.append((plan, "outside"))
            continue
        # Landing order puts each parent before its children, so one pass
        # reaches a whole stack. A plan stacked on one that merged outside the
        # stages is judged on its own, and its pull request's base then
        # decides its base condition.
        if plan.get("Base") in stopped:
            answer = Stopped(PARENT_STOPPED, "it stacks on %s, which stopped" % plan.get("Base"))
        elif plan.get("Base") in waiting:
            answer = waits_with_parent(plan.get("Base"))
        else:
            # Each issue is judged with the overrules that `open` received for
            # it. `open` runs before the owner answers any merge style, so a
            # plan without one is judged with no style.
            answer = ready_or_reason(plan, state, landing,
                                     overrules=overrules_of(facts, slug_of(plan)))
        kind = answer_kind(answer)
        if kind == "ready":
            landing.append(plan.get("Branch"))
        else:
            (waiting if kind == "waiting" else stopped).add(plan.get("Branch"))
        answers.append((plan, answer))
    return answers


def plan_of_issue(state, facts):
    return next((p for p in state.plans if slug_of(p) == facts.get("issue")), None)


# ---------------------------------------------------------------------------
# Where the run goes on
# ---------------------------------------------------------------------------

def order_of(state, facts):
    """Return the slugs of the run in landing order with what each is: ready,
    outside, waiting or stopped. `open` records them in the fact `order`,
    and a later step reads them there, because its State is the fresh read,
    on which a landed pull request is no longer open."""
    if "order" in facts:
        return [tuple(e.split(":", 1)) for e in facts["order"].split(",") if e]
    return [(slug_of(p), answer_kind(a)) for p, a in judged(state, facts)]


def waiting_issues(state, facts):
    """Return the slugs of the run that wait: those that `open` recorded as
    waiting, then those that `land` found waiting."""
    found = [s for s, kind in order_of(state, facts) if kind == "waiting"]
    return found + [s for s in listed(facts, "waiting") if s not in found]


def next_issue(state, facts):
    """Return (the step, the slug) of the next issue after the current one
    that lands or merged outside, or None."""
    entries = order_of(state, facts)
    slugs = [s for s, _ in entries]
    at = slugs.index(facts["issue"]) + 1 if facts.get("issue") in slugs else 0
    for slug, kind in entries[at:]:
        # `next_step` skips `merge-style` to `land` where the style is known.
        if kind == "ready":
            return "merge-style", slug
        if kind == "outside":
            return "outside", slug
    return None


def completed_units(state, facts):
    """Return the units of which this run deleted the last plan, in the order
    they completed, and which this run has not handed to the postmortem
    stage yet."""
    # The State keeps every plan that `open` read, also one that `cleanup`
    # deleted later, so the run records the issues whose plans are gone in
    # the fact `cleaned`. The call that follows `cleanup`, `milestone` or
    # `after`, adds its issue there in `with_call_facts`, unless it carries
    # `--kept`.
    cleaned = listed(facts, "cleaned")
    # The step `hand-unit` records its unit in the fact `handed`, so that a
    # unit is handed once.
    done = listed(facts, "handed")
    units = []
    for slug in cleaned:
        # `checked_call` admits only an issue of the run's plans, so every
        # cleaned slug has its plan here.
        unit = next(unit_of_plan(p) for p in state.plans if slug_of(p) == slug)
        rest = [p for p in state.plans if unit_of_plan(p) == unit and slug_of(p) not in cleaned]
        if not rest and unit not in units + done:
            units.append(unit)
    return units


def to_next(step):
    """Return a pick that names the next issue where its step is step."""
    def pick(state, facts):
        found = next_issue(state, facts)
        return {"issue": found[1]} if found and found[0] == step else None
    return pick


def to_unit(state, facts):
    """Return the first completed unit to hand to the postmortem stage, where
    no issue is left."""
    if next_issue(state, facts):
        return None
    units = completed_units(state, facts)
    return {"unit": units[0]} if units else None


def nothing_left(waits):
    """Return a pick for the end of an issue or of a completed unit. A pick
    is the function of an outcome that decides whether the outcome prints in
    the step's Next: it returns the values of the outcome's options, or
    None to leave the outcome out.

    The pick returns {} only where no issue is left to land and no completed
    unit is left to hand over. With waits SOME_WAIT, it also needs a pull
    request of the run that waits, and with waits NONE_WAIT, it needs that
    none waits. In every other run it returns None.
    """
    def pick(state, facts):
        if next_issue(state, facts) or completed_units(state, facts):
            return None
        return {} if bool(waiting_issues(state, facts)) == (waits == SOME_WAIT) else None
    return pick


def same_call(state, facts):
    """Return the issue and the unit of the call, for an outcome that stays
    with them."""
    return {"issue": facts.get("issue"), "unit": facts.get("unit")}


def first_issue(state, facts):
    """Return (kind, slug) of the first plan of the run that lands or that
    merged outside, or None where no plan does."""
    entries = order_of(state, facts)
    return next(((k, s) for s, k in entries if k in ("ready", "outside")), None)


def when_first(kind):
    def pick(state, facts):
        found = first_issue(state, facts)
        return {"issue": found[1]} if found and found[0] == kind else None
    return pick


def none_ready(waits):
    """Return a pick for the step `pulls`: {} where no pull request of the
    run lands or merged outside, and a pull request waits under SOME_WAIT
    and none under NONE_WAIT, else None."""
    def pick(state, facts):
        if first_issue(state, facts):
            return None
        return {} if bool(waiting_issues(state, facts)) == (waits == SOME_WAIT) else None
    return pick


# ---------------------------------------------------------------------------
# The parts and the values of the steps
# ---------------------------------------------------------------------------

def fixed_parts(*names):
    """Return a parts function that gives the same parts in every situation."""
    return lambda state, facts: list(names)


def merge_style_key(issue):
    """Return the fact that holds the owner's merge style for the issue."""
    return "merge_style_" + issue


def valid_style(text):
    """Return the merge style that text names, in any case, or None."""
    style = (text or "").strip().lower()
    return style if style in STYLE_PARTS else None


def merge_style_of(state, facts):
    """Return the merge style of the issue: its plan's line where it names
    one of the three, else the owner's answer in this run, or None."""
    plan = plan_of_issue(state, facts) or {}
    return (valid_style(plan.get("Merge style"))
            or valid_style(facts.get(merge_style_key(facts.get("issue") or ""))))


def lacks_merge_style(state, facts):
    """Return whether neither the issue's plan nor the owner's answer in
    this run names one of the three merge styles."""
    return not merge_style_of(state, facts)


def passes_blocked(state, facts):
    """Return whether the issue is ready only because the owner overruled a
    failed check for which the host blocks the merge. The host then merges
    the pull request only with its admin override."""
    pull = pull_of(plan_of_issue(state, facts) or {}, state)
    if not pull or issue_answer(state, facts) is not None:
        return False
    # A ready pull request whose merge state still answers a stop is ready
    # because the owner overruled the failed check behind the block. A block
    # with nothing behind it, or with a check that still runs, never makes
    # it ready.
    blocked = merge_state_answer(pull, merge_style_of(state, facts),
                                 labelled(state, "ci") != "none")
    return overruled(blocked, pull, overrules_of(facts, facts.get("issue") or ""))


def land_parts(state, facts):
    """Return the part of the issue's merge style, the part of the admin
    override where the overrule passes a `BLOCKED` merge state, and the
    rules of handing the merge to a skill."""
    style = merge_style_of(state, facts)
    # Under a fast-forward the part of the admin override still prints: it
    # tells the session to land nothing, because a push takes no admin
    # override.
    overrule = ["land-overrule"] if passes_blocked(state, facts) else []
    return [STYLE_PARTS.get(style, "land-unknown")] + overrule + ["handing"]


def release_lines(plan, state):
    """Return the lines of the plan's `Lands on:` after the base."""
    lines = [w.strip() for w in (plan.get("Lands on") or "").split(",") if w.strip()]
    return [w for w in lines if w != labelled(state, "base")]


def has_release_lines(state, facts):
    return bool(release_lines(plan_of_issue(state, facts) or {}, state))


def skill_of(step_pattern, plan):
    """Return the skill that the plan's `Steps:` line names for the step
    that step_pattern finds, such as TRACKER_STEP, or None where it names
    none."""
    m = step_pattern.search(plan.get("Steps") or "")
    return m.group(1) if m and m.group(1) != "none" else None


def has_item(state, facts):
    return bool(item_of(plan_of_issue(state, facts) or {}))


def item_parts(state, facts):
    """Return who closes the item: the skill the plan names for the tracker,
    `gh` for a GitHub issue, or nobody for an item of another tracker without
    a skill, which is reported and left."""
    plan = plan_of_issue(state, facts) or {}
    # The plan's `Steps:` line is asked before the form of the item, because
    # a skill closes an item by its own rule.
    if skill_of(TRACKER_STEP, plan):
        return ["item-skill"]
    return ["item-github" if GITHUB_ITEM.fullmatch(item_of(plan) or "") else "item-other"]


def has_milestones(state, facts):
    # An unknown count counts as milestones, so that the step reads the
    # milestone of the issue itself.
    return not labelled(state, "milestones").startswith("0 ")


def issue_pattern(slug):
    """Return the pattern of the names of an issue's files: the slug, one of
    the stems of a check file, and an optional `-task` with a part's
    number."""
    return re.compile(r"%s-(%s)(-task(-[0-9]+)?)?\.md" % (
        re.escape(slug), "|".join(re.escape(s) for s in ISSUE_FILE_STEMS)))


def issue_files(slug, names):
    """Return the files of the plans folder that belong to the issue: its
    plan, its check files and their task files."""
    # `<slug>-*` also takes the files of an issue whose slug opens with this
    # one, so a name that the pattern of such an issue, whose plan is in the
    # folder, also takes is that issue's.
    others = [n[: -len(PLAN_SUFFIX)] for n in names
              if n.endswith(PLAN_SUFFIX) and n.startswith(slug + "-") and n != slug + PLAN_SUFFIX]
    return sorted(n for n in names if issue_pattern(slug).fullmatch(n)
                  and not any(issue_pattern(o).fullmatch(n) for o in others))


def stop_reason(state, facts):
    """Return why the merge cannot run on this state, or None."""
    if isinstance(state, Stop):
        return state.reason
    # Tracked changes stop the merge, because it checks out and rebases
    # branches, where the build leaves them to the owner.
    if labelled(state, "tracked changes") != "0":
        return ("%s tracked changes in this checkout; the merge checks out and rebases "
                "branches" % labelled(state, "tracked changes"))
    sync = labelled(state, "base vs origin")
    if "fetch failed" in sync:
        return "the fetch failed: %s" % sync
    # In the main checkout, a local base ahead of origin would publish
    # commits nobody reviewed by a fast-forward.
    if "(main)" in labelled(state, "checkout") and not sync.startswith("0 "):
        return "the local base is %s commits ahead of origin; the owner decides" % \
            sync.split(" ")[0]
    if state.by_label.get("plan"):
        return "the plans folder could not be read: plan: %s" % state.by_label["plan"][0]
    if not run_plans(state, facts):
        return "no plan of the plans folder has a pull request to merge"
    return None


def stop_values(state, facts):
    return {"reason": stop_reason(state, facts)}


def frame_values(state, facts):
    return {"checkout": labelled(state, "checkout"), "github": labelled(state, "github"),
            "owner": labelled(state, "owner")}


def overrule_word(condition):
    """Return the word by which the option `--overrule` names a condition,
    or None where the owner may not overrule it."""
    return next((w for w, c in OVERRULABLE.items() if c == condition), None)


def pull_line(plan, answer, state):
    """Return the line of one pull request of the run: ready, merged outside,
    waiting with what it waits on, or stopped with its reason and the value
    by which the owner may overrule the stop, and other people's open
    threads."""
    pull = pull_of(plan, state)
    head = "branch %s (#%s)" % (plan.get("Branch"), pull["number"] if pull else "-")
    # The line names other people's open threads in every run, so that the
    # owner sees them, and they stop the pull request only under
    # `threads resolved`.
    threads = (", %s open threads of other people" % pull["threads"]) \
        if pull and pull["threads"] else ""
    kind = answer_kind(answer)
    if kind == "outside":
        return "%s: merged outside the stages" % slug_of(plan)
    if kind == "waiting":
        return "%s: %s, waits on %s%s" % (slug_of(plan), head, answer.detail, threads)
    word = overrule_word(answer.condition) if kind == "stopped" else None
    if word:
        return "%s: %s, stopped: %s, which the owner may overrule as `%s:%s:%s`%s" % (
            slug_of(plan), head, answer.detail, slug_of(plan), word, pull["sha"], threads)
    if kind == "stopped":
        return "%s: %s, stopped: %s%s" % (slug_of(plan), head, answer.detail, threads)
    return "%s: %s, ready%s" % (slug_of(plan), head, threads)


def pulls_values(state, facts):
    """Return a line per pull request of the run, and a line per plan whose
    pull request merged outside the stages and that the run leaves alone."""
    lines = [pull_line(p, a, state) for p, a in judged(state, facts)]
    run = run_plans(state, facts)
    lines += ["%s: merged outside the stages; name it to run what is left of it" % slug_of(p)
              for p in state.plans if merged_outside(p, state) and p not in run]
    return {"pulls": bullets(lines), "overrules": facts.get("overrule") or "none"}


def main_checkout(state):
    # The line reads `<top> (main)` or `<top> (linked, main <main>)`.
    value = labelled(state, "checkout")
    linked = value.partition(" (linked, main ")[2]
    return linked[:-1] if linked else value.rpartition(" (main)")[0]


def issue_answer(state, facts):
    """Return the answer of `ready_or_reason` for the issue of the call, with
    the branches of the issues that landed in this run as landing before
    it."""
    plan = plan_of_issue(state, facts) or {}
    # An issue stacked on one that waits waits with it, also where `open`
    # recorded it as ready and only `land` found its parent waiting. A
    # parent that `land` found stopped is recorded nowhere, and its child
    # stops at the base condition, because its base never landed.
    waiting = {p.get("Branch") for p in state.plans
               if slug_of(p) in waiting_issues(state, facts)}
    if plan.get("Base") in waiting:
        return waits_with_parent(plan["Base"])
    landed = set(listed(facts, "landed"))
    branches = [p.get("Branch") for p in state.plans if slug_of(p) in landed]
    return ready_or_reason(plan, state, branches, merge_style_of(state, facts),
                           overrules_of(facts, facts.get("issue") or ""))


def entry_check(answer):
    """Return the entry check of an issue as its steps show it: ready, what
    it waits on, or why it stopped."""
    kind = answer_kind(answer)
    if kind == "ready":
        return "ready"
    if kind == "waiting":
        return "waits on " + answer.detail
    return "stopped: " + answer.detail


def issue_values(state, facts):
    """Return the values that the steps of an issue name."""
    plan = plan_of_issue(state, facts) or {}
    slug = facts.get("issue") or "<issue>"
    pull = pull_of(plan, state)
    folder = labelled(state, "plans")
    merge = MERGE_STEP.search(plan.get("Steps") or "")
    answer = issue_answer(state, facts)
    # A plans folder that cannot be listed holds no file to delete, and the
    # step `cleanup` then lists none, which leaves the plan where it is.
    try:
        names = os.listdir(folder)
    except OSError:
        names = []
    return {
        "issue": slug,
        "plan": os.path.join(folder, slug + PLAN_SUFFIX),
        "plans_folder": folder,
        "branch": plan.get("Branch") or "<branch>",
        "base": labelled(state, "base"),
        "checkout": labelled(state, "checkout"),
        "pull": ("#%s, head %s, checks %s, merge %s, review %s, title \"%s\"" % (
            pull["number"], pull["sha"], pull["checks"], pull["merge"], pull["review"],
            plan.get("PR title") or "")) if pull else "none open",
        "ready": entry_check(answer),
        "head": pull["sha"] if pull else "none",
        "merge_style": merge_style_of(state, facts) or "unknown",
        "merge_skill": merge.group(1) if merge else "kt-github",
        "tracker_skill": skill_of(TRACKER_STEP, plan) or "none",
        "item": item_of(plan) or "none",
        "existing": "yes" if "existing" in (plan.get("Item") or "") else "no",
        "release_lines": ", ".join(release_lines(plan, state)) or "none",
        "commit_checks": plan.get("Commit checks") or "none",
        "files": " ".join(os.path.join(folder, n) for n in issue_files(slug, names)) or "none",
        "note_path": os.path.join(main_checkout(state), NOTE_PATH),
        # The value of the note's line ends in `(excluded yes|no|unknown)`.
        "note_excluded": labelled(state, "local note").rpartition("(excluded ")[2].rstrip(")"),
        "github": labelled(state, "github"),
    }


# The build names a unit's worktree `unit-<slug>` in katai's folder of
# worktrees, and the merge finds it by the same name.
WORKTREE_PREFIX = "unit-"


def unit_worktree(state, facts):
    """Return `<worktrees>/unit-<slug>` of the unit, or None where git lists
    no worktree there."""
    # `next_step` asks every row after a step of an issue whether it applies,
    # also this one, and the facts of an issue hold no unit.
    path = os.path.join(labelled(state, "worktrees"), WORKTREE_PREFIX + (facts.get("unit") or ""))
    listed_paths = {os.path.realpath(w) for w in state.worktrees or []}
    return path if os.path.realpath(path) in listed_paths else None


def unit_branches(state, unit):
    """Return the branches of the unit's plans, in the order of the plans.
    A plan file without a `Branch:` line names no branch, and adds none."""
    # The State holds the plans as `open` read them, also those that a later
    # `cleanup` deleted.
    return [p.get("Branch") for p in state.plans if unit_of_plan(p) == unit and p.get("Branch")]


def handed_file(state, unit):
    """Return the path of the file that marks the unit for its postmortem."""
    return os.path.join(labelled(state, "lessons"), unit + HANDED_SUFFIX)


def handed_text(unit, branches, today):
    """Return the text of the handed file of unit: its `Unit:` line, the
    date and one line per branch."""
    return "".join([UNIT_LINE % unit + "\n", "Date: %s\n" % today.isoformat()]
                   + ["Branch: %s\n" % b for b in branches])


def unit_values(state, facts):
    """Return the values that the steps of a completed unit name: the unit,
    its worktree, its branches and the file that marks it for its
    postmortem."""
    unit = facts["unit"]
    return {
        "unit": unit,
        # The step `worktree` prints only where git lists the worktree, and
        # `hand-unit` names none, so `<worktree>` never prints.
        "worktree": unit_worktree(state, facts) or "<worktree>",
        "branches": " ".join(unit_branches(state, unit)) or "none",
        "handed_file": handed_file(state, unit),
    }


def handed_any(state, facts):
    """Return {} where this run handed a unit to the postmortem stage, else
    None. The outcome that uses it carries no option, so {} holds no value
    and makes the outcome print, and None leaves it out."""
    return {} if listed(facts, "handed") else None


def postmortem_script(script):
    """Return the path of the postmortem stage's step script, in the folder
    `kt-postmortem` beside the merge's skill folder. script is the path that
    this script ran by.

    The path keeps the prefix that script was run by, `..` included. Where
    no handover replaces a session, the seed opens the plan stage, the plan
    stage the build and the build the merge in that one session, each by a
    path through the folder of the stage before it. The `SKILL.md` of each of
    those skills, and of the merge, names the postmortem's path in the form
    that such a session builds, in its `allowed-tools` line. The agent then
    approves the postmortem's commands in the same session as the merge's.
    """
    return os.path.join(os.path.dirname(os.path.dirname(script)), "..", "kt-postmortem",
                        "scripts", "step.py")


def handover_parts(state, facts):
    """Return the parts of the step `handover`: the part that hands the
    session over, where the install recorded a handover tool, and in every
    case the part that goes on in this session. A tool can be recorded and
    still be missing from the session, as where the owner turned its plugin
    off, and the session then takes the second part."""
    return ["handover"] + (["handover-tool"] if state.handover_tools else []) + ["handover-here"]


def handover_values(state, facts):
    """Return the values of the step `handover`: the units this run handed
    with their handed files, the lessons folder, the checkout, the handover
    tools, and the postmortem stage's step script in two forms.

    Where no handover takes place, the merge's session runs the path with
    `..`, and the `allowed-tools` line of the skill it opened approves that
    path in every agent. A session that a handover started has no skill
    open, so it runs the resolved path, which only the permission rules that
    the installer writes approve.
    """
    units = listed(facts, "handed")
    # `render_step` adds the path that this script ran by as `script`.
    script = postmortem_script(facts["script"])
    # The handover opens the postmortem of the first handed unit, and the
    # postmortem's step `after` goes on to the others by their handed files.
    # `checked_call` refuses the step in a run that handed none.
    return {"unit": units[0], "units": ", ".join(units),
            "handed": bullets([handed_file(state, u) for u in units]),
            "lessons_folder": labelled(state, "lessons"),
            "checkout": labelled(state, "checkout"),
            "handover_tools": handover_tools.tools_entry(state.handover_tools),
            # The installer normalises the paths of its rules the same way,
            # by their text and without following links.
            "postmortem_script": script, "resolved_postmortem_script": os.path.normpath(script)}


def closing_values(state, facts):
    """Return the values of the closing lines: what the run landed and
    handed, the kept worktrees, the owner's open pull requests and the
    overrules."""
    pulls = ["#%s %s onto %s, head %s, checks %s, %s open threads of other people" % (
        p["number"], p["head"], p["base"], p["sha"], p["checks"], p["threads"])
        for p in state.pulls or []]
    handed = ["%s, marked by %s" % (u, handed_file(state, u)) for u in listed(facts, "handed")]
    return {"landed": ", ".join(listed(facts, "landed")) or "none",
            "handed": bullets(handed),
            "kept_worktrees": ", ".join(listed(facts, "kept_worktrees")) or "none",
            "pulls": bullets(pulls), "overrules": facts.get("overrule") or "none"}


def watch_of(plan, answer):
    """Return what watches the Waiting answer of the plan's pull request:
    ("checks", skill) or ("reviews", skill), or None for a pull request that
    waits for its parent, whose watch reports it."""
    if answer.condition == PARENT_WAITS:
        return None
    pulls_skill = skill_of(PULLS_STEP, plan) or "kt-github"
    # The pull-request skill watches the checks where the plan names no CI
    # skill, because GitHub's view of a pull request's checks holds the
    # statuses of any CI.
    if answer.condition == CHECKS:
        return "checks", skill_of(CI_STEP, plan) or pulls_skill
    return "reviews", pulls_skill


def wait_line(plan, answer):
    """Return the line of one pull request of the step `wait`: what it waits
    on and the watch that reports it, or that it no longer waits."""
    slug = slug_of(plan)
    kind = answer_kind(answer)
    if kind != "waiting":
        return "%s: %s" % (slug, "ready now" if kind == "ready"
                           else "stopped now: " + answer.detail)
    watch = watch_of(plan, answer)
    if watch is None:
        return "%s: %s, and its parent's watch reports it" % (slug, answer.detail)
    return "%s: waits on %s; watch: %s by `%s`" % (slug, answer.detail, *watch)


def wait_values(state, facts):
    """Return the values of the closing lines so far, and one line per
    pull request that waits, with what it waits on and the watch that
    reports it: the CI skill of the plan's `Steps:` line for checks, else
    the pull-request skill, and the pull-request skill for a review."""
    # The plans come in the order of `waiting_issues`, the landing order.
    plans = [p for s in waiting_issues(state, facts) for p in state.plans if slug_of(p) == s]
    lines = [wait_line(p, issue_answer(state, {**facts, "issue": slug_of(p)})) for p in plans]
    return {**closing_values(state, facts), "waiting": bullets(lines)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)
ISSUE = Option("issue", value=None, optional=False)
MERGE_STYLE = Option("merge-style", value=None, optional=False)
# The owner's earlier pick of pull requests, which the command carries where
# the call gave one, so that naming the unit does not drop it.
KEEP_ISSUES = Option("issues", value=None, optional=True)
# The owner's pick of the pull requests to merge, which `open` narrows the
# run to.
PICKED = Option("issues", value=None, optional=False)
# The unit that the run was opened for, which the command carries where the
# run has one.
KEEP_UNIT = Option("unit", value=None, optional=True)
# The owner's overrules that the run holds, which the command carries where
# the run has some.
KEEP_OVERRULE = Option("overrule", value=None, optional=True)
# The overrules of a new overrule's command: those that the run holds and
# the one that the owner's words add.
OVERRULE = Option("overrule", value=None, optional=False)
# A plan that `cleanup` kept, because a row of its audit is not settled, so
# that its unit is not complete.
KEPT = Option("kept", value="yes", optional=False)
# The unit's worktree that git refused to remove, because it holds changes,
# which the closing lines name.
KEPT_WORKTREE = Option("kept-worktree", value=None, optional=False)


def go_on(words="the issue is done"):
    """Return the outcomes of the end of an issue: the next issue, the
    worktree of a completed unit, the wait for the pull requests that wait,
    or the closing lines."""
    return (Outcome(words + ", and the next pull request lands", "merge-style", (ISSUE,),
                    to_next("merge-style")),
            Outcome(words + ", and the next plan merged outside the stages", "outside", (ISSUE,),
                    to_next("outside")),
            Outcome(words + ", and the run completed a unit", "worktree", (UNIT,), to_unit),
            Outcome(words + ", and only pull requests that wait are left", "wait", (),
                    nothing_left(SOME_WAIT)),
            Outcome(words + ", and nothing is left", "closing", (), nothing_left(NONE_WAIT)))


def same_run(state, facts):
    """Return the owner's pick, the unit and the overrules of the run, for an
    outcome that opens the run again."""
    return {"issues": facts.get("issues"), "unit": facts.get("unit"),
            "overrule": facts.get("overrule")}


def new_overrule(state, facts):
    """Return the owner's pick and the unit of the run, for the outcome that
    opens the run again with one more overrule, which the owner's words
    give: the overrules that the run holds, then `<overrule>` for the
    session to fill in."""
    held = listed(facts, "overrule")
    # Without an overrule held, the option shows as `<overrule>` by itself.
    return {"issues": facts.get("issues"), "unit": facts.get("unit"),
            "overrule": ",".join(held + ["<overrule>"]) if held else None}


# The outcome of a step that shows stopped pull requests, where the owner
# overrules a failed check or unresolved threads in words. It prints in
# every run, because a stop that `land` finds is recorded in no fact that a
# pick could read.
OVERRULED = Outcome("the owner overruled a stop", "open", (KEEP_ISSUES, KEEP_UNIT, OVERRULE),
                    new_overrule)


def spans_units(state, facts):
    """Return whether the plans of the run name more than one unit and the
    call named none."""
    return len({unit_of_plan(p) for p in run_plans(state, facts)}) > 1 and not facts.get("unit")


# The rows stand in the order the stage runs them, which `next_step` follows
# to skip a step that does not apply.
STEPS = {
    "stop": Step("the stage cannot run here", fixed_parts("stop"), stop_values, (), None),
    "pulls": Step("the pull requests of this run", fixed_parts("pulls"), pulls_values, (
        Outcome("the owner named the unit", "open", (UNIT, KEEP_ISSUES),
                lambda s, f: {"unit": None} if spans_units(s, f) else None),
        Outcome("the owner picked which pull requests to merge", "open", (PICKED,),
                lambda s, f: {"issues": None}),
        Outcome("the first pull request lands", "merge-style", (ISSUE,), when_first("ready")),
        Outcome("the first plan merged outside the stages", "outside", (ISSUE,),
                when_first("outside")),
        Outcome("no pull request is ready, and one waits", "wait", (), none_ready(SOME_WAIT)),
        Outcome("no pull request is ready, and none waits", "closing", (),
                none_ready(NONE_WAIT)),
        OVERRULED,
    ), None),
    "merge-style": Step("ask the merge style", fixed_parts("merge-style", "facts"),
                        issue_values, (
        Outcome("the owner answered the merge style", "land", (ISSUE, MERGE_STYLE), same_call),
    ), lacks_merge_style),
    "land": Step("land the pull request", land_parts, issue_values, (
        Outcome("the pull request landed", "release-lines", (ISSUE,), same_call),
    ) + go_on("the fresh read stopped this pull request or found it waiting"), None),
    "release-lines": Step("carry it to its release lines", fixed_parts("release-lines"),
                          issue_values, (
        Outcome("each release line took it or stopped", "builds", (ISSUE,), same_call),
    ), has_release_lines),
    "builds": Step("make sure the builds run", fixed_parts("builds"), issue_values, (
        Outcome("the builds run", "item", (ISSUE,), same_call),
    ), None),
    "outside": Step("merged outside the stages", fixed_parts("outside"), issue_values, (
        Outcome("what is left of it runs", "item", (ISSUE,), same_call),
    ), None),
    "item": Step("close the tracker item", item_parts, issue_values, (
        Outcome("the item is closed or left", "cleanup", (ISSUE,), same_call),
    ), has_item),
    "cleanup": Step("delete the plan and its check files", fixed_parts("cleanup"),
                    issue_values, (
        Outcome("the plan is deleted", "milestone", (ISSUE,), same_call),
        Outcome("the plan stays, with its rows listed to the owner", "milestone",
                (ISSUE, KEPT), same_call),
    ), None),
    "milestone": Step("close a completed milestone", fixed_parts("milestone"), issue_values,
                      go_on(), has_milestones),
    "after": Step("go on", fixed_parts("after"), issue_values, go_on(), None),
    "worktree": Step("remove the unit's worktree", fixed_parts("worktree"), unit_values, (
        Outcome("the worktree is removed", "hand-unit", (UNIT,), same_call),
        Outcome("git refused, because the worktree holds changes", "hand-unit",
                (UNIT, KEPT_WORKTREE), same_call),
    ), lambda s, f: unit_worktree(s, f) is not None),
    # `main` wrote the unit's handed file at the `cleanup` of its last plan,
    # and the postmortem stage finds the unit by that file. A call of this
    # step adds its unit to the fact `handed` in `with_call_facts`, so that
    # the closing lines and the handover name it, and the step goes on to
    # the next completed unit.
    "hand-unit": Step("hand the unit to the postmortem stage", fixed_parts("hand-unit"),
                      unit_values, (
        Outcome("the run completed another unit", "worktree", (UNIT,), to_unit),
        Outcome("no unit is left, and pull requests wait", "wait", (), nothing_left(SOME_WAIT)),
        Outcome("no unit is left", "closing", (), nothing_left(NONE_WAIT)),
    ), None),
    "wait": Step("wait for the pull requests that wait", fixed_parts("closing", "wait"),
                 wait_values, (
        Outcome("a watcher reported", "open", (KEEP_ISSUES, KEEP_UNIT, KEEP_OVERRULE), same_run),
        OVERRULED,
    ), None),
    # Without a handed unit the closing lines end the turn, unless the owner
    # overrules a stop. The Next lists the outcomes in this order, and the
    # session picks one by its words, so the order changes nothing.
    "closing": Step("the closing lines", fixed_parts("closing"), closing_values, (
        OVERRULED,
        Outcome("the run handed a unit to the postmortem stage", "handover", (), handed_any),
    ), None),
    # The last step: its text names the postmortem's command, which the
    # session runs after the handover or in this session.
    "handover": Step("hand the units to the postmortem stage", handover_parts, handover_values,
                     (), None),
}
OPEN_OPTIONS = (KEEP_ISSUES, KEEP_UNIT, KEEP_OVERRULE)
# The steps of a completed unit take the unit, the steps that act on the
# whole run take neither, and every other later step takes the issue.
UNIT_STEPS = ("worktree", "hand-unit")
RUN_STEPS = ("wait", "closing", "handover")


def next_step(name, state, facts):
    """Return name where its step applies, else the first step after it, in
    the order of STEPS, that applies."""
    names = list(STEPS)
    for n in names[names.index(name):]:
        if STEPS[n].applies is None or STEPS[n].applies(state, facts):
            return n
    raise StepError("no step after %s applies" % name)


def first_step(state, facts):
    return "stop" if stop_reason(state, facts) else "pulls"


# ---------------------------------------------------------------------------
# Printing a step
# ---------------------------------------------------------------------------

def command(script, step, options):
    """Return the shell line that prints a step."""
    words = ['python3 "%s" %s' % (script, step)]
    for o in options:
        # A value of the owner's words may hold a space, and stays one word.
        word = "--%s %s" % (o.name, shlex.quote(o.value) if o.value else "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def outcome_lines(step, state, facts, script):
    """Return the line of each outcome of a step whose pick applies, with the
    command of the next step that applies to the issue or unit it names."""
    lines = []
    for o in step.outcomes:
        values = o.pick(state, facts)
        if values is None:
            continue
        target = {**facts, **{k: v for k, v in values.items() if v}}
        # An outcome that leads to `open` names it as it is, because `open`
        # is no step of the table and prints the first step itself.
        name = o.step if o.step == "open" else next_step(o.step, state, target)
        options = []
        for opt in o.options:
            value = values.get(opt.name) or (facts.get("issues") if opt.name == "issues"
                                             else None)
            # An optional option without a value is left out, such as the
            # owner's earlier pick of the issues where the call carried none.
            # An option that the outcome needs shows as `<name>` for the
            # session to fill in.
            if opt.optional and not value:
                continue
            options.append(opt._replace(value=value, optional=opt.optional and not value))
        lines.append("- %s: `%s`" % (o.words, command(script, name, options)))
    return lines


def render_step(name, state, facts, texts, script):
    """Return a step as it is printed: its title, its parts filled with the
    values of their placeholders, and one line per outcome with its command.

    Raises StepError when a part has no file in the steps folder, or holds a
    placeholder that the step gives no value.
    """
    step = STEPS[name]
    # The step `handover` builds the postmortem's path from the path this
    # script ran by.
    values = step.placeholders(state, {**facts, "script": script})
    parts = step.parts(state, facts)
    missing = [p for p in parts if p not in texts]
    if missing:
        raise StepError("no part %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[p].strip("\n"), values) for p in parts)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    lines = outcome_lines(step, state, facts, script)
    if lines:
        text += "\n## Next\n\n" + "\n".join(lines) + "\n"
    return text


def printed_name(step, state, facts):
    return first_step(state, facts) if step == "open" else step


def printed(step, state, facts, texts, script):
    """Return what one call prints, with the frame above the first step of a
    run where it applies."""
    name = printed_name(step, state, facts)
    text = render_step(name, state, facts, texts, script)
    if step == "open" and name not in FRAMELESS:
        text = fill(texts["frame"].strip("\n"), frame_values(state, facts)) + "\n\n" + text
    return text


def invoked_path(argv0):
    """Return the path that this script was run by, as the caller wrote it,
    so that the agent's approval of the first command covers every next one.
    Where the script runs by another name, as under a test, its own path
    stands in."""
    if os.path.basename(argv0) != os.path.basename(__file__):
        return os.path.abspath(__file__)
    return argv0 if os.path.isabs(argv0) else os.path.join(os.getcwd(), argv0)


# ---------------------------------------------------------------------------
# The run file and the call
# ---------------------------------------------------------------------------

def checkout_top(cwd):
    top, _ = git_out(runner(cwd), "rev-parse", "--show-toplevel")
    return top.strip() if top else os.path.realpath(cwd)


def run_path(top, home):
    """Return the run file of this stage for the checkout at top."""
    # Two worktrees of one repository run the same stage side by side, and
    # each gets a file of its own. Sixteen hex characters keep the file name
    # short, and two checkouts of one machine meet the same name only by
    # chance.
    digest = hashlib.sha256(os.path.realpath(top).encode()).hexdigest()[:16]
    return os.path.join(home, *RUNS, "%s-%s.json" % (STAGE, digest))


def read_run(path):
    """Return the State and the facts that the run file holds.

    Raises StepError that names `open` when no stage was opened in this
    checkout.
    """
    try:
        with open(path) as f:
            data = json.load(f)
    except FileNotFoundError:
        raise StepError("no run of %s in this checkout; run `open` first" % STAGE)
    except ValueError as e:
        raise StepError("the run file %s is no JSON (%s); run `open` again" % (path, e))
    try:
        return from_json(data["state"]), data["facts"]
    except (KeyError, TypeError, AttributeError) as e:
        raise StepError("the run file %s cannot be read (%s); run `open` again" % (path, e))


def checked_call(state, facts, step):
    """Refuse a call whose issue or unit is not one of the run's. The steps
    that act on the whole run, `wait`, `closing` and `handover`, carry
    neither.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage in this checkout. Raises StepError for a call
    of `handover` in a run that handed no unit, because the postmortem stage
    then has no unit to open.
    """
    if step == "handover" and not listed(facts, "handed"):
        raise StepError("the run in this checkout handed no unit to the postmortem stage; "
                        "end it at the closing lines")
    if step in UNIT_STEPS:
        if facts.get("unit") not in {unit_of_plan(p) for p in state.plans}:
            raise StepError("the run in this checkout holds no unit %s; run `open` to start "
                            "again" % facts.get("unit"))
    elif step not in RUN_STEPS and facts.get("issue") not in [slug_of(p) for p in
                                                             run_plans(state, facts)]:
        raise StepError("the run in this checkout holds no issue %s; run `open` to start "
                        "again" % facts.get("issue"))


def write_run(path, state, facts):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump({"state": to_json(state), "facts": facts}, f)


def read_texts(folder):
    texts = {}
    for name in os.listdir(folder):
        if name.endswith(".md"):
            with open(os.path.join(folder, name)) as f:
                texts[name[: -len(".md")]] = f.read()
    return texts


def allowed_options(step):
    """Return the names of the options that a call of step may carry."""
    if step == "open":
        return {o.name for o in OPEN_OPTIONS}
    # The kept plan's option reaches `after` too, where no milestone step
    # applies.
    kept = {"kept"} if step in ("milestone", "after") else set()
    return {"unit" if step in UNIT_STEPS else "issue"} | kept | {
        o.name for s in STEPS.values() for out in s.outcomes if out.step == step
        for o in out.options if o.name != "issues"}


def parse_args(argv):
    """Parse the step's name and its `--<fact> <value>` options, and refuse a
    call that no step prints.

    Returns the step and the facts, with a hyphen of an option's name as an
    underscore.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    step, rest = argv[0], argv[1:]
    # Only `open` prints `stop` and the list of pull requests, so no call
    # names them.
    if step != "open" and (step not in STEPS or step in FRAMELESS + ("pulls",)):
        raise StepError("no step %s that a call names" % step)
    allowed = allowed_options(step)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<fact> <value>` pairs")
    facts = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (step, name))
        facts[name[2:].replace("-", "_")] = value
    needed = "unit" if step in UNIT_STEPS else "issue"
    if step != "open" and step not in RUN_STEPS and not facts.get(needed):
        raise StepError("the step %s needs `--%s <slug>`" % (step, needed))
    return step, facts


def with_call_facts(facts, call_facts, step):
    """Return the recorded facts with those of a call added: the owner's
    merge style kept for its issue, the issue of a step after `cleanup`
    added to the issues done, and the unit of `hand-unit` added to the
    units handed to the postmortem stage.

    Raises StepError where the merge style of the call is not one that the
    stage takes.
    """
    facts = {**facts, **call_facts}
    if "merge_style" in facts:
        if not valid_style(facts["merge_style"]):
            raise StepError("--merge-style is one of %s" % ", ".join(sorted(STYLE_PARTS)))
        facts[merge_style_key(facts["issue"])] = valid_style(facts.pop("merge_style"))
    # The steps after `cleanup` count its issue as done, so that their
    # outcomes see the unit it completed, unless `cleanup` kept the plan.
    kept = facts.pop("kept", None)
    if step in ("milestone", "after") and not kept \
            and facts["issue"] not in listed(facts, "cleaned"):
        facts["cleaned"] = ",".join(listed(facts, "cleaned") + [facts["issue"]])
    # `hand-unit` counts its unit as handed, so that its outcomes see which
    # units are left.
    if step == "hand-unit" and facts["unit"] not in listed(facts, "handed"):
        facts["handed"] = ",".join(listed(facts, "handed") + [facts["unit"]])
    return facts


def with_found_wait(state, facts, step):
    """Return the facts with the issue of a `land` whose fresh read finds its
    pull request waiting added to the waiting issues."""
    # The outcomes of `land` read the waiting issues, so the issue is added
    # before the step prints. Its outcomes then lead to the step `wait`,
    # which watches it, where no other issue is left to land.
    waiting = listed(facts, "waiting")
    if step != "land" or facts["issue"] in waiting \
            or not isinstance(issue_answer(state, facts), Waiting):
        return facts
    return {**facts, "waiting": ",".join(waiting + [facts["issue"]])}


def facts_to_record(name, facts):
    """Return the facts that the run file keeps after the step name printed.

    A `release-lines`, `builds` or `item` step records its issue as landed.
    A call that names a kept worktree, which only the outcome "git refused"
    of `worktree` carries, adds it to the kept worktrees.
    """
    def add(key, value):
        return ",".join(listed(facts, key) + ([value] if value not in listed(facts, key)
                                              else []))
    added = {}
    if name in ("release-lines", "builds", "item") and facts.get("issue"):
        added["landed"] = add("landed", facts["issue"])
    # The kept worktree reaches the closing lines through the run file, so
    # that a session whose conversation was cleared still names it.
    kept = facts.get("kept_worktree")
    if kept:
        # The facts keep a list as words joined by commas, so a path that
        # holds a comma would show as two entries in the closing lines.
        added["kept_worktrees"] = add("kept_worktrees", kept)
    # The call's own fact goes, so that the next call does not add it again.
    # The parsed overrules go too, because the run file keeps their text.
    return {k: v for k, v in {**facts, **added}.items()
            if k not in ("kept_worktree", "overrules")}


def with_fresh(state, pulls, heads):
    """Return the state with the pull requests and the heads of the local
    branches of a fresh read."""
    branches = [{**b, "head": heads.get(b["name"])} for b in state.branches or []]
    return state._replace(pulls=pulls, branches=branches)


def unit_that_cleanup_completes(state, facts):
    """Return the unit of the call's issue where every other plan of that
    unit is cleaned in this run, so that the deletion of the issue's plan
    completes the unit, else None."""
    plan = plan_of_issue(state, facts)
    if not plan:
        return None
    cleaned = ",".join(listed(facts, "cleaned") + [facts["issue"]])
    unit = unit_of_plan(plan)
    return unit if unit in completed_units(state, {**facts, "cleaned": cleaned}) else None


def write_handed_file(path, text):
    """Write the text of a handed file at path, and create its folder where
    it does not exist."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


def main(argv=None, cwd=None, home=None, read=state_or_stop, fresh=read_fresh, today=None):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-merge: <reason>` on stderr when the call is
    refused, the step cannot be printed, GitHub cannot be read again, or the
    run file or a handed file cannot be written. read reads the repository
    and fresh reads the open pull requests and the local heads again, and a
    test passes functions of its own. today is the date that a handed file
    carries.
    """
    # `open` reads the state from the repository, and every later call reads
    # it from the run file.
    #
    # 1. We get the state and the facts recorded so far, and parse the
    #    owner's overrules once per call, where they enter it: from the
    #    option of `open`, or from the run file.
    # 2. A step that judges a pull request replaces the pull requests and the
    #    local heads by a fresh read. A read that fails prints one line, and
    #    the run file stays as it was, so the same command runs it again.
    # 3. We add the facts of this call. A `land` whose fresh read finds its
    #    pull request waiting adds its issue to the waiting issues, because
    #    the outcomes of the step read them. The `cleanup` of the last plan
    #    of a unit writes the unit's handed file before the session deletes
    #    that plan, because once the plan is gone, no `open` of the merge
    #    finds the unit, and a session cleared before `hand-unit` would lose
    #    it. A call that says `cleanup` kept the plan removes that file
    #    again, because the unit is not complete. We record the facts, or
    #    remove the run file where the step stops the run.
    # 4. We print the step only after the run file is written.
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    today = today or datetime.date.today()
    script = invoked_path(sys.argv[0])
    try:
        step, call_facts = parse_args(sys.argv[1:] if argv is None else argv)
        path = run_path(checkout_top(cwd), home)

        # 1. get the state
        if step == "open":
            state, facts = read(cwd, home), {}
            call_facts = with_overrules(call_facts)
            if not stop_reason(state, call_facts):
                facts = {"order": ",".join("%s:%s" % e for e in order_of(state, call_facts))}
        else:
            state, recorded = read_run(path)
            facts = with_overrules(recorded)

        # 2. read GitHub again
        if step in FRESH_STEPS:
            found, reason = fresh(cwd, home)
            if found is None:
                raise StepError("GitHub could not be read again (%s); run the same command "
                                "again" % reason)
            state = with_fresh(state, *found)

        # 3. add the facts and record them
        facts = with_call_facts(facts, call_facts, step)
        if step != "open":
            checked_call(state, facts, step)
        facts = with_found_wait(state, facts, step)
        text = printed(step, state, facts, read_texts(STEPS_FOLDER), script)
        name = printed_name(step, state, facts)
        # `with_call_facts` took `kept` out of the facts, so the call's own
        # facts say whether `cleanup` kept the plan. The unit is then the one
        # that the deletion of the plan would have completed.
        kept = call_facts.get("kept")
        completed = unit_that_cleanup_completes(state, facts) \
            if name == "cleanup" or kept else None
        if name == "cleanup" and completed:
            write_handed_file(handed_file(state, completed),
                              handed_text(completed, unit_branches(state, completed), today))
        if kept and completed and os.path.exists(handed_file(state, completed)):
            os.remove(handed_file(state, completed))
        if name == "stop" and os.path.exists(path):
            os.remove(path)
        elif name != "stop":
            write_run(path, state, facts_to_record(name, facts))
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 4. print
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
