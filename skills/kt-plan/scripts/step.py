#!/usr/bin/env python3
"""Print one step of the plan stage of katai per call.

    step.py open [--unit SLUG]
    step.py <step> --unit SLUG

`open` reads the repository, keeps what it read in a run file and prints the
first step that the repository calls for: a stop, the question which unit,
the review of draft plans, or the first step of the plans. Every later call
names the step that the last one ended with and the unit, and prints that
step. A step's text is put together from the part files in `steps/`, and it
ends with the command of each way the step can end. A step that this run has
no use for, such as the tracker items of a repository without a tracker, is
left out, and the command names the next step that applies.

A call that cannot be printed, such as a step that no outcome leads to, exits
2 with one line `kt-plan: <reason>` on stderr and leaves the run file as it
was.
"""

import datetime
import hashlib
import json
import os
import re
import sys
from collections import namedtuple

from state import (CHECKS_FOLDER, PLANNED_STATUS, STANDARDS, STATE_FOLDER, State, Stop,
                   from_json, git_out, read_plans, runner, state_or_stop, to_json, unknown_value)
# `state` puts the scripts folder of kt-standards on the path.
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
# The heading that the root instruction file has where the repository has a
# documentation structure.
STRATEGY_HEADING = "Documentation strategy"
# How the items of a repository are made: by the skill that takes the
# tracker step, as GitHub issues, in another tracker, or not at all.
BY_SKILL, AS_GITHUB_ISSUES, IN_ANOTHER_TRACKER, NO_ITEMS = "skill", "github", "other", "none"
# The count of a key form in the `item keys` value, as in `AB-<n> 3/5`.
KEY_COUNT = re.compile(r" ([0-9]+)/([0-9]+)")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of an outcome. A value of None stands for one
# that the run fills in, such as the unit's slug, and an optional option may
# be left out. The script requires no option, and `optional` only marks the
# option in the printed command.
Option = namedtuple("Option", "name value optional")
# One way a step can end: the words the model matches, the step it leads to,
# and the options its command takes.
Outcome = namedtuple("Outcome", "words step options")
# One step: its title, the function that gives the parts of its text in
# order, the function that gives the value of each placeholder in them, its
# outcomes, and the function that says whether the step is part of this run,
# or None for a step that always is. A step without outcomes is the last of
# the stage's run.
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


# ---------------------------------------------------------------------------
# The unit and its situation
# ---------------------------------------------------------------------------

def units_at_stage(state):
    """Return the unit slugs that have a seed report or a draft plan: those of
    the seed reports first, then those of the draft plans, each in the order
    of their folders."""
    units = [r["unit"] for r in state.seed_reports]
    units += [p["unit"] for p in state.plans if p.get("Status") == "draft"]
    return list(dict.fromkeys(units))


def plans_of(state, unit):
    """Return the plans in the folder of the unit."""
    return [p for p in state.plans if p["unit"] == unit]


def report_of(state, unit):
    """Return the seed report of the unit, or None."""
    return next((r for r in state.seed_reports if r["unit"] == unit), None)


def folder_of_unit(state, unit):
    """Return the folder of the unit, where its seed report or its plans
    lie, or None where it has neither."""
    # The read takes all files of a unit from one folder, the newest of the
    # unit's slug, so the first file's folder is the folder of every file.
    paths = [r["path"] for r in state.seed_reports if r["unit"] == unit]
    paths += [p["path"] for p in plans_of(state, unit)]
    return os.path.dirname(paths[0]) if paths else None


def unit_folder(state, unit):
    """Return the folder of the unit for a printed step, or "none" where it
    has neither a seed report nor a plan."""
    # `stop_reason` stops a unit that has neither before any step prints,
    # so "none" reaches no printed path.
    return folder_of_unit(state, unit) or "none"


def the_unit(state, facts):
    """Return the unit the run is for: the one the call named, or the one
    unit at this stage, or None where neither gives one."""
    units = units_at_stage(state)
    return facts.get("unit") or (units[0] if len(units) == 1 else None)


def has_drafts(state, facts):
    """Return whether the unit of the run has draft plans."""
    return any(p.get("Status") == "draft" for p in plans_of(state, the_unit(state, facts)))


