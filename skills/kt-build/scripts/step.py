#!/usr/bin/env python3
"""Print one step of the build stage of katai per call.

    step.py open [--issues WORDS] [--unit SLUG]
    step.py <step> --issue SLUG --unit SLUG [--merge-style STYLE]

`open` reads the repository, keeps what it read in a run file of the unit and
prints the issues of the run in landing order, each with where its build
starts, or a stop. Where the plans of the run name several units, it asks
which one and keeps no run file. Every later call names the step that the
last one ended with and the issue it is for, and prints that step. A step's text is put together from the
part files in `steps/`, and it ends with the command of each way the step can
end, each for the issue it leads to. A step that the issue has no use for,
such as the question for the merge style of a plan that names one, is left
out, and the command names the next step that applies.

A call that cannot be printed, such as a step that no outcome leads to, exits
2 with one line `kt-build: <reason>` on stderr and leaves the run file as it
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

from state import (CHECKS_FOLDER, PLAN_HEADER_LINES, PLAN_SUFFIX, STANDARDS, STATE_FOLDER,
                   UNITS_FOLDER, State, Stop,
                   fresh_pulls, from_json, git_out, header_key, label_values, plan_header,
                   main_checkout_in, parse_worktrees, read_tree, runner, state_or_stop,
                   to_json, tree_lines)
# `state` puts the scripts folder of kt-standards on the path.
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
# other two names have theirs in the postmortem's state.py. Tests pin them.
RECORD_FILE = "postmortem.md"
WAITING_STATUS = "waiting"
RECORDED_STATUS = "recorded"
# Any text between two pairs of braces counts as a placeholder, so that a
# misspelled one is refused and not printed.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# The steps that print without the frame.
FRAMELESS = ("stop",)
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
# Where the build of an issue starts. BRANCH and CI name the issue's first
# step. REVIEW is the start of an issue whose pull request waits for its
# reviews, and its first step is `how-it-works`, which comes before the step
# `review`. HALTED, MERGED and PAST say why the issue has no step. PAST is the
# start of an issue whose plan reads `reviewed`.
BRANCH, CI, REVIEW, HALTED, MERGED, PAST = "branch", "ci", "review", "halted", "merged", "past"
# The plan's `Status:` once the owner approved the plans, which the plan
# stage writes, and once the owner approved the build review of its pull
# request, which this stage writes.
APPROVED_STATUS, REVIEWED_STATUS = "approved", "reviewed"
Start = namedtuple("Start", "at reason")
# Every issue whose build ran or runs in this stage gets a review, bottom of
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


# One option of the command of an outcome. A value of None stands for one
# that the run fills in, such as the issue's slug, and an optional option may
# be left out.
Option = namedtuple("Option", "name value optional")
# One way a step can end: the words the model matches, the step it leads to,
# the options its command takes, and the function that names the issue the
# command is for. An outcome whose function names no issue is not printed.
Outcome = namedtuple("Outcome", "words step options issue")
# One step: its title, the function that gives the parts of its text in
# order, the function that gives the value of each placeholder in them, its
# outcomes, and the function that says whether the step is part of the run
# for the issue, or None for a step that always is. A step without outcomes
# ends the stage's turn.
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


def unit_of_plan(plan):
    """Return the unit of a plan: the slug in the name of the unit folder it
    lies in, `a` for `0001-a`."""
    return plan["unit"]


def folder_of_unit(state, unit):
    """Return the folder of the unit, the folder that its plans lie in, or
    None where no plan of the state has the unit."""
    # The read takes all plans of a unit from one folder, the newest of the
    # unit's slug, so the first plan's folder is the folder of every plan.
    return next((os.path.dirname(p["path"]) for p in state.plans if unit_of_plan(p) == unit),
                None)


def unit_folder(state, unit):
    """Return the folder of the unit for a printed step, or `<unit folder>`
    where no plan of the state has the unit."""
    return folder_of_unit(state, unit) or "<unit folder>"


def keep_unit_versions(state, facts, step):
    """Keep the versions of the files of the run's unit for a call of step,
    where the unit's folder exists, and return the name of the version
    folder, or None where the call kept none. Raises OSError where a file
    cannot be read or copied."""
    folder = folder_of_unit(state, unit_of_run(state, facts))
    # The State comes from the run file of an earlier call, so the owner may
    # have removed the folder since.
    if folder is None or not os.path.isdir(folder):
        return None
    return unit_versions.keep_versions(folder, STAGE, step)


def item_of(plan):
    """Return the item of a plan without the word `existing`, or None."""
    item = (plan.get("Item") or "none").replace(" existing", "")
    return None if item == "none" else item


# ---------------------------------------------------------------------------
# The issues of the run
# ---------------------------------------------------------------------------

def named_by(plan, words):
    """Return whether one of the owner's words names the plan: its item, its
    branch, its slug or its unit."""
    names = {item_of(plan), plan.get("Branch"), slug_of(plan), unit_of_plan(plan)} - {None}
    return any(w in names for w in words)


def run_plans(state, facts):
    """Return the plans of the run. Without words, they are the approved and
    the reviewed plans. The word `all` takes every plan, and other words take
    the plans they name. Where the call names a unit, only that unit's plans
    stay."""
    words = [w for w in re.split(r"[\s,]+", facts.get("issues", "")) if w]
    if not words:
        # A reviewed plan stays in the run, so that its issue is listed as past
        # the build and a later call for it is an issue of the run.
        plans = [p for p in state.plans if p.get("Status") in (APPROVED_STATUS, REVIEWED_STATUS)]
    elif "all" in words:
        plans = list(state.plans)
    else:
        plans = [p for p in state.plans if named_by(p, words)]
    unit = facts.get("unit")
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
        # so an issue stacked on a branch that is already pushed orders like
        # an issue on the base. `start_of` asks that such a branch is in this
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


def pull_of(branch, state):
    """Return the open pull request whose head is the branch, or None."""
    return next((p for p in state.pulls or [] if p["head"] == branch), None)


def worktree_of(state, facts):
    """Return the folder where the run's unit is built, or None where two
    checkouts hold branches of the unit or the run has no unit yet."""
    unit = unit_of_run(state, facts)
    if unit is None:
        return None
    # Every plan of the unit counts, also one that the owner's words leave
    # out, so that each call of the run finds the same folder.
    names = {p.get("Branch") for p in state.plans if unit_of_plan(p) == unit}
    # Two spellings of one folder, such as through a link, count as one
    # checkout, and the folder keeps the spelling that git listed.
    held = {os.path.realpath(b["worktree"]): b["worktree"] for b in state.branches or []
            if b["name"] in names and b["worktree"]}
    if len(held) > 1:
        return None
    # git refuses a second worktree on a branch that a checkout holds, so a
    # unit begun in a checkout, such as the main one, is built there.
    if held:
        return next(iter(held.values()))
    # A folder of worktrees that the read could not give stops the run in
    # `stop_reason`, before any step uses this path.
    return os.path.join(labelled(state, "worktrees"), WORKTREE_PREFIX + unit)


def start_of(plan, state, worktree, run_branches=()):
    """Return where the build of the plan's issue starts, with the reason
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
    pull = pull_of(name, state)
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
    # branch is read, because no step can tell the two issues apart.
    if sum(1 for p in state.plans if p.get("Branch") == name) > 1:
        return Start(HALTED, "two plans name the branch %s; the owner decides" % name)
    if state.branches is None or state.pulls is None:
        return Start(HALTED, "the branches or the pull requests could not be read")
    branch = next((b for b in state.branches if b["name"] == name), None)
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
        ci = labelled(state, "ci")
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
    local = {b["name"] for b in state.branches if b["local"]}
    if base != labelled(state, "base") and base not in local | set(run_branches):
        return Start(HALTED, "the branch it stacks on, %s, is not in this clone" % base)
    return Start(BRANCH, "no branch yet")


