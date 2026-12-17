#!/usr/bin/env python3
"""Print one step of the seed stage of katai per call.

    step.py open [--next yes] [--invoked SKILL]
    step.py <step> [--<option> <value>]...

The stage's definition, `STEPS`, is a state machine: it maps each step to the
definition of that step, a StepDefinition, which holds the templates of its
text and its transitions. The rest of the script is the step engine, which
answers a call from the definition.

`open` reads the repository state, keeps it in a run file with the run
state, which is what a run keeps from call to call, and prints the first step
that the repository state calls for: a stop, the models of the roles, the
project seed, what the owner asked for, or the candidates of `kt-start-next`.
Every later call names the step that the last one ended with, lays the
options the session reported, such as the kind of the unit or its slug, over
the run state, and prints that step. A step's text is put together from its
templates, the files in `steps/`, and it ends with the command of each
transition.

A call that cannot be printed, such as a step that no transition leads to,
exits 2 with one line `kt-start: <reason>` on stderr and leaves the run file
as it was.
"""

import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import namedtuple

from repo_state import (LAST_UNIT_NUMBER, NOTE_PATH, PLAN_SUFFIX, SEED_FILE, STANDARDS,
                        STATE_FOLDER, UNIT_FOLDER_NAME, WORK_ITEMS_HEADING, RepoState, Stop,
                        from_json, listed, next_number, note_case, repo_state_or_stop,
                        to_json, unit_folder_name)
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
# Any text between two pairs of braces counts as a placeholder, so that a
# misspelled one is refused and not printed.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# The steps that print without the frame, because none of them seeds a unit
# or reports on one: a stop, the question for the models of the roles, and
# the project seed.
FRAMELESS = ("stop", "models", "project")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of a transition. A value of None stands for one
# that the session fills in, such as the unit's slug, and an optional option
# may be left out. The script requires no option, because the transitions that
# lead to one step carry different options, and `optional` only marks the
# option in the printed command.
Option = namedtuple("Option", "name value optional")
# One way a step can end: `label` is the text that the session matches against
# how the step ended, `to` the step it leads to or `open`, and `options` the
# options of its command.
StepTransition = namedtuple("StepTransition", "label to options")
# The definition of one step: its title, the function that gives the names of
# the templates of its text in order, the function that gives the value of
# each placeholder in them, and its transitions. A step without transitions
# ends the stage's turn.
StepDefinition = namedtuple("StepDefinition", "title templates template_values transitions")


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


def slug_of(plan):
    """Return the slug of a plan, the name of its file without `-plan.md`."""
    return plan["file"][: -len(PLAN_SUFFIX)]


def ticket_of(plan):
    """Return the ticket that a command names for a plan: its ticket without
    the word `existing`, or the plan's slug where it has none."""
    ticket = (plan.get("Ticket") or "none").replace(" existing", "")
    return slug_of(plan) if ticket == "none" else ticket


def unit_of_plan(plan):
    """Return the unit of a plan: the slug in the name of the unit folder it
    lies in, `a` for `0001-a`."""
    return plan["unit"]


def branch_and_pull(plan, branches, pulls):
    """Return the branch of a plan, and its open pull request, each None
    where there is none."""
    branch = next((b for b in branches if b["name"] == plan.get("Branch")), None)
    pull = next((p for p in pulls if p["head"] == plan.get("Branch")), None)
    return branch, pull


# The words of GitHub for checks that ended red, in the combined state of the
# checks on a head that the read gives as `checks`. The build stage's step
# script holds the same words, and each stage keeps its own copy, because a
# stage shares no code with another stage (ADR-0011).
RED = ("FAILURE", "ERROR")


