#!/usr/bin/env python3
"""Print one step of the build stage of katai per call.

    step.py open [--selection WORDS] [--unit SLUG]
    step.py <step> --work-item SLUG --unit SLUG [--merge-style STYLE]

The stage's definition, STEPS, is a state machine: it maps each step to the
definition of that step, a StepDefinition, which holds the templates of its
text, its transitions and, for a step that a run may skip, a guard. The rest
of the script is the step engine, which answers a call from the definition.

`open` reads the repository state and keeps it, with the run state, in a run
file of the unit. The run state is what a run keeps from call to call: the
options that its calls gave, and what the script records after a step. `open`
then prints the work items of the run in landing order, each with where its
build starts, or a stop. A work item is one piece of work of a unit, with one
plan, one branch and one pull request. Where the plans of the run name several
units, it asks which one and keeps no run file. Every later call names the step
that the last one ended with and the work item it is for, and prints that step.
A step's text is put together from its templates, the files in `steps/`, and it
ends with the command of each transition, each for the work item it leads to. A
step whose guard fails for the work item, such as the question for the merge
style of a plan that names one, is left out, and the command names the first
enabled step after it.

A call that cannot be printed, such as a step that no transition leads to,
exits 2 with one line `kt-build: <reason>` on stderr and leaves the run file
as it was.
"""

import datetime
import hashlib
import json
import os
import re
import shlex
import sys
from collections import namedtuple

from repo_state import (CHECKS_FOLDER, PLAN_HEADER_LINES, PLAN_SUFFIX, STANDARDS,
                        STATE_FOLDER, UNITS_FOLDER, RepoState, Stop,
                        fresh_pulls, from_json, git_out, header_key, label_values,
                        plan_header, main_checkout_in, parse_worktrees, read_tree,
                        repo_state_or_stop, runner, to_json, tree_lines)
# `repo_state` puts the scripts folder of kt-standards on the path.
import handover_tools  # noqa: E402
import unit_versions  # noqa: E402

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
SKILL = os.path.dirname(SCRIPTS)
STEPS_FOLDER = os.path.join(SKILL, "steps")
# The stage has the name of the skill's folder, which is the name the owner
# types.
STAGE = os.path.basename(SKILL)
# The run files of every repository lie in one folder of katai's state folder.
RUNS = STATE_FOLDER + ("runs",)
# The unit's record is `postmortem.md` in the unit's folder. The build writes
# it with `Status: waiting` once every plan of the unit reads reviewed, and
# the postmortem writes it again with `Status: recorded`. The postmortem
# stage finds a waiting unit by the first status, and the seed names
# `kt-postmortem <unit>` for it. `WAITING_STATUS` has its home here, and the
# other two names have theirs in the postmortem's repo_state.py. Tests pin them.
RECORD_FILE = "postmortem.md"
WAITING_STATUS = "waiting"
RECORDED_STATUS = "recorded"
# Any text between two pairs of braces counts as a placeholder, so that a
# misspelled one is refused and not printed.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# The steps that print without the frame.
FRAMELESS = ("stop",)
# The steps that only `open` reaches, so that no call may name them.
INTERNAL_STEPS = ("stop", "work-items")
# The two reviews of a pull request: the step `how-it-works` follows one input
# through its code, and then the step `review` walks its diff.
REVIEW_STEPS = ("how-it-works", "review")
# The steps that judge a pull request, and so read the owner's pull requests
# again before they print. The two reviews and the message show the owner the
# checks and the review state of each pull request, which may have changed
# since the stage opened.
FRESH_STEPS = REVIEW_STEPS + ("message",)
# The folder of a unit's worktree in katai's folder of worktrees is the unit's
# slug after this prefix. The release picks of the github skill name theirs
# `<n>-<release>`, and a slug such as `42-hotfix` could meet such a name.
WORKTREE_PREFIX = "unit-"
# Where the build of a work item starts. BRANCH and CI name the step that the
# work item's build starts at, and the question for the merge style comes
# before `branch` where the plan names no style. REVIEW is the start of a work
# item whose pull request waits for its reviews, and its first step is
# `how-it-works`, which comes before the step `review`. HALTED, MERGED and PAST
# say why the run builds nothing of the work item. PAST is the start of a work
# item whose plan reads `reviewed` and whose head is not red.
BRANCH, CI, REVIEW, HALTED, MERGED, PAST = "branch", "ci", "review", "halted", "merged", "past"
# The plan's `Status:` once the owner approved the plans, which the plan
# stage writes, and once the owner approved the build review of its pull
# request, which this stage writes.
APPROVED_STATUS, REVIEWED_STATUS = "approved", "reviewed"
Start = namedtuple("Start", "at reason")
# Every work item whose build ran or runs in this stage gets a review, bottom of
# a stack first.
REVIEWED = (BRANCH, CI, REVIEW)
# The words of GitHub for checks whose runs are still going, and for checks
# that ended red.
RUNNING = ("PENDING", "EXPECTED")
RED = ("FAILURE", "ERROR")
# The skills that a plan's `Steps:` line names for CI and for the pull
# requests.
CI_STEP = re.compile(r"\bCI\s+([^,\s]+)")
PULL_REQUEST_STEP = re.compile(r"\bpull requests\s+([^,\s]+)")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of a transition. A value of None stands for one
# that the run fills in, such as the work item's slug, or one that the session
# fills in, which `command` prints as `<name>`. An optional option may be left
# out.
Option = namedtuple("Option", "name value optional")
# One way a step can end: `label` is the text that the session matches against
# how the step ended, `to` the step it leads to or `open`, `options` the
# options of its command, and `work_item_of` the function that names the work
# item the command is for. A transition whose function names no work item is
# not printed.
StepTransition = namedtuple("StepTransition", "label to options work_item_of")
# The definition of one step of the stage's definition: `title` is its title,
# `templates` the function that gives the names of the templates of its text in
# order, `template_values` the function that gives the value of each
# placeholder in them, `transitions` its transitions, and `guard` the function
# that says whether the step is part of the run for the work item, or None for a
# step that always is. A step without transitions ends the stage's turn.
StepDefinition = namedtuple("StepDefinition",
                            "title templates template_values transitions guard")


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


def unit_of_plan(plan):
    """Return the unit of a plan: the slug in the name of the unit folder it
    lies in, `a` for `0001-a`."""
    return plan["unit"]


def folder_of_unit(repo_state, unit):
    """Return the folder of the unit, the folder that its plans lie in, or
    None where no plan of the repository state has the unit."""
    # The read takes all plans of a unit from one folder, the newest of the
    # unit's slug, so the first plan's folder is the folder of every plan.
    return next((os.path.dirname(p["path"]) for p in repo_state.plans
                 if unit_of_plan(p) == unit), None)


def unit_folder(repo_state, unit):
    """Return the folder of the unit for a printed step, or `<unit folder>`
    where no plan of the repository state has the unit."""
    return folder_of_unit(repo_state, unit) or "<unit folder>"


def keep_unit_versions(repo_state, run_state, target):
    """Keep the versions of the files of the run's unit for a call of target,
    where the unit's folder exists, and return the name of the version
    folder, or None where the call kept none. Raises OSError where a file
    cannot be read or copied."""
    folder = folder_of_unit(repo_state, unit_of_run(repo_state, run_state))
    # A RepoState that comes from the run file of an earlier call may name a
    # folder that the owner has removed since.
    if folder is None or not os.path.isdir(folder):
        return None
    return unit_versions.keep_versions(folder, STAGE, target)


def ticket_of(plan):
    """Return the ticket of a plan without the word `existing`, or None."""
    ticket = (plan.get("Ticket") or "none").replace(" existing", "")
    return None if ticket == "none" else ticket


# ---------------------------------------------------------------------------
# The work items of the run
# ---------------------------------------------------------------------------

def named_by(plan, words):
    """Return whether one of the owner's words names the plan: its ticket, its
    branch, its slug or its unit."""
    names = {ticket_of(plan), plan.get("Branch"), slug_of(plan), unit_of_plan(plan)} - {None}
    return any(w in names for w in words)


