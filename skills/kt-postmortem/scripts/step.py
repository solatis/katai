#!/usr/bin/env python3
"""Print one step of the postmortem stage of katai per call.

    step.py open [--unit SLUG]
    step.py <step> --unit SLUG

The stage's definition, `STEPS`, is a state machine: it maps each step to the
definition of that step, a StepDefinition, which holds the templates of its
text and its transitions. The rest of the script is the step engine, which
answers a call from that definition.

`open` reads the repository state and keeps it in a run file of the unit,
together with the run state: the unit the run is for and the step printed
last. It then prints the first step that the unit folders call for. A unit
folder is the folder outside every checkout where katai keeps the files of
one unit of the repository, and the files there say whether the unit waits
for its postmortem and how far it got. `first_step` picks one of four:

- the step `stop`, where the stage cannot run here or no unit waits;
- the step `unit`, which asks the owner which unit, where several units
  wait and the call named none;
- the step `handover`, which opens the merge of a named unit that does not
  wait;
- else the step where the unit's postmortem stands.

Every later call names the step that the last one ended with and the unit,
and prints that step. A step's text is put together from its templates, the
files in `steps/`, and it ends with the command of each transition. The step
`after` tells the owner how the unit's postmortem ended, and the step
`handover` after it opens the merge of the unit.

A call that cannot be printed, such as a step that no transition leads to,
exits 2 with one line `kt-postmortem: <reason>` on stderr and leaves the run
file as it was.
"""

import hashlib
import json
import os
import re
import sys
from collections import namedtuple

from repo_state import (CANDIDATES_FILE, CHECKS_FOLDER, DRAFT_ANSWER, RECORD_FILE, STANDARDS,
                        STATE_FOLDER, UNITS_UNREAD, Stop, from_json, git_out,
                        repo_state_or_stop, runner, to_json)
# `repo_state` puts the scripts folder of kt-standards on the path.
import handover_tools  # noqa: E402
import unit_versions  # noqa: E402

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
SKILL = os.path.dirname(SCRIPTS)
STEPS_FOLDER = os.path.join(SKILL, "steps")
# The stage has the name of the skill's folder, which is the name the owner
# types.
STAGE = os.path.basename(SKILL)
# The run files of every repository lie in one folder of katai's state folder,
# which STATE_FOLDER names below the home folder.
RUNS = STATE_FOLDER + ("runs",)
# Any text between two pairs of braces counts as a placeholder, so that a
# misspelled one is refused and not printed.
PLACEHOLDER = re.compile(r"\{\{([^{}]*)\}\}")
# `open` prints the frame, the text of `steps/frame.md`, above the first step
# of a run. These two steps print without it, because they work on no unit.
FRAMELESS = ("stop", "unit")


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of a transition. A value of None prints as
# `<name>`, which the session fills in, and an optional option may be left out.
Option = namedtuple("Option", "name value optional")
# One way a step can end. `label` is the text that the session matches against
# how the step ended, `to` the step it leads to or `open`, and `options` the
# options of its command. `values` is its option values function, which
# returns the values of those options, or None where the transition is not
# offered.
StepTransition = namedtuple("StepTransition", "label to options values")
# The definition of one step. `title` is its heading. `templates` is a
# function that returns the names of the templates that make up its text, in
# the order they print. `template_values` is a function that returns the value
# of each placeholder in those templates. `transitions` lists its
# StepTransitions. A step that prints no transition ends the stage's turn.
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


def bullets(lines):
    """Return lines as a list of bullets, or "none" where there is no line."""
    return "\n".join("- " + line for line in lines) if lines else "none"


# ---------------------------------------------------------------------------
# The unit and where its postmortem stands
# ---------------------------------------------------------------------------

def the_unit(repo_state, run_state):
    """Return the unit the run is for, or None. It is the unit that the call
    named, or else the only unit whose record waits, where exactly one does.
    The build writes a unit's record, `postmortem.md` in its folder, with
    `Status: waiting` to mark the unit as waiting for its postmortem. A
    candidates file does not choose the unit, because a postmortem runs only
    for a unit whose record waits."""
    return run_state.get("unit") or (
        repo_state.waiting[0] if len(repo_state.waiting) == 1 else None)