def stage_of(plan, branches, pulls, waiting):
    """Return the stage that a work item in flight is at, and the command the
    owner types next, from its plan, its branch, its pull request and the
    units that wait for their postmortem."""
    # The cases are the stages of a work item in flight, and the first that
    # applies returns. The draft plan comes first, the merged pull request
    # before the reviewed plan, and the reviewed plan before the open pull
    # request, for the reasons in the notes at each. A reviewed plan waits
    # for the postmortem where its unit's record reads `waiting`, and else
    # for the merge.
    ticket = ticket_of(plan)
    # A draft plan comes first, because no branch is cut before its plan is
    # approved.
    if plan.get("Status") == "draft":
        return "plan, review not approved", "kt-plan, which resumes at the review"
    # A list that could not be read stands as None, so that an open pull
    # request that went unread reads as unknown and not as none.
    if branches is None or pulls is None:
        return ("unknown, because the branches or the pull requests could not be read",
                "read the pull request with `gh pr list --head %s --state all`"
                % plan.get("Branch"))
    branch, pull = branch_and_pull(plan, branches, pulls)
    # A merged pull request comes before the commit count, because its
    # branch still holds commits and would read as partly landed.
    if branch and branch["state"] == "merged":
        return "merged outside the stages", "kt-merge %s, which runs what is left" % ticket
    # Its work item waits for the postmortem or the merge, also with a closed
    # pull request, which the merge reports. A red head, red before or after
    # the approval, takes the work item back to the build, which starts it at its
    # CI.
    if plan.get("Status") == "reviewed" and not (pull and pull["checks"] in RED):
        # Without the waiting records, nothing tells the two stages apart.
        # `kt-postmortem` opens the merge itself where no postmortem waits, so
        # its command serves in both cases once the folder can be read.
        if waiting is None:
            return ("postmortem or merge, unknown because the units folder could not be "
                    "read", "kt-postmortem %s once the units folder can be read"
                    % unit_of_plan(plan))
        # The build marks the unit when its last plan reads reviewed, and the
        # postmortem opens the merge when it ends, so the merge comes after.
        if unit_of_plan(plan) in waiting:
            return ("postmortem, the build review approved",
                    "kt-postmortem %s" % unit_of_plan(plan))
        return "merge, the build review approved", "kt-merge %s" % ticket
    # A plan that reaches this case with an open pull request is not reviewed,
    # or its head ended red, so the pull request waits for the build's checks
    # and review.
    if pull:
        return ("build, checks and review",
                "kt-build %s, which resumes at the checks and reviews" % ticket)
    # A count that could not be read counts as no commits.
    if branch and branch["commits"]:
        return "build, partly landed", "the owner decides; kt-build stops for that work item"
    return "build waits", "kt-build %s" % ticket


def in_flight(repo_state):
    """Return the entries of the work in flight: each plan with its stage, each
    seed report that no plan names, each open pull request that no plan
    names, and each unit that waits for its postmortem and has no plan
    left. A read that failed, of the pull requests or of the waiting records,
    gives one entry that says so."""
    units = {unit_of_plan(p) for p in repo_state.plans}
    heads = {p.get("Branch") for p in repo_state.plans}
    entries = [(p["file"],) + stage_of(p, repo_state.branches, repo_state.pulls,
                                       repo_state.waiting)
               for p in repo_state.plans]
    pulls = repo_state.pulls or []
    # A unit with a seed report and no plan waits for its plan stage.
    entries += [("seed report of %s" % r["unit"], "plan waits", "kt-plan")
                for r in repo_state.seed_reports if r["unit"] not in units]
    if repo_state.pulls is None:
        entries.append(("pull requests", "unknown, because they could not be read",
                        "the owner decides"))
    entries += [("pull request #%s (%s)" % (p["number"], p["head"]), "outside the stages",
                 "the owner decides") for p in pulls if p["head"] not in heads]
    if repo_state.waiting is None:
        entries.append(("waiting records", "unknown, because the units folder could not be read",
                        "the owner decides"))
    # A typed `kt-merge` may land a unit that the build marked before its
    # postmortem ran. Its plans then read merged while its record still reads
    # waiting.
    entries += [("unit %s" % u, "postmortem, its pull requests merged",
                 "kt-postmortem %s" % u) for u in repo_state.waiting or [] if u not in units]
    return entries


def leftovers(repo_state):
    """Return one line per kind of leftover, with its count and its names.

    Whether a plan's ticket is closed is not read here, and the step's text has
    the session read it.
    """
    lines = []
    tracked = labelled(repo_state, "tracked changes")
    if tracked != "0":
        lines.append("tracked changes: %s" % tracked)
    # `base vs origin` reads `<ahead> <behind>`, maybe followed by why the
    # fetch failed.
    behind = labelled(repo_state, "base vs origin").split()
    if len(behind) >= 2 and behind[1].isdigit() and behind[1] != "0":
        lines.append("base behind origin: %s commits" % behind[1])
    # A branch whose pull request is open is in flight, and no leftover. That
    # holds for the `rules-` branch of a rule change too. Untracked files are
    # never a leftover. So only merged and closed branches are listed.
    for kind in ("merged", "closed"):
        group = ["%s%s%s" % (b["name"], " #%s" % b["number"] if b["number"] else "",
                             " [worktree %s]" % b["worktree"] if b["worktree"] else "")
                 for b in repo_state.branches or [] if b["state"] == kind and b["local"]]
        if group:
            lines.append("branch %s: %d (%s)" % (kind, len(group), ", ".join(group)))
    return lines


def first_step(repo_state, run_state):
    """Return the name of the step that `open` prints, for the RepoState of
    the repository or the Stop that the read returned."""
    # The first case that applies returns, and each case has its place for a
    # reason.
    #
    # A Stop is tested first, by its type, because it holds no other value.
    if isinstance(repo_state, Stop):
        return "stop"
    # A role without a model comes next, before every step of the
    # repository, because the models hold in every repository of the user.
    # Its step ends with `open`, which then prints the step that this
    # repository needs.
    if repo_state.roles_without_model:
        return "models"
    # A missing note comes before the argument and the candidates, because
    # the project is seeded before any unit.
    if note_case(repo_state.note) == "none":
        return "project"
    # The value `next` of the run state, which the command of `kt-start-next`
    # passes, sends the run to the candidates.
    if run_state.get("next"):
        return "candidates"
    return "argument"


