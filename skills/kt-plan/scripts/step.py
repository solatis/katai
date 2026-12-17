#!/usr/bin/env python3
"""Print one step of the plan stage of katai per call.

    step.py open [--unit SLUG]
    step.py <step> --unit SLUG

The stage's definition, `STEPS`, is a state machine: it maps each step to the
definition of that step, a StepDefinition, which holds the templates of the
step's text, its transitions and, for a step that a run may skip, a guard. The
rest of this script is the step engine, which answers a call from the
definition.

`open` reads the repository state, keeps it in a run file with the run state
and prints the first step that the repository state calls for: a stop, the
question which unit, the review of draft plans, or the first step of the
plans. The run state is what a run keeps from call to call: the options that
its calls gave, such as the unit, and the step that the last call printed.
Every later call names the step that the last one ended with and the unit,
and prints that step. A step's text is put together from its templates, the
files in `steps/`, and it ends with the command of each transition. A step
whose guard fails for this run, such as the tickets of a repository
without a tracker, is left out, and the command names the first enabled step
after it.

A call that cannot be printed, such as a step that no transition leads to,
exits 2 with one line `kt-plan: <reason>` on stderr and leaves the run file as
it was.
"""

import datetime
import hashlib
import json
import os
import re
import sys
from collections import namedtuple

from repo_state import (CHECKS_FOLDER, PLANNED_STATUS, STANDARDS, STATE_FOLDER, RepoState,
                        Stop, from_json, git_out, read_plans, repo_state_or_stop, runner,
                        to_json, unknown_value)
# `repo_state` puts the scripts folder of kt-standards on the path.
import handover_tools  # noqa: E402
from unit_versions import keep_versions  # noqa: E402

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
# The steps that read the unit folders again, because a step before them
# changed it after `open` read it.
FRESH_PLANS_STEPS = ("handover",)
# The steps that print without the frame, because they plan nothing.
FRAMELESS = ("stop", "unit")
# The steps that only `open` reaches, so that no call may name them.
INTERNAL_STEPS = ("stop", "unit")
# The heading that the root instruction file has where the repository has a
# documentation structure.
STRATEGY_HEADING = "Documentation strategy"
# How the tickets of a repository are made: by the skill that takes the
# tracker step, as GitHub issues, in another tracker, or not at all.
BY_SKILL, AS_GITHUB_ISSUES, IN_ANOTHER_TRACKER, NO_TICKETS = "skill", "github", "other", "none"
# The count of a key form in the `ticket keys` value, as in `AB-<n> 3/5`.
KEY_COUNT = re.compile(r" ([0-9]+)/([0-9]+)")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of a transition's command. A value of None stands for one that
# the run fills in, such as the unit's slug, and an optional option may be
# left out. The script requires no option, and `optional` only marks the
# option in the printed command.
Option = namedtuple("Option", "name value optional")
# One way a step can end: `label` is the text that the session matches against
# how the step ended, `to` is the step it leads to or `open`, and `options` are
# the options of its command.
StepTransition = namedtuple("StepTransition", "label to options")
# The definition of one step. `title` is its title. `templates` is the
# function that gives the names of the templates of its text in order, and
# `template_values` the function that gives the value of each placeholder in
# them. `transitions` are its transitions. `guard` is the function that says
# whether the step is part of this run, or None for a step that always is. A
# step without transitions is the last of the stage's run.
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


# ---------------------------------------------------------------------------
# The unit and where it stands
# ---------------------------------------------------------------------------

def units_at_stage(repo_state):
    """Return the unit slugs that have a seed report or a draft plan: those of
    the seed reports first, then those of the draft plans, each in the order
    of their folders."""
    units = [r["unit"] for r in repo_state.seed_reports]
    units += [p["unit"] for p in repo_state.plans if p.get("Status") == "draft"]
    return list(dict.fromkeys(units))


def plans_of(repo_state, unit):
    """Return the plans in the folder of the unit."""
    return [p for p in repo_state.plans if p["unit"] == unit]