def stop_reason(repo_state, run_state):
    """Return why the stage stops for its unit, or None where it goes on."""
    if isinstance(repo_state, Stop):
        return repo_state.reason
    if repo_state.by_label.get(UNITS_UNREAD):
        return "the unit folders could not be read: %s" % labelled(repo_state, UNITS_UNREAD)
    # `first_step` asks which unit before this, where several wait and the
    # call named none, so None here means that no unit waits.
    unit = the_unit(repo_state, run_state)
    if unit is None:
        return ("no unit waits for its postmortem in %s; the build marks a unit there once "
                "every plan of the unit reads `Status: reviewed`"
                % labelled(repo_state, "units"))
    # Every step of a unit names files in its folder, and a slug without a
    # folder names no unit that a stage started.
    if unit not in repo_state.unit_folders:
        return "no folder of the unit %s in %s" % (unit, labelled(repo_state, "units"))
    # A plan that does not read reviewed means that the unit's build is not
    # done, so the build is the unit's next stage. The merge would only stop
    # each such plan as not reviewed. `unit_statuses` holds no merged plan,
    # because the read leaves those out.
    if unit not in repo_state.waiting:
        unreviewed = [s for s in repo_state.unit_statuses.get(unit, []) if s != "reviewed"]
        if unreviewed:
            return ("the unit %s has no waiting record, and %d of its plans do not read "
                    "`Status: reviewed`, so its build is not done; `kt-build %s` resumes it"
                    % (unit, len(unreviewed), unit))
    return None


def same_unit(repo_state, run_state):
    """Return the unit of the run, for a transition that stays with it."""
    return {"unit": run_state.get("unit")}


def no_waiting_record(repo_state, run_state):
    """Return whether the run's unit has no record that reads `Status:
    waiting`, which `open` finds for a unit whose postmortem ended or that
    the build never marked."""
    return the_unit(repo_state, run_state) not in repo_state.waiting


# ---------------------------------------------------------------------------
# The templates and the values of the steps
# ---------------------------------------------------------------------------

def fixed_templates(*names):
    """Return a templates function that gives the same templates in every
    context."""
    return lambda repo_state, run_state: list(names)


def opening_templates(name):
    """Return a templates function that gives the template `rules` above the
    template name in the first step of a run, and the template name alone in
    every later step. `rules.md` says that the postmortem reads
    `rule-changes.md` and changes no rule file."""
    # A run opens at the candidates, the pick, the draft or the record, by
    # where the unit's postmortem stands, and the rules hold for each of
    # them. `main` writes `last_step` into the run file after each step, so
    # only the first step of a run has a run state without it.
    return lambda repo_state, run_state: (
        ["rules"] if "last_step" not in run_state else []) + [name]


def stop_values(repo_state, run_state):
    return {"reason": stop_reason(repo_state, run_state)}


def units_values(repo_state, run_state):
    return {"units": bullets(repo_state.waiting)}


def frame_values(repo_state, run_state):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(repo_state, "checkout"),
            "github": labelled(repo_state, "github"), "owner": labelled(repo_state, "owner")}


def unit_values(repo_state, run_state):
    """Return the values that the steps of the postmortem name: the unit,
    its folder, the files of the unit there, the task script and the
    standards."""
    unit = run_state["unit"]
    folder = repo_state.unit_folders[unit]
    return {
        "unit": unit,
        "unit_folder": folder,
        "candidates_file": os.path.join(folder, CANDIDATES_FILE),
        "record_file": os.path.join(folder, RECORD_FILE),
        # The reader's two passes are of the unit as a whole, so their tasks
        # have no work item's prefix. Each pass keeps its own task for the
        # history of the unit.
        "candidates_task": os.path.join(folder, CHECKS_FOLDER, "postmortem-candidates-task.md"),
        "draft_task": os.path.join(folder, CHECKS_FOLDER, "postmortem-draft-task.md"),
        "draft_answer": os.path.join(folder, CHECKS_FOLDER, DRAFT_ANSWER),
        # `render_step` adds the path this script ran by as `script`. The task
        # script keeps its prefix, and the `allowed-tools` lines of the skills
        # that reach this stage name both scripts by it (ADR-0022).
        "postmortem_task": os.path.join(os.path.dirname(run_state["script"]),
                                        "postmortem_task.py"),
        "standards": STANDARDS,
    }


