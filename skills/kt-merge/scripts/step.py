#!/usr/bin/env python3
"""Print one step of the merge stage of katai per call.

    step.py open [--selection WORDS] [--unit SLUG] [--overrule VALUE]
    step.py <step> --work-item SLUG [--merge-style STYLE] [--kept yes]
    step.py worktree | unit-completed --unit SLUG
    step.py wait | closing

The stage's definition, `STEPS`, is a state machine: it maps each step to the
definition of that step, a StepDefinition, which holds the templates of its
text, its transitions and, for a step that a run may skip, a guard. The rest
of the script is the step engine, which answers a call from that definition.

`open` reads the repository state and starts the run state, the values that a
run keeps from call to call: the options that its calls gave and what the
script records after a step, such as the landing order of the work items and
the work items landed. It keeps both in a run file and prints the pull
requests of the run in landing order, each ready, waiting or stopped with its
reason, or a stop. Every later call names the step that the last one ended
with and the work item or the unit it is for, and prints that step. `wait` and
`closing` act on the whole run, the work items that `open` recorded and the
units that the run completed, so they need neither a work item nor a unit. A
step's text is put together from its templates, the files in `steps/`, and it
ends with the command of each transition. A step whose guard fails for the
work item, such as the release lines of a plan that lands on the base alone,
is left out, and the command names the first enabled step after it.

A call that cannot be printed, such as a step that no transition leads to,
exits 2 with one line `kt-merge: <reason>` on stderr and leaves the run file
as it was.
"""

import hashlib
import json
import os
import re
import shlex
import sys
from collections import namedtuple

from repo_state import (CHECKS_FOLDER, MERGED_STATUS, NOTE_PATH, PLAN_SUFFIX, STATE_FOLDER,
                        Stop, from_json, git_out, read_fresh, repo_state_or_stop, runner,
                        to_json)
# `repo_state` puts the scripts folder of kt-standards on the path.
import unit_versions  # noqa: E402

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
SKILL = os.path.dirname(SCRIPTS)
STEPS_FOLDER = os.path.join(SKILL, "steps")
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
# The steps that only `open` reaches, so no call may name them.
INTERNAL_STEPS = ("stop", "pulls")
# The steps that read GitHub and the local branches again before they print:
# `land` judges its pull request, and `wait` and `closing` show the open pull
# requests. A squash rebases each child and pushes it, so the repository state
# that `open` read is stale once the first pull request landed.
FRESH_STEPS = ("land", "wait", "closing")
# The merge states under which GitHub merges the pull request as it is, with
# no block, no conflict and no rebase. UNSTABLE carries a failed or running
# check that the host does not require, which the merge leaves to the host as
# well. `merge_state_answer` reads every other state.
MERGEABLE = ("CLEAN", "HAS_HOOKS", "UNSTABLE")
# What a plan's `Merge style:` line holds.
SQUASH, FAST_FORWARD, MERGE_COMMIT = "squash", "fast-forward", "merge commit"
STYLE_TEMPLATES = {SQUASH: "land-squash", FAST_FORWARD: "land-fast-forward",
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
 PARENT_STOPPED, CHANGES, BLOCKED, PARENT_WAITS, NOT_REVIEWED) = range(12)
# The plan's `Status:` once the owner approved the build review of its pull
# request, which the build stage writes.
REVIEWED_STATUS = "reviewed"
# The check states of GitHub's rollup that a watcher can still see pass.
# `none` is the word that `pull_request` of repo_state.py gives a head where
# GitHub names no rollup, because no check has reported on it yet.
NOT_FINAL = ("PENDING", "EXPECTED", "none")
# The owner's overrule of one condition of one work item, on the head that the
# owner saw: the full commit or a prefix of it.
Overrule = namedtuple("Overrule", "slug condition head")
# The conditions that the owner may overrule in words, by the word that the
# option `--overrule` names each. The list is ADR-0023's: a missing review
# that the host requires waits for the review, and every other condition
# stops.
OVERRULABLE = {"checks": CHECKS}
# The shortest prefix of a commit that an overrule may name, as git shortens
# a commit by default.
SHORT_HEAD = re.compile(r"[0-9a-f]{7,40}")
# An option values function returns the values of the options of a
# transition's command, or None where the transition is not offered.
# `none_ready` and `nothing_left` build the option values functions of the
# transitions that end a run. Their argument says which case the transition
# is for: SOME_WAIT, where a pull request of the run waits, or NONE_WAIT,
# where none waits. They are words and not True and False, so that a call
# such as `none_ready(SOME_WAIT)` reads as the case it names.
SOME_WAIT, NONE_WAIT = "some wait", "none waits"
# The skills that a plan's `Steps:` line names for the merge, for the
# tracker, for pull requests and for CI. The line reads, for example,
# `tracker none, pull requests kt-github, CI none, merge kt-github`.
MERGE_STEP = re.compile(r"\bmerge\s+([^,\s]+)")
TRACKER_STEP = re.compile(r"\btracker\s+([^,\s]+)")
PULLS_STEP = re.compile(r"\bpull requests\s+([^,\s]+)")
CI_STEP = re.compile(r"\bCI\s+([^,\s]+)")
# A GitHub issue on a plan's `Ticket:` line: `#<n>` or a bare number.
GITHUB_ISSUE = re.compile(r"#?([0-9]+)")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of a transition. A value of None stands for one
# that the run fills in, and an optional option may be left out.
Option = namedtuple("Option", "name value optional")
# One way a step can end: `label` is the text that the model matches, `to` the
# step it leads to or `open`, `options` the options of its command, and
# `values` the option values function, which gives the values of those
# options, or None where the transition is not offered.
StepTransition = namedtuple("StepTransition", "label to options values")
# The definition of one step: its title, `templates`, the function that gives
# the names of the templates of its text in order, `template_values`, the
# function that gives the value of each placeholder in them, its
# `transitions`, and `guard`, the function that says whether the step is part
# of the run for the work item, or None for a step that always is.
StepDefinition = namedtuple("StepDefinition", "title templates template_values transitions guard")


def fill(text, template_values):
    """Replace each `{{name}}` in text by its value.

    Raises StepError that names the placeholder when template_values has no
    such name.
    """
    def value(m):
        if m.group(1) not in template_values:
            raise StepError("no value for {{%s}}" % m.group(1))
        return template_values[m.group(1)]

    return PLACEHOLDER.sub(value, text)


def labelled(repo_state, label):
    """Return the first value of a label, or "unknown" where the read gave none."""
    return (repo_state.by_label.get(label) or ["unknown"])[0]


def bullets(lines):
    """Return lines as a list of bullets, or "none" where there is no line."""
    return "\n".join("- " + line for line in lines) if lines else "none"


def slug_of(plan):
    return plan["file"][: -len(PLAN_SUFFIX)]