def report_of(repo_state, unit):
    """Return the seed report of the unit, or None."""
    return next((r for r in repo_state.seed_reports if r["unit"] == unit), None)


def folder_of_unit(repo_state, unit):
    """Return the folder of the unit, where its seed report or its plans
    lie, or None where it has neither."""
    # The read takes all files of a unit from one folder, the newest of the
    # unit's slug, so the first file's folder is the folder of every file.
    paths = [r["path"] for r in repo_state.seed_reports if r["unit"] == unit]
    paths += [p["path"] for p in plans_of(repo_state, unit)]
    return os.path.dirname(paths[0]) if paths else None


def unit_folder(repo_state, unit):
    """Return the folder of the unit for a printed step, or "none" where it
    has neither a seed report nor a plan."""
    # `stop_reason` stops a unit that has neither before any step prints,
    # so "none" reaches no printed path.
    return folder_of_unit(repo_state, unit) or "none"


def the_unit(repo_state, run_state):
    """Return the unit the run is for: the one the call named, or the one
    unit at this stage, or None where neither gives one."""
    units = units_at_stage(repo_state)
    return run_state.get("unit") or (units[0] if len(units) == 1 else None)


def has_drafts(repo_state, run_state):
    """Return whether the unit of the run has draft plans."""
    return any(p.get("Status") == "draft"
               for p in plans_of(repo_state, the_unit(repo_state, run_state)))


def stop_reason(repo_state, run_state):
    """Return why the stage stops for its unit, or None where it goes on."""
    if isinstance(repo_state, Stop):
        return repo_state.reason
    # A unit folder that could not be read holds no unit that the stage can
    # tell, so its reason is shown and not read as an empty folder. The read
    # gives that reason the label `plan`, beside the folder's own `units`.
    if repo_state.by_label.get("plan"):
        return "the unit folders could not be read: plan: %s" % repo_state.by_label["plan"][0]
    unit = the_unit(repo_state, run_state)
    plans, report = plans_of(repo_state, unit), report_of(repo_state, unit)
    if unit is None or (not plans and report is None):
        return ("no seed report and no draft plan of %s in the units folder %s; the seed "
                "of the unit comes first" % (unit or "any unit", labelled(repo_state, "units")))
    # A plan that reads `approved` or `reviewed` is through this stage, and
    # the build writes `reviewed`.
    if plans and all(p.get("Status") in ("approved", "reviewed") for p in plans):
        # The step `approve` writes each plan's status and then marks the seed
        # report planned, so a session that ended between the two leaves the
        # report in flight.
        # A report written before reports had a status has no `Status:` line.
        status = ("`Status: %s`" % report["Status"] if report and report.get("Status")
                  else "no `Status:` line")
        left = (" The seed report %s still reads %s, because an approval was cut off: "
                "mark it %s as the step approve says." % (report["path"], status, PLANNED_STATUS)
                ) if report else ""
        return ("every plan of %s is approved or reviewed, so the unit is through this stage.%s"
                % (unit, left))
    return None


def tickets_made_by(repo_state, run_state):
    """Return how the tickets of the unit are made: by the skill that takes
    the tracker step, as GitHub issues, in another tracker, or not at all."""
    report = report_of(repo_state, the_unit(repo_state, run_state)) or {}
    # The skill that the seed report names is asked before the evidence.
    if report.get("tracker_skill"):
        return BY_SKILL
    keys, milestones, issues = (labelled(repo_state, label)
                                for label in ("ticket keys", "milestones", "issues"))
    # Another tracker's keys in the history win over GitHub issues, because a
    # GitHub issue there is a stray ticket. Evidence that reads `unknown`
    # counts as another tracker, whose template asks the owner how the
    # ticket is made.
    if keys_in_use(keys) or any(v.startswith("unknown") for v in (keys, milestones, issues)):
        return IN_ANOTHER_TRACKER
    if not milestones.startswith("0 ") or not issues.startswith("0 "):
        return AS_GITHUB_ISSUES
    return NO_TICKETS