def merge_script(script):
    """Return the path of the merge stage's step script, in the folder
    `kt-merge` beside the postmortem's skill folder. script is the path that
    this script ran by.

    The path keeps the prefix that script was run by, `..` included. Each
    skill that runs the postmortem's script, the build, plan and seed skills
    included, names the merge's path in that form in its `allowed-tools`
    line, so the agent approves the merge's commands in the same session as
    the postmortem's.
    """
    return os.path.join(os.path.dirname(os.path.dirname(script)), "..", "kt-merge",
                        "scripts", "step.py")


def handover_templates(repo_state, run_state):
    """Return the templates of the step `handover`: the template that hands
    the session over, where the install recorded a handover tool, and in every
    case the template that goes on in this session. A tool can be recorded and
    still be missing from the session, as where the owner turned its plugin
    off, and the session then takes the second template."""
    return (["handover"] + (["handover-tool"] if repo_state.handover_tools else [])
            + ["handover-here"])


def handover_values(repo_state, run_state):
    """Return the values of the step `handover`: the unit, the message for
    the owner, the unit's folder, the checkout, the handover tools, and the
    merge's step script in two forms.

    Where no handover takes place, the session runs the path with `..`,
    which the `allowed-tools` line of the skill it opened approves. A session
    that a handover started has no skill open, so it runs the resolved path,
    which only the permission rules that the installer writes approve.
    """
    # `render_step` adds the path that this script ran by as `script`.
    script = merge_script(run_state["script"])
    unit = run_state["unit"]
    folder = repo_state.unit_folders[unit]
    # `main` writes `last_step` into the run file after each step, so a run
    # without it is one that `open` started at this step, for a unit whose
    # postmortem ran no step in this run.
    message = ("the line of the step `after` on how the postmortem of %s ended" % unit
               if "last_step" in run_state else
               "one line that says that the unit %s has no postmortem waiting, because its "
               "folder, %s, holds no record that reads `Status: waiting`" % (unit, folder))
    return {"unit": unit, "message": message, "unit_folder": folder,
            "checkout": labelled(repo_state, "checkout"),
            "handover_tools": handover_tools.tools_entry(repo_state.handover_tools),
            # The installer normalises the paths of its rules the same way,
            # by their text and without following links.
            "merge_script": script, "resolved_merge_script": os.path.normpath(script)}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)