def listed(run_state, key):
    """Return the slugs or units that a value of the run state holds as a comma
    list."""
    return [w for w in run_state.get(key, "").split(",") if w]


# ---------------------------------------------------------------------------
# The plans and the pull requests of the run
# ---------------------------------------------------------------------------

def ticket_of(plan):
    """Return the plan's ticket without the word `existing`, which marks a
    ticket the unit did not make, or None."""
    ticket = (plan.get("Ticket") or "none").replace(" existing", "")
    return None if ticket == "none" else ticket


def unit_of_plan(plan):
    """Return the unit of a plan: the slug in the name of the unit folder it
    lies in, `a` for `0001-a`."""
    return plan["unit"]


def named_by(plan, words, repo_state):
    """Return whether one of the owner's words names the plan: its ticket, its
    branch, its slug, its unit or the number of its pull request."""
    pull = pull_of(plan, repo_state)
    branch = branch_of(plan, repo_state)
    number = pull["number"] if pull else branch["number"] if branch else None
    names = {ticket_of(plan), plan.get("Branch"), slug_of(plan), unit_of_plan(plan),
             str(number) if number else None} - {None}
    return any(w.lstrip("#") in {n.lstrip("#") for n in names} for w in words)


def pull_of(plan, repo_state):
    """Return the open pull request whose head is the plan's branch, or None."""
    return next((p for p in repo_state.pulls or [] if p["head"] == plan.get("Branch")), None)


def branch_of(plan, repo_state):
    """Return the branch entry of the plan's branch, or None."""
    return next((b for b in repo_state.branches or [] if b["name"] == plan.get("Branch")), None)


def merged_outside(plan, repo_state):
    """Return whether the state of the plan's branch is `merged`."""
    branch = branch_of(plan, repo_state)
    return bool(branch and branch["state"] == "merged")


def run_plans(repo_state, run_state):
    """Return the plans of the run: those the owner's words name, or every
    plan with an open pull request, and of these the ones of the named unit.
    A plan whose pull request merged outside the stages is of the run only
    where the owner's words name it, because what is left of it closes its
    ticket and marks its plan merged."""
    words = [w for w in re.split(r"[\s,]+", run_state.get("selection", "")) if w]
    plans = [p for p in repo_state.plans
             if (named_by(p, words, repo_state) if words and "all" not in words
                 else pull_of(p, repo_state))]
    unit = run_state.get("unit")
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


def review_answer(pull):
    """Return None where the reviews let the pull request land, Waiting
    where the host requires a review that nobody gave yet, or the Stopped
    of a change request."""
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