def stop_reason(state, facts):
    """Return why the stage stops for its unit, or None where it goes on."""
    if isinstance(state, Stop):
        return state.reason
    # A unit folder that could not be read holds no unit that the stage can
    # tell, so its reason is shown and not read as an empty folder. The read
    # gives that reason the label `plan`, beside the folder's own `units`.
    if state.by_label.get("plan"):
        return "the unit folders could not be read: plan: %s" % state.by_label["plan"][0]
    unit = the_unit(state, facts)
    plans, report = plans_of(state, unit), report_of(state, unit)
    if unit is None or (not plans and report is None):
        return ("no seed report and no draft plan of %s in the units folder %s; the seed "
                "of the unit comes first" % (unit or "any unit", labelled(state, "units")))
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


def items_made_by(state, facts):
    """Return how the items of the unit are made: by the skill that takes
    the tracker step, as GitHub issues, in another tracker, or not at all."""
    report = report_of(state, the_unit(state, facts)) or {}
    # The skill that the seed report names is asked before the evidence.
    if report.get("tracker_skill"):
        return BY_SKILL
    keys, milestones, issues = (labelled(state, label)
                                for label in ("item keys", "milestones", "issues"))
    # Another tracker's keys in the history win over GitHub issues, because a
    # GitHub issue there is a stray item. Evidence that reads `unknown`
    # counts as another tracker, whose part asks the owner how the item is
    # made.
    if keys_in_use(keys) or any(v.startswith("unknown") for v in (keys, milestones, issues)):
        return IN_ANOTHER_TRACKER
    if not milestones.startswith("0 ") or not issues.startswith("0 "):
        return AS_GITHUB_ISSUES
    return NO_ITEMS


def keys_in_use(value):
    """Return whether the `item keys` value shows a key form in at least half
    of the branch names or the titles it counted."""
    # A tracker whose items the work cites puts its key on most names. A name
    # here and there that matches the pattern of a key, such as the branch
    # `dependabot/npm_and_yarn/lodash-4.17.21` or the title "fix utf-8
    # decoding", is no tracker.
    return any(int(total) and 2 * int(n) >= int(total)
               for n, total in KEY_COUNT.findall(value))


def has_tracker(state, facts):
    """Return whether the run has the step that creates items."""
    return items_made_by(state, facts) != NO_ITEMS


def own_without_structure(state, facts):
    """Return whether the repository is the owner's own and its root
    `AGENTS.md` has no "Documentation strategy"."""
    # Whether a plan already proposes the structure lies in a plan's body,
    # which the script does not parse, so the part's text has the session
    # look.
    headings = labelled(state, "root AGENTS.md").split(", ")
    return labelled(state, "owner") == "own" and STRATEGY_HEADING not in headings


# ---------------------------------------------------------------------------
# The parts and the values of the steps
# ---------------------------------------------------------------------------

def fixed_parts(*names):
    """Return a parts function that gives the same parts in every situation."""
    return lambda state, facts: list(names)


def items_parts(state, facts):
    """Return the parts that say how items are made here, with the rules of
    handing the step to a skill."""
    way = items_made_by(state, facts)
    return ["read-report", "items", "items-" + way] + (["handing"] if way == BY_SKILL else [])


def rules_parts(state, facts):
    """Return the parts of the step that reads the rules, with the read of
    the seed report first where no step that creates items came before."""
    return (["rules"] if has_tracker(state, facts) else ["read-report", "rules"])


def answers_parts(state, facts):
    """Return the parts of the step that writes down the owner's answers:
    the answers, where a fact goes, and one part for each of the three things
    the unit's first plan carries."""
    report = report_of(state, the_unit(state, facts)) or {}
    parts = ["answers"]
    parts += ["gitignore"] if report.get("gitignore") else []
    parts += ["orientation"] if report.get("orientation") else []
    parts += ["structure"] if own_without_structure(state, facts) else []
    return parts + ["facts"]


def review_parts(state, facts):
    """Return the parts of the review: where the stage opened at draft
    plans, how the owner's answer is read comes first."""
    # Only the first step of a run carries no `last_step`, so a review that a
    # redirect leads to again reads no answer from the channel first.
    opened_here = facts.get("drafts") and "last_step" not in facts
    return (["review-resume"] if opened_here else []) + ["review"]


def stop_values(state, facts):
    return {"reason": stop_reason(state, facts)}


def unit_values(state, facts):
    return {"units": bullets(units_at_stage(state))}


def frame_values(state, facts):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(state, "checkout"), "github": labelled(state, "github"),
            "owner": labelled(state, "owner")}