# The steps of a unit's postmortem stand in the order the stage runs them,
# after the two steps that `open` prints before any unit's step. No code
# reads the order.
STEPS = {
    "stop": StepDefinition("the stage cannot run here", fixed_templates("stop"), stop_values,
                           ()),
    "unit": StepDefinition("which unit", fixed_templates("unit"), units_values, (
        # The unit has no value, so the command shows `<unit>` for the
        # session to fill in with the owner's answer.
        StepTransition("the owner named the unit", "open", (UNIT,), lambda r, s: {"unit": None}),
    )),
    # On `no record` the text writes the unit's record with `Status:
    # recorded`, so the unit no longer waits.
    "candidates": StepDefinition("the candidates", opening_templates("candidates"), unit_values, (
        StepTransition("the reader returned candidates", "pick", (UNIT,), same_unit),
        StepTransition("the reader answered `no record`", "after", (UNIT,), same_unit),
    )),
    "pick": StepDefinition("the owner picks", opening_templates("pick"), unit_values, (
        StepTransition("the owner picked lessons", "draft", (UNIT,), same_unit),
        StepTransition("the owner picked no lesson", "record", (UNIT,), same_unit),
    )),
    # Both one-line answers keep the candidates and the waiting record, so
    # that `kt-postmortem <unit>` resumes at the draft. The candidates pass
    # found the owner's remarks, so a `no record` here means this pass could
    # not reach them, unlike the same answer of the candidates pass.
    "draft": StepDefinition("the draft", opening_templates("draft"), unit_values, (
        StepTransition("the reader returned the draft", "record", (UNIT,), same_unit),
        StepTransition("the reader answered one line, `no draft` or `no record`", "after",
                       (UNIT,), same_unit),
    )),
    "record": StepDefinition("write the record", opening_templates("record"), unit_values, (
        StepTransition("the record is written", "after", (UNIT,), same_unit),
    )),
    # Every way the postmortem ends leads on to the merge, a one-line draft
    # too, because the merge needs nothing of the postmortem.
    "after": StepDefinition("after the postmortem", fixed_templates("after"), unit_values, (
        StepTransition("the owner was told how the postmortem ended", "handover", (UNIT,),
                       same_unit),
    )),
    # The last step: its text names the merge's command, which the session
    # runs after the handover or in this session.
    "handover": StepDefinition("open the merge of the unit", handover_templates, handover_values,
                               ()),
}
# The steps that the command of a transition names. `open` prints the others,
# `stop`, `unit` and `candidates`, from the repository state that it reads.
CALLED_STEPS = {transition.to for s in STEPS.values()
                for transition in s.transitions} - {"open"}
# The options that `open` takes. The step `unit` leads back to `open` with
# the unit named.
OPEN_OPTIONS = (Option("unit", value=None, optional=True),)


def first_step(repo_state, run_state):
    """Return the name of the step that `open` prints, for the RepoState of
    the repository or the Stop that the read returned."""
    # The cases are tested in order, and the first that applies returns. A Stop
    # comes first, the question which unit comes before the stops of one
    # unit, and a unit without a waiting record goes to the merge only after
    # those stops.
    #
    # A Stop is tested first, by its type, because it holds no other value.
    if isinstance(repo_state, Stop):
        return "stop"
    # More than one waiting unit without one named is asked before anything
    # of a unit is read.
    if not run_state.get("unit") and len(repo_state.waiting) > 1:
        return "unit"
    # A unit folder that could not be read shows no waiting record, so its
    # stop comes before the test of the record.
    if stop_reason(repo_state, run_state):
        return "stop"
    # A named unit without a waiting record has had its postmortem, as after
    # the step `record` or the candidates' `no record`, or the build never
    # marked it. Where every
    # plan of the unit reads reviewed, which `stop_reason` tested, its merge
    # is the next stage, and the merge stops on its own where the unit has no
    # plan left.
    if no_waiting_record(repo_state, run_state):
        return "handover"
    # A candidates file resumes where the owner's answer leaves it: at the
    # pick without an answer, at the record where the answer picks no
    # lesson, and at the draft where it picks lessons. The reader then does
    # not run again, and the owner's pick is kept.
    unit = the_unit(repo_state, run_state)
    found = repo_state.candidates.get(unit)
    # A saved draft is the reader's answer, so a resume writes the record
    # from it, and a second read would replace it.
    if found == "picked" and unit in repo_state.full_drafts:
        return "record"
    return {"unanswered": "pick", "picked none": "record",
            "picked": "draft"}.get(found, "candidates")


def opening_run_state(repo_state, run_state):
    """Return the run state that `open` starts the run with: the run state of
    the call, and the unit the run is for."""
    if isinstance(repo_state, Stop) or the_unit(repo_state, run_state) is None:
        return run_state
    return {**run_state, "unit": the_unit(repo_state, run_state)}


# ---------------------------------------------------------------------------
# Printing a step
# ---------------------------------------------------------------------------

def command(script, target, options):
    """Return the shell line that prints a step."""
    words = ['python3 "%s" %s' % (script, target)]
    for o in options:
        word = "--%s %s" % (o.name, o.value or "<%s>" % o.name)
        words.append("[%s]" % word if o.optional else word)
    return " ".join(words)