def with_note_move(templates, repo_state, run_state):
    """Return templates with the move of an earlier note before them, where
    the note lay at the earlier place when the run opened and no step of the
    run has printed the move yet."""
    # Only a step that reads or writes the note takes this, so that a start
    # that only reports moves no note. The RepoState keeps the note as `open`
    # read it, so the value `note_moved` of the run state, which `main`
    # records, says that the move was printed.
    if note_case(repo_state.note) == "earlier" and not run_state.get("note_moved"):
        return ["move-note"] + templates
    return templates


def project_templates(repo_state, run_state):
    """Return the templates of the project seed: its own text, the values it
    asks and how it asks."""
    # The template on the exclude line is left out where git already ignores
    # the note.
    exclude = [] if repo_state.note.excluded == "yes" else ["project-exclude"]
    # "The values asked once" cites the defaults of names, of branches and
    # commits and of the tracker, so the project seed prints those templates
    # too.
    return (["project"] + exclude
            + ["asked-once", "how-to-ask", "names", "branches-and-commits", "tracker"])


def context_templates(repo_state, run_state):
    """Return the templates of the context step: the read of the tickets only
    where the session reported tickets, and the rules of the tracker."""
    tickets = ["context-tickets"] if run_state.get("unit_kind") == "tickets" else []
    return with_note_move(tickets + ["context", "tracker"], repo_state, run_state)


def has_open_milestone(repo_state):
    """Return whether the repository has one open milestone or more."""
    return labelled(repo_state, "milestones").split(" ")[0] not in ("0", "unknown")


def candidates_templates(repo_state, run_state):
    """Return the templates of the step that finds candidates: the goals of an
    open milestone, or existing tickets."""
    # One open milestone or more means that the candidates are cut from its
    # goals, unless the session reported that they are existing tickets, as
    # after the last open milestone closed or after the owner named a list.
    goals = has_open_milestone(repo_state) and run_state.get("source") != "tickets"
    source = "candidates-milestones" if goals else "candidates-tickets"
    return with_note_move(["candidates", source, "tracker"], repo_state, run_state)


def triage_templates(repo_state, run_state):
    """Return "Check and cut" for candidates cut from goals, whose context
    the session loaded, and "Triage" for existing tickets."""
    return ["check-and-cut"] if run_state.get("unit_kind") == "candidates" else ["triage"]


def fixed_templates(*names):
    """Return a templates function that gives the same templates in every
    context."""
    return lambda repo_state, run_state: list(names)


def slugs_in_flight(repo_state):
    """Return the slugs in flight in the repository, sorted: the units of the
    plans, the seed reports and the waiting records, the work items of each
    seed report and the slugs of the plans. The step `names` prints them, and
    a new slug of the unit or of a work item must be none of them."""
    # A waiting unit keeps its slug, because `kt-postmortem <slug>` takes the
    # newest folder of the slug, and a new unit of that slug would hide it.
    return sorted({unit_of_plan(p) for p in repo_state.plans}
                  | {r["unit"] for r in repo_state.seed_reports}
                  | set(repo_state.waiting or [])
                  | {i for r in repo_state.seed_reports for i in r["work_items"]}
                  | {slug_of(p) for p in repo_state.plans})


def paths_values(repo_state, run_state):
    """Return the values that several steps name: the units folder, the
    unit's folder, the slugs in flight, the note's
    place, the unit's slug where the session reported it, and the skill the
    owner invoked. The unit's folder is the folder that the step `report`
    created for the unit and recorded in the run state, and a placeholder
    before that step."""
    # The note's path is the main checkout's path with NOTE_PATH after it.
    main = repo_state.note.path[: -len(NOTE_PATH) - 1]
    unit_folder = run_state.get("unit_folder", "<the unit's folder>")
    return {
        "units_folder": labelled(repo_state, "units"),
        "unit_folder": unit_folder,
        "slugs_in_flight": ", ".join(slugs_in_flight(repo_state)) or "none",
        "note_path": repo_state.note.path,
        "earlier_note": repo_state.note.earlier_path,
        "exclude_file": os.path.join(main, ".git", "info", "exclude"),
        "unit": run_state.get("unit", "<unit>"),
        "invoked": run_state.get("invoked", "none"),
        "standards": STANDARDS,
    }


def scouts_values(repo_state, run_state):
    """Return the values of the step `scouts`: those of `paths_values`, and
    the model lines of explore and trace that the RepoState holds."""
    return {**paths_values(repo_state, run_state),
            "explore_model": repo_state.model_lines["explore"],
            "trace_model": repo_state.model_lines["trace"]}


def frame_values(repo_state, run_state):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(repo_state, "checkout"),
            "github": labelled(repo_state, "github"), "owner": labelled(repo_state, "owner")}


def bullets(lines):
    """Return lines as a list of bullets, or "none" where there is no line."""
    return "\n".join("- " + line for line in lines) if lines else "none"