def plan_values(state, facts):
    """Return the values that the steps of a unit name: the unit, its seed
    report and plans, the folders, the scripts the steps run, the tracker
    skill and the evidence a step decides from."""
    unit = the_unit(state, facts)
    report = report_of(state, unit) or {}
    folder = unit_folder(state, unit)
    script = facts["script"]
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
                          for p in plans_of(state, unit)]),
        "note_path": state.note.path,
        "standards": STANDARDS,
        "attack_script": attack,
        "tracker_skill": report.get("tracker_skill") or "none",
        "tracker_evidence": "\n".join("%s: %s" % (label, labelled(state, label))
                                      for label in ("milestones", "issues", "item keys")),
        "approvals": labelled(state, "approvals"),
        "root_agents": labelled(state, "root AGENTS.md"),
        "write_command": command(script, "write", (unit_option(facts),)),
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


def approved_plans(state, unit):
    """Return the file names of the unit's plans in the State, and only
    where every one of them reads `Status: approved`.

    Raises StepError that names the step `approve` where the unit folders
    could not be read, where the unit has no plan, or where a plan of the
    unit reads another status, because the build that the handover opens
    takes only the unit's approved plans and leaves out the others without a
    word.
    """
    # The read puts the reason that the unit folders could not be read
    # under the label `plan`.
    if state.by_label.get("plan"):
        raise StepError("the unit folders could not be read: %s; approve the plans as the "
                        "step approve says" % state.by_label["plan"][0])
    mine = plans_of(state, unit)
    if not mine:
        raise StepError("no plan of %s in %s; approve the plans as the step approve says"
                        % (unit, labelled(state, "units")))
    left = [p["file"] for p in mine if p.get("Status") != "approved"]
    if left:
        raise StepError("%s not approved on disk; set the Status lines as the step approve "
                        "says" % ", ".join(left))
    return [p["file"] for p in mine]


def handover_parts(state, facts):
    """Return the parts of the step `handover`: the handover where the
    install recorded a tool for it, and in every case the way on in this
    session, which a session without such a tool takes."""
    return ["handover"] + (["handover-tool"] if state.handover_tools else []) + ["handover-here"]


def handover_values(state, facts):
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
    script = build_script(facts["script"])
    values = plan_values(state, facts)
    plans = approved_plans(state, values["unit"])
    return {**values, "plans": bullets(plans), "checkout": labelled(state, "checkout"),
            "handover_tools": handover_tools.tools_entry(state.handover_tools),
            # The installer normalises the paths of its rules the same way,
            # by their text and without following links.
            "build_script": script, "resolved_build_script": os.path.normpath(script)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)


def unit_option(facts):
    """Return the unit's option with the slug of the run filled in."""
    return UNIT._replace(value=facts.get("unit")) if facts.get("unit") else UNIT


STEPS = {
    "stop": Step("the stage cannot run here", fixed_parts("stop"), stop_values, (), None),
    "unit": Step("which unit", fixed_parts("unit"), unit_values, (
        Outcome("the owner named the unit", "open", (UNIT,)),
    ), None),
    "items": Step("create the tracker items", items_parts, plan_values, (
        Outcome("each issue has its item", "rules", (UNIT,)),
    ), has_tracker),
    "rules": Step("read the rules", rules_parts, plan_values, (
        Outcome("the rules are read, and each conflict is noted for the questions", "questions",
                (UNIT,)),
    ), None),
    # The step runs after `rules`, before the plans, for the seed report's
    # open questions and the rule conflicts, and after `check`, for what the
    # checks left for the owner. A resumed review also leads here, and an
    # answer that adds an issue comes back through `items` and `rules`. Each
    # place asks by the same rules, so one entry and one text serve them all,
    # and the outcomes tell the places apart by whether every issue of the
    # unit has a plan.
    "questions": Step("ask the owner", fixed_parts("questions"), plan_values, (
        Outcome("nothing is left to ask, and an issue of the unit has no plan yet", "write",
                (UNIT,)),
        Outcome("nothing is left to ask, and every plan of the unit is checked", "review",
                (UNIT,)),
        Outcome("an answer changes the shape of a written plan", "write", (UNIT,)),
        Outcome("an answer changes a checked plan and no shape", "check", (UNIT,)),
        Outcome("an answer adds an issue", "items", (UNIT,)),
    ), None),
    "write": Step("write the plans", fixed_parts("write", "plan-shape"), plan_values, (
        Outcome("each plan is written", "answers", (UNIT,)),
    ), None),
    "answers": Step("write down the owner's answers", answers_parts, plan_values, (
        Outcome("each answer is written down", "check", (UNIT,)),
    ), None),
    "check": Step("check the plans", fixed_parts("check"), plan_values, (
        Outcome("each plan is checked", "questions", (UNIT,)),
    ), None),
    "review": Step("show the plans for review", review_parts, plan_values, (
        Outcome("the owner answered the review", "answer", (UNIT,)),
        # A question waits when a session sent it and no session has written
        # its answer down yet.
        Outcome("the stage resumed, and a question of the plans waits or no review was sent",
                "questions", (UNIT,)),
    ), None),
    "answer": Step("the owner's answer", fixed_parts("answer", "facts"), plan_values, (
        Outcome("the owner approved", "approve", (UNIT,)),
        Outcome("a redirect adds an issue", "items", (UNIT,)),
        Outcome("a redirect changes the shape of a plan", "write", (UNIT,)),
        Outcome("a redirect changes no shape", "check", (UNIT,)),
    ), None),
    # The approval writes the plans' statuses and marks the seed report
    # planned before the handover, which checks the statuses on disk.
    "approve": Step("approve and write the message", fixed_parts("approve"), plan_values, (
        Outcome("the plans are approved and the message is written", "handover", (UNIT,)),
    ), None),
    # The last step: its text names the build's command, which the session
    # runs after the handover or in this session.
    "handover": Step("hand the unit to the build stage", handover_parts, handover_values, (),
                     None),
}
# The options that `open` takes. The step `unit` leads back to `open` with
# the unit named.
OPEN_OPTIONS = (Option("unit", value=None, optional=True),)