def keys_in_use(value):
    """Return whether the `ticket keys` value shows a key form in at least half
    of the branch names or the titles it counted."""
    # A tracker whose tickets the work cites puts its key on most names. A name
    # here and there that matches the pattern of a key, such as the branch
    # `dependabot/npm_and_yarn/lodash-4.17.21` or the title "fix utf-8
    # decoding", is no tracker.
    return any(int(total) and 2 * int(n) >= int(total)
               for n, total in KEY_COUNT.findall(value))


def has_tracker(repo_state, run_state):
    """Return whether the run has the step that creates tickets."""
    return tickets_made_by(repo_state, run_state) != NO_TICKETS


def own_without_structure(repo_state, run_state):
    """Return whether the repository is the owner's own and its root
    `AGENTS.md` has no "Documentation strategy"."""
    # Whether a plan already proposes the structure lies in a plan's body,
    # which the script does not parse, so the template's text has the session
    # look.
    headings = labelled(repo_state, "root AGENTS.md").split(", ")
    return labelled(repo_state, "owner") == "own" and STRATEGY_HEADING not in headings


# ---------------------------------------------------------------------------
# The templates and the values of the steps
# ---------------------------------------------------------------------------

def fixed_templates(*names):
    """Return a templates function that gives the same templates in every
    context."""
    return lambda repo_state, run_state: list(names)


def tickets_templates(repo_state, run_state):
    """Return the templates that say how tickets are made here, with the rules
    of handing the step to a skill."""
    way = tickets_made_by(repo_state, run_state)
    return ["read-report", "tickets", "tickets-" + way] + (["handing"] if way == BY_SKILL else [])


def rules_templates(repo_state, run_state):
    """Return the templates of the step that reads the rules, with the read of
    the seed report first where no step that creates tickets came before."""
    return (["rules"] if has_tracker(repo_state, run_state) else ["read-report", "rules"])


def answers_templates(repo_state, run_state):
    """Return the templates of the step that writes down the owner's answers:
    the answers, where a fact goes, and one template for each of the three
    things the unit's first plan carries."""
    report = report_of(repo_state, the_unit(repo_state, run_state)) or {}
    templates = ["answers"]
    templates += ["gitignore"] if report.get("gitignore") else []
    templates += ["orientation"] if report.get("orientation") else []
    templates += ["structure"] if own_without_structure(repo_state, run_state) else []
    return templates + ["facts"]


def review_templates(repo_state, run_state):
    """Return the templates of the review: where the stage opened at draft
    plans, how the owner's answer is read comes first."""
    # Only the first step of a run carries no `last_step`, so a review that a
    # redirect leads to again reads no answer from the channel first.
    opened_here = run_state.get("drafts") and "last_step" not in run_state
    return (["review-resume"] if opened_here else []) + ["review"]


def stop_values(repo_state, run_state):
    return {"reason": stop_reason(repo_state, run_state)}


def unit_values(repo_state, run_state):
    return {"units": bullets(units_at_stage(repo_state))}


def frame_values(repo_state, run_state):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(repo_state, "checkout"),
            "github": labelled(repo_state, "github"), "owner": labelled(repo_state, "owner")}