def transition_lines(step, repo_state, run_state, script):
    """Return one line for each transition of a step whose option values
    function returns a mapping. A function that returns None leaves its
    transition out. The line holds the transition's label and the command
    that prints the step the transition leads to."""
    lines = []
    for transition in step.transitions:
        values = transition.values(repo_state, run_state)
        if values is None:
            continue
        # An option without a value shows as `<name>` for the session to
        # fill in, such as the unit that the owner names.
        options = [opt._replace(value=values.get(opt.name)) for opt in transition.options]
        lines.append("- %s: `%s`" % (transition.label,
                                     command(script, transition.to, options)))
    return lines


def render_step(name, repo_state, run_state, texts, script):
    """Return a step as it is printed: its title, its templates filled with
    the values of their placeholders, and one line per transition with its
    command.

    Raises StepError when a template has no file in the steps folder, or
    holds a placeholder that the step gives no value.
    """
    step = STEPS[name]
    # The steps of a unit name the task script, and the step `handover` the
    # merge's script, by the path that this script ran by.
    template_values = step.template_values(repo_state, {**run_state, "script": script})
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
    """Return the name of the step that a call prints: for `open` the one
    that `first_step` names, and for every other call the one it names."""
    return first_step(repo_state, run_state) if target == "open" else target


def printed(target, repo_state, run_state, texts, script):
    """Return (the name of the step that one call prints, what it prints),
    with the frame above the first step of a run where it applies."""
    name = printed_name(target, repo_state, run_state)
    text = render_step(name, repo_state, run_state, texts, script)
    if target == "open" and name not in FRAMELESS:
        text = fill(texts["frame"].strip("\n"), frame_values(repo_state, run_state)) \
            + "\n\n" + text
    return name, text


def invoked_path(argv0, cwd):
    """Return the path that this script was run by, with the prefix that the
    caller wrote, made absolute from cwd, the folder it ran in, where that
    prefix is relative. The commands that the steps print run the script by this path,
    and the agent approves a command whose text matches a pattern of an
    `allowed-tools` line, so a pattern that matched the first command
    matches every next one. Where the script runs by another name, as under
    a test, its own path stands in."""
    if os.path.basename(argv0) != os.path.basename(__file__):
        return os.path.abspath(__file__)
    return argv0 if os.path.isabs(argv0) else os.path.join(cwd, argv0)


# ---------------------------------------------------------------------------
# The run file and the call
# ---------------------------------------------------------------------------

def checkout_top(cwd):
    """Return the top folder of the checkout that cwd is in, or cwd where git
    finds none."""
    top, _ = git_out(runner(cwd), "rev-parse", "--show-toplevel")
    return top.strip() if top else cwd


def run_path(top, unit, home):
    """Return the run file of this stage for the unit, in the checkout at
    top."""
    # Two sessions that build two units of one repository hand both units
    # over in one checkout, and each postmortem keeps a run of its own. The
    # digest keeps the name short and free of any character that a path or
    # a slug may hold. Sixteen hex characters meet the same name only by
    # chance.
    key = "%s\0%s" % (os.path.realpath(top), unit)
    digest = hashlib.sha256(key.encode()).hexdigest()[:16]
    return os.path.join(home, *RUNS, "%s-%s.json" % (STAGE, digest))


def read_run(path):
    """Return the RepoState and the run state that the run file holds.

    Raises StepError that names `open` when no stage was opened for the unit
    in this checkout, or when the file is no JSON or holds other keys or
    fields.
    """
    try:
        with open(path) as f:
            data = json.load(f)
    except FileNotFoundError:
        raise StepError("no run of %s for this unit in this checkout, %s; run `open` first"
                        % (STAGE, path))
    except ValueError as e:
        raise StepError("the run file %s is no JSON (%s); run `open` again" % (path, e))
    try:
        return from_json(data["repo_state"]), data["run_state"]
    # A run file of another version of this script holds other keys and other
    # fields.
    except (KeyError, TypeError, AttributeError) as e:
        raise StepError("the run file %s cannot be read (%s); run `open` again" % (path, e))