def next_step(name, state, facts):
    """Return name where its step applies to this run, else the first step
    after it, in the order of STEPS, that applies."""
    names = list(STEPS)
    for n in names[names.index(name):]:
        if STEPS[n].applies is None or STEPS[n].applies(state, facts):
            return n
    raise StepError("no step after %s applies" % name)


def first_step(state, facts):
    """Return the name of the step that `open` prints, for the State of the
    repository or the Stop that the read returned."""
    # The first case that applies returns, and each case has its place for a
    # reason.
    #
    # A Stop is tested first, by its type, because it holds no other value.
    if isinstance(state, Stop):
        return "stop"
    # More than one unit without one named is asked before anything of a
    # unit is read.
    if not facts.get("unit") and len(units_at_stage(state)) > 1:
        return "unit"
    # Each stop of a unit is tested before its drafts and its seed report: a
    # unit folder that could not be read, a unit with neither, and plans
    # that are all approved or reviewed. An approval that was cut off leaves
    # the report beside approved plans. Without the stop, `open` would go on
    # from the report to the step `items`, which would make each tracker item
    # a second time.
    if stop_reason(state, facts):
        return "stop"
    # Draft plans are tested before the seed report, because a unit with
    # drafts has both until the approval, and it resumes at the review.
    if has_drafts(state, facts):
        return "review"
    return next_step("items", state, facts)


def opening_facts(state, facts):
    """Return the facts that `open` adds: the unit the run is for, and
    whether it opened at draft plans."""
    if isinstance(state, Stop) or the_unit(state, facts) is None:
        return facts
    drafts = {"drafts": "yes"} if has_drafts(state, facts) else {}
    return {**facts, "unit": the_unit(state, facts), **drafts}


# ---------------------------------------------------------------------------
# Printing a step
# ---------------------------------------------------------------------------