def run_plans(repo_state, run_state):
    """Return the plans of the run. Without words, they are the approved and
    the reviewed plans. The word `all` takes every plan, and other words take
    the plans they name. Where the call names a unit, only that unit's plans
    stay."""
    words = [w for w in re.split(r"[\s,]+", run_state.get("selection", "")) if w]
    if not words:
        # A reviewed plan stays in the run, so that its work item is listed as
        # past the build and a later call for it is a work item of the run.
        plans = [p for p in repo_state.plans
                 if p.get("Status") in (APPROVED_STATUS, REVIEWED_STATUS)]
    elif "all" in words:
        plans = list(repo_state.plans)
    else:
        plans = [p for p in repo_state.plans if named_by(p, words)]
    unit = run_state.get("unit")
    return [p for p in plans if not unit or unit_of_plan(p) == unit]


def landing_order(plans):
    """Return (the plans so that each comes after the plan whose branch its
    `Base:` names, the plans whose bases lead back to themselves)."""
    # A topological sort in rounds: each round places every plan whose base
    # is outside the run or already placed, so a placed plan never comes
    # before its base.
    by_branch = {p.get("Branch"): p for p in plans}
    ordered, placed = [], set()
    while True:
        # A base that no plan of the run has counts as landed in the order,
        # so a work item stacked on a branch that is already pushed orders like
        # a work item on the base. `start_of` asks that such a branch is in this
        # clone.
        ready = [p for p in plans if p["file"] not in placed
                 and (p.get("Base") not in by_branch
                      or by_branch[p.get("Base")]["file"] in placed)
                 and p.get("Base") != p.get("Branch")]
        if not ready:
            break
        for p in ready:
            ordered.append(p)
            placed.add(p["file"])
    # What is left has no place: a plan whose `Base:` names its own branch,
    # or a ring of plans, or a plan stacked on one of these.
    return ordered, [p for p in plans if p["file"] not in placed]


def pull_of(branch, repo_state):
    """Return the open pull request whose head is the branch, or None."""
    return next((p for p in repo_state.pulls or [] if p["head"] == branch), None)


def worktree_of(repo_state, run_state):
    """Return the folder where the run's unit is built, or None where two
    checkouts hold branches of the unit or the run has no unit yet."""
    unit = unit_of_run(repo_state, run_state)
    if unit is None:
        return None
    # Every plan of the unit counts, also one that the owner's words leave
    # out, so that each call of the run finds the same folder.
    names = {p.get("Branch") for p in repo_state.plans if unit_of_plan(p) == unit}
    # Two spellings of one folder, such as through a link, count as one
    # checkout, and the folder keeps the spelling that git listed.
    held = {os.path.realpath(b["worktree"]): b["worktree"] for b in repo_state.branches or []
            if b["name"] in names and b["worktree"]}
    if len(held) > 1:
        return None
    # git refuses a second worktree on a branch that a checkout holds, so a
    # unit begun in a checkout, such as the main one, is built there.
    if held:
        return next(iter(held.values()))
    # A folder of worktrees that the read could not give stops the run in
    # `stop_reason`, before any step uses this path.
    return os.path.join(labelled(repo_state, "worktrees"), WORKTREE_PREFIX + unit)


def start_of(plan, repo_state, worktree, run_branches=()):
    """Return where the build of the plan's work item starts, with the reason
    where it does not start. worktree is the folder of the unit's build, and
    run_branches are the branches of the run's plans, which the run may cut
    before this one."""
    # The first case that applies returns. The statuses come before the
    # branch is read, and for a reviewed plan the function reads only the
    # checks of its pull request. A branch that two plans name or that another
    # checkout holds comes before its pull request, and the checks come
    # before the review, each for the reason in the note at its case. A
    # branch that the unit's worktree holds goes on, because the step script
    # switches that worktree from branch to branch.
    name = plan.get("Branch")
    pull = pull_of(name, repo_state)
    # A reviewed plan is tested first, because its build is over. A red head,
    # red before or after the approval, goes on to its CI and a new review,
    # and a running head stays past the build until a later run reads it.
    if plan.get("Status") == REVIEWED_STATUS and not (pull and pull["checks"] in RED):
        return Start(PAST, "the owner approved its build review, and it waits for the "
                           "merge, which the build opens once the unit is ready")
    # Nothing of a plan that is neither approved nor reviewed, such as a
    # draft, is built.
    if plan.get("Status") not in (APPROVED_STATUS, REVIEWED_STATUS):
        return Start(HALTED, "the plan is not approved")
    # A branch that a second plan names is a stop before anything of the
    # branch is read, because no step can tell the two work items apart.
    if sum(1 for p in repo_state.plans if p.get("Branch") == name) > 1:
        return Start(HALTED, "two plans name the branch %s; the owner decides" % name)
    if repo_state.branches is None or repo_state.pulls is None:
        return Start(HALTED, "the branches or the pull requests could not be read")
    branch = next((b for b in repo_state.branches if b["name"] == name), None)
    # A branch that another checkout holds is tested before its pull request,
    # because the step script cannot switch the unit's worktree to it. A run
    # that still asks which unit knows no worktree.
    if branch and branch["worktree"] and worktree and \
            os.path.realpath(branch["worktree"]) != os.path.realpath(worktree):
        return Start(HALTED, "the worktree %s holds the branch %s" % (branch["worktree"], name))
    # The checks of an open pull request are tested before its review,
    # because a head whose runs are still going or ended red is watched or
    # fixed and not reviewed, and one on which nothing ran stops.
    if pull:
        if pull["checks"] in RUNNING + RED:
            return Start(CI, "pull request #%s, checks %s" % (pull["number"], pull["checks"]))
        # A head without checks stops only where the repository shows a CI
        # that should have run. Without a CI it goes to the review, and so
        # does a head whose CI could not be read, whose review shows the
        # owner its checks as none.
        ci = labelled(repo_state, "ci")
        if pull["checks"] == "none" and ci != "none" and not ci.startswith("unknown"):
            return Start(HALTED, "nothing ran for the head of pull request #%s, though the "
                                 "repository has CI" % pull["number"])
        return Start(REVIEW, "pull request #%s, checks %s" % (pull["number"], pull["checks"]))
    state_of = branch["state"] if branch else "no pull request"
    # An open pull request that the read of open pull requests did not hold,
    # as for an owner with more of them than it reads, is no branch to cut
    # again.
    if state_of == "open":
        return Start(HALTED, "its pull request #%s is open, and the read of the open pull "
                             "requests did not hold it" % branch["number"])
    if state_of == "merged":
        return Start(MERGED, "merged outside the stages as #%s; the owner types `kt-merge %s`, "
                             "which runs what is left" % (branch["number"], branch["number"]))
    if state_of == "closed":
        return Start(HALTED, "its pull request #%s is closed; the owner decides"
                     % branch["number"])
    if state_of == "unknown":
        return Start(HALTED, "the state of its pull request could not be read")
    if branch and branch["local"]:
        return Start(HALTED, "the branch exists without a pull request, so an earlier session "
                             "landed part of it; the owner decides")
    # A branch is cut at the head of the branch it stacks on, so that branch
    # is in this clone, or a plan of the run cuts it first.
    base = plan.get("Base")
    local = {b["name"] for b in repo_state.branches if b["local"]}
    if base != labelled(repo_state, "base") and base not in local | set(run_branches):
        return Start(HALTED, "the branch it stacks on, %s, is not in this clone" % base)
    return Start(BRANCH, "no branch yet")


def work_items_of(repo_state, run_state):
    """Return (each plan of the run in landing order with its start, the
    plans whose bases lead back to themselves)."""
    ordered, cycles = landing_order(run_plans(repo_state, run_state))
    worktree = worktree_of(repo_state, run_state)
    branches = [p.get("Branch") for p in ordered]
    return [(p, start_of(p, repo_state, worktree, branches)) for p in ordered], cycles


def plan_of_work_item(repo_state, run_state):
    """Return the plan of the work item the call is for, or None."""
    return next((p for p in repo_state.plans if slug_of(p) == run_state.get("work_item")), None)


# ---------------------------------------------------------------------------
# The work item each transition is for
# ---------------------------------------------------------------------------

def current(repo_state, run_state):
    return run_state.get("work_item")


def built_key(work_item):
    """Return the key of the run state that says the run reached the CI of the
    work item's pushed head."""
    return "built_" + work_item