def in_flight_values(repo_state, run_state):
    """Return what is in flight and the leftovers, as the lines that the
    steps show."""
    return {**paths_values(repo_state, run_state),
            "in_flight": bullets(["%s: %s; next: %s" % e for e in in_flight(repo_state)]),
            "leftovers": bullets(leftovers(repo_state))}


def plan_script(script):
    """Return the path of the plan stage's step script, in the folder
    `kt-plan` beside the seed's skill folder. script is the path that the
    seed's step script ran by.

    The path keeps the prefix that script was run by, `..` included, so that
    the agent approves the plan stage's commands as it approves the seed's.
    """
    return os.path.join(os.path.dirname(os.path.dirname(script)), "..", "kt-plan",
                        "scripts", "step.py")


def report_section(text, heading):
    """Return the lines of the report's section under heading, up to the
    next heading of its level, stripped, or None where the report has no
    such section."""
    lines = text.split("\n")
    if heading not in lines:
        return None
    start = lines.index(heading) + 1
    end = next((i for i in range(start, len(lines)) if lines[i].startswith("# ")), len(lines))
    return "\n".join(lines[start:end]).strip("\n")


def written_work_items(path):
    """Return the Work items section of the seed report at path.

    Raises StepError that names the step `report` where the report is not
    written or has no Work items section, because the handover shows what
    the report holds.
    """
    try:
        with open(path) as f:
            text = f.read()
    except OSError as e:
        raise StepError("no seed report at %s (%s); write it as the step report says"
                        % (path, e.strerror))
    work_items = report_section(text, WORK_ITEMS_HEADING)
    if not work_items:
        raise StepError("the seed report %s has no section %s; write it as the step report says"
                        % (path, WORK_ITEMS_HEADING))
    return work_items


def handover_templates(repo_state, run_state):
    """Return the templates of the step `handover`: the handover where the
    install recorded a tool for it, and in every case the way on in this
    session, which a session without such a tool takes."""
    return (["handover"] + (["handover-tool"] if repo_state.handover_tools else [])
            + ["handover-here"])


def handover_values(repo_state, run_state):
    """Return the values of the step `handover`: those of `in_flight_values`,
    the seed report's path and its work items, the handover tools, and the plan
    stage's step script in two forms.

    The session runs `plan_script` by the path the seed ran by, which the
    `allowed-tools` lines of the seed's skills approve. A session after a
    handover has no skill open and runs the resolved path, which the
    permission rules that the installer writes approve.
    """
    values = in_flight_values(repo_state, run_state)
    report = os.path.join(values["unit_folder"], SEED_FILE)
    script = plan_script(run_state["script"])
    return {**values, "checkout": labelled(repo_state, "checkout"), "seed_report": report,
            "work_items": written_work_items(report),
            "handover_tools": handover_tools.tools_entry(repo_state.handover_tools),
            "plan_script": script, "resolved_plan_script": os.path.normpath(script)}


def position(plan, repo_state):
    """Return the line of one plan's position: its file and status, its
    branch with its commits, and its pull request."""
    branch, pull = branch_and_pull(plan, repo_state.branches or [], repo_state.pulls or [])
    # A branch that is gone from this clone has an entry too, so that
    # `stage_of` sees its merged pull request, and it has no commits to count
    # here.
    if repo_state.branches is None:
        where = "branches unknown"
    elif branch and branch["local"]:
        commits = "unknown" if branch["commits"] is None else branch["commits"]
        where = "branch %s, %s commits over %s" % (branch["name"], commits, plan.get("Base"))
    else:
        where = "no local branch %s" % plan.get("Branch")
    pr = ("pull request #%s open, checks %s, review %s" % (pull["number"], pull["checks"],
                                                             pull["review"])
          if pull else "no open pull request")
    return "%s, Status: %s; %s; %s" % (plan["file"], plan.get("Status"), where, pr)


def resume_values(repo_state, run_state):
    """Return the position and the next command of each entry of the work in
    flight, as the lines the session shows."""
    # `in_flight` gives the plans first, in their order, and then the entries
    # that no plan names: seed reports, pull requests, and units that wait for
    # their postmortem.
    entries = in_flight(repo_state)
    positions = [position(p, repo_state) + "; stage: " + stage
                 for p, (_, stage, _) in zip(repo_state.plans, entries)]
    positions += ["%s: %s" % (name, stage)
                  for name, stage, _ in entries[len(repo_state.plans):]]
    return {**in_flight_values(repo_state, run_state), "position": bullets(positions),
            "next": bullets(["%s: %s" % (name, nxt) for name, _, nxt in entries])}


def context_values(repo_state, run_state):
    """Return the values the unit rests on, each as `label: value`, with the
    folders and the note's text."""
    lines = ["%s: %s" % (label, v)
             for label, values in repo_state.by_label.items() for v in values]
    note = (repo_state.note.earlier_text if note_case(repo_state.note) == "earlier"
            else repo_state.note.text)
    return {**in_flight_values(repo_state, run_state), "values": "\n".join(lines),
            "note_text": note or ""}