def plan_values(repo_state, run_state):
    """Return the values that the steps of a unit name: the unit, its seed
    report and plans, the folders, the scripts the steps run, the tracker
    skill and the evidence a step decides from."""
    unit = the_unit(repo_state, run_state)
    report = report_of(repo_state, unit) or {}
    folder = unit_folder(repo_state, unit)
    script = run_state["script"]
    # The attack script lies beside this script, and its path keeps the prefix
    # that this script was run by, so that the allowed-tools line of the seed,
    # which runs this script after its report, approves the attack's command.
    attack = os.path.join(os.path.dirname(script), "attack_task.py")
    return {
        "unit": unit,
        "unit_folder": folder,
        "checks_folder": os.path.join(folder, CHECKS_FOLDER),
        "seed_report": report.get("path", "none"),
        "planned_status": PLANNED_STATUS,
        "plans": bullets(["%s, Status: %s" % (p["file"], p.get("Status"))
                          for p in plans_of(repo_state, unit)]),
        "note_path": repo_state.note.path,
        "standards": STANDARDS,
        "attack_script": attack,
        "tracker_skill": report.get("tracker_skill") or "none",
        "tracker_evidence": "\n".join("%s: %s" % (label, labelled(repo_state, label))
                                      for label in ("milestones", "issues", "ticket keys")),
        "approvals": labelled(repo_state, "approvals"),
        "root_agents": labelled(repo_state, "root AGENTS.md"),
        "write_command": command(script, "write", (unit_option(run_state),)),
    }


def build_script(script):
    """Return the path of the build stage's step script, in the folder
    `kt-build` beside the plan stage's skill folder. script is the path that
    this script ran by.

    The path keeps the prefix that script was run by, `..` included, so that
    the agent approves the build's commands as it approves the plan stage's:
    each skill that runs the plan stage's script, the seed's two skills
    included, names the build's path in that form in its `allowed-tools`
    line.
    """
    return os.path.join(os.path.dirname(os.path.dirname(script)), "..", "kt-build",
                        "scripts", "step.py")


def approved_plans(repo_state, unit):
    """Return the file names of the unit's plans in the RepoState, and only
    where every one of them reads `Status: approved`.

    Raises StepError that names the step `approve` where the unit folders
    could not be read, where the unit has no plan, or where a plan of the
    unit reads another status, because the build that the handover opens
    takes only the unit's approved plans and leaves out the others without a
    word.
    """
    # The read puts the reason that the unit folders could not be read
    # under the label `plan`.
    if repo_state.by_label.get("plan"):
        raise StepError("the unit folders could not be read: %s; approve the plans as the "
                        "step approve says" % repo_state.by_label["plan"][0])
    mine = plans_of(repo_state, unit)
    if not mine:
        raise StepError("no plan of %s in %s; approve the plans as the step approve says"
                        % (unit, labelled(repo_state, "units")))
    left = [p["file"] for p in mine if p.get("Status") != "approved"]
    if left:
        raise StepError("%s not approved on disk; set the Status lines as the step approve "
                        "says" % ", ".join(left))
    return [p["file"] for p in mine]


def handover_templates(repo_state, run_state):
    """Return the templates of the step `handover`: the handover where the
    install recorded a tool for it, and in every case the way on in this
    session, which a session without such a tool takes."""
    return (["handover"] + (["handover-tool"] if repo_state.handover_tools else [])
            + ["handover-here"])


def handover_values(repo_state, run_state):
    """Return the values of the step `handover`: those of `plan_values`, the
    unit's approved plans, the checkout, the handover tools, and the build's
    step script in two forms.

    The session runs the build's step script by the path that the plan stage
    ran by, which
    the `allowed-tools` lines of the plan and seed skills approve. A session
    after a handover has no skill open and runs the resolved path, which the
    permission rules that the installer writes approve.

    Raises StepError that names the step `approve` where a plan of the unit
    does not read `Status: approved`.
    """
    script = build_script(run_state["script"])
    values = plan_values(repo_state, run_state)
    plans = approved_plans(repo_state, values["unit"])
    return {**values, "plans": bullets(plans), "checkout": labelled(repo_state, "checkout"),
            "handover_tools": handover_tools.tools_entry(repo_state.handover_tools),
            # The installer normalises the paths of its rules the same way,
            # by their text and without following links.
            "build_script": script, "resolved_build_script": os.path.normpath(script)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)


def unit_option(run_state):
    """Return the unit's option with the slug of the run filled in."""
    return UNIT._replace(value=run_state.get("unit")) if run_state.get("unit") else UNIT