def starts_of(repo_state, run_state):
    """Return each work item of the run in landing order with where its build
    started, as `open` recorded it, or as the repository state gives it before
    `open` records it. A work item whose CI this run reached counts at REVIEW,
    because nothing of it is left to build, and its pull request waits for its
    reviews."""
    # The starts are recorded at `open`, because a review writes the pull
    # requests of a fresh read into the run file, and a work item that this run
    # pushed would then start at its review or stop on a head that no check
    # has reached yet.
    if "starts" in run_state:
        recorded = [tuple(e.split(":", 1)) for e in run_state["starts"].split(",") if e]
    else:
        work_items, _ = work_items_of(repo_state, run_state)
        recorded = [(slug_of(p), s.at) for p, s in work_items]
    # Say the run built work items a and b, and the owner asks for changes on
    # a's review. The redirect leads to a's CI, and b's recorded start still
    # reads `branch`, or `ci` where b's pull request was open at `open`. Counted
    # at either, b would be built or watched again. A head of b that ends red
    # later is handled by the CI watch, as the step `ci` says, and the next
    # `open` starts b at its CI again.
    return [(slug, REVIEW if at in (BRANCH, CI) and run_state.get(built_key(slug)) else at)
            for slug, at in recorded]


def recorded_starts(repo_state, run_state):
    """Return the starts of the run as `open` records them."""
    return ",".join("%s:%s" % e for e in starts_of(repo_state, run_state))


def first_at(*starts):
    """Return a function that names the first work item of the run whose build
    starts at one of starts."""
    def name_work_item(repo_state, run_state):
        return next((slug for slug, at in starts_of(repo_state, run_state)
                     if at in starts), None)
    return name_work_item


def after_current(*starts):
    """Return a function that names the first work item after the current one,
    in landing order, whose build starts at one of starts."""
    def name_work_item(repo_state, run_state):
        entries = starts_of(repo_state, run_state)
        slugs = [slug for slug, _ in entries]
        at = slugs.index(run_state["work_item"]) + 1 if run_state.get("work_item") in slugs else 0
        return next((slug for slug, s in entries[at:] if s in starts), None)
    return name_work_item


def to_build(at, name_among):
    """Return a function that names the work item that name_among names among
    the work items still to build, those at the commits or at their CI, where
    that work item starts at `at`."""
    def name_work_item(repo_state, run_state):
        slug = name_among(BRANCH, CI)(repo_state, run_state)
        return slug if slug and dict(starts_of(repo_state, run_state))[slug] == at else None
    return name_work_item


def last_review_key(work_item):
    """Return the key of the run state that holds the review the run showed
    last for the work item."""
    return "last_review_" + work_item


def review_after_ci(repo_state, run_state):
    """Return the work item whose head the step `ci` goes on to show for review:
    none while a work item is left to build, the current one where the run
    showed it a review already, as after a redirect, and else the first to
    review."""
    if after_current(BRANCH, CI)(repo_state, run_state):
        return None
    if run_state.get(last_review_key(run_state["work_item"])):
        return run_state["work_item"]
    return first_at(*REVIEWED)(repo_state, run_state)


def back_to(review, name_work_item):
    """Return a function that names the work item that name_work_item names,
    where the review the run showed that work item last is the step that
    review names."""
    def name_if_shown(repo_state, run_state):
        work_item = name_work_item(repo_state, run_state)
        # A work item that the run has shown no review gets "How it works"
        # first, because its guided review goes out only after the owner
        # approved "How it works".
        shown = run_state.get(last_review_key(work_item or ""), "how-it-works")
        return work_item if work_item and shown == review else None
    return name_if_shown


def when_none(blocker, name_work_item):
    """Return a function that names the work item name_work_item names, where
    blocker names none."""
    return lambda repo_state, run_state: (
        None if blocker(repo_state, run_state) else name_work_item(repo_state, run_state))


def unit_of_run(repo_state, run_state):
    """Return the unit of the run: the call's `--unit`, else the one unit of
    the plans of the run, or None where they name several or none."""
    units = {unit_of_plan(p) for p in run_plans(repo_state, run_state)}
    return run_state.get("unit") or (units.pop() if len(units) == 1 else None)


def asks_unit(repo_state, run_state):
    """Return whether the plans of the run name more than one unit and the
    call named none."""
    return unit_of_run(repo_state, run_state) is None


def units_to_ask(repo_state, run_state):
    """Return "-" where the run asks which unit, so that the transition that
    names the unit is printed."""
    return "-" if asks_unit(repo_state, run_state) else None


def first_past_work_item_when_all_past_or_merged(repo_state, run_state):
    """Return the first work item of the run that starts at `past`, where every
    work item of the run starts at `past` or merged outside the stages, or
    None."""
    starts = starts_of(repo_state, run_state)
    # The message is for a past work item, because the step `message` checks out
    # the branch of its work item, and the branch of a merged pull request may
    # be deleted from this clone.
    past = [slug for slug, at in starts if at == PAST]
    # A run of merged work items alone gives None and ends at the list of work
    # items, which names the command of each.
    return past[0] if past and all(at in (PAST, MERGED) for _, at in starts) else None


def plans_to_merge(repo_state, run_state):
    """Return the plans of the run's unit that the merge lands: every plan of
    the unit, also one that the owner's words leave out, except a plan whose
    pull request merged outside the stages."""
    unit = unit_of_run(repo_state, run_state)
    # For a pull request that merged outside the stages, the merge closes its
    # ticket and marks its plan merged, whatever the plan's status, so such a
    # plan does not hold back the unit.
    # Where the branches could not be read, no plan counts as merged, so a
    # plan that merged holds back the unit, because nothing shows its merge.
    merged = {b["name"] for b in repo_state.branches or [] if b["state"] == "merged"}
    return [p for p in repo_state.plans
            if unit_of_plan(p) == unit and p.get("Branch") not in merged]


def merge_hold(plan, repo_state):
    """Return why the plan holds the merge of its unit back, or None where
    it reads `reviewed` and has an open pull request whose head is green, or
    has no checks where the repository has no CI."""
    if plan.get("Status") != REVIEWED_STATUS:
        return "its plan reads `Status: %s`" % plan.get("Status")
    pull = pull_of(plan.get("Branch"), repo_state)
    if pull is None:
        return "it has no open pull request"
    # A CI that could not be read counts as CI here, as the merge counts it,
    # so a head without checks holds the merge back. `start_of` still shows
    # such a head for review, where the owner sees its checks as none.
    if pull["checks"] == "SUCCESS" or (pull["checks"] == "none"
                                       and labelled(repo_state, "ci") == "none"):
        return None
    return "pull request #%s, checks %s" % (pull["number"], pull["checks"])


def merge_holds(repo_state, run_state):
    """Return one line per plan that holds the merge of the run's unit back,
    its slug and its reason, in the order of the plans of the repository
    state."""
    return ["%s: %s" % (slug_of(p), merge_hold(p, repo_state))
            for p in plans_to_merge(repo_state, run_state) if merge_hold(p, repo_state)]


def work_item_when_unit_ready(repo_state, run_state):
    """Return the work item of the call where the run's unit is ready for the
    merge, as `merge_hold` judges each plan that the merge lands, or None."""
    plans = plans_to_merge(repo_state, run_state)
    # A unit with no plan left to merge has nothing to hand over. The
    # transition is for the call's own work item, which every call after `open`
    # names, as `parse_args` requires.
    if plans and not merge_holds(repo_state, run_state):
        return run_state.get("work_item")
    return None


def unit_to_mark(repo_state, run_state, status):
    """Return the run's unit when the build should mark it as waiting for its
    postmortem, else None. That is when every plan that the merge lands
    reads `Status: reviewed` and the unit has no record yet, which `status`
    gives as None."""
    plans = plans_to_merge(repo_state, run_state)
    # Only the statuses count, and the heads do not, because the merge lands
    # every reviewed plan. A unit whose runs still go is then marked before
    # the owner can type `kt-merge` for it.
    if not plans or any(p.get("Status") != REVIEWED_STATUS for p in plans):
        return None
    # Any record, waiting or recorded, means the unit was marked. A second
    # mark would make the postmortem ask again which lessons to keep, or
    # write a waiting record over the recorded one.
    return None if status else unit_of_run(repo_state, run_state)


# ---------------------------------------------------------------------------
# The templates and the values of the steps
# ---------------------------------------------------------------------------

def fixed_templates(*names):
    """Return a templates function that gives the same templates in every
    context."""
    return lambda repo_state, run_state: list(names)