def project_values(repo_state, run_state):
    """Return the values that the project seed recommends from, the exclude
    file, and the command to type again."""
    # The labels name the values of the read that suggest an answer to a
    # question of the project seed. The base and the merge style come first,
    # then the values of history that the template `project` names.
    history = ["%s: %s" % (label, v)
               for label in ("base", "merge style", "merge", "recent", "ci",
                             "milestones", "issues", "ticket keys", "release candidates",
                             "approvals")
               for v in repo_state.by_label.get(label, [])]
    # The command is `kt-start-next` where the run was opened with `next`, so
    # that the owner types again what the owner typed.
    command_again = "kt-start-next" if run_state.get("next") else "kt-start"
    return {**paths_values(repo_state, run_state), "values": "\n".join(history),
            "command": command_again}


def models_values(repo_state, run_state):
    """Return the values of the step `models`: one line per installed agent
    with the roles that have no model, and the script that records an
    answer."""
    return {"agents": bullets(["%s: %s" % (a, ", ".join(roles))
                               for a, roles in sorted(repo_state.roles_without_model.items())]),
            "role_models": os.path.join(STANDARDS, "scripts", "role_models.py")}


def stop_values(repo_state, run_state):
    return {"reason": repo_state.reason}


def candidates_values(repo_state, run_state):
    """Return the values of the step that finds candidates: what is in
    flight, the leftovers and the milestones line."""
    return {**in_flight_values(repo_state, run_state),
            "milestones": labelled(repo_state, "milestones")}


UNIT = Option("unit", value=None, optional=False)
INVOKED = Option("invoked", value=None, optional=True)


# The options that `open` takes. The step `models` leads back to `open` with
# them, so that the owner's command goes on as it was typed.
OPEN_OPTIONS = (Option("next", value="yes", optional=True), INVOKED)


def unit_kind_options(value):
    """Return the options of a transition that names the kind of the unit.

    Each such transition also takes `--invoked`, because the owner's argument
    that the kind comes from may name a way of working.
    """
    return (Option("unit-kind", value=value, optional=False), INVOKED)


STEPS = {
    "stop": StepDefinition("the stage cannot run here", fixed_templates("stop"), stop_values,
                           ()),
    "models": StepDefinition(
        "ask for the models of the roles", fixed_templates("models"), models_values, (
            StepTransition("every answer is recorded", "open", OPEN_OPTIONS),
        )),
    "project": StepDefinition("seed the project", project_templates, project_values, ()),
    "argument": StepDefinition(
        "what the owner asked for", fixed_templates("argument"), in_flight_values, (
            StepTransition("the argument is empty or names plans in flight, and nothing else",
                           "resume", ()),
            StepTransition("the argument describes new work", "context",
                           unit_kind_options("description")),
            StepTransition("the argument names tickets that have not started", "context",
                           unit_kind_options("tickets")),
        )),
    "resume": StepDefinition(
        "where the work stands", fixed_templates("resume"), resume_values, (
            StepTransition("the argument also named tickets that have not started", "context",
                           unit_kind_options("tickets")),
        )),
    "candidates": StepDefinition(
        "find the candidates", candidates_templates, candidates_values, (
            StepTransition("the candidates are cut from a milestone's goals", "context",
                           unit_kind_options("candidates")),
            StepTransition("the candidates are existing tickets", "triage", ()),
            StepTransition("the last open milestone closed, so the candidates are existing "
                           "tickets", "candidates",
                           (Option("source", value="tickets", optional=False),)),
            StepTransition("there is no candidate, and the owner said what to work on",
                           "context", unit_kind_options("description")),
        )),
    "context": StepDefinition("load the context", context_templates, context_values, (
        StepTransition("a question goes to a scout", "scouts", ()),
        StepTransition("the context of the unit is loaded", "shape", ()),
        StepTransition("the context was loaded for candidates cut from goals", "triage", ()),
    )),
    "scouts": StepDefinition("send a scout", fixed_templates("scouts"), scouts_values, (
        StepTransition("the context needs more reading", "context", ()),
        StepTransition("the context of the unit is loaded", "shape", ()),
        StepTransition("the context was loaded for candidates cut from goals", "triage", ()),
    )),
    "triage": StepDefinition("check, cut and triage", triage_templates, in_flight_values, (
        StepTransition("the candidates are ready to put to the owner", "ask", ()),
    )),
    "ask": StepDefinition(
        "ask the owner which work is next", fixed_templates("ask"), in_flight_values, (
            StepTransition("the owner picked candidates cut from goals", "shape", ()),
            StepTransition("the owner picked existing tickets", "context",
                           unit_kind_options("tickets")),
            StepTransition("the answer corrects where the candidates come from", "candidates",
                           # Without `--source`, the candidates come again from where the
                           # repository's milestones say.
                           (Option("source", value="tickets", optional=True),)),
        )),
    "shape": StepDefinition(
        "shape each work item", fixed_templates("shape", "names"), paths_values, (
            StepTransition("each work item is shaped, and the unit has its slug", "challenge",
                           (UNIT,)),
        )),
    "challenge": StepDefinition(
        "put the choices to the owner",
        fixed_templates("challenge", "asked-once", "how-to-ask", "branches-and-commits",
                        "facts"),
        paths_values, (
            StepTransition("an answer gave a work item a new direction", "shape", ()),
            StepTransition("the choices are settled", "report", ()),
        )),
    "report": StepDefinition("write the seed report", fixed_templates("report"), paths_values, (
        StepTransition("the report and the note are written", "handover", (UNIT,)),
    )),
    "handover": StepDefinition("hand the unit to the plan stage", handover_templates,
                               handover_values, ()),
}