def issues_of(state, facts):
    """Return (each plan of the run in landing order with its start, the
    plans whose bases lead back to themselves)."""
    ordered, cycles = landing_order(run_plans(state, facts))
    worktree = worktree_of(state, facts)
    branches = [p.get("Branch") for p in ordered]
    return [(p, start_of(p, state, worktree, branches)) for p in ordered], cycles


def plan_of_issue(state, facts):
    """Return the plan of the issue the call is for, or None."""
    return next((p for p in state.plans if slug_of(p) == facts.get("issue")), None)


# ---------------------------------------------------------------------------
# The issue each outcome is for
# ---------------------------------------------------------------------------

def current(state, facts):
    return facts.get("issue")


def built_key(issue):
    """Return the fact that says the run reached the CI of the issue's pushed head."""
    return "built_" + issue


def starts_of(state, facts):
    """Return each issue of the run in landing order with where its build
    started, as `open` recorded it, or as the state gives it before `open`
    records it. An issue whose CI this run reached counts at REVIEW, because
    nothing of it is left to build, and its pull request waits for its
    reviews."""
    # The starts are recorded at `open`, because a review writes the pull
    # requests of a fresh read into the run file, and an issue that this run
    # pushed would then start at its review or stop on a head that no check
    # has reached yet.
    if "starts" in facts:
        recorded = [tuple(e.split(":", 1)) for e in facts["starts"].split(",") if e]
    else:
        issues, _ = issues_of(state, facts)
        recorded = [(slug_of(p), s.at) for p, s in issues]
    # Say the run built issues a and b, and the owner asks for changes on a's
    # review. The redirect leads to a's CI, and b's recorded start still
    # reads `branch`, or `ci` where b's pull request was open at `open`.
    # Counted at either, b would be built or watched again. A head of b that
    # ends red later is handled by the CI watch, as the step `ci` says, and
    # the next `open` starts b at its CI again.
    return [(slug, REVIEW if at in (BRANCH, CI) and facts.get(built_key(slug)) else at)
            for slug, at in recorded]


def recorded_starts(state, facts):
    """Return the starts of the run as `open` records them."""
    return ",".join("%s:%s" % e for e in starts_of(state, facts))


def first_at(*starts):
    """Return a function that names the first issue of the run whose build
    starts at one of starts."""
    def pick(state, facts):
        return next((slug for slug, at in starts_of(state, facts) if at in starts), None)
    return pick


def after_current(*starts):
    """Return a function that names the first issue after the current one,
    in landing order, whose build starts at one of starts."""
    def pick(state, facts):
        entries = starts_of(state, facts)
        slugs = [slug for slug, _ in entries]
        at = slugs.index(facts["issue"]) + 1 if facts.get("issue") in slugs else 0
        return next((slug for slug, s in entries[at:] if s in starts), None)
    return pick


def to_build(at, pick_among):
    """Return a function that names the issue that pick_among names among
    the issues still to build, those at the commits or at their CI, where
    that issue starts at `at`."""
    def pick(state, facts):
        slug = pick_among(BRANCH, CI)(state, facts)
        return slug if slug and dict(starts_of(state, facts))[slug] == at else None
    return pick


def last_review_key(issue):
    """Return the fact that holds the review the run showed last for the issue."""
    return "last_review_" + issue


def review_after_ci(state, facts):
    """Return the issue whose head the step `ci` goes on to show for review:
    none while an issue is left to build, the current one where the run
    showed it a review already, as after a redirect, and else the first to
    review."""
    if after_current(BRANCH, CI)(state, facts):
        return None
    if facts.get(last_review_key(facts["issue"])):
        return facts["issue"]
    return first_at(*REVIEWED)(state, facts)


def back_to(review, pick):
    """Return a function that names the issue that pick names, where the
    review the run showed that issue last is the step that review names."""
    def picked(state, facts):
        issue = pick(state, facts)
        # An issue that the run has shown no review gets "How it works"
        # first, because its guided review goes out only after the owner
        # approved "How it works".
        shown = facts.get(last_review_key(issue or ""), "how-it-works")
        return issue if issue and shown == review else None
    return picked