def merge_style_of(repo_state, run_state):
    """Return the merge style of the work item: its plan's line, or the owner's
    answer in this run, or None."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    return plan.get("Merge style") or run_state.get(
        merge_style_key(run_state.get("work_item") or ""))


def merge_style_key(work_item):
    """Return the key of the run state that holds the owner's merge style for
    the work item."""
    return "merge_style_" + work_item


def lacks_merge_style(repo_state, run_state):
    """Return whether the work item's plan has no `Merge style:` line and the
    owner has not answered it in this run."""
    return not merge_style_of(repo_state, run_state)


def work_items_templates(repo_state, run_state):
    """Return the templates of the step that lists the work items, with the
    question which unit where the plans of the run name more than one."""
    return ["work-items"] + (["work-items-units"] if asks_unit(repo_state, run_state) else [])


def on_base(repo_state, run_state):
    """Return whether the work item's plan stacks on no other branch."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    return plan.get("Base") == labelled(repo_state, "base")


def base_ref(repo_state, run_state):
    """Return the ref the work item's branch is cut from and counted against:
    origin's base, or the branch it stacks on."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    return "origin/" + labelled(repo_state, "base") if on_base(repo_state, run_state) else \
        (plan.get("Base") or "<base>")


def ci_skill(plan):
    """Return the skill that the plan's `Steps:` line names for CI, or None."""
    m = CI_STEP.search(plan.get("Steps") or "")
    return m.group(1) if m and m.group(1) != "none" else None


def ci_templates(repo_state, run_state):
    """Return who checks the pushed head: the skill the plan names for CI,
    katai's own watch, or the local checks of a repository without CI."""
    ci = labelled(repo_state, "ci")
    # The plan's `Steps:` line is asked before the repository's CI, because a
    # skill that takes the step also knows a CI that the files do not show.
    if ci_skill(plan_of_work_item(repo_state, run_state) or {}):
        way = "ci-skill"
    elif ci == "none":
        way = "ci-local"
    # A CI that reads `unknown` gets the template that asks the owner whether a
    # CI checks the pull requests here, as a stage does where its text is
    # silent.
    elif ci.startswith("unknown"):
        way = "ci-unknown"
    else:
        way = "ci-watch"
    # A skill that takes the step gets the rules of handing a step over.
    return ["where", way, "ci"] + (["handing"] if way == "ci-skill" else [])


def stop_reason(repo_state, run_state):
    """Return why the stage stops, or None where it goes on."""
    if isinstance(repo_state, Stop):
        return repo_state.reason
    # `read_sync` marks the value with `(fetch failed: ...)` when the fetch of
    # `open` failed.
    if "fetch failed" in labelled(repo_state, "base vs origin"):
        return ("the fetch failed (%s), and the branches are cut from what the fetch brought"
                % labelled(repo_state, "base vs origin"))
    if repo_state.by_label.get("plan"):
        return ("the units folder or the folder of a unit could not be read: plan: %s"
                % repo_state.by_label["plan"][0])
    if not run_plans(repo_state, run_state):
        return ("no plan in the units folder, %s, is named, or none is approved or reviewed"
                % labelled(repo_state, UNITS_FOLDER))
    if unit_of_run(repo_state, run_state) and labelled(repo_state, "worktrees") == "unknown":
        return "the folder of katai's worktrees could not be read"
    if unit_of_run(repo_state, run_state) and worktree_of(repo_state, run_state) is None:
        return ("two checkouts hold branches of the unit %s, and the build of a unit runs "
                "in one; the owner decides" % unit_of_run(repo_state, run_state))
    return None


def stop_values(repo_state, run_state):
    return {"reason": stop_reason(repo_state, run_state)}


def frame_values(repo_state, run_state):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(repo_state, "checkout"), "github": labelled(repo_state, "github"),
            "owner": labelled(repo_state, "owner")}


def work_item_line(plan, start):
    """Return the line of one work item: its slug, its branch and base, its
    ticket, and where its build starts."""
    return "%s: branch %s on %s, ticket %s; %s (%s)" % (
        slug_of(plan), plan.get("Branch"), plan.get("Base"), ticket_of(plan) or "none",
        {BRANCH: "starts at the commits", CI: "starts at the CI of its head",
         REVIEW: "starts at its review", HALTED: "stops", MERGED: "merged",
         PAST: "past the build"}[start.at],
        start.reason)


def work_items_values(repo_state, run_state):
    """Return one line per work item of the run, in landing order, with where it
    starts or why it does not, the count of changed tracked files, and the
    units of the run, which the question which unit lists."""
    work_items, cycles = work_items_of(repo_state, run_state)
    lines = [work_item_line(p, s) for p, s in work_items]
    lines += ["%s: stops, because its `Base:` leads back to its own branch" % slug_of(p)
              for p in cycles]
    units = sorted({unit_of_plan(p) for p in run_plans(repo_state, run_state)})
    return {"work_items": bullets(lines),
            "tracked_changes": labelled(repo_state, "tracked changes"),
            "units": ", ".join(units)}


def main_checkout(repo_state):
    """Return the main checkout's path, from the `checkout` value."""
    value = labelled(repo_state, "checkout")
    # A linked checkout reads `<path> (linked, main <path>)`, and the main
    # checkout `<path> (main)`.
    linked = value.partition(" (linked, main ")[2]
    return linked[:-1] if linked else value.rpartition(" (main)")[0]


def work_item_values(repo_state, run_state):
    """Return the values that the steps of a work item name: its plan and its
    header lines, its branch and base, the folders, the checks' inputs, the
    skills of its steps and the pull requests."""
    plan = plan_of_work_item(repo_state, run_state) or {}
    slug = run_state.get("work_item") or "<work-item>"
    folder = unit_folder(repo_state, unit_of_run(repo_state, run_state))
    pr_step = PULL_REQUEST_STEP.search(plan.get("Steps") or "")
    pull = pull_of(plan.get("Branch"), repo_state)
    return {
        "work_item": slug,
        "worktree": worktree_of(repo_state, run_state) or "<worktree>",
        "plan": os.path.join(folder, slug + PLAN_SUFFIX),
        "unit_folder": folder,
        "checks_folder": os.path.join(folder, CHECKS_FOLDER),
        "note_path": os.path.join(main_checkout(repo_state), ".katai", "AGENTS.md"),
        "branch": plan.get("Branch") or "<branch>",
        "base_branch": plan.get("Base") or "<base>",
        "base": base_ref(repo_state, run_state),
        "range": "%s...HEAD" % base_ref(repo_state, run_state),
        "pr_title": plan.get("PR title") or "<PR title>",
        "reviewer": plan.get("Reviewer") or "none",
        "pr_body": plan.get("PR body") or "empty",
        "merge_style": merge_style_of(repo_state, run_state) or "unknown",
        "commit_checks": plan.get("Commit checks") or "none",
        # Where the `Steps:` line names no skill for the pull requests, katai's
        # own github skill takes them.
        "pull_request_skill": pr_step.group(1) if pr_step else "kt-github",
        "ci_skill": ci_skill(plan) or "none",
        "ci": labelled(repo_state, "ci"),
        "records": labelled(repo_state, "records"),
        "owner": labelled(repo_state, "owner"),
        "standards": STANDARDS,
        "pull": ("#%s, head %s, checks %s, merge %s, review %s, %s open threads, %s comments "
                 "after the last push" % (pull["number"], pull["sha"], pull["checks"],
                                          pull["merge"], pull["review"], pull["threads"],
                                          pull["comments"])) if pull else "none",
    }


def message_values(repo_state, run_state):
    """Return the work items of the run, the owner's open pull requests as
    GitHub shows them now, and the plans of the unit that hold its merge back,
    each with its reason."""
    pulls = ["#%s %s onto %s, head %s, checks %s, review %s" % (
        p["number"], p["head"], p["base"], p["sha"], p["checks"], p["review"])
        for p in repo_state.pulls or []]
    plans = plans_to_merge(repo_state, run_state)
    held = merge_holds(repo_state, run_state)
    # "none" says that no plan holds the merge back, so the unit is ready,
    # and the message then leads to the handover.
    return {**work_items_values(repo_state, run_state), "pulls": bullets(pulls),
            "held_back": bullets(held) if plans else "every plan of the unit merged"}