def ready_or_reason(plan, repo_state, landing, style=None, overrules=()):
    """Return None where the plan's pull request may merge, Waiting where it
    waits on a condition that time can meet, or the Stopped that says which
    condition failed.

    landing holds the branches of the pull requests that land before this one
    in the run, style the merge style the owner answered in this run where
    the plan names none, and overrules the owner's Overrules of this work item.
    """
    # The host's merge rule must let the pull request land, and the owner
    # must have approved its build review.
    #
    # 1. We test the plan, its status and the head, each of which stops the
    #    pull request before any other condition is read, for the reason
    #    that the note at its test gives.
    # 2. We read what the other conditions need: the style, the CI and the
    #    line of the step check.
    # 3. We judge every other condition.
    # 4. We pick the first Stopped that the owner did not overrule on the
    #    pull request's head, else the first Waiting, so that a pull request
    #    never waits while another condition already stops it. An overrule
    #    binds the head, so a push after the owner's words asks again.

    # 1. test the plan, status and head
    # A pull request without a plan is not this stage's, and nothing else is
    # read for it.
    pull = pull_of(plan, repo_state) if plan else None
    if not plan or not pull:
        return Stopped(NO_PLAN, "no open pull request of a plan")
    # The status is the owner's yes on the code, which no host rule and no
    # overrule stands in for, so it is tested before the host is read.
    if plan.get("Status") != REVIEWED_STATUS:
        return Stopped(NOT_REVIEWED, "its plan reads `Status: %s`, and the owner approves its "
                       "build review in the build stage" % plan.get("Status"))
    # The head is compared before the checks are read, because the checks of
    # another commit say nothing about the code that would land.
    branch = branch_of(plan, repo_state)
    if not branch or not branch.get("head") or branch["head"] != pull["full_sha"]:
        return Stopped(HEAD_DIFFERS, "the head on GitHub, %s, is not the local branch's head"
                       % pull["sha"])
    # 2. read the inputs of the conditions
    style = valid_style(plan.get("Merge style")) or style
    # The `ci:` line reads `none` where the repository has no CI. A line that
    # could not be read counts as CI, so that a check that may still start
    # is waited for.
    has_ci = labelled(repo_state, "ci") != "none"
    # The read ran the step check of the standards, `check_steps.py`, over
    # the change's comments, and kept its last line, such as
    # `check_steps: 0 findings in 3 files at abc1234`.
    check = (repo_state.step_checks or {}).get(str(pull["number"]), "no line of the step check")

    # 3. judge every condition
    answers = (
        review_answer(pull),
        merge_state_answer(pull, style, has_ci),
        None if check.startswith("check_steps: 0 findings") else Stopped(STEP_CHECK, check),
        None if pull["base"] == labelled(repo_state, "base") or pull["base"] in landing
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


def with_overrules(run_state):
    """Return the run state with the list `overrules`, which holds one Overrule
    for each value of the option `--overrule`. The run state keeps those values
    as text, joined by commas, under `overrule`.

    Raises StepError where a value is not an overrule that the stage takes.
    """
    return {**run_state, "overrules": [parse_overrule(t) for t in listed(run_state, "overrule")]}


def overrules_of(run_state, slug):
    """Return the owner's Overrules of the work item slug, from the run state
    that `with_overrules` parsed."""
    return [o for o in run_state.get("overrules", []) if o.slug == slug]


def waits_with_parent(parent):
    """Return the Waiting of a plan stacked on the branch parent, whose pull
    request waits."""
    return Waiting(PARENT_WAITS, "it stacks on %s, which waits" % parent)


def judged(repo_state, run_state):
    """Return each plan of the run in landing order with None where it may
    merge, "outside" where it merged outside the stages, Waiting where it
    waits, or the Stopped that stops it. A stop reaches every plan stacked on
    a stopped one, and a wait every plan stacked on a waiting one."""
    ordered = landing_order(run_plans(repo_state, run_state))
    # `landing` starts empty, because the base condition of `ready_or_reason`
    # accepts the base branch itself.
    answers, landing, stopped, waiting = [], [], set(), set()
    for plan in ordered:
        if merged_outside(plan, repo_state):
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
            # Each work item is judged with the overrules that `open` received
            # for it. `open` runs before the owner answers any merge style, so
            # a plan without one is judged with no style.
            answer = ready_or_reason(plan, repo_state, landing,
                                     overrules=overrules_of(run_state, slug_of(plan)))
        kind = answer_kind(answer)
        if kind == "ready":
            landing.append(plan.get("Branch"))
        else:
            (waiting if kind == "waiting" else stopped).add(plan.get("Branch"))
        answers.append((plan, answer))
    return answers


def plan_of_work_item(repo_state, run_state):
    return next((p for p in repo_state.plans if slug_of(p) == run_state.get("work_item")), None)


def keep_unit_versions(repo_state, run_state, target):
    """Keep the versions of the files of the call's unit for a call of target,
    where the unit's folder exists, and return the name of the version
    folder, or None where the call kept none. The unit is the run's, or the
    unit of the plan of the call's work item in a run that names no unit.
    Raises OSError where a file cannot be read or copied."""
    plan = plan_of_work_item(repo_state, run_state)
    unit = run_state.get("unit") or (unit_of_plan(plan) if plan else None)
    folder = repo_state.unit_folders.get(unit)
    # The repository state comes from the run file of an earlier call, so the
    # owner may have removed the folder since.
    return (unit_versions.keep_versions(folder, STAGE, target)
            if folder and os.path.isdir(folder) else None)


# ---------------------------------------------------------------------------
# Where the run goes on
# ---------------------------------------------------------------------------

def order_of(repo_state, run_state):
    """Return the slugs of the run in landing order with what each is: ready,
    outside, waiting or stopped. `open` records them in the value `order` of
    the run state, and a later step reads them there, because its repository
    state is the fresh read, on which a landed pull request is no longer
    open."""
    if "order" in run_state:
        return [tuple(e.split(":", 1)) for e in run_state["order"].split(",") if e]
    return [(slug_of(p), answer_kind(a)) for p, a in judged(repo_state, run_state)]


def waiting_work_items(repo_state, run_state):
    """Return the slugs of the run that wait: those that `open` recorded as
    waiting, then those that `land` found waiting."""
    found = [s for s, kind in order_of(repo_state, run_state) if kind == "waiting"]
    return found + [s for s in listed(run_state, "waiting") if s not in found]


def next_work_item(repo_state, run_state):
    """Return (the step, the slug) of the next work item after the current one
    that lands or merged outside, or None."""
    entries = order_of(repo_state, run_state)
    slugs = [s for s, _ in entries]
    at = slugs.index(run_state["work_item"]) + 1 if run_state.get("work_item") in slugs else 0
    for slug, kind in entries[at:]:
        # `first_enabled` skips `merge-style` to `land` where the style is known.
        if kind == "ready":
            return "merge-style", slug
        if kind == "outside":
            return "outside", slug
    return None


def completed_units(repo_state, run_state):
    """Return the units of which this run marked the last plan merged and which
    the step `unit-completed` has not recorded yet, in the order of the first
    cleaned work item of each unit."""
    # The repository state keeps every plan as `open` read it, also one that
    # `cleanup` marked merged later, so the run records the work items whose
    # plans read merged in the value `cleaned` of the run state.
    # `with_call_run_state` adds the work item there when a call follows
    # `cleanup`, `milestone` or `after`, unless the call carries `--kept`,
    # which says that `cleanup` kept the plan at `reviewed`, because a row of
    # its audit is not settled.
    cleaned = listed(run_state, "cleaned")
    # The step `unit-completed` records its unit in the value
    # `units_completed` of the run state, so that a unit completes once.
    done = listed(run_state, "units_completed")
    units = []
    for slug in cleaned:
        # `checked_call` admits only a work item of the run's plans, so every
        # cleaned slug has its plan here.
        unit = next(unit_of_plan(p) for p in repo_state.plans if slug_of(p) == slug)
        rest = [p for p in repo_state.plans
                if unit_of_plan(p) == unit and slug_of(p) not in cleaned]
        if not rest and unit not in units + done:
            units.append(unit)
    return units


def key_of(name):
    """Return the key that the run state keeps the value of the option named
    name under: the name with each hyphen as an underscore."""
    return name.replace("-", "_")


def to_next(step):
    """Return an option values function that names the next work item where
    its step is step."""
    def option_values(repo_state, run_state):
        found = next_work_item(repo_state, run_state)
        return {"work_item": found[1]} if found and found[0] == step else None
    return option_values


def to_unit(repo_state, run_state):
    """Return the first completed unit that the run has not recorded, where
    no work item is left."""
    if next_work_item(repo_state, run_state):
        return None
    units = completed_units(repo_state, run_state)
    return {"unit": units[0]} if units else None


def nothing_left(waits):
    """Return an option values function for the end of a work item or of a
    completed unit. The function decides whether the transition prints in the
    step's Next: it returns the values of the transition's options, or None to
    leave the transition out.

    The function returns {} only where no work item is left to land and no
    completed unit is left to record. With waits SOME_WAIT, it also needs a
    pull request of the run that waits, and with waits NONE_WAIT, it needs
    that none waits. In every other run it returns None.
    """
    def option_values(repo_state, run_state):
        if next_work_item(repo_state, run_state) or completed_units(repo_state, run_state):
            return None
        waiting = bool(waiting_work_items(repo_state, run_state))
        return {} if waiting == (waits == SOME_WAIT) else None
    return option_values


def same_call(repo_state, run_state):
    """Return the work item and the unit of the call, for a transition that
    stays with them."""
    return {"work_item": run_state.get("work_item"), "unit": run_state.get("unit")}


def first_work_item(repo_state, run_state):
    """Return (kind, slug) of the first plan of the run that lands or that
    merged outside, or None where no plan does."""
    entries = order_of(repo_state, run_state)
    return next(((k, s) for s, k in entries if k in ("ready", "outside")), None)


def when_first(kind):
    def option_values(repo_state, run_state):
        found = first_work_item(repo_state, run_state)
        return {"work_item": found[1]} if found and found[0] == kind else None
    return option_values


def none_ready(waits):
    """Return an option values function for the step `pulls`: {} where no
    pull request of the run lands or merged outside, and a pull request waits
    under SOME_WAIT and none under NONE_WAIT, else None."""
    def option_values(repo_state, run_state):
        if first_work_item(repo_state, run_state):
            return None
        waiting = bool(waiting_work_items(repo_state, run_state))
        return {} if waiting == (waits == SOME_WAIT) else None
    return option_values


# ---------------------------------------------------------------------------
# The templates and the values of the steps
# ---------------------------------------------------------------------------

def fixed_templates(*names):
    """Return a templates function that gives the same templates in every
    context."""
    return lambda repo_state, run_state: list(names)


def merge_style_key(work_item):
    """Return the key of the run state that holds the owner's merge style for
    the work item."""
    return "merge_style_" + work_item


def valid_style(text):
    """Return the merge style that text names, in any case, or None."""
    style = (text or "").strip().lower()
    return style if style in STYLE_TEMPLATES else None


def merge_style_of(repo_state, run_state):
    """Return the merge style of the work item: its plan's line where it names
    one of the three, else the owner's answer in this run, or None."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    return (valid_style(plan.get("Merge style"))
            or valid_style(run_state.get(merge_style_key(run_state.get("work_item") or ""))))


def lacks_merge_style(repo_state, run_state):
    """Return whether neither the work item's plan nor the owner's answer in
    this run names one of the three merge styles."""
    return not merge_style_of(repo_state, run_state)


def passes_blocked(repo_state, run_state):
    """Return whether the work item is ready only because the owner overruled a
    failed check for which the host blocks the merge. The host then merges
    the pull request only with its admin override."""
    pull = pull_of(plan_of_work_item(repo_state, run_state) or {}, repo_state)
    if not pull or work_item_answer(repo_state, run_state) is not None:
        return False
    # A ready pull request whose merge state still answers a stop is ready
    # because the owner overruled the failed check behind the block. A block
    # with nothing behind it, or with a check that still runs, never makes
    # it ready.
    blocked = merge_state_answer(pull, merge_style_of(repo_state, run_state),
                                 labelled(repo_state, "ci") != "none")
    return overruled(blocked, pull, overrules_of(run_state, run_state.get("work_item") or ""))


def land_templates(repo_state, run_state):
    """Return the template of the work item's merge style, the template of the
    admin override where the overrule passes a `BLOCKED` merge state, and the
    rules of handing the merge to a skill."""
    style = merge_style_of(repo_state, run_state)
    # Under a fast-forward the template of the admin override still prints: it
    # tells the session to land nothing, because a push takes no admin
    # override.
    overrule = ["land-overrule"] if passes_blocked(repo_state, run_state) else []
    return [STYLE_TEMPLATES.get(style, "land-unknown")] + overrule + ["handing"]


def release_lines(plan, repo_state):
    """Return the lines of the plan's `Lands on:` after the base."""
    lines = [w.strip() for w in (plan.get("Lands on") or "").split(",") if w.strip()]
    return [w for w in lines if w != labelled(repo_state, "base")]


def has_release_lines(repo_state, run_state):
    return bool(release_lines(plan_of_work_item(repo_state, run_state) or {}, repo_state))


def skill_of(step_pattern, plan):
    """Return the skill that the plan's `Steps:` line names for the step
    that step_pattern finds, such as TRACKER_STEP, or None where it names
    none."""
    m = step_pattern.search(plan.get("Steps") or "")
    return m.group(1) if m and m.group(1) != "none" else None


def has_ticket(repo_state, run_state):
    return bool(ticket_of(plan_of_work_item(repo_state, run_state) or {}))


def ticket_templates(repo_state, run_state):
    """Return who closes the ticket: the skill the plan names for the tracker,
    `gh` for a GitHub issue, or nobody for a ticket of another tracker without
    a skill, which is reported and left."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    # The plan's `Steps:` line is asked before the form of the ticket, because
    # a skill closes a ticket by its own rule.
    if skill_of(TRACKER_STEP, plan):
        return ["ticket-skill"]
    github = GITHUB_ISSUE.fullmatch(ticket_of(plan) or "")
    return ["ticket-github" if github else "ticket-other"]


def has_milestones(repo_state, run_state):
    # An unknown count counts as milestones, so that the step reads the
    # milestone of the issue itself.
    return not labelled(repo_state, "milestones").startswith("0 ")


def stop_reason(repo_state, run_state):
    """Return why the merge cannot run on this repository state, or None."""
    if isinstance(repo_state, Stop):
        return repo_state.reason
    # Tracked changes stop the merge, because it checks out and rebases
    # branches, where the build leaves them to the owner.
    if labelled(repo_state, "tracked changes") != "0":
        return ("%s tracked changes in this checkout; the merge checks out and rebases "
                "branches" % labelled(repo_state, "tracked changes"))
    sync = labelled(repo_state, "base vs origin")
    if "fetch failed" in sync:
        return "the fetch failed: %s" % sync
    # In the main checkout, a local base ahead of origin would publish
    # commits nobody reviewed by a fast-forward.
    if "(main)" in labelled(repo_state, "checkout") and not sync.startswith("0 "):
        return "the local base is %s commits ahead of origin; the owner decides" % \
            sync.split(" ")[0]
    if repo_state.by_label.get("plan"):
        return "the units folder could not be read: plan: %s" % repo_state.by_label["plan"][0]
    if not run_plans(repo_state, run_state):
        return "no plan in the units folder has a pull request to merge"
    return None


def stop_values(repo_state, run_state):
    return {"reason": stop_reason(repo_state, run_state)}


def frame_values(repo_state, run_state):
    return {"checkout": labelled(repo_state, "checkout"),
            "github": labelled(repo_state, "github"), "owner": labelled(repo_state, "owner")}


def overrule_word(condition):
    """Return the word by which the option `--overrule` names a condition,
    or None where the owner may not overrule it."""
    return next((w for w, c in OVERRULABLE.items() if c == condition), None)


def pull_line(plan, answer, repo_state):
    """Return the line of one pull request of the run: ready, merged outside,
    waiting with what it waits on, or stopped with its reason and the value
    by which the owner may overrule the stop, and other people's open
    threads."""
    pull = pull_of(plan, repo_state)
    head = "branch %s (#%s)" % (plan.get("Branch"), pull["number"] if pull else "-")
    # The line names other people's open threads in every run, so that the
    # owner sees them. They stop the pull request only where the host
    # requires them resolved, which its merge state shows.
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


def pulls_values(repo_state, run_state):
    """Return a line per pull request of the run, and a line per plan whose
    pull request merged outside the stages and that the run leaves alone."""
    lines = [pull_line(p, a, repo_state) for p, a in judged(repo_state, run_state)]
    run = run_plans(repo_state, run_state)
    lines += ["%s: merged outside the stages; name it to run what is left of it" % slug_of(p)
              for p in repo_state.plans if merged_outside(p, repo_state) and p not in run]
    return {"pulls": bullets(lines), "overrules": run_state.get("overrule") or "none"}


def main_checkout(repo_state):
    # The line reads `<top> (main)` or `<top> (linked, main <main>)`.
    value = labelled(repo_state, "checkout")
    linked = value.partition(" (linked, main ")[2]
    return linked[:-1] if linked else value.rpartition(" (main)")[0]


def work_item_answer(repo_state, run_state):
    """Return the answer of `ready_or_reason` for the work item of the call,
    with the branches of the work items that landed in this run as landing
    before it."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    # A work item stacked on one that waits waits with it, also where `open`
    # recorded it as ready and only `land` found its parent waiting. A
    # parent that `land` found stopped is recorded nowhere, and its child
    # stops at the base condition, because its base never landed.
    waiting = {p.get("Branch") for p in repo_state.plans
               if slug_of(p) in waiting_work_items(repo_state, run_state)}
    if plan.get("Base") in waiting:
        return waits_with_parent(plan["Base"])
    landed = set(listed(run_state, "landed"))
    branches = [p.get("Branch") for p in repo_state.plans if slug_of(p) in landed]
    return ready_or_reason(plan, repo_state, branches, merge_style_of(repo_state, run_state),
                           overrules_of(run_state, run_state.get("work_item") or ""))


def entry_check(answer):
    """Return the entry check of a work item as its steps show it: ready, what
    it waits on, or why it stopped."""
    kind = answer_kind(answer)
    if kind == "ready":
        return "ready"
    if kind == "waiting":
        return "waits on " + answer.detail
    return "stopped: " + answer.detail


def work_item_values(repo_state, run_state):
    """Return the values that the steps of a work item name."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    slug = run_state.get("work_item") or "<work-item>"
    pull = pull_of(plan, repo_state)
    unit = plan.get("unit")
    folder = repo_state.unit_folders.get(unit) or "<unit folder>"
    checks = os.path.join(folder, CHECKS_FOLDER)
    merge = MERGE_STEP.search(plan.get("Steps") or "")
    answer = work_item_answer(repo_state, run_state)
    return {
        "work_item": slug,
        "plan": plan.get("path") or os.path.join(folder, slug + PLAN_SUFFIX),
        "unit_folder": folder,
        "checks_folder": checks,
        "branch": plan.get("Branch") or "<branch>",
        "base": labelled(repo_state, "base"),
        "checkout": labelled(repo_state, "checkout"),
        "pull": ("#%s, head %s, checks %s, merge %s, review %s, title \"%s\"" % (
            pull["number"], pull["sha"], pull["checks"], pull["merge"], pull["review"],
            plan.get("PR title") or "")) if pull else "none open",
        "ready": entry_check(answer),
        "head": pull["sha"] if pull else "none",
        "merge_style": merge_style_of(repo_state, run_state) or "unknown",
        "merge_skill": merge.group(1) if merge else "kt-github",
        "tracker_skill": skill_of(TRACKER_STEP, plan) or "none",
        "ticket": ticket_of(plan) or "none",
        "existing": "yes" if "existing" in (plan.get("Ticket") or "") else "no",
        "release_lines": ", ".join(release_lines(plan, repo_state)) or "none",
        "commit_checks": plan.get("Commit checks") or "none",
        "merged_status": MERGED_STATUS,
        "note_path": os.path.join(main_checkout(repo_state), NOTE_PATH),
        # The value of the note's line ends in `(excluded yes|no|unknown)`.
        "note_excluded": labelled(repo_state, "local note").rpartition("(excluded ")[2]
        .rstrip(")"),
        "github": labelled(repo_state, "github"),
    }


# The build names a unit's worktree `unit-<slug>` in katai's folder of
# worktrees, and the merge finds it by the same name.
WORKTREE_PREFIX = "unit-"


def unit_worktree(repo_state, run_state):
    """Return `<worktrees>/unit-<slug>` of the unit, or None where git lists
    no worktree there."""
    # A run that `open` started without `--unit` holds no unit in its run
    # state until a transition names one. The prefix is then the bare
    # `unit-`, which names no worktree that git lists.
    prefix = WORKTREE_PREFIX + (run_state.get("unit") or "")
    path = os.path.join(labelled(repo_state, "worktrees"), prefix)
    listed_paths = {os.path.realpath(w) for w in repo_state.worktrees or []}
    return path if os.path.realpath(path) in listed_paths else None


def unit_branches(repo_state, unit):
    """Return the branches of the unit's plans, in the order of the plans.
    A plan file without a `Branch:` line names no branch, and adds none."""
    # The repository state holds the plans as `open` read them, also those
    # that a later `cleanup` marked merged.
    return [p.get("Branch") for p in repo_state.plans
            if unit_of_plan(p) == unit and p.get("Branch")]


def unit_values(repo_state, run_state):
    """Return the value that the step `unit-completed` names: the unit."""
    return {"unit": run_state["unit"]}


def worktree_values(repo_state, run_state):
    """Return the values that the step `worktree` names: the unit, its
    worktree and its branches. The guard of the step passes only where git
    lists the worktree."""
    unit = run_state["unit"]
    return {"unit": unit, "worktree": unit_worktree(repo_state, run_state),
            "branches": " ".join(unit_branches(repo_state, unit)) or "none"}


def closing_values(repo_state, run_state):
    """Return the values of the closing lines: what the run landed, the
    units it completed, the kept worktrees, the owner's open pull requests
    and the overrules."""
    pulls = ["#%s %s onto %s, head %s, checks %s, %s open threads of other people" % (
        p["number"], p["head"], p["base"], p["sha"], p["checks"], p["threads"])
        for p in repo_state.pulls or []]
    return {"landed": ", ".join(listed(run_state, "landed")) or "none",
            "units_completed": bullets(listed(run_state, "units_completed")),
            "kept_worktrees": ", ".join(listed(run_state, "kept_worktrees")) or "none",
            "pulls": bullets(pulls), "overrules": run_state.get("overrule") or "none"}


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


def wait_values(repo_state, run_state):
    """Return the values of the closing lines so far, and one line per
    pull request that waits, with what it waits on and the watch that
    reports it: the CI skill of the plan's `Steps:` line for checks, else
    the pull-request skill, and the pull-request skill for a review."""
    # The plans come in the order of `waiting_work_items`: those that `open`
    # recorded as waiting, then those that `land` found waiting.
    plans = [p for s in waiting_work_items(repo_state, run_state)
             for p in repo_state.plans if slug_of(p) == s]
    lines = [wait_line(p, work_item_answer(repo_state, {**run_state, "work_item": slug_of(p)}))
             for p in plans]
    return {**closing_values(repo_state, run_state), "waiting": bullets(lines)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)
WORK_ITEM = Option("work-item", value=None, optional=False)
MERGE_STYLE = Option("merge-style", value=None, optional=False)
# The owner's earlier pick of pull requests, which the command carries where
# the call gave one, so that naming the unit does not drop it.
KEEP_SELECTION = Option("selection", value=None, optional=True)
# The owner's pick of the pull requests to merge, which `open` narrows the
# run to.
PICKED = Option("selection", value=None, optional=False)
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


def go_on(label="the work item is done"):
    """Return the transitions of the end of a work item: the next work item, the
    worktree of a completed unit, the wait for the pull requests that wait,
    or the closing lines."""
    return (StepTransition(label + ", and the next pull request lands", "merge-style", (WORK_ITEM,),
                           to_next("merge-style")),
            StepTransition(label + ", and the next plan merged outside the stages", "outside",
                           (WORK_ITEM,), to_next("outside")),
            StepTransition(label + ", and the run completed a unit", "worktree", (UNIT,), to_unit),
            StepTransition(label + ", and only pull requests that wait are left", "wait", (),
                           nothing_left(SOME_WAIT)),
            StepTransition(label + ", and nothing is left", "closing", (),
                           nothing_left(NONE_WAIT)))


def same_run(repo_state, run_state):
    """Return the owner's pick, the unit and the overrules of the run, for a
    transition that opens the run again."""
    return {"selection": run_state.get("selection"), "unit": run_state.get("unit"),
            "overrule": run_state.get("overrule")}


def new_overrule(repo_state, run_state):
    """Return the owner's pick and the unit of the run, for the transition that
    opens the run again with one more overrule, which the owner's words
    give: the overrules that the run holds, then `<overrule>` for the
    session to fill in."""
    held = listed(run_state, "overrule")
    # Without an overrule held, the option shows as `<overrule>` by itself.
    return {"selection": run_state.get("selection"), "unit": run_state.get("unit"),
            "overrule": ",".join(held + ["<overrule>"]) if held else None}


# The transition of a step that shows stopped pull requests, where the owner
# overrules a failed check in words. It is offered in every run. The run state
# does not record a stop that `land` finds on its fresh read, so no option
# values function could tell whether one exists.
OVERRULED = StepTransition("the owner overruled a stop", "open",
                           (KEEP_SELECTION, KEEP_UNIT, OVERRULE), new_overrule)


def spans_units(repo_state, run_state):
    """Return whether the plans of the run name more than one unit and the
    call named none."""
    return (len({unit_of_plan(p) for p in run_plans(repo_state, run_state)}) > 1
            and not run_state.get("unit"))


# The steps stand in the order the stage runs them, which `first_enabled`
# follows to skip a step whose guard fails for the run.
STEPS = {
    "stop": StepDefinition("the stage cannot run here", fixed_templates("stop"), stop_values, (),
                           None),
    "pulls": StepDefinition("the pull requests of this run", fixed_templates("pulls"),
                            pulls_values, (
        StepTransition("the owner named the unit", "open", (UNIT, KEEP_SELECTION),
                       lambda repo_state, run_state:
                       {"unit": None} if spans_units(repo_state, run_state) else None),
        StepTransition("the owner picked which pull requests to merge", "open", (PICKED,),
                       lambda repo_state, run_state: {"selection": None}),
        StepTransition("the first pull request lands", "merge-style", (WORK_ITEM,),
                       when_first("ready")),
        StepTransition("the first plan merged outside the stages", "outside", (WORK_ITEM,),
                       when_first("outside")),
        StepTransition("no pull request is ready, and one waits", "wait", (),
                       none_ready(SOME_WAIT)),
        StepTransition("no pull request is ready, and none waits", "closing", (),
                       none_ready(NONE_WAIT)),
        OVERRULED,
    ), None),
    "merge-style": StepDefinition("ask the merge style", fixed_templates("merge-style", "facts"),
                                  work_item_values, (
        StepTransition("the owner answered the merge style", "land", (WORK_ITEM, MERGE_STYLE),
                       same_call),
    ), lacks_merge_style),
    "land": StepDefinition("land the pull request", land_templates, work_item_values, (
        StepTransition("the pull request landed", "release-lines", (WORK_ITEM,), same_call),
    ) + go_on("the fresh read stopped this pull request or found it waiting"), None),
    "release-lines": StepDefinition("carry it to its release lines",
                                    fixed_templates("release-lines"), work_item_values, (
        StepTransition("each release line took it or stopped", "builds", (WORK_ITEM,), same_call),
    ), has_release_lines),
    "builds": StepDefinition("make sure the builds run", fixed_templates("builds"),
                             work_item_values, (
        StepTransition("the builds run", "ticket", (WORK_ITEM,), same_call),
    ), None),
    "outside": StepDefinition("merged outside the stages", fixed_templates("outside"),
                              work_item_values, (
        StepTransition("what is left of it runs", "ticket", (WORK_ITEM,), same_call),
    ), None),
    "ticket": StepDefinition("close the ticket", ticket_templates, work_item_values, (
        StepTransition("the ticket is closed or left", "cleanup", (WORK_ITEM,), same_call),
    ), has_ticket),
    "cleanup": StepDefinition("mark the plan merged", fixed_templates("cleanup"),
                              work_item_values, (
        StepTransition("the plan reads merged", "milestone", (WORK_ITEM,), same_call),
        StepTransition("the plan keeps `reviewed`, with its rows listed to the owner",
                       "milestone", (WORK_ITEM, KEPT), same_call),
    ), None),
    "milestone": StepDefinition("close a completed milestone", fixed_templates("milestone"),
                                work_item_values, go_on(), has_milestones),
    "after": StepDefinition("go on", fixed_templates("after"), work_item_values, go_on(), None),
    "worktree": StepDefinition("remove the unit's worktree", fixed_templates("worktree"),
                               worktree_values, (
        StepTransition("the worktree is removed", "unit-completed", (UNIT,), same_call),
        StepTransition("git refused, because the worktree holds changes", "unit-completed",
                       (UNIT, KEPT_WORKTREE), same_call),
    ), lambda repo_state, run_state: unit_worktree(repo_state, run_state) is not None),
    # A call of this step adds its unit to the value `units_completed` of the
    # run state in `with_call_run_state`, so that the closing lines name it,
    # and the step goes on to the next completed unit, the wait or the closing
    # lines. It has no guard, so it prints for every completed unit, also one
    # without a worktree, which the step `worktree` leaves out.
    "unit-completed": StepDefinition("the unit is complete", fixed_templates("unit-completed"),
                                     unit_values, (
        StepTransition("the run completed another unit", "worktree", (UNIT,), to_unit),
        StepTransition("no unit is left, and pull requests wait", "wait", (),
                       nothing_left(SOME_WAIT)),
        StepTransition("no unit is left", "closing", (), nothing_left(NONE_WAIT)),
    ), None),
    "wait": StepDefinition("wait for the pull requests that wait",
                           fixed_templates("closing", "wait"), wait_values, (
        StepTransition("a watcher reported", "open", (KEEP_SELECTION, KEEP_UNIT, KEEP_OVERRULE),
                       same_run),
        OVERRULED,
    ), None),
    # The closing lines end the run's turn, unless the owner overrules a
    # stop. The merge is the last stage of a unit and hands nothing over.
    "closing": StepDefinition("the closing lines", fixed_templates("closing"), closing_values, (
        OVERRULED,
    ), None),
}
OPEN_OPTIONS = (KEEP_SELECTION, KEEP_UNIT, KEEP_OVERRULE)
# The steps of a completed unit take the unit, the steps that act on the
# whole run need neither, and every other later step takes the work item.
UNIT_STEPS = ("worktree", "unit-completed")
RUN_STEPS = ("wait", "closing")


def first_enabled(name, repo_state, run_state):
    """Return name where the guard of its step passes for this run, else the
    first step after it, in the order of STEPS, whose guard passes. A step
    without a guard always passes.

    Raises StepError where no step from name on passes.
    """
    names = list(STEPS)
    for n in names[names.index(name):]:
        if STEPS[n].guard is None or STEPS[n].guard(repo_state, run_state):
            return n
    raise StepError("no step from %s on has a guard that the run passes" % name)


def first_step(repo_state, run_state):
    return "stop" if stop_reason(repo_state, run_state) else "pulls"


# ---------------------------------------------------------------------------
# Printing a step
# ---------------------------------------------------------------------------

def command(script, target, options):
    """Return the shell line of a call that names target."""
    words = ['python3 "%s" %s' % (script, target)]
    for o in options:
        # A value of the owner's words may hold a space, and stays one word.
        word = "--%s %s" % (o.name, shlex.quote(o.value) if o.value else "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def transition_lines(step, repo_state, run_state, script):
    """Return the line of each transition of a step that its option values
    function offers. A line ends with the command of the step the transition
    leads to, or of the first enabled step after it where the guard of that
    step fails. The command carries the work item or the unit that the option
    values function gave."""
    lines = []
    for transition in step.transitions:
        values = transition.values(repo_state, run_state)
        if values is None:
            continue
        next_run_state = {**run_state, **{k: v for k, v in values.items() if v}}
        # A transition that leads to `open` names it as it is, because `open`
        # is no step of the stage's definition and prints the first step
        # itself.
        name = (transition.to if transition.to == "open"
                else first_enabled(transition.to, repo_state, next_run_state))
        options = []
        for opt in transition.options:
            # A transition's values are keyed as the run state is, because
            # they are laid over it, so `--work-item` finds its value under
            # `work_item`. The run state's selection fills the option where
            # the transition's values give none, so that naming the unit does
            # not drop the owner's selection.
            value = values.get(key_of(opt.name)) or (
                run_state.get("selection") if opt.name == KEEP_SELECTION.name else None)
            # An optional option without a value is left out, such as the
            # owner's earlier selection where the call carried none. An option
            # that the transition needs shows as `<name>` for the session to
            # fill in.
            if opt.optional and not value:
                continue
            options.append(opt._replace(value=value, optional=opt.optional and not value))
        lines.append("- %s: `%s`" % (transition.label, command(script, name, options)))
    return lines


def render_step(name, repo_state, run_state, texts, script):
    """Return a step as it is printed: its title, its templates filled with
    the template values, and one line per transition with its command.

    Raises StepError when a template has no file in the steps folder, or
    holds a placeholder that the step gives no value.
    """
    step = STEPS[name]
    template_values = step.template_values(repo_state, run_state)
    templates = step.templates(repo_state, run_state)
    missing = [template for template in templates if template not in texts]
    if missing:
        raise StepError("no template %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[template].strip("\n"), template_values)
                       for template in templates)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    lines = transition_lines(step, repo_state, run_state, script)
    if lines:
        text += "\n## Next\n\n" + "\n".join(lines) + "\n"
    return text


def printed_name(target, repo_state, run_state):
    return first_step(repo_state, run_state) if target == "open" else target


def printed(target, repo_state, run_state, texts, script):
    """Return what one call prints, with the frame above the first step of a
    run where it applies."""
    name = printed_name(target, repo_state, run_state)
    text = render_step(name, repo_state, run_state, texts, script)
    if target == "open" and name not in FRAMELESS:
        frame = fill(texts["frame"].strip("\n"), frame_values(repo_state, run_state))
        text = frame + "\n\n" + text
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
    """Return the repository state and the run state that the run file holds.

    Raises StepError that names `open` when no stage was opened in this
    checkout, or when the file holds other keys or fields.
    """
    try:
        with open(path) as f:
            data = json.load(f)
    except FileNotFoundError:
        raise StepError("no run of %s in this checkout; run `open` first" % STAGE)
    except ValueError as e:
        raise StepError("the run file %s is no JSON (%s); run `open` again" % (path, e))
    try:
        return from_json(data["repo_state"]), data["run_state"]
    # A run file of another version of this script holds other keys and other
    # fields.
    except (KeyError, TypeError, AttributeError) as e:
        raise StepError("the run file %s cannot be read (%s); run `open` again" % (path, e))


def checked_call(repo_state, run_state, target):
    """Refuse a call whose work item is not one of the run's plans, or whose unit
    is not the unit of any plan in the repository state. The steps that act
    on the whole run, `wait` and `closing`, carry neither.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage in this checkout.
    """
    if target in UNIT_STEPS:
        if run_state.get("unit") not in {unit_of_plan(p) for p in repo_state.plans}:
            raise StepError("the run in this checkout holds no unit %s; run `open` to start "
                            "again" % run_state.get("unit"))
    elif target not in RUN_STEPS and run_state.get("work_item") not in [
            slug_of(p) for p in run_plans(repo_state, run_state)]:
        raise StepError("the run in this checkout holds no work item %s; run `open` to "
                        "start again" % run_state.get("work_item"))


def write_run(path, repo_state, run_state):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump({"repo_state": to_json(repo_state), "run_state": run_state}, f)


def read_texts(folder):
    texts = {}
    for name in os.listdir(folder):
        if name.endswith(".md"):
            with open(os.path.join(folder, name)) as f:
                texts[name[: -len(".md")]] = f.read()
    return texts


def allowed_options(target):
    """Return the names of the options that a call that names target may
    carry."""
    if target == "open":
        return {o.name for o in OPEN_OPTIONS}
    # The kept plan's option reaches `after` too, where the guard of the
    # milestone step fails.
    kept = {"kept"} if target in ("milestone", "after") else set()
    # Only `open` takes the selection, which a transition back to `open`
    # shows.
    return {UNIT.name if target in UNIT_STEPS else WORK_ITEM.name} | kept | {
        o.name for s in STEPS.values() for transition in s.transitions
        if transition.to == target for o in transition.options
        if o.name != KEEP_SELECTION.name}


def parse_args(argv):
    """Parse the target and its `--<option> <value>` options, and refuse a
    call that no step prints.

    Returns the target and the run state of the call, each value under the key
    of its option.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    target, rest = argv[0], argv[1:]
    if target != "open" and (target not in STEPS or target in INTERNAL_STEPS):
        raise StepError("no step %s that a call names" % target)
    allowed = allowed_options(target)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<option> <value>` pairs")
    call_run_state = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (target, name))
        call_run_state[key_of(name[2:])] = value
    # A step of a unit needs `--unit`, and every other step needs
    # `--work-item`, apart from `open` and the steps of the whole run, which
    # need neither. The run state keeps an option's value under the key that `key_of` gives
    # the option's name, so the test reads that key.
    needed = UNIT.name if target in UNIT_STEPS else WORK_ITEM.name
    if (target != "open" and target not in RUN_STEPS
            and not call_run_state.get(key_of(needed))):
        raise StepError("the step %s needs `--%s <slug>`" % (target, needed))
    return target, call_run_state


def with_call_run_state(run_state, call_run_state, target):
    """Return the recorded run state with the values of a call laid over it:
    the owner's merge style kept for its work item, the work item of a step
    after `cleanup` added to the work items done, and the unit of
    `unit-completed` added to the units completed.

    Raises StepError where the merge style of the call is not one that the
    stage takes.
    """
    run_state = {**run_state, **call_run_state}
    if "merge_style" in run_state:
        if not valid_style(run_state["merge_style"]):
            raise StepError("--merge-style is one of %s" % ", ".join(sorted(STYLE_TEMPLATES)))
        key = merge_style_key(run_state["work_item"])
        run_state[key] = valid_style(run_state.pop("merge_style"))
    # The steps after `cleanup` count its work item as done, so that their
    # transitions see the unit it completed, unless `cleanup` kept the plan.
    kept = run_state.pop("kept", None)
    if target in ("milestone", "after") and not kept \
            and run_state["work_item"] not in listed(run_state, "cleaned"):
        run_state["cleaned"] = ",".join(listed(run_state, "cleaned") + [run_state["work_item"]])
    # `unit-completed` counts its unit as completed, so that its transitions
    # see which units are left.
    if target == "unit-completed" and run_state["unit"] not in listed(run_state,
                                                                      "units_completed"):
        run_state["units_completed"] = ",".join(
            listed(run_state, "units_completed") + [run_state["unit"]])
    return run_state


def with_found_wait(repo_state, run_state, target):
    """Return the run state with the work item of a `land` whose fresh read
    finds its pull request waiting added to the waiting work items."""
    # The transitions of `land` read the waiting work items, so the work item
    # is added before the step prints. Its transitions then lead to the step
    # `wait`, which watches it, where no other work item is left to land.
    waiting = listed(run_state, "waiting")
    if target != "land" or run_state["work_item"] in waiting \
            or not isinstance(work_item_answer(repo_state, run_state), Waiting):
        return run_state
    return {**run_state, "waiting": ",".join(waiting + [run_state["work_item"]])}


def run_state_to_record(name, run_state):
    """Return the run state that the run file keeps after the step name
    printed.

    A `release-lines`, `builds` or `ticket` step records its work item as
    landed.
    A call that names a kept worktree, which only the transition "git
    refused" of `worktree` carries, adds it to the kept worktrees.
    """
    def add(key, value):
        held = listed(run_state, key)
        return ",".join(held + ([value] if value not in held else []))
    added = {}
    if name in ("release-lines", "builds", "ticket") and run_state.get("work_item"):
        added["landed"] = add("landed", run_state["work_item"])
    # The kept worktree reaches the closing lines through the run file, so
    # that a session whose conversation was cleared still names it.
    kept = run_state.get("kept_worktree")
    if kept:
        # The run state keeps a list as words joined by commas, so a path that
        # holds a comma would show as two entries in the closing lines.
        added["kept_worktrees"] = add("kept_worktrees", kept)
    # The call's own value of the run state goes, so that the next call does
    # not add it again. The parsed overrules go too, because the run file
    # keeps their text.
    return {k: v for k, v in {**run_state, **added}.items()
            if k not in ("kept_worktree", "overrules")}


def with_fresh(repo_state, pulls, heads):
    """Return the repository state with the pull requests and the heads of the
    local branches of a fresh read."""
    branches = [{**b, "head": heads.get(b["name"])} for b in repo_state.branches or []]
    return repo_state._replace(pulls=pulls, branches=branches)


def main(argv=None, cwd=None, home=None, read=repo_state_or_stop, fresh=read_fresh):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-merge: <reason>` on stderr when the call is
    refused, the step cannot be printed, GitHub cannot be read again, a
    version of the unit's files cannot be kept, or the run file cannot be
    written. read reads the repository state and fresh reads
    the open pull requests and the local heads again, and a test passes
    functions of its own.
    """
    # `open` reads the repository state from the repository, and every later
    # call reads it from the run file.
    #
    # 1. We get the repository state and the run state recorded so far, and
    #    parse the owner's overrules once per call, where they enter it: from
    #    the option of `open`, or from the run file.
    # 2. A step that judges a pull request replaces the pull requests and the
    #    local heads by a fresh read. A read that fails prints one line, and
    #    the run file stays as it was, so the same command runs it again.
    # 3. We lay the run state of this call over the recorded one. A `land`
    #    whose fresh read finds its pull request waiting adds its work item to
    #    the waiting work items, because the transitions of the step read them.
    # 4. We keep the versions of the unit's files before the session acts on
    #    this step, so that the version holds the files as the earlier step
    #    left them. Each call of a work item's steps names `--work-item`, so it
    #    finds the unit. The calls that name neither, such as `wait`, `closing` and
    #    an `open` without `--unit`, lead to no write into a unit's folder,
    #    so there is nothing for them to keep.
    #    A copy that fails prints one line, because a call that went on would
    #    lose the version.
    # 5. We put the step together and record the run state, or remove the run
    #    file where the step stops the run.
    # 6. We print the step only after the run file is written.
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    script = invoked_path(sys.argv[0])
    try:
        target, call_run_state = parse_args(sys.argv[1:] if argv is None else argv)
        path = run_path(checkout_top(cwd), home)

        # 1. get the repository state
        if target == "open":
            repo_state, run_state = read(cwd, home), {}
            call_run_state = with_overrules(call_run_state)
            if not stop_reason(repo_state, call_run_state):
                order = order_of(repo_state, call_run_state)
                run_state = {"order": ",".join("%s:%s" % e for e in order)}
        else:
            repo_state, recorded = read_run(path)
            run_state = with_overrules(recorded)

        # 2. read GitHub again
        if target in FRESH_STEPS:
            found, reason = fresh(cwd, home)
            if found is None:
                raise StepError("GitHub could not be read again (%s); run the same command "
                                "again" % reason)
            repo_state = with_fresh(repo_state, *found)

        # 3. lay the call over the run state
        run_state = with_call_run_state(run_state, call_run_state, target)
        if target != "open":
            checked_call(repo_state, run_state, target)
        run_state = with_found_wait(repo_state, run_state, target)

        # 4. keep the versions
        # A stop of `open` holds no plans, so it has no unit folder.
        if not isinstance(repo_state, Stop):
            keep_unit_versions(repo_state, run_state, target)

        # 5. put the step together and record it
        text = printed(target, repo_state, run_state, read_texts(STEPS_FOLDER), script)
        name = printed_name(target, repo_state, run_state)
        if name == "stop" and os.path.exists(path):
            os.remove(path)
        elif name != "stop":
            write_run(path, repo_state, run_state_to_record(name, run_state))
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 6. print
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