def command(script, target, options):
    """Return the shell line that prints a step."""
    words = ['python3 "%s" %s' % (script, target)]
    for o in options:
        word = "--%s %s" % (o.name, o.value or "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def render_step(name, repo_state, run_state, texts, script):
    """Return a step as it is printed: its title, its templates filled with
    their template values, and one line per transition with its command.

    Raises StepError when a template has no file in the steps folder, or holds
    a placeholder that the step gives no value.
    """
    step = STEPS[name]
    # A template_values function reads the path that this script was run by
    # from the run state, as `handover_values` does for the plan stage's step
    # script.
    template_values = step.template_values(repo_state, {**run_state, "script": script})
    templates = step.templates(repo_state, run_state)
    missing = [template for template in templates if template not in texts]
    if missing:
        raise StepError("no template %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[template].strip("\n"), template_values)
                       for template in templates)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    # A last step has no "Next", because it either ends the stage's turn or
    # names the next command in its own text, as the step `handover` names
    # the plan stage's `open`.
    if step.transitions:
        text += "\n## Next\n\n" + "\n".join(
            "- %s: `%s`" % (t.label, command(script, t.to, t.options))
            for t in step.transitions
        ) + "\n"
    return text


def printed_name(target, repo_state, run_state):
    """Return the name of the step that a call prints: for `open` the one
    that `first_step` names, and for every other call the one it names."""
    return first_step(repo_state, run_state) if target == "open" else target


def run_state_to_record(name, repo_state, run_state):
    """Return the run state that the run file keeps after the step name
    printed: the run state, the step's name, and that the note's move was
    printed where the step printed it."""
    moved = "move-note" in STEPS[name].templates(repo_state, run_state)
    return {**run_state, "last_step": name, **({"note_moved": "yes"} if moved else {})}


def printed(target, repo_state, run_state, texts, script):
    """Return what one call prints: for `open` the step that `first_step`
    names, for every other call the step it names, with the frame above it
    where it applies."""
    name = printed_name(target, repo_state, run_state)
    text = render_step(name, repo_state, run_state, texts, script)
    # The frame goes above the first step of `open` and above no step of
    # FRAMELESS, so that a first start gets the project seed's text alone.
    if target == "open" and name not in FRAMELESS:
        text = (fill(texts["frame"].strip("\n"), frame_values(repo_state, run_state))
                + "\n\n" + text)
    return text


def invoked_path(argv0):
    """Return the path that this script was run by, as the caller wrote it.

    `kt-start-next` runs the script as `<its folder>/../kt-start/...`, and
    the agent approves each next command only where it opens with that same
    text, so the path keeps its `..`. Where the script runs by another name,
    as under a test, its own path stands in.
    """
    if os.path.basename(argv0) != os.path.basename(__file__):
        return os.path.abspath(__file__)
    # A relative path is joined to the working folder without `abspath`,
    # which would fold its `..` away.
    return argv0 if os.path.isabs(argv0) else os.path.join(os.getcwd(), argv0)


def checkout_top(cwd):
    """Return the top folder of the checkout that cwd is in, or cwd where git
    finds none."""
    done = subprocess.run(["git", "rev-parse", "--show-toplevel"], cwd=cwd,
                          capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 else os.path.realpath(cwd)


def run_path(top, home):
    """Return the run file of this stage for the checkout at top."""
    # Two worktrees of one repository run the same stage side by side, and
    # each gets a file of its own.
    # Sixteen hex characters keep the file name short, and two checkouts of
    # one machine meet the same name only by chance.
    digest = hashlib.sha256(os.path.realpath(top).encode()).hexdigest()[:16]
    return os.path.join(home, *RUNS, "%s-%s.json" % (STAGE, digest))


def read_run(path):
    """Return the RepoState and the run state that the run file holds.

    Raises StepError that names `open` when no stage was opened in this
    checkout, or when the file is no JSON or holds other keys or fields.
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


def checked_unit(run_state, unit, target):
    """Refuse a call that names another unit than the run state of the run file holds.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage in this checkout. A call or a run file that
    names no unit passes, and so does the challenge round after a reshape,
    which may give the unit another slug.
    """
    reshaped = target == "challenge" and run_state.get("last_step") == "shape"
    if unit and run_state.get("unit") and unit != run_state["unit"] and not reshaped:
        raise StepError("the run in this checkout is for the unit %s, not %s; run `open` "
                        "to start again" % (run_state["unit"], unit))


def shares_number(names, name):
    """Return whether another unit folder among names, the names of the
    entries of the units folder, has the number of the unit folder name."""
    return len(folders_of_number(names, name)) > 1


def folders_of_number(names, name):
    """Return the sorted unit folders among names, the names of the entries
    of the units folder, that have the number of the unit folder name."""
    number = UNIT_FOLDER_NAME.fullmatch(name).group(1)
    return sorted(n for n in names
                  if (m := UNIT_FOLDER_NAME.fullmatch(n)) and m.group(1) == number)


def number_after_giving_up(names, name):
    """Return the lowest number that a claim tries after it gave up the
    unit folder name, which shares its number with other folders among
    names. Each folder of that number takes the next number after its place
    among them, so `0005-a` and `0005-b` try 6 and 7."""
    number = int(UNIT_FOLDER_NAME.fullmatch(name).group(1))
    return number + 1 + folders_of_number(names, name).index(name)


def claim_unit_folder(units, unit):
    """Create the folder of a new unit with the slug unit in units under the
    next free number, creating units first where it does not exist, and
    return its path. Raises OSError where the folder cannot be created, also
    where the units folder already holds the number `LAST_UNIT_NUMBER`."""
    # The claim runs in rounds until one folder keeps its number. Of two
    # seeds that took one number, at most one keeps it, because the folder
    # that a seed created before the other listed is seen by the other.
    #
    # 1. We list the units folder and take the next number, or a higher one
    #    where an earlier round gave a number up.
    # 2. We create the folder of that number. Where a seed of the same slug
    #    created it first, the round starts again.
    # 3. We list again, and keep the folder where no other folder has its
    #    number. Otherwise we give it up, and each of two seeds that saw the
    #    other tries a number of its own, so the next round parts them.
    lowest = 1
    while True:
        # 1. list and take the next number
        os.makedirs(units, exist_ok=True)
        names, reason = listed(units)
        if names is None:
            raise OSError(reason)
        number = max(next_number(names), lowest)
        # A folder of five digits would match no `UNIT_FOLDER_NAME`, so no
        # stage would find it and every later claim would take its number.
        if number > LAST_UNIT_NUMBER:
            raise OSError("the units folder %s has no free number up to %d, the last number "
                          "a unit folder can carry" % (units, LAST_UNIT_NUMBER))
        # 2. create the folder
        name = unit_folder_name(number, unit)
        path = os.path.join(units, name)
        try:
            os.mkdir(path)
        except FileExistsError:
            continue
        # 3. keep the folder or give it up
        names, reason = listed(units)
        if names is None:
            raise OSError(reason)
        if not shares_number(names, name):
            return path
        os.rmdir(path)
        lowest = number_after_giving_up(names, name)


def reshaped_folder(folder, unit):
    """Return the path that the unit folder folder gets when its unit takes
    the slug unit: the same number with the new slug, `0003-b` for `0003-a`
    and `b`."""
    number = int(UNIT_FOLDER_NAME.fullmatch(os.path.basename(folder)).group(1))
    return os.path.join(os.path.dirname(folder), unit_folder_name(number, unit))


def claim_or_rename_unit_folder(units, run_state):
    """Return the folder of the run's unit: a folder claimed now where the
    run has none, else the folder that the run claimed, renamed where a
    reshape gave the unit another slug. Raises OSError where a folder cannot
    be created or renamed."""
    folder = run_state.get("unit_folder")
    if not folder:
        return claim_unit_folder(units, run_state["unit"])
    reshaped = reshaped_folder(folder, run_state["unit"])
    # The folder keeps its number, and a seed report written under the old
    # slug moves with it. Where the write of the run file failed after a
    # rename, the run state still holds the old path, and the next call finds
    # the folder already renamed.
    if reshaped != folder and not (os.path.isdir(reshaped) and not os.path.exists(folder)):
        os.rename(folder, reshaped)
    return reshaped


def write_run(path, repo_state, run_state):
    """Write the RepoState and the run state as the run file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump({"repo_state": to_json(repo_state), "run_state": run_state}, f)


def read_texts(folder):
    """Return the text of each file in the steps folder, by its name without
    `.md`. A template of a step is one such text."""
    texts = {}
    for name in os.listdir(folder):
        if name.endswith(".md"):
            with open(os.path.join(folder, name)) as f:
                texts[name[: -len(".md")]] = f.read()
    return texts


def allowed_options(target):
    """Return the options that a call of target may carry, each with the
    values it takes, or None where it takes any value: those of `open`, or
    those of each transition that leads to target."""
    options = OPEN_OPTIONS if target == "open" else [
        o for s in STEPS.values() for t in s.transitions if t.to == target for o in t.options]
    allowed = {}
    for o in options:
        # An option that one transition fills in takes any value, and one that
        # every transition fixes takes each of the fixed values. Once an option
        # takes any value, a later fixed value does not narrow it.
        if o.value is None or allowed.get(o.name, set()) is None:
            allowed[o.name] = None
        else:
            allowed[o.name] = allowed.get(o.name, set()) | {o.value}
    return allowed


def parse_args(argv):
    """Parse the target and its `--<option> <value>` options, and refuse a
    call that no step prints.

    Returns the target and the run state of the call, with a hyphen of an
    option's name as an underscore. Raises StepError for a step that no
    transition leads to, for an option that no transition leading to the step
    carries, and for a value that no such transition gives the option.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    target, rest = argv[0], argv[1:]
    # A step that no transition leads to, such as `stop`, only `open` prints.
    if target != "open" and target not in {t.to for s in STEPS.values() for t in s.transitions}:
        raise StepError("no step %s that a call names" % target)
    # The options are read from the transitions in `STEPS` that lead to the
    # step, so that a step takes a new option by a change to those
    # transitions alone.
    allowed = allowed_options(target)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<option> <value>` pairs")
    call_run_state = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (target, name))
        values = allowed[name[2:]]
        if values is not None and value not in values:
            raise StepError("%s is one of %s" % (name, ", ".join(sorted(values))))
        call_run_state[name[2:].replace("-", "_")] = value
    return target, call_run_state


def main(argv=None, cwd=None, home=None, today=None, read=repo_state_or_stop):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-start: <reason>` on stderr when the call is
    refused, the step cannot be printed, a version of the unit's files cannot
    be kept or the run file cannot be written. read reads the repository, as
    `repo_state_or_stop` does, and a test passes a function that returns a
    RepoState of its own.
    """
    # `open` reads the repository state from the repository, and every later
    # call reads it from the run file, whose path follows from the checkout's
    # folder alone.
    #
    # 1. We get the repository state and the run state recorded so far. `open`
    #    starts a run with an empty run state.
    # 2. We lay the run state of this call over the recorded one, so that a
    #    value of this call wins over a recorded one of the same name, such
    #    as the slug of a unit that a reshape renamed.
    # 3. Where the run has claimed the unit's folder, we keep a version of
    #    each file of the unit that changed since its last kept copy. This
    #    comes before every write of the call, so that the version holds the
    #    files as the earlier call left them.
    # 4. Before the step `report`, which writes the seed report into the
    #    unit's folder, we claim that folder once per run and record it in
    #    the run state, so that a resumed run writes into the folder it began.
    #    A reshape that gave the unit another slug renames the folder, and its
    #    versions move with it.
    # 5. We put the step together, and record in the run file that it moved
    #    the note where it did, and which step it was.
    # 6. We print the step only after the run file is written, so that a
    #    step the session never finishes still leaves what it reported, and
    #    we print nothing where a call was refused.
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    today = today or datetime.date.today()
    script = invoked_path(sys.argv[0])
    try:
        # `main` parses before it reads or writes the run file, so that a
        # misspelled step or option leaves the run as it was.
        target, call_run_state = parse_args(sys.argv[1:] if argv is None else argv)
        path = run_path(checkout_top(cwd), home)

        # 1. get the repository state
        if target == "open":
            repo_state, run_state = read(cwd, home, today), {}
            # The file of an earlier run goes where the read stops the stage,
            # so that no later call reads it as this run's.
            if not isinstance(repo_state, RepoState) and os.path.exists(path):
                os.remove(path)
        else:
            repo_state, run_state = read_run(path)
            checked_unit(run_state, call_run_state.get("unit"), target)

        # 2. lay the call over the run state
        run_state = {**run_state, **call_run_state}

        # 3. keep the versions
        # The claim recorded an absolute path, and the owner may have removed
        # the folder since. A version kept by a call that is refused later
        # stays, because it holds the files as they were.
        if run_state.get("unit_folder") and os.path.isdir(run_state["unit_folder"]):
            unit_versions.keep_versions(run_state["unit_folder"], STAGE, target)

        # 4. claim the unit's folder
        if printed_name(target, repo_state, run_state) == "report":
            if not run_state.get("unit"):
                raise StepError("the run names no unit; run `challenge` with `--unit` first")
            # A run file holds the RepoState that `open` read, and every read
            # of the repository writes the `units` line, so the label is never
            # missing here.
            run_state["unit_folder"] = claim_or_rename_unit_folder(
                labelled(repo_state, "units"), run_state)

        # 5. put the step together and record it
        text = printed(target, repo_state, run_state, read_texts(STEPS_FOLDER), script)
        # A Stop writes no run file, because there may be no checkout whose
        # path names it.
        if isinstance(repo_state, RepoState):
            write_run(path, repo_state,
                      run_state_to_record(printed_name(target, repo_state, run_state),
                                          repo_state, run_state))
    # A folder that cannot be written, as under a sandbox that lets a command
    # write in the workspace only, is reported in one line and not as a
    # traceback.
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 6. print
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