def postmortem_script(script):
    """Return the path of the postmortem stage's step script, in the folder
    `kt-postmortem` beside the build's skill folder. script is the path that
    this script ran by.

    The path keeps the prefix that script was run by, `..` included. Each
    skill that runs the build's script, the plan and seed skills included,
    names the postmortem's path in that form in its `allowed-tools` line, so
    the agent approves the postmortem's commands in the same session as the
    build's.
    """
    return os.path.join(os.path.dirname(os.path.dirname(script)), "..", "kt-postmortem",
                        "scripts", "step.py")


def record_path(repo_state, unit):
    """Return the path of the unit's record, `postmortem.md` in its folder."""
    return os.path.join(unit_folder(repo_state, unit), RECORD_FILE)


def waiting_record(unit, branches, today):
    """Return the text of the record of a unit that waits for its postmortem:
    `Status: waiting`, its `Unit:` line, the date and one line per branch."""
    return "".join(["Status: %s\n" % WAITING_STATUS, "Unit: %s\n" % unit,
                    "Date: %s\n" % today.isoformat()]
                   + ["Branch: %s\n" % b for b in branches])


def handover_templates(repo_state, run_state):
    """Return the templates of the step `handover`: what the postmortem finds
    of the unit, the handover where the install recorded a tool for it, and in
    every case the way on in this session, which a session without such a
    tool takes."""
    # The step `message` records whether the unit's record reads `recorded`.
    # The postmortem then has nothing to do and goes on to the merge at once.
    found = "handover-recorded" if run_state.get("recorded") == "yes" else "handover-marked"
    return (["handover", found] + (["handover-tool"] if repo_state.handover_tools else [])
            + ["handover-here"])


def handover_values(repo_state, run_state):
    """Return the values of the step `handover`: the unit, the unit's
    folder, the files of the plans that the merge lands, the unit's record,
    the checkout, the handover tools, and the
    postmortem stage's step script in two forms. `main` prints the step only
    where `checked_ready` finds every one of those plans reviewed and green.

    A session after a handover has no skill open and runs the
    resolved path, which the permission rules that the installer writes
    approve.
    """
    unit = unit_of_run(repo_state, run_state)
    script = postmortem_script(run_state["script"])
    return {"unit": unit, "unit_folder": unit_folder(repo_state, unit),
            "plans": bullets([p["file"] for p in plans_to_merge(repo_state, run_state)]),
            "record_file": record_path(repo_state, unit),
            "checkout": labelled(repo_state, "checkout"),
            "handover_tools": handover_tools.tools_entry(repo_state.handover_tools),
            # The installer normalises the paths of its rules the same way,
            # by their text and without following links.
            "postmortem_script": script,
            "resolved_postmortem_script": os.path.normpath(script)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)
# When the owner is asked which unit, the command back to `open` carries the
# owner's words for the work items, so that the unit narrows the run the owner
# named.
KEEP_SELECTION = Option("selection", value=None, optional=True)
WORK_ITEM = Option("work-item", value=None, optional=False)
MERGE_STYLE = Option("merge-style", value=None, optional=False)
# The work item whose review the owner approved, which the call marks reviewed.
REVIEWED_WORK_ITEM = Option("reviewed", value=None, optional=False)


def to(step, label, work_item_of=current, options=(WORK_ITEM,)):
    return StepTransition(label, step, options, work_item_of)


# The definitions stand in the order the stage runs them, which `first_enabled`
# follows to skip a step whose guard fails.
STEPS = {
    "stop": StepDefinition("the stage cannot run here", fixed_templates("stop"), stop_values,
                           (), None),
    "work-items": StepDefinition("the work items of this run", work_items_templates,
                                 work_items_values, (
        StepTransition("the owner named the unit", "open", (UNIT, KEEP_SELECTION), units_to_ask),
        to("merge-style", "the first work item to build starts at the commits",
           to_build(BRANCH, first_at)),
        to("ci", "the first work item to build has an open pull request whose runs are going or "
                 "ended red", to_build(CI, first_at)),
        to("how-it-works", "no work item is to build, and an open pull request waits for its "
                           "review",
           when_none(first_at(BRANCH, CI), first_at(REVIEW))),
        to("message", "every work item of the run is past the build or merged",
           first_past_work_item_when_all_past_or_merged),
    ), None),
    "merge-style": StepDefinition("ask the merge style",
                                  fixed_templates("where", "merge-style", "facts"),
                                  work_item_values, (
        to("branch", "the owner answered the merge style", options=(WORK_ITEM, MERGE_STYLE)),
    ), lacks_merge_style),
    "branch": StepDefinition("cut the branch", fixed_templates("where", "branch"),
                             work_item_values, (
        to("commits", "the branch is cut"),
    ), None),
    "commits": StepDefinition("land the plan's commits", fixed_templates("where", "commits"),
                              work_item_values, (
        to("checks", "the plan's last commit landed"),
    ), None),
    "checks": StepDefinition("check the change", fixed_templates("where", "checks"),
                             work_item_values, (
        to("push", "every check ran and each finding is closed"),
    ), None),
    "push": StepDefinition("push and open the pull request",
                           fixed_templates("where", "push", "handing"), work_item_values, (
        to("ci", "the pull request is open"),
    ), None),
    "ci": StepDefinition("check the pushed head", ci_templates, work_item_values, (
        to("merge-style", "the next work item to build starts at the commits",
           to_build(BRANCH, after_current)),
        to("ci", "the next work item to build has an open pull request whose runs are going or "
                 "ended red", to_build(CI, after_current)),
        to("how-it-works", "no work item is left to build, and a pull request waits for How it "
                           "works", back_to("how-it-works", review_after_ci)),
        to("review", "no work item is left to build, and a pull request waits for its guided "
                     "review", back_to("review", review_after_ci)),
    ), None),
    # "How it works" and the owner's answer to it come before the step
    # `review`, because the guided review goes out only after the owner
    # approved "How it works".
    "how-it-works": StepDefinition("show how the pull request works",
                                   fixed_templates("where", "how-it-works"), work_item_values, (
        # The session may also read the owner's answer back from the review
        # channel, where an earlier session showed "How it works".
        to("how-it-works-answer", "the owner answered How it works, now or in an earlier "
                                  "session"),
    ), None),
    "how-it-works-answer": StepDefinition("the owner's answer to How it works",
                                          fixed_templates("where", "how-it-works-answer"),
                                          work_item_values, (
        to("review", "approved"),
        to("how-it-works", "the owner asked for changes to the text of How it works"),
        to("redirect", "the owner asked for changes to the code"),
        to("rule-change", "the owner wrote that a rule changes now"),
    ), None),
    "review": StepDefinition("show the head for review", fixed_templates("where", "review"),
                             work_item_values, (
        to("answer", "the owner answered the review"),
    ), None),
    "answer": StepDefinition("the owner's answer", fixed_templates("where", "answer"),
                             work_item_values, (
        # The next pull request opens its reviews with "How it works", also
        # where the run showed it a review before, because the remarks of an
        # approval may change the branch it stacks on, and its branch is then
        # rebased onto that new head.
        to("how-it-works", "approved, and the next pull request waits for its review",
           after_current(*REVIEWED), options=(WORK_ITEM, REVIEWED_WORK_ITEM)),
        to("message", "approved, and no pull request waits for its review",
           when_none(after_current(*REVIEWED), current), options=(WORK_ITEM, REVIEWED_WORK_ITEM)),
        to("redirect", "the owner asked for changes"),
        to("rule-change", "the owner wrote that a rule changes now"),
    ), None),
    "redirect": StepDefinition("fold a redirect in", fixed_templates("where", "redirect"),
                               work_item_values, (
        to("ci", "the changes are pushed"),
    ), None),
    "rule-change": StepDefinition("change a rule",
                                  fixed_templates("where", "rule-change", "facts"),
                                  work_item_values, (
        to("ci", "the rule landed as a commit of this branch"),
        # A rule outside the repository is no code that an input passes, so
        # it gets no "How it works" of its own, and the work item goes back to
        # the review that the owner's answer came from.
        to("how-it-works", "the rule is a file outside the repository, and How it works waits "
                         "for its approval", back_to("how-it-works", current)),
        to("review", "the rule is a file outside the repository, shown in a chapter of its "
                     "own", back_to("review", current)),
    ), None),
    # The message leads on only where the unit is ready for its postmortem
    # and its merge, and else it ends the turn.
    "message": StepDefinition("the build-stage message", fixed_templates("message"),
                              message_values, (
        to("handover", "the message is written, and the unit is ready for its postmortem",
           work_item_when_unit_ready),
    ), None),
    # The last step: its text names the postmortem's command, which the
    # session runs after the handover or in this session. The postmortem
    # opens the merge of the unit when the unit's postmortem ends.
    "handover": StepDefinition("hand the unit to the postmortem stage", handover_templates,
                               handover_values, (), None),
}
# The options that `open` takes: the owner's words for the work items, and the
# unit where the plans of the run name more than one.
OPEN_OPTIONS = (KEEP_SELECTION, UNIT._replace(optional=True))