def when_none(blocker, pick):
    """Return a function that names the issue pick names, where blocker names
    none."""
    return lambda state, facts: None if blocker(state, facts) else pick(state, facts)


def unit_of_run(state, facts):
    """Return the unit of the run: the call's `--unit`, else the one unit of
    the plans of the run, or None where they name several or none."""
    units = {unit_of_plan(p) for p in run_plans(state, facts)}
    return facts.get("unit") or (units.pop() if len(units) == 1 else None)


def asks_unit(state, facts):
    """Return whether the plans of the run name more than one unit and the
    call named none."""
    return unit_of_run(state, facts) is None


def units_to_ask(state, facts):
    """Return "-" where the run asks which unit, so that the outcome that
    names the unit is printed."""
    return "-" if asks_unit(state, facts) else None


def first_past_issue_when_all_past_or_merged(state, facts):
    """Return the first issue of the run that starts at `past`, where every
    issue of the run starts at `past` or merged outside the stages, or
    None."""
    starts = starts_of(state, facts)
    # The message is for a past issue, because the step `message` checks out
    # the branch of its issue, and the branch of a merged pull request may be
    # deleted from this clone.
    past = [slug for slug, at in starts if at == PAST]
    # A run of merged issues alone gives None and ends at the list of issues,
    # which names the command of each.
    return past[0] if past and all(at in (PAST, MERGED) for _, at in starts) else None


def plans_to_merge(state, facts):
    """Return the plans of the run's unit that the merge lands: every plan of
    the unit, also one that the owner's words leave out, except a plan whose
    pull request merged outside the stages."""
    unit = unit_of_run(state, facts)
    # For a pull request that merged outside the stages, the merge closes its
    # item and marks its plan merged, whatever the plan's status, so such a
    # plan does not hold back the unit.
    # Where the branches could not be read, no plan counts as merged, so a
    # plan that merged holds back the unit, because nothing shows its merge.
    merged = {b["name"] for b in state.branches or [] if b["state"] == "merged"}
    return [p for p in state.plans
            if unit_of_plan(p) == unit and p.get("Branch") not in merged]


def merge_hold(plan, state):
    """Return why the plan holds the merge of its unit back, or None where
    it reads `reviewed` and has an open pull request whose head is green, or
    has no checks where the repository has no CI."""
    if plan.get("Status") != REVIEWED_STATUS:
        return "its plan reads `Status: %s`" % plan.get("Status")
    pull = pull_of(plan.get("Branch"), state)
    if pull is None:
        return "it has no open pull request"
    # A CI that could not be read counts as CI here, as the merge counts it,
    # so a head without checks holds the merge back. `start_of` still shows
    # such a head for review, where the owner sees its checks as none.
    if pull["checks"] == "SUCCESS" or (pull["checks"] == "none"
                                       and labelled(state, "ci") == "none"):
        return None
    return "pull request #%s, checks %s" % (pull["number"], pull["checks"])


def merge_holds(state, facts):
    """Return one line per plan that holds the merge of the run's unit back,
    its slug and its reason, in the order of the plans of the state."""
    return ["%s: %s" % (slug_of(p), merge_hold(p, state)) for p in plans_to_merge(state, facts)
            if merge_hold(p, state)]


def issue_when_unit_ready(state, facts):
    """Return the issue of the call where the run's unit is ready for the
    merge, as `merge_hold` judges each plan that the merge lands, or None."""
    plans = plans_to_merge(state, facts)
    # A unit with no plan left to merge has nothing to hand over. The
    # outcome is for the call's own issue, which every call after `open`
    # names, as `parse_args` requires.
    if plans and not merge_holds(state, facts):
        return facts.get("issue")
    return None


def unit_to_mark(state, facts, status):
    """Return the run's unit when the build should mark it as waiting for its
    postmortem, else None. That is when every plan that the merge lands
    reads `Status: reviewed` and the unit has no record yet, which `status`
    gives as None."""
    plans = plans_to_merge(state, facts)
    # Only the statuses count, and the heads do not, because the merge lands
    # every reviewed plan. A unit whose runs still go is then marked before
    # the owner can type `kt-merge` for it.
    if not plans or any(p.get("Status") != REVIEWED_STATUS for p in plans):
        return None
    # Any record, waiting or recorded, means the unit was marked. A second
    # mark would make the postmortem ask again which lessons to keep, or
    # write a waiting record over the recorded one.
    return None if status else unit_of_run(state, facts)


# ---------------------------------------------------------------------------
# The parts and the values of the steps
# ---------------------------------------------------------------------------

def fixed_parts(*names):
    """Return a parts function that gives the same parts in every situation."""
    return lambda state, facts: list(names)


def merge_style_of(state, facts):
    """Return the merge style of the issue: its plan's line, or the owner's
    answer in this run, or None."""
    plan = plan_of_issue(state, facts) or {}
    return plan.get("Merge style") or facts.get(merge_style_key(facts.get("issue") or ""))


def merge_style_key(issue):
    """Return the fact that holds the owner's merge style for the issue."""
    return "merge_style_" + issue


def lacks_merge_style(state, facts):
    """Return whether the issue's plan has no `Merge style:` line and the
    owner has not answered it in this run."""
    return not merge_style_of(state, facts)


def issues_parts(state, facts):
    """Return the parts of the step that lists the issues, with the question
    which unit where the plans of the run name more than one."""
    return ["issues"] + (["issues-units"] if asks_unit(state, facts) else [])


def on_base(state, facts):
    """Return whether the issue's plan stacks on no other branch."""
    return (plan_of_issue(state, facts) or {}).get("Base") == labelled(state, "base")


def base_ref(state, facts):
    """Return the ref the issue's branch is cut from and counted against:
    origin's base, or the branch it stacks on."""
    plan = plan_of_issue(state, facts) or {}
    return "origin/" + labelled(state, "base") if on_base(state, facts) else \
        (plan.get("Base") or "<base>")