STEPS = {
    "stop": StepDefinition("the stage cannot run here", fixed_templates("stop"), stop_values,
                           (), None),
    "unit": StepDefinition("which unit", fixed_templates("unit"), unit_values, (
        StepTransition("the owner named the unit", "open", (UNIT,)),
    ), None),
    "tickets": StepDefinition("create the tickets", tickets_templates, plan_values, (
        StepTransition("each work item has its ticket", "rules", (UNIT,)),
    ), has_tracker),
    "rules": StepDefinition("read the rules", rules_templates, plan_values, (
        StepTransition("the rules are read, and each conflict is noted for the questions",
                       "questions", (UNIT,)),
    ), None),
    # The step runs after `rules`, before the plans, for the seed report's
    # open questions and the rule conflicts, and after `check`, for what the
    # checks left for the owner. A resumed review also leads here, and an
    # answer that adds a work item comes back through `tickets` and `rules`.
    # Each place asks by the same rules, so one entry and one text serve them
    # all, and the transitions tell the places apart by whether every work
    # item of the unit has a plan.
    "questions": StepDefinition("ask the owner", fixed_templates("questions"), plan_values, (
        StepTransition("nothing is left to ask, and a work item of the unit has no plan yet",
                       "write", (UNIT,)),
        StepTransition("nothing is left to ask, and every plan of the unit is checked",
                       "review", (UNIT,)),
        StepTransition("an answer changes the shape of a written plan", "write", (UNIT,)),
        StepTransition("an answer changes a checked plan and no shape", "check", (UNIT,)),
        StepTransition("an answer adds a work item", "tickets", (UNIT,)),
    ), None),
    "write": StepDefinition("write the plans", fixed_templates("write", "plan-shape"),
                            plan_values, (
        StepTransition("each plan is written", "answers", (UNIT,)),
    ), None),
    "answers": StepDefinition("write down the owner's answers", answers_templates, plan_values, (
        StepTransition("each answer is written down", "check", (UNIT,)),
    ), None),
    "check": StepDefinition("check the plans", fixed_templates("check"), plan_values, (
        StepTransition("each plan is checked", "questions", (UNIT,)),
    ), None),
    "review": StepDefinition("show the plans for review", review_templates, plan_values, (
        StepTransition("the owner answered the review", "answer", (UNIT,)),
        # A question waits when a session sent it and no session has written
        # its answer down yet.
        StepTransition("the stage resumed, and a question of the plans waits or no review was "
                       "sent", "questions", (UNIT,)),
    ), None),
    "answer": StepDefinition("the owner's answer", fixed_templates("answer", "facts"),
                             plan_values, (
        StepTransition("the owner approved", "approve", (UNIT,)),
        StepTransition("a redirect adds a work item", "tickets", (UNIT,)),
        StepTransition("a redirect changes the shape of a plan", "write", (UNIT,)),
        StepTransition("a redirect changes no shape", "check", (UNIT,)),
    ), None),
    # The approval writes the plans' statuses and marks the seed report
    # planned before the handover, which checks the statuses on disk.
    "approve": StepDefinition("approve and write the message", fixed_templates("approve"),
                              plan_values, (
        StepTransition("the plans are approved and the message is written", "handover",
                       (UNIT,)),
    ), None),
    # The last step: its text names the build's command, which the session
    # runs after the handover or in this session.
    "handover": StepDefinition("hand the unit to the build stage", handover_templates,
                               handover_values, (), None),
}
# The options that `open` takes. The step `unit` leads back to `open` with
# the unit named.
OPEN_OPTIONS = (Option("unit", value=None, optional=True),)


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
    """Return the name of the step that `open` prints, for the RepoState of
    the repository or the Stop that the read returned."""
    # The first case that applies returns, and each case has its place for a
    # reason.
    #
    # A Stop is tested first, by its type, because it holds no other value.
    if isinstance(repo_state, Stop):
        return "stop"
    # More than one unit without one named is asked before anything of a
    # unit is read.
    if not run_state.get("unit") and len(units_at_stage(repo_state)) > 1:
        return "unit"
    # Each stop of a unit is tested before its drafts and its seed report: a
    # unit folder that could not be read, a unit with neither, and plans
    # that are all approved or reviewed. An approval that was cut off leaves
    # the report beside approved plans. Without the stop, `open` would go on
    # from the report to the step `tickets`, which would make each ticket
    # a second time.
    if stop_reason(repo_state, run_state):
        return "stop"
    # Draft plans are tested before the seed report, because a unit with
    # drafts has both until the approval, and it resumes at the review.
    if has_drafts(repo_state, run_state):
        return "review"
    return first_enabled("tickets", repo_state, run_state)