def first_enabled(name, repo_state, run_state):
    """Return name where the guard of its step passes for the work item, else
    the first step after it, in the order of STEPS, whose guard passes. A step
    without a guard always passes. Raises StepError where no step from name on
    passes."""
    names = list(STEPS)
    for n in names[names.index(name):]:
        if STEPS[n].guard is None or STEPS[n].guard(repo_state, run_state):
            return n
    raise StepError("no step from %s on has a guard that the run passes" % name)


def first_step(repo_state, run_state):
    """Return the name of the step that `open` prints, for the RepoState of
    the repository or the Stop that the read returned."""
    return "stop" if stop_reason(repo_state, run_state) else "work-items"


# ---------------------------------------------------------------------------
# Printing a step
# ---------------------------------------------------------------------------

def command(script, target, options):
    """Return the shell line that prints a step."""
    words = ['python3 "%s" %s' % (script, target)]
    for o in options:
        # A value of the owner's words may hold a space, and stays one word.
        word = "--%s %s" % (o.name, shlex.quote(o.value) if o.value else "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def filled_option(opt, work_item, run_state):
    """Return an option of a transition's command with the value that the run
    gives it."""
    # The option takes the slug that the transition's `work_item_of` returned,
    # the work item that the transition is for, which is not always the
    # call's own.
    if opt.name == WORK_ITEM.name:
        return opt._replace(value=work_item)
    # The option takes the call's own work item, whose review the owner
    # approved.
    if opt.name == REVIEWED_WORK_ITEM.name:
        return opt._replace(value=run_state["work_item"])
    # The option takes the owner's words that the call carried, and the next
    # command requires them.
    if opt.name == KEEP_SELECTION.name:
        return opt._replace(value=run_state["selection"], optional=False)
    return opt


def transition_lines(step, repo_state, run_state, script):
    """Return one line for each transition of the step whose function names a
    work item. The line holds the transition's label and a command for that work
    item. The command prints the transition's step, or the first enabled step
    after it where that step's guard fails.

    Every command that leads to a step of a work item carries the run's unit,
    and none is printed while the run has no unit.
    """
    lines = []
    # A stop has no transition, and its repository state may be a Stop, which
    # holds no plans to name a unit.
    unit = unit_of_run(repo_state, run_state) if step.transitions else None
    for t in step.transitions:
        work_item = t.work_item_of(repo_state, run_state)
        if not work_item or (t.to != "open" and unit is None):
            continue
        next_run_state = {**run_state, "work_item": work_item}
        # A transition that leads to `open` names it as it is, because `open`
        # is no step of the stage's definition and prints the first step
        # itself.
        name = t.to if t.to == "open" else first_enabled(t.to, repo_state, next_run_state)
        # The owner's words for the work items are left out where the call
        # carried none.
        options = [filled_option(opt, work_item, run_state) for opt in t.options
                   if opt.name != KEEP_SELECTION.name or run_state.get("selection")]
        if t.to != "open":
            options.append(UNIT._replace(value=unit))
        lines.append("- %s: `%s`" % (t.label, command(script, name, options)))
    return lines


def render_step(name, repo_state, run_state, texts, script):
    """Return a step as it is printed: its title, its templates filled with
    the values of their placeholders, and one line per transition with its
    command.

    Raises StepError when a template has no file in the steps folder, or holds
    a placeholder that the step gives no value.
    """
    step = STEPS[name]
    # The step `handover` builds the postmortem's path from the path this
    # script ran by.
    template_values = step.template_values(repo_state, {**run_state, "script": script})
    templates = step.templates(repo_state, run_state)
    missing = [template for template in templates if template not in texts]
    if missing:
        raise StepError("no template %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[template].strip("\n"), template_values)
                       for template in templates)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    lines = transition_lines(step, repo_state, run_state, script)
    # A step without a transition that names a work item ends the stage's turn,
    # and its text says what the owner types next.
    if lines:
        text += "\n## Next\n\n" + "\n".join(lines) + "\n"
    return text


def printed_name(target, repo_state, run_state):
    """Return the name of the step that a call prints: for `open` the one
    that `first_step` names, and for every other call the one it names."""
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

def main_checkout_at(run_in, cwd):
    """Return the main checkout of the repository that cwd is in, also from a
    linked worktree, or cwd where git lists none. run_in gives the function
    that runs git in a folder, as `runner` does."""
    # A folder outside a repository, a bare clone and a listing that fails key
    # the run by the folder itself, because `open` then stops with its reason
    # and the run has no other checkout to share.
    listing, _ = git_out(run_in(cwd), "worktree", "list", "--porcelain")
    main = main_checkout_in(parse_worktrees(listing)) if listing else None
    return main or cwd


# What brings a worktree to a work item's branch: add the worktree, nothing,
# refuse, or switch it.
ADD, NOTHING, REFUSE, SWITCH = "add", "nothing", "refuse", "switch"


def entry_action(exists, head, changes, branch):
    """Return what brings a worktree to the work item's branch, from whether it
    exists, the branch it holds and the changes that `git status
    --porcelain` lists in it."""
    # The first case that applies returns, and each has its place for a
    # reason.
    #
    # A missing worktree is added on the branch, which needs no check of
    # changes, because nothing is there.
    if not exists:
        return ADD
    # A worktree on the branch already needs nothing, also with changes,
    # because they are this work item's.
    if head == branch:
        return NOTHING
    # A worktree with a change, untracked files included, is refused before
    # any switch, because `git switch` carries a change into the other branch
    # where the two do not conflict.
    if changes:
        return REFUSE
    return SWITCH


def entry_command(action, worktree, branch, base, local, remote):
    """Return the git arguments that add the worktree or switch it to the
    branch, for an action of `entry_action`, and whether they run in the
    main checkout. local and remote say whether the branch exists here or
    only on origin."""
    new = "-b" if action == ADD else "-c"
    if local:
        cut = [branch]
    # A branch that only origin holds keeps its pull request's commits and
    # tracks origin's branch, so that a fix pushes onto the pull request.
    elif remote:
        cut = ["--track", new, branch, "origin/" + branch]
    # A new branch cut from origin's base does not track the base, so that
    # its first push sets its own upstream.
    else:
        cut = ["--no-track", new, branch, base]
    if action == SWITCH:
        return ["switch"] + cut, False
    # `git worktree add` takes the folder before the branch it checks out.
    # For a branch from origin or a new one, the options and the branch's name
    # come before the folder, and the start point comes last.
    if local:
        return ["worktree", "add", worktree] + cut, True
    return ["worktree", "add"] + cut[:-1] + [worktree, cut[-1]], True


def ref_exists(call, ref):
    """Return (whether git knows ref, None), or (False, the reason) where git
    failed otherwise."""
    _, reason = git_out(call, "rev-parse", "--verify", "--quiet", ref)
    # `rev-parse --verify --quiet` exits 1 and prints nothing for a missing
    # ref, which `stdout_or_reason` reads as this reason.
    if reason is None or reason == "git: exit status 1":
        return reason is None, None
    return False, reason


def enter_work_item(run_in, main, worktree, branch, base):
    """Bring the worktree to the work item's branch. A missing worktree is added
    from the main checkout, and a missing branch is created, whether the
    worktree is added or switched. A branch that only
    origin holds, as one pushed from another clone, is taken from origin, and
    a new branch is cut at base.

    run_in gives the function that runs git in a folder, as `runner` does.
    Returns None, or the reason the worktree could not be brought there, such
    as the changes it holds.
    """
    exists = os.path.isdir(worktree)
    head = changes = None
    if exists:
        out, reason = git_out(run_in(worktree), "status", "--porcelain")
        if out is None:
            return reason
        # Each line of the listing opens with its status columns, which a strip
        # of the whole text would cut from the first line.
        changes = "\n".join(line for line in out.splitlines() if line.strip())
        out, reason = git_out(run_in(worktree), "rev-parse", "--abbrev-ref", "HEAD")
        if out is None:
            return reason
        head = out.strip()
    action = entry_action(exists, head, changes, branch)
    if action == NOTHING:
        return None
    if action == REFUSE:
        return ("the worktree %s holds changes, so it does not switch to %s; commit or "
                "discard them first: %s" % (worktree, branch, "; ".join(changes.splitlines())))
    local, reason = ref_exists(run_in(main), "refs/heads/" + branch)
    if reason:
        return reason
    remote, reason = ref_exists(run_in(main), "refs/remotes/origin/" + branch)
    if reason:
        return reason
    args, in_main = entry_command(action, worktree, branch, base, local, remote)
    _, reason = git_out(run_in(main if in_main else worktree), *args)
    return reason


def run_path(main, unit, home):
    """Return the run file of this stage for the unit, in the repository whose
    main checkout is main."""
    # Two sessions build two units of one repository side by side, and each
    # unit gets a file of its own. The digest keeps the name short and free
    # of any character that a path or a slug may hold.
    key = "%s\0%s" % (os.path.realpath(main), unit)
    return os.path.join(home, *RUNS, "%s-%s.json" % (STAGE, digest_of(key)))


def digest_of(text):
    """Return the first sixteen hex characters of the SHA-256 of text."""
    # Sixteen characters keep a file name short, and two texts of one
    # machine meet the same digest only by chance.
    return hashlib.sha256(text.encode()).hexdigest()[:16]


def read_run(path):
    """Return the repository state and the run state that the run file holds.

    Raises StepError that names `open` when no stage was opened for the unit
    in this repository, or when the file holds other keys or fields.
    """
    try:
        with open(path) as f:
            data = json.load(f)
    except FileNotFoundError:
        raise StepError("no run of %s for this unit in this repository; run `open` "
                        "first" % STAGE)
    except ValueError as e:
        raise StepError("the run file %s is no JSON (%s); run `open` again" % (path, e))
    try:
        return from_json(data["repo_state"]), data["run_state"]
    # A run file of another version of this script holds other keys and other
    # fields.
    except (KeyError, TypeError, AttributeError) as e:
        raise StepError("the run file %s cannot be read (%s); run `open` again" % (path, e))


def checked_work_item(repo_state, run_state, work_item):
    """Refuse a call whose work item is no work item of the run.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage for the unit.
    """
    slugs = [slug_of(p) for p in run_plans(repo_state, run_state)]
    if work_item not in slugs:
        raise StepError("the run of this unit holds no work item %s; check the slug, or run "
                        "`open` to start again" % work_item)


def checked_ready(repo_state, run_state):
    """Refuse a call of the step `handover` where the run's unit is not
    ready for the merge, as `merge_hold` judges each plan that the merge
    lands.

    Raises StepError that names the step `message`, which prints the
    handover's command only for a ready unit and names each plan that holds
    the merge back.
    """
    plans = plans_to_merge(repo_state, run_state)
    held = merge_holds(repo_state, run_state)
    if not plans or held:
        raise StepError("the unit %s is not ready for the merge (%s); run the step `message`"
                        % (unit_of_run(repo_state, run_state),
                           "; ".join(held) or "no plan to merge"))


def write_run(path, repo_state, run_state):
    """Write the repository state and the run state as the run file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump({"repo_state": to_json(repo_state), "run_state": run_state}, f)


def read_texts(folder):
    """Return the text of each file in the steps folder, by its name without `.md`."""
    texts = {}
    for name in os.listdir(folder):
        if name.endswith(".md"):
            with open(os.path.join(folder, name)) as f:
                texts[name[: -len(".md")]] = f.read()
    return texts


def allowed_options(target):
    """Return the names of the options that a call of target may carry: those
    of `open`, or for any other step the work item, the unit and the options of
    each transition that leads to it."""
    if target == "open":
        return {o.name for o in OPEN_OPTIONS}
    return {WORK_ITEM.name, UNIT.name} | {o.name for s in STEPS.values()
                                          for t in s.transitions
                                          if t.to == target for o in t.options}


def parse_args(argv):
    """Parse the target and its `--<option> <value>` options, and refuse a
    call that no step prints.

    Returns the target and the run state of the call, with a hyphen of an
    option's name as an underscore. Raises StepError for a step that no call
    names, for an option that the step takes not, and for a later step without
    `--work-item` or `--unit`.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    target, rest = argv[0], argv[1:]
    # Only `open` prints the steps of INTERNAL_STEPS, so no call names them.
    if target != "open" and (target not in STEPS or target in INTERNAL_STEPS):
        raise StepError("no step %s that a call names" % target)
    allowed = allowed_options(target)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<option> <value>` pairs")
    call_run_state = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (target, name))
        call_run_state[name[2:].replace("-", "_")] = value
    # The call gave `--work-item`, and the run state holds it as `work_item`.
    if target != "open" and not call_run_state.get("work_item"):
        raise StepError("the step %s is for one work item; name it with "
                        "`--work-item <slug>`" % target)
    if target != "open" and not call_run_state.get("unit"):
        raise StepError("the step %s is for one unit; name it with `--unit <slug>`" % target)
    return target, call_run_state


def with_call_run_state(run_state, call_run_state):
    """Return the recorded run state with the run state of a call added, and
    the owner's merge style kept for the work item it was asked for."""
    run_state = {**run_state, **call_run_state}
    if "merge_style" in run_state:
        run_state[merge_style_key(run_state["work_item"])] = run_state.pop("merge_style")
    return run_state


def run_state_to_record(name, run_state):
    """Return the run state that the run file keeps after a call printed the
    step name. After either review, the run records the step's name under the
    work item's `last_review_<work_item>`, so that a later `ci` or `rule-change`
    leads back to that review, as after a redirect. After the step `ci`, it
    records `built_<work_item>`, which `starts_of` reads, so that no later
    transition builds the work item again. The run does not keep the call's
    `--reviewed`, because the call has written that status, and a later review
    of the same work item sets it back."""
    kept = {k: v for k, v in run_state.items() if k != "reviewed"}
    # Both values stay for the rest of the run, and `open` starts the next run
    # without them.
    shown = {last_review_key(run_state["work_item"]): name} if name in REVIEW_STEPS else {}
    built = {built_key(run_state["work_item"]): "yes"} if name == "ci" else {}
    return {**kept, **shown, **built}


def status_change(target, plan, run_state):
    """Return the status that a call of target sets on the plan, or None:
    `reviewed` for the plan that the call's `--reviewed` names while it reads
    `approved`, and `approved` for the plan whose "How it works" or guided
    review the step shows while the plan reads `reviewed`."""
    slug = slug_of(plan)
    if slug == run_state.get("reviewed"):
        # A plan that reads another status, such as one without a `Status:`
        # line, gets none, because its work item stops at the list of work items
        # and has no build review that the owner could approve.
        return REVIEWED_STATUS if plan.get("Status") == APPROVED_STATUS else None
    # A review shown again, as after a red run, waits for an approval that
    # the owner has not given yet, and the merge lands no plan meanwhile.
    if target in REVIEW_STEPS and slug == run_state.get("work_item") and \
            plan.get("Status") == REVIEWED_STATUS:
        return APPROVED_STATUS
    return None


def with_status(text, status):
    """Return the text of a plan with its `Status:` header line set to
    status, and every other line as it was."""
    lines = text.splitlines(keepends=True)
    for i, line in enumerate(lines[:PLAN_HEADER_LINES]):
        # Only the first `Status:` line among the header lines changes, the
        # line that `plan_header` reads, because the plan's body may quote
        # such a line.
        if header_key(line) == "Status":
            ending = line[len(line.rstrip("\r\n")):]
            lines[i] = "Status: %s%s" % (status, ending)
            break
    return "".join(lines)


def write_status(plan, status):
    """Write status into the plan's file, and return the plan with that
    status. Raises OSError where the file cannot be read or written."""
    with open(plan["path"]) as f:
        text = f.read()
    with open(plan["path"], "w") as f:
        f.write(with_status(text, status))
    return {**plan, "Status": status}


def read_record(repo_state, unit):
    """Return the text of the unit's record, `postmortem.md` in its folder,
    or None where the file does not exist. Raises OSError where the file
    cannot be read."""
    # A unit without a plan gets the placeholder folder, which holds no
    # record, and `unit_to_mark` marks no unit without a plan anyway.
    try:
        with open(record_path(repo_state, unit)) as f:
            return f.read()
    except FileNotFoundError:
        return None


def record_status(text):
    """Return the status of a record from its text: None for no record,
    `waiting` or `recorded` from its `Status:` line, and `recorded` for a
    record without one. Raises StepError that names the value where the
    line holds another status."""
    if text is None:
        return None
    status = plan_header(text).get("Status")
    # A record written before records had a status holds a finished
    # postmortem, as the seed and the postmortem read it too.
    if status is None:
        return RECORDED_STATUS
    # A status that no stage writes would mark the unit here and leave it
    # out of the postmortem's waiting units, so the call stops on it.
    if status not in (WAITING_STATUS, RECORDED_STATUS):
        raise StepError("the unit's record reads `Status: %s`, which is neither %s nor %s"
                        % (status, WAITING_STATUS, RECORDED_STATUS))
    return status


def write_waiting_record(path, text):
    """Write the waiting record at path, and create its folder where it does
    not exist."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


def with_tree(repo_state, run_in, worktree):
    """Return repo_state with the counts of changes of the unit's worktree, or
    with counts of zero where no worktree exists yet or the run has no unit.
    run_in gives the function that runs git in a folder, as `runner` does."""
    lines = (read_tree(run_in(worktree)) if worktree and os.path.isdir(worktree)
             else tree_lines(0, 0))
    return repo_state._replace(by_label={**repo_state.by_label, **label_values(lines)})


def main(argv=None, cwd=None, home=None, read=repo_state_or_stop, fresh=fresh_pulls,
         enter=enter_work_item, today=None):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-build: <reason>` on stderr when the call is
    refused, the step cannot be printed, the pull requests cannot be read
    again, a plan's status or the unit's waiting record cannot be written,
    the unit's record cannot be read or reads an unknown status, the unit's
    worktree cannot be brought to the work item's branch, a version of the
    unit's files cannot be kept or the run file cannot be written. read
    reads the repository, fresh reads the owner's open pull requests and
    enter brings the worktree to the branch, and a test passes functions of
    its own. today is the date that a waiting record carries.
    """
    # `open` reads the repository state from the repository, and every later
    # call reads it from the run file of the main checkout and the unit, so
    # that two sessions that build two units of one repository keep two runs.
    #
    # 1. We get the repository state and the run state recorded so far. `open`
    #    derives the unit first, and where the plans name several, it prints
    #    the question which unit and records no run, because the run file needs
    #    the unit. It counts the changes of the unit's worktree, which holds
    #    the build.
    # 2. A step that judges a pull request replaces the pull requests of the
    #    repository state by a fresh read. A read that fails prints one line
    #    with the reason, and the run file stays as it was, so that the same
    #    command runs the step again.
    # 3. A step of a work item brings the unit's worktree to the work item's
    #    branch before anything is written. A refusal leaves the run and the
    #    plans as they were, and the same command runs the step again once its
    #    cause, such as a change in the worktree, is gone.
    # 4. We keep the versions of the unit's files before the call writes into
    #    the unit's folder, so that the version holds the files as the earlier
    #    call left them. A copy that fails prints one line, because a call
    #    that went on would lose the version.
    # 5. We write the status that the call sets into the plan's file and into
    #    the repository state, before the step is put together, because the
    #    step reads the statuses: the lines of the message's work items and
    #    the test whether the unit is ready for its postmortem. The run file
    #    then records the new status, so that a later call and the plan files
    #    agree. A write that fails prints one line, and the same command
    #    writes the status again.
    # 6. We put the step together, and record the repository state and the run
    #    state in the run file. A message whose unit `unit_to_mark` names
    #    writes the unit's waiting record first, so that a postmortem that the
    #    owner types in a cleared session finds the unit, also where the chain
    #    stops at the message. A write that fails leaves the run file as it
    #    was, and the same command writes the waiting record again.
    # 7. We print the step only after the run file is written, and print
    #    nothing where a call was refused.
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    today = today or datetime.date.today()
    script = invoked_path(sys.argv[0])
    try:
        # `main` parses before it reads or writes the run file, so that a
        # misspelled step or option leaves the run as it was.
        target, call_run_state = parse_args(sys.argv[1:] if argv is None else argv)
        main_checkout_path = main_checkout_at(runner, cwd)

        # 1. get the repository state
        if target == "open":
            repo_state, run_state = read(cwd, home), {}
            unit = (call_run_state.get("unit") if isinstance(repo_state, Stop)
                    else unit_of_run(repo_state, call_run_state))
            # The starts are recorded with the run, so that every later step
            # orders the work items as `open` found them.
            if not stop_reason(repo_state, call_run_state):
                run_state = {"starts": recorded_starts(repo_state, call_run_state)}
                if unit:
                    run_state["unit"] = unit
                # The changes are counted in the unit's worktree, and are zero
                # before a unit is named.
                repo_state = with_tree(repo_state, runner, worktree_of(repo_state, run_state))
        else:
            unit = call_run_state["unit"]
            repo_state, run_state = read_run(run_path(main_checkout_path, unit, home))
        path = run_path(main_checkout_path, unit, home) if unit else None
        # The work item of the call is checked before any further read, so that
        # a misspelled one costs nothing.
        run_state = with_call_run_state(run_state, call_run_state)
        if target != "open":
            checked_work_item(repo_state, run_state, run_state["work_item"])
        if run_state.get("reviewed"):
            checked_work_item(repo_state, run_state, run_state["reviewed"])
        # The step `handover` reads the pull requests that the step `message`
        # recorded, which judged the unit ready when it printed the command.
        if target == "handover":
            checked_ready(repo_state, run_state)

        # 2. read the pull requests again
        if target in FRESH_STEPS:
            pulls, reason = fresh(cwd, home)
            if pulls is None:
                raise StepError("the pull requests could not be read again (%s); run the "
                                "same command again" % reason)
            repo_state = repo_state._replace(pulls=pulls)

        # 3. enter the unit's worktree
        if target != "open":
            plan = plan_of_work_item(repo_state, run_state)
            # `open` stopped where the unit has no single worktree. A plan
            # without a `Branch:` line gives no branch, and git then refuses
            # with a reason that the call prints.
            reason = enter(runner, main_checkout_path, worktree_of(repo_state, run_state),
                           plan.get("Branch"), base_ref(repo_state, run_state))
            if reason:
                raise StepError(reason)

        # 4. keep the versions
        # The repository state of a stop of `open` may be a Stop, which holds
        # no plans and so has no unit folder.
        if isinstance(repo_state, RepoState):
            keep_unit_versions(repo_state, run_state, target)

        # 5. write the status
        if target != "open":
            changes = [(p, status_change(target, p, run_state)) for p in repo_state.plans]
            repo_state = repo_state._replace(plans=[write_status(p, status) if status else p
                                                    for p, status in changes])

        # 6. put the step together and record it
        text = printed(target, repo_state, run_state, read_texts(STEPS_FOLDER), script)
        name = printed_name(target, repo_state, run_state)
        marked = None
        if name == "message":
            status = record_status(read_record(repo_state, unit_of_run(repo_state, run_state)))
            # Any record keeps the unit from a second mark, and only a record
            # that reads `recorded` means its postmortem ran. The step
            # `handover`, a later call, reads `recorded` from the run file.
            run_state = {**run_state, "recorded": "yes" if status == RECORDED_STATUS else "no"}
            marked = unit_to_mark(repo_state, run_state, status)
        if marked:
            # The record names the branches of the plans that the merge
            # lands, and a pull request that merged outside the stages has
            # no plan among them.
            branches = [p["Branch"] for p in plans_to_merge(repo_state, run_state)
                        if p.get("Branch")]
            write_waiting_record(record_path(repo_state, marked),
                                 waiting_record(marked, branches, today))
        # A stop writes no run file, and removes the run file of its unit, so
        # that a later call names `open`. The runs of other units belong to
        # other sessions and stay. A run without a unit has no run file.
        if name == "stop" and path and os.path.exists(path):
            os.remove(path)
        elif name != "stop" and path:
            write_run(path, repo_state, run_state_to_record(name, run_state))
    # A folder that cannot be written, as under a sandbox that lets a command
    # write in the workspace only, is reported in one line and not as a
    # traceback.
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 7. print
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