def ci_skill(plan):
    """Return the skill that the plan's `Steps:` line names for CI, or None."""
    m = CI_STEP.search(plan.get("Steps") or "")
    return m.group(1) if m and m.group(1) != "none" else None


def ci_parts(state, facts):
    """Return who checks the pushed head: the skill the plan names for CI,
    katai's own watch, or the local checks of a repository without CI."""
    ci = labelled(state, "ci")
    # The plan's `Steps:` line is asked before the repository's CI, because a
    # skill that takes the step also knows a CI that the files do not show.
    if ci_skill(plan_of_issue(state, facts) or {}):
        way = "ci-skill"
    elif ci == "none":
        way = "ci-local"
    # A CI that reads `unknown` gets the part that asks the owner whether a CI
    # checks the pull requests here, as a stage does where its text is
    # silent.
    elif ci.startswith("unknown"):
        way = "ci-unknown"
    else:
        way = "ci-watch"
    # A skill that takes the step gets the rules of handing a step over.
    return ["where", way, "ci"] + (["handing"] if way == "ci-skill" else [])


def stop_reason(state, facts):
    """Return why the stage stops, or None where it goes on."""
    if isinstance(state, Stop):
        return state.reason
    # `read_sync` marks the value with `(fetch failed: ...)` when the fetch of
    # `open` failed.
    if "fetch failed" in labelled(state, "base vs origin"):
        return ("the fetch failed (%s), and the branches are cut from what the fetch brought"
                % labelled(state, "base vs origin"))
    if state.by_label.get("plan"):
        return ("the units folder or the folder of a unit could not be read: plan: %s"
                % state.by_label["plan"][0])
    if not run_plans(state, facts):
        return ("no plan in the units folder, %s, is named, or none is approved or reviewed"
                % labelled(state, UNITS_FOLDER))
    if unit_of_run(state, facts) and labelled(state, "worktrees") == "unknown":
        return "the folder of katai's worktrees could not be read"
    if unit_of_run(state, facts) and worktree_of(state, facts) is None:
        return ("two checkouts hold branches of the unit %s, and the build of a unit runs "
                "in one; the owner decides" % unit_of_run(state, facts))
    return None


def stop_values(state, facts):
    return {"reason": stop_reason(state, facts)}


def frame_values(state, facts):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(state, "checkout"), "github": labelled(state, "github"),
            "owner": labelled(state, "owner")}


def issue_line(plan, start):
    """Return the line of one issue: its slug, its branch and base, its item,
    and where its build starts."""
    return "%s: branch %s on %s, item %s; %s (%s)" % (
        slug_of(plan), plan.get("Branch"), plan.get("Base"), item_of(plan) or "none",
        {BRANCH: "starts at the commits", CI: "starts at the CI of its head",
         REVIEW: "starts at its review", HALTED: "stops", MERGED: "merged",
         PAST: "past the build"}[start.at],
        start.reason)


def issues_values(state, facts):
    """Return one line per issue of the run, in landing order, with where it
    starts or why it does not, the count of changed tracked files, and the
    units of the run, which the question which unit lists."""
    issues, cycles = issues_of(state, facts)
    lines = [issue_line(p, s) for p, s in issues]
    lines += ["%s: stops, because its `Base:` leads back to its own branch" % slug_of(p)
              for p in cycles]
    units = sorted({unit_of_plan(p) for p in run_plans(state, facts)})
    return {"issues": bullets(lines), "tracked_changes": labelled(state, "tracked changes"),
            "units": ", ".join(units)}


def main_checkout(state):
    """Return the main checkout's path, from the `checkout` value."""
    value = labelled(state, "checkout")
    # A linked checkout reads `<path> (linked, main <path>)`, and the main
    # checkout `<path> (main)`.
    linked = value.partition(" (linked, main ")[2]
    return linked[:-1] if linked else value.rpartition(" (main)")[0]


def issue_values(state, facts):
    """Return the values that the steps of an issue name: its plan and its
    header lines, its branch and base, the folders, the checks' inputs, the
    skills of its steps and the pull requests."""
    plan = plan_of_issue(state, facts) or {}
    slug = facts.get("issue") or "<issue>"
    folder = unit_folder(state, unit_of_run(state, facts))
    pr_step = PULL_REQUEST_STEP.search(plan.get("Steps") or "")
    pull = pull_of(plan.get("Branch"), state)
    return {
        "issue": slug,
        "worktree": worktree_of(state, facts) or "<worktree>",
        "plan": os.path.join(folder, slug + PLAN_SUFFIX),
        "unit_folder": folder,
        "checks_folder": os.path.join(folder, CHECKS_FOLDER),
        "note_path": os.path.join(main_checkout(state), ".katai", "AGENTS.md"),
        "branch": plan.get("Branch") or "<branch>",
        "base_branch": plan.get("Base") or "<base>",
        "base": base_ref(state, facts),
        "range": "%s...HEAD" % base_ref(state, facts),
        "pr_title": plan.get("PR title") or "<PR title>",
        "reviewer": plan.get("Reviewer") or "none",
        "pr_body": plan.get("PR body") or "empty",
        "merge_style": merge_style_of(state, facts) or "unknown",
        "commit_checks": plan.get("Commit checks") or "none",
        # Where the `Steps:` line names no skill for the pull requests, katai's
        # own github skill takes them.
        "pull_request_skill": pr_step.group(1) if pr_step else "kt-github",
        "ci_skill": ci_skill(plan) or "none",
        "ci": labelled(state, "ci"),
        "records": labelled(state, "records"),
        "owner": labelled(state, "owner"),
        "standards": STANDARDS,
        "pull": ("#%s, head %s, checks %s, merge %s, review %s, %s open threads, %s comments "
                 "after the last push" % (pull["number"], pull["sha"], pull["checks"],
                                          pull["merge"], pull["review"], pull["threads"],
                                          pull["comments"])) if pull else "none",
    }