def command(script, step, options):
    """Return the shell line that prints a step."""
    words = ['python3 "%s" %s' % (script, step)]
    for o in options:
        word = "--%s %s" % (o.name, o.value or "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def render_step(name, state, facts, texts, script):
    """Return a step as it is printed: its title, its parts filled with the
    values of their placeholders, and one line per outcome with its command,
    which names the next step that applies.

    Raises StepError when a part has no file in the steps folder, or holds a
    placeholder that the step gives no value.
    """
    step = STEPS[name]
    values = step.placeholders(state, {**facts, "script": script})
    parts = step.parts(state, facts)
    missing = [p for p in parts if p not in texts]
    if missing:
        raise StepError("no part %s in the steps folder" % ", ".join(missing))
    body = "\n\n".join(fill(texts[p].strip("\n"), values) for p in parts)
    text = "# %s: %s\n\n%s\n" % (STAGE, step.title, body)
    # A last step has no "Next": its text names what comes after the stage,
    # such as the command that the owner types or that the session runs.
    if step.outcomes:
        text += "\n## Next\n\n" + "\n".join(
            "- %s: `%s`" % (o.words, command(
                # An outcome that leads to `open` names it as it is, because
                # `open` is no step of the table and prints the first step
                # itself.
                script, o.step if o.step == "open" else next_step(o.step, state, facts),
                [unit_option(facts) if opt.name == "unit" else opt for opt in o.options]))
            for o in step.outcomes
        ) + "\n"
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

def with_fresh_plans(state):
    """Return the State with the plans and seed reports of the unit folders
    as they are now, and the reason under the label `plan` where they cannot
    be read."""
    plans, reports, reason = read_plans(labelled(state, "units"))
    by_label = {k: v for k, v in state.by_label.items() if k != "plan"}
    if reason:
        by_label["plan"] = [unknown_value(reason)]
    return state._replace(by_label=by_label, plans=plans, seed_reports=reports)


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
    # A run file of another version of this script holds other fields.
    except (KeyError, TypeError, AttributeError) as e:
        raise StepError("the run file %s cannot be read (%s); run `open` again" % (path, e))


def checked_unit(facts, unit):
    """Refuse a call that names another unit than the facts of the run file
    hold, or that names none where the run file holds none.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage in this checkout, or to a run that asked which
    unit, and every step after `open` acts on one.
    """
    if not (unit or facts.get("unit")):
        raise StepError("the run in this checkout has no unit; run `open --unit <slug>`")
    if unit and facts.get("unit") and unit != facts["unit"]:
        raise StepError("the run in this checkout is for the unit %s, not %s; run `open` "
                        "to start again" % (facts["unit"], unit))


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
    of `open`, or for any other step those of every outcome. Every outcome
    carries the unit alone, so every later step takes the same options."""
    if step == "open":
        return {o.name for o in OPEN_OPTIONS}
    return {o.name for s in STEPS.values() for out in s.outcomes for o in out.options}


def parse_args(argv):
    """Parse the step's name and its `--<fact> <value>` options, and refuse a
    call that no step prints.

    Returns the step and the facts. Raises StepError for a step that no
    outcome leads to and that no command names, and for an option that no
    outcome carries.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    step, rest = argv[0], argv[1:]
    # The frameless steps, `stop` and `unit`, are the steps that only `open`
    # prints, and no call names them.
    if step != "open" and (step not in STEPS or step in FRAMELESS):
        raise StepError("no step %s that a call names" % step)
    allowed = allowed_options(step)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<fact> <value>` pairs")
    facts = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (step, name))
        facts[name[2:]] = value
    return step, facts


def main(argv=None, cwd=None, home=None, today=None, read=state_or_stop):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-plan: <reason>` on stderr when the call is
    refused, the step cannot be printed, a version of the unit's files cannot
    be kept or the run file cannot be written. read reads the repository, as
    `state_or_stop` does, and a test passes a
    function that returns a State of its own.
    """
    # `open` reads the state from the repository, and every later call reads
    # it from the run file, whose path follows from the checkout's folder
    # alone.
    #
    # 1. We get the state and the facts recorded so far. `open` starts a run
    #    with the unit it is for. The steps of FRESH_PLANS_STEPS read the
    #    unit folders again.
    # 2. We add the facts of this call to the ones recorded.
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
        step, call_facts = parse_args(sys.argv[1:] if argv is None else argv)
        path = run_path(checkout_top(cwd), home)

        # 1. get the state
        if step == "open":
            state = read(cwd, home, today)
            facts = opening_facts(state, call_facts)
        else:
            state, facts = read_run(path)
            checked_unit(facts, call_facts.get("unit"))
            if step in FRESH_PLANS_STEPS:
                state = with_fresh_plans(state)

        # 2. add the facts
        facts = {**facts, **call_facts}

        # 3. keep the versions
        # A Stop of the read, and a unit without a seed report or a plan,
        # have no folder, so the call keeps no version and goes on. The owner
        # may also have removed the folder since the run file was written.
        folder = (folder_of_unit(state, the_unit(state, facts)) if isinstance(state, State)
                  else None)
        if folder is not None and os.path.isdir(folder):
            keep_versions(folder, STAGE, step)

        # 4. put the step together and record it
        text = printed(step, state, facts, read_texts(STEPS_FOLDER), script)
        name = printed_name(step, state, facts)
        # A stop writes no run file, also one that `stop_reason` gives for a
        # State, and removes the run file of an earlier run, so that a later
        # call names `open`.
        if name == "stop" and os.path.exists(path):
            os.remove(path)
        # The run file records the step, so that `review_parts` tells the
        # first step of a run from a later one.
        elif name != "stop":
            write_run(path, state, {**facts, "last_step": name})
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