def opening_run_state(repo_state, run_state):
    """Return the run state that `open` starts the run with: the run state of
    the call, the unit the run is for, and whether it opened at draft plans."""
    if isinstance(repo_state, Stop) or the_unit(repo_state, run_state) is None:
        return run_state
    drafts = {"drafts": "yes"} if has_drafts(repo_state, run_state) else {}
    return {**run_state, "unit": the_unit(repo_state, run_state), **drafts}


# ---------------------------------------------------------------------------
# Printing a step
# ---------------------------------------------------------------------------

def command(script, target, options):
    """Return the shell line that prints the step target."""
    words = ['python3 "%s" %s' % (script, target)]
    for o in options:
        word = "--%s %s" % (o.name, o.value or "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def render_step(name, repo_state, run_state, texts, script):
    """Return a step as it is printed: its title, its templates filled with
    the values of their placeholders, and one line per transition with its
    command, which names the first enabled step from the transition's step on.

    Raises StepError when a template has no file in the steps folder, or holds
    a placeholder that the step gives no value.
    """
    step = STEPS[name]
    template_values = step.template_values(repo_state, {**run_state, "script": script})
    templates = step.templates(repo_state, run_state)
    missing = [template for template in templates if template not in texts]
    if missing:
        raise StepError("no template %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[template].strip("\n"), template_values)
                       for template in templates)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    # A last step has no "Next": its text names what comes after the stage,
    # such as the command that the owner types or that the session runs.
    if step.transitions:
        text += "\n## Next\n\n" + "\n".join(
            "- %s: `%s`" % (t.label, command(
                # A transition that leads to `open` names it as it is, because
                # `open` is no step of the stage's definition and prints the
                # first step itself.
                script, t.to if t.to == "open" else first_enabled(t.to, repo_state, run_state),
                [unit_option(run_state) if opt.name == "unit" else opt for opt in t.options]))
            for t in step.transitions
        ) + "\n"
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
        text = (fill(texts["frame"].strip("\n"), frame_values(repo_state, run_state))
                + "\n\n" + text)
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

def with_fresh_plans(repo_state):
    """Return the RepoState with the plans and seed reports of the unit
    folders as they are now, and the reason under the label `plan` where they
    cannot be read."""
    plans, reports, reason = read_plans(labelled(repo_state, "units"))
    by_label = {k: v for k, v in repo_state.by_label.items() if k != "plan"}
    if reason:
        by_label["plan"] = [unknown_value(reason)]
    return repo_state._replace(by_label=by_label, plans=plans, seed_reports=reports)


def checkout_top(cwd):
    """Return the top folder of the checkout that cwd is in, or cwd where git
    finds none."""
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


def checked_unit(run_state, unit):
    """Refuse a call that names another unit than the run state of the run
    file holds, or that names none where the run file holds none.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage in this checkout, or to a run that asked which
    unit, and every step after `open` acts on one.
    """
    if not (unit or run_state.get("unit")):
        raise StepError("the run in this checkout has no unit; run `open --unit <slug>`")
    if unit and run_state.get("unit") and unit != run_state["unit"]:
        raise StepError("the run in this checkout is for the unit %s, not %s; run `open` "
                        "to start again" % (run_state["unit"], unit))


def write_run(path, repo_state, run_state):
    """Write the RepoState and the run state as the run file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump({"repo_state": to_json(repo_state), "run_state": run_state}, f)


def read_texts(folder):
    """Return the text of each template file in the steps folder, by its name
    without `.md`."""
    texts = {}
    for name in os.listdir(folder):
        if name.endswith(".md"):
            with open(os.path.join(folder, name)) as f:
                texts[name[: -len(".md")]] = f.read()
    return texts


def allowed_options(target):
    """Return the names of the options that a call of target may carry: those
    of `open`, or for any other step those of every transition. Every
    transition carries the unit alone, so every later step takes the same
    options."""
    if target == "open":
        return {o.name for o in OPEN_OPTIONS}
    return {o.name for s in STEPS.values() for t in s.transitions for o in t.options}


def parse_args(argv):
    """Parse the target and its `--<option> <value>` options, and refuse a
    call that no step prints.

    Returns the target and the run state of the call. Raises StepError for a
    step that no transition leads to and that no command names, and for an
    option that no transition carries.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    target, rest = argv[0], argv[1:]
    # Only `open` prints the internal steps, and no call names them.
    if target != "open" and (target not in STEPS or target in INTERNAL_STEPS):
        raise StepError("no step %s that a call names" % target)
    allowed = allowed_options(target)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<option> <value>` pairs")
    call_run_state = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (target, name))
        call_run_state[name[2:]] = value
    return target, call_run_state


def main(argv=None, cwd=None, home=None, today=None, read=repo_state_or_stop):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-plan: <reason>` on stderr when the call is
    refused, the step cannot be printed, a version of the unit's files cannot
    be kept or the run file cannot be written. read reads the repository, as
    `repo_state_or_stop` does, and a test passes a function that returns a
    RepoState of its own.
    """
    # `open` reads the repository state from the repository, and every later
    # call reads it from the run file, whose path follows from the checkout's
    # folder alone.
    #
    # 1. We get the repository state and the run state recorded so far.
    #    `open` starts a run with the unit it is for. The steps of
    #    FRESH_PLANS_STEPS read the unit folders again.
    # 2. We lay the run state of this call over the recorded one.
    # 3. We keep a version of each file of the unit that changed since its
    #    last kept copy, before the call writes anything, so that the version
    #    holds the files as the earlier call and the session left them.
    # 4. We put the step together, and record in the run file which step it
    #    was.
    # 5. We print the step only after the run file is written, so that a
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
            repo_state = read(cwd, home, today)
            run_state = opening_run_state(repo_state, call_run_state)
        else:
            repo_state, run_state = read_run(path)
            checked_unit(run_state, call_run_state.get("unit"))
            if target in FRESH_PLANS_STEPS:
                repo_state = with_fresh_plans(repo_state)

        # 2. lay the call over the run state
        run_state = {**run_state, **call_run_state}

        # 3. keep the versions
        # A Stop of the read, and a unit without a seed report or a plan,
        # have no folder, so the call keeps no version and goes on. The owner
        # may also have removed the folder since the run file was written.
        folder = (folder_of_unit(repo_state, the_unit(repo_state, run_state))
                  if isinstance(repo_state, RepoState) else None)
        if folder is not None and os.path.isdir(folder):
            keep_versions(folder, STAGE, target)

        # 4. put the step together and record it
        text = printed(target, repo_state, run_state, read_texts(STEPS_FOLDER), script)
        name = printed_name(target, repo_state, run_state)
        # A stop writes no run file, also one that `stop_reason` gives for a
        # RepoState, and removes the run file of an earlier run, so that a
        # later call names `open`.
        if name == "stop" and os.path.exists(path):
            os.remove(path)
        # The run file records the step, so that `review_templates` tells the
        # first step of a run from a later one.
        elif name != "stop":
            write_run(path, repo_state, {**run_state, "last_step": name})
    # A folder that cannot be written, as under a sandbox that lets a command
    # write in the workspace only, is reported in one line and not as a
    # traceback.
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 5. print
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