def message_values(state, facts):
    """Return the issues of the run, the owner's open pull requests as GitHub
    shows them now, and the plans of the unit that hold its merge back, each
    with its reason."""
    pulls = ["#%s %s onto %s, head %s, checks %s, review %s" % (
        p["number"], p["head"], p["base"], p["sha"], p["checks"], p["review"])
        for p in state.pulls or []]
    plans = plans_to_merge(state, facts)
    held = merge_holds(state, facts)
    # "none" says that no plan holds the merge back, so the unit is ready,
    # and the message then leads to the handover.
    return {**issues_values(state, facts), "pulls": bullets(pulls),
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


def record_path(state, unit):
    """Return the path of the unit's record, `postmortem.md` in its folder."""
    return os.path.join(unit_folder(state, unit), RECORD_FILE)


def waiting_record(unit, branches, today):
    """Return the text of the record of a unit that waits for its postmortem:
    `Status: waiting`, its `Unit:` line, the date and one line per branch."""
    return "".join(["Status: %s\n" % WAITING_STATUS, "Unit: %s\n" % unit,
                    "Date: %s\n" % today.isoformat()]
                   + ["Branch: %s\n" % b for b in branches])


def handover_parts(state, facts):
    """Return the parts of the step `handover`: what the postmortem finds of
    the unit, the handover where the install recorded a tool for it, and in
    every case the way on in this session, which a session without such a
    tool takes."""
    # The step `message` records whether the unit's record reads `recorded`.
    # The postmortem then has nothing to do and goes on to the merge at once.
    found = "handover-recorded" if facts.get("recorded") == "yes" else "handover-marked"
    return (["handover", found] + (["handover-tool"] if state.handover_tools else [])
            + ["handover-here"])


def handover_values(state, facts):
    """Return the values of the step `handover`: the unit, the unit's
    folder, the files of the plans that the merge lands, the unit's record,
    the checkout, the handover tools, and the
    postmortem stage's step script in two forms. `main` prints the step only
    where `checked_ready` finds every one of those plans reviewed and green.

    A session after a handover has no skill open and runs the
    resolved path, which the permission rules that the installer writes
    approve.
    """
    unit = unit_of_run(state, facts)
    script = postmortem_script(facts["script"])
    return {"unit": unit, "unit_folder": unit_folder(state, unit),
            "plans": bullets([p["file"] for p in plans_to_merge(state, facts)]),
            "record_file": record_path(state, unit),
            "checkout": labelled(state, "checkout"),
            "handover_tools": handover_tools.tools_entry(state.handover_tools),
            # The installer normalises the paths of its rules the same way,
            # by their text and without following links.
            "postmortem_script": script,
            "resolved_postmortem_script": os.path.normpath(script)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)
# When the owner is asked which unit, the command back to `open` carries the
# owner's words for the issues, so that the unit narrows the run the owner
# named.
KEEP_ISSUES = Option("issues", value=None, optional=True)
ISSUE = Option("issue", value=None, optional=False)
MERGE_STYLE = Option("merge-style", value=None, optional=False)
# The issue whose review the owner approved, which the call marks reviewed.
REVIEWED_ISSUE = Option("reviewed", value=None, optional=False)


def to(step, words, issue=current, options=(ISSUE,)):
    return Outcome(words, step, options, issue)


# The rows stand in the order the stage runs them, which `next_step` follows
# to skip a step that does not apply.
STEPS = {
    "stop": Step("the stage cannot run here", fixed_parts("stop"), stop_values, (), None),
    "issues": Step("the issues of this run", issues_parts, issues_values, (
        Outcome("the owner named the unit", "open", (UNIT, KEEP_ISSUES), units_to_ask),
        to("merge-style", "the first issue to build starts at the commits",
           to_build(BRANCH, first_at)),
        to("ci", "the first issue to build has an open pull request whose runs are going or "
                 "ended red", to_build(CI, first_at)),
        to("how-it-works", "no issue is to build, and an open pull request waits for its review",
           when_none(first_at(BRANCH, CI), first_at(REVIEW))),
        to("message", "every issue of the run is past the build or merged",
           first_past_issue_when_all_past_or_merged),
    ), None),
    "merge-style": Step("ask the merge style", fixed_parts("where", "merge-style", "facts"),
                        issue_values, (
        to("branch", "the owner answered the merge style", options=(ISSUE, MERGE_STYLE)),
    ), lacks_merge_style),
    "branch": Step("cut the branch", fixed_parts("where", "branch"), issue_values, (
        to("commits", "the branch is cut"),
    ), None),
    "commits": Step("land the plan's commits", fixed_parts("where", "commits"), issue_values, (
        to("checks", "the plan's last commit landed"),
    ), None),
    "checks": Step("check the change", fixed_parts("where", "checks"), issue_values, (
        to("push", "every check ran and each finding is closed"),
    ), None),
    "push": Step("push and open the pull request", fixed_parts("where", "push", "handing"),
                 issue_values, (
        to("ci", "the pull request is open"),
    ), None),
    "ci": Step("check the pushed head", ci_parts, issue_values, (
        to("merge-style", "the next issue to build starts at the commits",
           to_build(BRANCH, after_current)),
        to("ci", "the next issue to build has an open pull request whose runs are going or "
                 "ended red", to_build(CI, after_current)),
        to("how-it-works", "no issue is left to build, and a pull request waits for How it works",
           back_to("how-it-works", review_after_ci)),
        to("review", "no issue is left to build, and a pull request waits for its guided review",
           back_to("review", review_after_ci)),
    ), None),
    # "How it works" and the owner's answer to it come before the step
    # `review`, because the guided review goes out only after the owner
    # approved "How it works".
    "how-it-works": Step("show how the pull request works", fixed_parts("where", "how-it-works"),
                       issue_values, (
        # The session may also read the owner's answer back from the review
        # channel, where an earlier session showed "How it works".
        to("how-it-works-answer", "the owner answered How it works, now or in an earlier "
                                  "session"),
    ), None),
    "how-it-works-answer": Step("the owner's answer to How it works",
                                fixed_parts("where", "how-it-works-answer"), issue_values, (
        to("review", "approved"),
        to("how-it-works", "the owner asked for changes to the text of How it works"),
        to("redirect", "the owner asked for changes to the code"),
        to("rule-change", "the owner wrote that a rule changes now"),
    ), None),
    "review": Step("show the head for review", fixed_parts("where", "review"), issue_values, (
        to("answer", "the owner answered the review"),
    ), None),
    "answer": Step("the owner's answer", fixed_parts("where", "answer"), issue_values, (
        # The next pull request opens its reviews with "How it works", also
        # where the run showed it a review before, because the remarks of an
        # approval may change the branch it stacks on, and its branch is then
        # rebased onto that new head.
        to("how-it-works", "approved, and the next pull request waits for its review",
           after_current(*REVIEWED), options=(ISSUE, REVIEWED_ISSUE)),
        to("message", "approved, and no pull request waits for its review",
           when_none(after_current(*REVIEWED), current), options=(ISSUE, REVIEWED_ISSUE)),
        to("redirect", "the owner asked for changes"),
        to("rule-change", "the owner wrote that a rule changes now"),
    ), None),
    "redirect": Step("fold a redirect in", fixed_parts("where", "redirect"), issue_values, (
        to("ci", "the changes are pushed"),
    ), None),
    "rule-change": Step("change a rule", fixed_parts("where", "rule-change", "facts"),
                        issue_values, (
        to("ci", "the rule landed as a commit of this branch"),
        # A rule outside the repository is no code that an input passes, so
        # it gets no "How it works" of its own, and the issue goes back to
        # the review that the owner's answer came from.
        to("how-it-works", "the rule is a file outside the repository, and How it works waits "
                         "for its approval", back_to("how-it-works", current)),
        to("review", "the rule is a file outside the repository, shown in a chapter of its "
                     "own", back_to("review", current)),
    ), None),
    # The message leads on only where the unit is ready for its postmortem
    # and its merge, and else it ends the turn.
    "message": Step("the build-stage message", fixed_parts("message"), message_values, (
        to("handover", "the message is written, and the unit is ready for its postmortem",
           issue_when_unit_ready),
    ), None),
    # The last step: its text names the postmortem's command, which the
    # session runs after the handover or in this session. The postmortem
    # opens the merge of the unit when the unit's postmortem ends.
    "handover": Step("hand the unit to the postmortem stage", handover_parts, handover_values,
                     (), None),
}
# The options that `open` takes: the owner's words for the issues, and the
# unit where the plans of the run name more than one.
OPEN_OPTIONS = (Option("issues", value=None, optional=True),
                Option("unit", value=None, optional=True))


def next_step(name, state, facts):
    """Return name where its step applies to the issue, else the first step
    after it, in the order of STEPS, that applies."""
    names = list(STEPS)
    for n in names[names.index(name):]:
        if STEPS[n].applies is None or STEPS[n].applies(state, facts):
            return n
    raise StepError("no step after %s applies" % name)


def first_step(state, facts):
    """Return the name of the step that `open` prints, for the State of the
    repository or the Stop that the read returned."""
    return "stop" if stop_reason(state, facts) else "issues"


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


def filled_option(opt, issue, facts):
    """Return an option of an outcome's command with the value that the run
    gives it. The issue option takes issue, the issue the outcome is for.
    The option `--reviewed` takes the call's own issue, whose review the
    owner approved. The option `--issues` takes the owner's words that the
    call carried, and the next command requires it."""
    if opt.name == "issue":
        return opt._replace(value=issue)
    if opt.name == "reviewed":
        return opt._replace(value=facts["issue"])
    if opt.name == "issues":
        return opt._replace(value=facts["issues"], optional=False)
    return opt


def outcome_lines(step, state, facts, script):
    """Return the line of each outcome of a step whose function names an
    issue, with the command of the next step that applies to that issue.

    Every command that leads to a step of an issue carries the run's unit,
    and none is printed while the run has no unit.
    """
    lines = []
    # A stop has no outcome, and its State is a Stop that holds no plans.
    unit = unit_of_run(state, facts) if step.outcomes else None
    for o in step.outcomes:
        issue = o.issue(state, facts)
        if not issue or (o.step != "open" and unit is None):
            continue
        target = {**facts, "issue": issue}
        # An outcome that leads to `open` names it as it is, because `open`
        # is no step of the table and prints the first step itself.
        name = o.step if o.step == "open" else next_step(o.step, state, target)
        # The owner's words for the issues are left out where the call
        # carried none.
        options = [filled_option(opt, issue, facts) for opt in o.options
                   if opt.name != "issues" or facts.get("issues")]
        if o.step != "open":
            options.append(UNIT._replace(value=unit))
        lines.append("- %s: `%s`" % (o.words, command(script, name, options)))
    return lines


def render_step(name, state, facts, texts, script):
    """Return a step as it is printed: its title, its parts filled with the
    values of their placeholders, and one line per outcome with its command.

    Raises StepError when a part has no file in the steps folder, or holds a
    placeholder that the step gives no value.
    """
    step = STEPS[name]
    # The step `handover` builds the merge's path from the path this script
    # ran by.
    values = step.placeholders(state, {**facts, "script": script})
    parts = step.parts(state, facts)
    missing = [p for p in parts if p not in texts]
    if missing:
        raise StepError("no part %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[p].strip("\n"), values) for p in parts)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    lines = outcome_lines(step, state, facts, script)
    # A step without an outcome that names an issue ends the stage's turn,
    # and its text says what the owner types next.
    if lines:
        text += "\n## Next\n\n" + "\n".join(lines) + "\n"
    return text


def printed_name(step, state, facts):
    """Return the name of the step that a call prints: for `open` the one
    that `first_step` names, and for every other call the one it names."""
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


# What brings a worktree to an issue's branch: add the worktree, nothing,
# refuse, or switch it.
ADD, NOTHING, REFUSE, SWITCH = "add", "nothing", "refuse", "switch"


def entry_action(exists, head, changes, branch):
    """Return what brings a worktree to the issue's branch, from whether it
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
    # because they are this issue's.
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


def enter_issue(run_in, main, worktree, branch, base):
    """Bring the worktree to the issue's branch. A missing worktree is added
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
    """Return the State and the facts that the run file holds.

    Raises StepError that names `open` when no stage was opened for the unit
    in this repository.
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
        return from_json(data["state"]), data["facts"]
    # A run file of another version of this script holds other fields.
    except (KeyError, TypeError, AttributeError) as e:
        raise StepError("the run file %s cannot be read (%s); run `open` again" % (path, e))


def checked_issue(state, facts, issue):
    """Refuse a call whose issue is no issue of the run.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage for the unit.
    """
    slugs = [slug_of(p) for p in run_plans(state, facts)]
    if issue not in slugs:
        raise StepError("the run of this unit holds no issue %s; check the slug, or run "
                        "`open` to start again" % issue)


def checked_ready(state, facts):
    """Refuse a call of the step `handover` where the run's unit is not
    ready for the merge, as `merge_hold` judges each plan that the merge
    lands.

    Raises StepError that names the step `message`, which prints the
    handover's command only for a ready unit and names each plan that holds
    the merge back.
    """
    plans = plans_to_merge(state, facts)
    held = merge_holds(state, facts)
    if not plans or held:
        raise StepError("the unit %s is not ready for the merge (%s); run the step `message`"
                        % (unit_of_run(state, facts), "; ".join(held) or "no plan to merge"))


def write_run(path, state, facts):
    """Write the State and the facts as the run file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump({"state": to_json(state), "facts": facts}, f)


def read_texts(folder):
    """Return the text of each file in the steps folder, by its name without `.md`."""
    texts = {}
    for name in os.listdir(folder):
        if name.endswith(".md"):
            with open(os.path.join(folder, name)) as f:
                texts[name[: -len(".md")]] = f.read()
    return texts


def allowed_options(step):
    """Return the names of the options that a call of step may carry: those
    of `open`, or for any other step the issue, the unit and the options of
    each outcome that leads to it."""
    if step == "open":
        return {o.name for o in OPEN_OPTIONS}
    return {"issue", "unit"} | {o.name for s in STEPS.values() for out in s.outcomes
                        if out.step == step for o in out.options}


def parse_args(argv):
    """Parse the step's name and its `--<fact> <value>` options, and refuse a
    call that no step prints.

    Returns the step and the facts, with a hyphen of an option's name as an
    underscore. Raises StepError for a step that no call names, for an option
    that the step takes not, and for a later step without `--issue` or
    `--unit`.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    step, rest = argv[0], argv[1:]
    # Only `open` prints `stop` and the list of issues, so no call names them.
    if step != "open" and (step not in STEPS or step in FRAMELESS + ("issues",)):
        raise StepError("no step %s that a call names" % step)
    allowed = allowed_options(step)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<fact> <value>` pairs")
    facts = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (step, name))
        facts[name[2:].replace("-", "_")] = value
    if step != "open" and not facts.get("issue"):
        raise StepError("the step %s is for one issue; name it with `--issue <slug>`" % step)
    if step != "open" and not facts.get("unit"):
        raise StepError("the step %s is for one unit; name it with `--unit <slug>`" % step)
    return step, facts


def with_call_facts(facts, call_facts):
    """Return the recorded facts with those of a call added, and the owner's
    merge style kept for the issue it was asked for."""
    facts = {**facts, **call_facts}
    if "merge_style" in facts:
        facts[merge_style_key(facts["issue"])] = facts.pop("merge_style")
    return facts


def facts_to_record(name, facts):
    """Return the facts that the run file keeps after a call printed the step
    name. After either review, the run records the step's name under the
    issue's `last_review_<issue>`, so that a later `ci` or `rule-change` leads
    back to that review, as after a redirect. After the step `ci`, it records
    `built_<issue>`, which `starts_of` reads, so that no later outcome builds
    the issue again. The run
    does not keep the call's `--reviewed`, because the call has written that
    status, and a later review of the same issue sets it back."""
    kept = {k: v for k, v in facts.items() if k != "reviewed"}
    # Both facts stay for the rest of the run, and `open` starts the next run
    # without them.
    shown = {last_review_key(facts["issue"]): name} if name in REVIEW_STEPS else {}
    built = {built_key(facts["issue"]): "yes"} if name == "ci" else {}
    return {**kept, **shown, **built}


def status_change(step, plan, facts):
    """Return the status that a call of step sets on the plan, or None:
    `reviewed` for the plan that the call's `--reviewed` names while it reads
    `approved`, and `approved` for the plan whose "How it works" or guided
    review the step shows while the plan reads `reviewed`."""
    slug = slug_of(plan)
    if slug == facts.get("reviewed"):
        # A plan that reads another status, such as one without a `Status:`
        # line, gets none, because its issue stops at the list of issues and
        # has no build review that the owner could approve.
        return REVIEWED_STATUS if plan.get("Status") == APPROVED_STATUS else None
    # A review shown again, as after a red run, waits for an approval that
    # the owner has not given yet, and the merge lands no plan meanwhile.
    if step in REVIEW_STEPS and slug == facts.get("issue") and \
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


def read_record(state, unit):
    """Return the text of the unit's record, `postmortem.md` in its folder,
    or None where the file does not exist. Raises OSError where the file
    cannot be read."""
    # A unit without a plan gets the placeholder folder, which holds no
    # record, and `unit_to_mark` marks no unit without a plan anyway.
    try:
        with open(record_path(state, unit)) as f:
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


def with_tree(state, run_in, worktree):
    """Return state with the counts of changes of the unit's worktree, or
    with counts of zero where no worktree exists yet or the run has no unit.
    run_in gives the function that runs git in a folder, as `runner` does."""
    lines = (read_tree(run_in(worktree)) if worktree and os.path.isdir(worktree)
             else tree_lines(0, 0))
    return state._replace(by_label={**state.by_label, **label_values(lines)})


def main(argv=None, cwd=None, home=None, read=state_or_stop, fresh=fresh_pulls,
         enter=enter_issue, today=None):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-build: <reason>` on stderr when the call is
    refused, the step cannot be printed, the pull requests cannot be read
    again, a plan's status or the unit's waiting record cannot be written,
    the unit's record cannot be read or reads an unknown status, the unit's
    worktree cannot be brought to the issue's branch, a version of the
    unit's files cannot be kept or the run file cannot be written. read
    reads the repository, fresh reads the owner's open pull requests and
    enter brings the worktree to the branch, and a test passes functions of
    its own. today is the date that a waiting record carries.
    """
    # `open` reads the state from the repository, and every later call reads
    # it from the run file of the main checkout and the unit, so that two
    # sessions that build two units of one repository keep two runs.
    #
    # 1. We get the state and the facts recorded so far. `open` derives the
    #    unit first, and where the plans name several, it prints the question
    #    which unit and records no run, because the run file needs the unit.
    #    It counts the changes of the unit's worktree, which holds the build.
    # 2. A step that judges a pull request replaces the pull requests of the
    #    state by a fresh read. A read that fails prints one line with the
    #    reason, and the run file stays as it was, so that the same command
    #    runs the step again.
    # 3. A step of an issue brings the unit's worktree to the issue's branch
    #    before anything is written. A refusal leaves the run and the plans as
    #    they were, and the same command runs the step again once its cause,
    #    such as a change in the worktree, is gone.
    # 4. We keep the versions of the unit's files before the call writes into
    #    the unit's folder, so that the version holds the files as the earlier
    #    call left them. A copy that fails prints one line, because a call
    #    that went on would lose the version.
    # 5. We write the status that the call sets into the plan's file and into
    #    the state, before the step is put together, because the step reads
    #    the statuses: the lines of the message's issues and the test whether
    #    the unit is ready for its postmortem. The run file then records the
    #    new status, so that a later call and the plan files agree. A write
    #    that fails prints one line, and the same command writes the status
    #    again.
    # 6. We put the step together, and record the state and the facts in the
    #    run file. A message whose unit `unit_to_mark` names writes the
    #    unit's waiting record first, so that a postmortem that the owner
    #    types in a cleared session finds the unit, also where the chain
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
        step, call_facts = parse_args(sys.argv[1:] if argv is None else argv)
        main_checkout_path = main_checkout_at(runner, cwd)

        # 1. get the state
        if step == "open":
            state, facts = read(cwd, home), {}
            unit = (call_facts.get("unit") if isinstance(state, Stop)
                    else unit_of_run(state, call_facts))
            # The starts are recorded with the run, so that every later step
            # orders the issues as `open` found them.
            if not stop_reason(state, call_facts):
                facts = {"starts": recorded_starts(state, call_facts)}
                if unit:
                    facts["unit"] = unit
                # The changes are counted in the unit's worktree, and are zero
                # before a unit is named.
                state = with_tree(state, runner, worktree_of(state, facts))
        else:
            unit = call_facts["unit"]
            state, facts = read_run(run_path(main_checkout_path, unit, home))
        path = run_path(main_checkout_path, unit, home) if unit else None
        # The issue of the call is checked before any further read, so that a
        # misspelled one costs nothing.
        facts = with_call_facts(facts, call_facts)
        if step != "open":
            checked_issue(state, facts, facts["issue"])
        if facts.get("reviewed"):
            checked_issue(state, facts, facts["reviewed"])
        # The step `handover` reads the pull requests that the step `message`
        # recorded, which judged the unit ready when it printed the command.
        if step == "handover":
            checked_ready(state, facts)

        # 2. read the pull requests again
        if step in FRESH_STEPS:
            pulls, reason = fresh(cwd, home)
            if pulls is None:
                raise StepError("the pull requests could not be read again (%s); run the "
                                "same command again" % reason)
            state = state._replace(pulls=pulls)

        # 3. enter the unit's worktree
        if step != "open":
            plan = plan_of_issue(state, facts)
            # `open` stopped where the unit has no single worktree. A plan
            # without a `Branch:` line gives no branch, and git then refuses
            # with a reason that the call prints.
            reason = enter(runner, main_checkout_path, worktree_of(state, facts),
                           plan.get("Branch"), base_ref(state, facts))
            if reason:
                raise StepError(reason)

        # 4. keep the versions
        # A stop of `open` holds no plans, so it has no unit folder.
        if isinstance(state, State):
            keep_unit_versions(state, facts, step)

        # 5. write the status
        if step != "open":
            changes = [(p, status_change(step, p, facts)) for p in state.plans]
            state = state._replace(plans=[write_status(p, status) if status else p
                                          for p, status in changes])

        # 6. put the step together and record it
        text = printed(step, state, facts, read_texts(STEPS_FOLDER), script)
        name = printed_name(step, state, facts)
        marked = None
        if name == "message":
            status = record_status(read_record(state, unit_of_run(state, facts)))
            # Two facts differ here. Any record keeps the unit from a second
            # mark, and only a record that reads `recorded` means its
            # postmortem ran. The
            # step `handover`, a later call, reads `recorded` from the run file.
            facts = {**facts, "recorded": "yes" if status == RECORDED_STATUS else "no"}
            marked = unit_to_mark(state, facts, status)
        if marked:
            # The record names the branches of the plans that the merge
            # lands, and a pull request that merged outside the stages has
            # no plan among them.
            branches = [p["Branch"] for p in plans_to_merge(state, facts) if p.get("Branch")]
            write_waiting_record(record_path(state, marked),
                                 waiting_record(marked, branches, today))
        # A stop writes no run file, and removes the run file of its unit, so
        # that a later call names `open`. The runs of other units belong to
        # other sessions and stay. A run without a unit has no run file.
        if name == "stop" and path and os.path.exists(path):
            os.remove(path)
        elif name != "stop" and path:
            write_run(path, state, facts_to_record(name, facts))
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