def checked_unit(unit):
    """Refuse a call after `open` that names no unit.

    Raises StepError, because the run file of a call is the unit's, and
    every step after `open` acts on one unit.
    """
    if not unit:
        raise StepError("every step after `open` takes `--unit <slug>`")


def write_run(path, repo_state, run_state):
    """Write the RepoState and the run state as the run file."""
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
    of `open`, or for any other step those of every transition. Every
    transition carries the unit alone, so every later step takes the same
    options."""
    if target == "open":
        return {o.name for o in OPEN_OPTIONS}
    # The options are not kept per step, so a transition that carried another
    # option would let every later step take that option too.
    return {o.name for s in STEPS.values() for transition in s.transitions
            for o in transition.options}


def parse_args(argv):
    """Parse the target and its `--<option> <value>` options, and refuse a
    call that no step prints.

    Returns the target and the run state of the call. Raises StepError for a
    step that no transition leads to, and for an option that no transition
    carries.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    target, rest = argv[0], argv[1:]
    if target != "open" and target not in CALLED_STEPS:
        raise StepError("no step %s that a call names; run `open`" % target)
    allowed = allowed_options(target)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<option> <value>` pairs")
    call_run_state = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (target, name))
        call_run_state[name[2:]] = value
    return target, call_run_state


def main(argv=None, cwd=None, home=None, read=repo_state_or_stop):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-postmortem: <reason>` on stderr when the call
    is refused, the step cannot be printed, a version of the unit's files
    cannot be kept or the run file cannot be written. read reads the
    repository, as `repo_state_or_stop` does, and a test passes a function of
    its own.
    """
    # `open` reads the repository state from the repository, and every later
    # call reads it from the run file of the checkout and the unit, so that
    # two units handed over in one checkout keep two runs.
    #
    # 1. We get the repository state and the run state. `open` derives the
    #    unit the run is for before the path of the run file, which needs the
    #    unit, and keeps no run where it asks which unit or finds none. Every
    #    later call names its unit, which gives the run file.
    # 2. We put the step together. It writes nothing, and a call that it
    #    refuses stops here, before the versions are kept.
    # 3. Where the call has a unit whose folder exists, we keep a version of
    #    each file of the unit that changed since its last kept copy, before
    #    any write, so that the version holds the files as the earlier call
    #    left them.
    # 4. We record in the run file which step it was, so that
    #    `opening_templates` prints the template `rules` above the first step
    #    of a run and above no later one.
    # 5. We print the step only after the run file is written. The commands
    #    that a step with a run file prints read that file, and a call that
    #    was refused prints nothing.
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    script = invoked_path(sys.argv[0], cwd)
    try:
        # `main` parses before it reads or writes the run file, so that a
        # misspelled step or option leaves the run as it was.
        target, call_run_state = parse_args(sys.argv[1:] if argv is None else argv)
        top = checkout_top(cwd)

        # 1. get the repository state and the run state
        if target == "open":
            repo_state = read(cwd, home)
            run_state = opening_run_state(repo_state, call_run_state)
        else:
            checked_unit(call_run_state.get("unit"))
            repo_state, run_state = read_run(run_path(top, call_run_state["unit"], home))
        path = run_path(top, run_state["unit"], home) if run_state.get("unit") else None

        # 2. put the step together
        name, text = printed(target, repo_state, run_state, read_texts(STEPS_FOLDER), script)

        # 3. keep the versions
        # A RepoState that comes from the run file of an earlier call may
        # name a folder that the owner has removed since.
        folder = (None if isinstance(repo_state, Stop)
                  else repo_state.unit_folders.get(run_state.get("unit")))
        if folder and os.path.isdir(folder):
            unit_versions.keep_versions(folder, STAGE, target)

        # 4. record the step
        # A stop writes no run file and removes the run file of an earlier
        # run of its unit, so that a later call names `open`. The question
        # which unit has no unit and keeps no run.
        if name == "stop" and path and os.path.exists(path):
            os.remove(path)
        elif name != "stop" and path:
            write_run(path, repo_state, {**run_state, "last_step": name})
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 5. print
    sys.stdout.write(text)
    return 0

if __name__ == "__main__":
    sys.exit(main())
