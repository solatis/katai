#!/usr/bin/env python3
"""Print one step of the postmortem stage of katai per call.

    step.py open [--unit SLUG]
    step.py <step> --unit SLUG

`open` reads the repository, keeps what it read in a run file and prints the
first step that the lessons folder calls for. The lessons folder is the
folder outside every checkout where katai keeps the lessons of the
repository's units, and the files there say which units wait for their
postmortem and how far each got. `first_step` picks one of three:

- the step `stop`, where the stage cannot run here or no unit waits;
- the step `unit`, which asks the owner which unit, where several units
  wait and the call named none;
- else the step where the unit's postmortem stands.

Every later call names the step that the last one ended with and the unit,
and prints that step. A
step's text is put together from the part files in `steps/`, and it ends
with the command of each way the step can end.

A call that cannot be printed, such as a step that no outcome leads to, exits
2 with one line `kt-postmortem: <reason>` on stderr and leaves the run file
as it was.
"""

import hashlib
import json
import os
import re
import sys
from collections import namedtuple

from state import (CANDIDATES_SUFFIX, HANDED_SUFFIX, LESSONS_UNREAD, STANDARDS, STATE_FOLDER,
                   Stop, from_json, git_out, lessons_of, runner, state_or_stop, to_json,
                   unknown_value)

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
# `after` reads the lessons folder again before it prints, because the steps
# `candidates` and `record` delete files there after `open` read it.
FRESH_STEPS = ("after",)


class StepError(Exception):
    """Says why a step cannot be printed, in the one line the session reads."""


# One option of the command of an outcome. A value of None prints as `<name>`,
# which the session fills in, and an optional option may be left out.
Option = namedtuple("Option", "name value optional")
# One way a step can end: the words that the session matches against how the
# step ended, the step it leads to,
# the options its command takes, and its pick, the function that returns the
# values of those options, or returns None where the outcome does not apply.
Outcome = namedtuple("Outcome", "words step options pick")
# One step: its title, the function that gives the parts of its text in
# order, the function that gives the value of each placeholder in them, and
# its outcomes. A step that prints no outcome ends the stage's turn.
Step = namedtuple("Step", "title parts placeholders outcomes")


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
# The unit and where its postmortem stands
# ---------------------------------------------------------------------------

def the_unit(state, facts):
    """Return the unit the run is for, or None. It is the unit that the call
    named, or else the only unit with a handed file, where exactly one has
    one. A handed file is the file in the lessons folder by which the merge
    marks a unit as waiting for its postmortem. The candidates files name no
    unit here, because the stage runs only for a unit with a handed file."""
    return facts.get("unit") or (state.waiting[0] if len(state.waiting) == 1 else None)


def stop_reason(state, facts):
    """Return why the stage stops for its unit, or None where it goes on."""
    if isinstance(state, Stop):
        return state.reason
    if state.by_label.get(LESSONS_UNREAD):
        return "the lessons folder could not be read: %s" % labelled(state, LESSONS_UNREAD)
    unit = the_unit(state, facts)
    # `first_step` asks which unit before this, where several wait and the
    # call named none, so None here means that no unit waits.
    if unit is None:
        return ("no unit waits for its postmortem in %s; the merge marks a unit there after "
                "its last pull request" % labelled(state, "lessons"))
    # A unit without a handed file has had its postmortem, or the merge has
    # not completed it.
    if unit not in state.waiting:
        return ("the unit %s does not wait for its postmortem: %s holds no %s%s"
                % (unit, labelled(state, "lessons"), unit, HANDED_SUFFIX))
    return None


def answered_units(state, facts):
    """Return the waiting units other than the run's whose candidates file
    holds the owner's answer, which `kt-postmortem <unit>` resumes."""
    return [u for u in state.waiting if u != facts.get("unit")
            and state.candidates.get(u) in ("picked", "picked none")]


def next_unit(state, facts):
    """Return {"unit": <slug>} of the first unit other than the run's that
    has a handed file and no answer of the owner, from the lessons folder as
    `after` read it again, or None. The outcome that uses it leads to
    `open --unit <slug>`, so that `first_step` picks where that unit
    resumes."""
    # A unit with the owner's answer is left out. Where the subagent of the
    # step `draft` answers one line, `no draft` or `no record`, the unit keeps
    # its handed file and its candidates file. Two such units would then each
    # lead `after` to the other, and each would run that subagent again.
    others = [u for u in state.waiting if u != facts.get("unit")
              and u not in answered_units(state, facts)]
    return {"unit": others[0]} if others else None


def same_unit(state, facts):
    """Return the unit of the run, for an outcome that stays with it."""
    return {"unit": facts.get("unit")}


# ---------------------------------------------------------------------------
# The parts and the values of the steps
# ---------------------------------------------------------------------------

def fixed_parts(*names):
    """Return a parts function that gives the same parts in every situation."""
    return lambda state, facts: list(names)


def opening_parts(name):
    """Return a parts function that gives the part `rules` above the part
    name in the first step of a run, and the part name alone in every later
    step. `rules.md` says that the postmortem reads `rule-changes.md` and
    changes no rule file."""
    # A run opens at the candidates, the pick, the draft or the record, by
    # where the unit's postmortem stands, and the rules hold for each of
    # them. `main` writes `last_step` into the run file after each step, so
    # only the first step of a run has facts without it.
    return lambda state, facts: (["rules"] if "last_step" not in facts else []) + [name]


def after_parts(state, facts):
    """Return the parts of the step `after`: the line of the unit's outcome
    for the owner, then the part that leads to the next unit, or the reason
    that the lessons folder could not be read again."""
    # The fresh read of `after` puts that reason under LESSONS_UNREAD,
    # and its list of waiting units is then empty, so no command follows.
    return ["after", "after-unread" if state.by_label.get(LESSONS_UNREAD) else "after-next"]


def stop_values(state, facts):
    return {"reason": stop_reason(state, facts)}


def units_values(state, facts):
    return {"units": bullets(state.waiting)}


def frame_values(state, facts):
    """Return the values of the frame: the checkout, the repository, and
    whether it is the owner's own."""
    return {"checkout": labelled(state, "checkout"), "github": labelled(state, "github"),
            "owner": labelled(state, "owner")}


def unit_values(state, facts):
    """Return the values that the steps of the postmortem name: the unit,
    the lessons folder, the files of the unit there, the task script and
    the standards."""
    unit = facts["unit"]
    lessons = labelled(state, "lessons")
    return {
        "unit": unit,
        "lessons_folder": lessons,
        "handed_file": os.path.join(lessons, unit + HANDED_SUFFIX),
        "candidates_file": os.path.join(lessons, unit + CANDIDATES_SUFFIX),
        "record_file": os.path.join(lessons, unit + ".md"),
        "task_file": os.path.join(lessons, unit + "-postmortem-task.md"),
        # `render_step` adds the path this script ran by as `script`. The task
        # script lies beside this script, and its path keeps that prefix. The
        # merge, and the build, the plan stage and the seed before it, run
        # this script by a path through their own folders, and the
        # `allowed-tools` line of each of their skills names the task script
        # by that path too, so the agent approves the task's command.
        "postmortem_task": os.path.join(os.path.dirname(facts["script"]), "postmortem_task.py"),
        "standards": STANDARDS,
    }


def after_values(state, facts):
    """Return the values of the step `after`: those of the unit, the waiting
    units with the owner's answer, to which no command leads, and why the
    lessons folder could not be read again, or "none"."""
    return {**unit_values(state, facts), "answered": bullets(answered_units(state, facts)),
            "reason": labelled(state, LESSONS_UNREAD) if state.by_label.get(LESSONS_UNREAD)
            else "none"}


# ---------------------------------------------------------------------------
# The steps
# ---------------------------------------------------------------------------

UNIT = Option("unit", value=None, optional=False)

# The rows of a unit's postmortem stand in the order the stage runs them,
# after the two steps that `open` prints before any unit's step. No code
# reads the order.
STEPS = {
    "stop": Step("the stage cannot run here", fixed_parts("stop"), stop_values, ()),
    "unit": Step("which unit", fixed_parts("unit"), units_values, (
        # The unit has no value, so the command shows `<unit>` for the
        # session to fill in with the owner's answer.
        Outcome("the owner named the unit", "open", (UNIT,), lambda s, f: {"unit": None}),
    )),
    # On `no record` the text deletes the unit's handed file.
    "candidates": Step("the candidates", opening_parts("candidates"), unit_values, (
        Outcome("the reader returned candidates", "pick", (UNIT,), same_unit),
        Outcome("the reader answered `no record`", "after", (UNIT,), same_unit),
    )),
    "pick": Step("the owner picks", opening_parts("pick"), unit_values, (
        Outcome("the owner picked lessons", "draft", (UNIT,), same_unit),
        Outcome("the owner picked no lesson", "record", (UNIT,), same_unit),
    )),
    # Both one-line answers keep the candidates and the handed file, so that
    # `kt-postmortem <unit>` resumes at the draft.
    "draft": Step("the draft", opening_parts("draft"), unit_values, (
        Outcome("the reader returned the draft", "record", (UNIT,), same_unit),
        Outcome("the reader answered one line, `no draft` or `no record`", "after", (UNIT,),
                same_unit),
    )),
    "record": Step("write the record", opening_parts("record"), unit_values, (
        Outcome("the record is written", "after", (UNIT,), same_unit),
    )),
    # The next waiting unit goes through `open`, which holds the rule of
    # where a unit resumes. Where no unit waits, the step prints no outcome,
    # and the stage ends.
    "after": Step("after the postmortem", after_parts, after_values, (
        Outcome("another unit waits for its postmortem", "open", (UNIT,), next_unit),
    )),
}
# The steps that the command of an outcome names. `open` prints the others,
# `stop`, `unit` and `candidates`, from the state that it reads.
CALLED_STEPS = {out.step for s in STEPS.values() for out in s.outcomes} - {"open"}
# The options that `open` takes. The step `unit` leads back to `open` with
# the unit named.
OPEN_OPTIONS = (Option("unit", value=None, optional=True),)


def first_step(state, facts):
    """Return the name of the step that `open` prints, for the State of the
    repository or the Stop that the read returned."""
    # The cases are tested in order, and the first that applies returns.
    #
    # A Stop is tested first, by its type, because it holds no other value.
    if isinstance(state, Stop):
        return "stop"
    # More than one waiting unit without one named is asked before anything
    # of a unit is read.
    if not facts.get("unit") and len(state.waiting) > 1:
        return "unit"
    if stop_reason(state, facts):
        return "stop"
    # A candidates file resumes where the owner's answer leaves it: at the
    # pick without an answer, at the record where the answer picks no
    # lesson, and at the draft where it picks lessons. The reader then does
    # not run again, and the owner's pick is kept.
    found = state.candidates.get(the_unit(state, facts))
    return {"unanswered": "pick", "picked none": "record",
            "picked": "draft"}.get(found, "candidates")


def opening_facts(state, facts):
    """Return the facts that `open` adds: the unit the run is for."""
    if isinstance(state, Stop) or the_unit(state, facts) is None:
        return facts
    return {**facts, "unit": the_unit(state, facts)}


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


def outcome_lines(step, state, facts, script):
    """Return the line of each outcome of a step whose pick applies, with the
    command of the step it leads to."""
    lines = []
    for o in step.outcomes:
        values = o.pick(state, facts)
        if values is None:
            continue
        # An option without a value shows as `<name>` for the session to
        # fill in, such as the unit that the owner names.
        options = [opt._replace(value=values.get(opt.name)) for opt in o.options]
        lines.append("- %s: `%s`" % (o.words, command(script, o.step, options)))
    return lines


def render_step(name, state, facts, texts, script):
    """Return a step as it is printed: its title, its parts filled with the
    values of their placeholders, and one line per outcome with its command.

    Raises StepError when a part has no file in the steps folder, or holds a
    placeholder that the step gives no value.
    """
    step = STEPS[name]
    # The values of the postmortem's steps name the task script by the path
    # this script ran by, and only they need it.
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
    """Return the name of the step that a call prints: for `open` the one
    that `first_step` names, and for every other call the one it names."""
    return first_step(state, facts) if step == "open" else step


def printed(step, state, facts, texts, script):
    """Return (the name of the step that one call prints, what it prints),
    with the frame above the first step of a run where it applies."""
    name = printed_name(step, state, facts)
    text = render_step(name, state, facts, texts, script)
    if step == "open" and name not in FRAMELESS:
        text = fill(texts["frame"].strip("\n"), frame_values(state, facts)) + "\n\n" + text
    return name, text


def invoked_path(argv0):
    """Return the path that this script was run by, with the prefix that the
    caller wrote, made absolute from the current folder where that prefix is
    relative. The commands that the steps print run the script by this path,
    and the agent approves a command whose text matches a pattern of an
    `allowed-tools` line, so a pattern that matched the first command
    matches every next one. Where the script runs by another name, as under
    a test, its own path stands in."""
    if os.path.basename(argv0) != os.path.basename(__file__):
        return os.path.abspath(__file__)
    return argv0 if os.path.isabs(argv0) else os.path.join(os.getcwd(), argv0)


# ---------------------------------------------------------------------------
# The run file and the call
# ---------------------------------------------------------------------------

def with_fresh_lessons(state, waiting, candidates, reason):
    """Return the State with the waiting units and the candidates of a fresh
    read of the lessons folder, and with reason under LESSONS_UNREAD
    where that read failed. by_label holds a list of values per label, as
    `label_values` of state.py gives it."""
    by_label = {k: v for k, v in state.by_label.items() if k != LESSONS_UNREAD}
    if reason:
        by_label[LESSONS_UNREAD] = [unknown_value(reason)]
    return state._replace(by_label=by_label, waiting=waiting, candidates=candidates)


def checkout_top(cwd):
    """Return the top folder of the checkout that cwd is in, or cwd where git
    finds none."""
    top, _ = git_out(runner(cwd), "rev-parse", "--show-toplevel")
    return top.strip() if top else cwd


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
    hold, or that names none.

    Raises StepError that names `open`, because the run file then belongs to
    another run of the stage in this checkout, or to a run that asked which
    unit, and every step after `open` acts on one.
    """
    if not unit:
        raise StepError("every step after `open` takes `--unit <slug>`")
    if unit != facts.get("unit"):
        raise StepError("the run in this checkout is for the unit %s, not %s; run `open` "
                        "to start again" % (facts.get("unit") or "none", unit))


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
    carries the unit alone, so every later step takes the same options. The
    options are not kept per step, so an outcome that carried another option
    would let every later step take that option too."""
    if step == "open":
        return {o.name for o in OPEN_OPTIONS}
    return {o.name for s in STEPS.values() for out in s.outcomes for o in out.options}


def parse_args(argv):
    """Parse the step's name and its `--<fact> <value>` options, and refuse a
    call that no step prints.

    Returns the step and the facts. Raises StepError for a step that no
    outcome leads to, and for an option that no outcome carries.
    """
    if not argv:
        raise StepError("name a step, such as `open`")
    step, rest = argv[0], argv[1:]
    if step != "open" and step not in CALLED_STEPS:
        raise StepError("no step %s that a call names; run `open`" % step)
    allowed = allowed_options(step)
    if len(rest) % 2 or not all(w.startswith("--") for w in rest[::2]):
        raise StepError("options come as `--<fact> <value>` pairs")
    facts = {}
    for name, value in zip(rest[::2], rest[1::2]):
        if name[2:] not in allowed:
            raise StepError("the step %s takes no option %s" % (step, name))
        facts[name[2:]] = value
    return step, facts


def main(argv=None, cwd=None, home=None, read=state_or_stop, fresh=lessons_of):
    """Print one step and return the exit status.

    Returns 2 with one line `kt-postmortem: <reason>` on stderr when the call
    is refused, the step cannot be printed or the run file cannot be
    written. read reads the repository, as `state_or_stop` does, and fresh
    reads the lessons folder again, as `lessons_of` does. A test passes
    functions of its own.
    """
    # `open` reads the state from the repository, and every later call reads
    # it from the run file, whose path follows from the checkout's folder
    # alone.
    #
    # 1. We get the state and the facts. `open` starts a run with the unit it
    #    is for. Every later call names the unit that the run file holds,
    #    and the steps of FRESH_STEPS read the lessons folder again.
    # 2. We put the step together, and record in the run file which step it
    #    was, so that `opening_parts` prints the part `rules` above the first
    #    step of a run and above no later one.
    # 3. We print the step only after the run file is written. The commands
    #    that a step prints read that run file, so a step is never printed
    #    without it, and a call that was refused prints nothing.
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    script = invoked_path(sys.argv[0])
    try:
        # `main` parses before it reads or writes the run file, so that a
        # misspelled step or option leaves the run as it was.
        step, call_facts = parse_args(sys.argv[1:] if argv is None else argv)
        path = run_path(checkout_top(cwd), home)

        # 1. get the state
        if step == "open":
            state = read(cwd, home)
            facts = opening_facts(state, call_facts)
        else:
            state, facts = read_run(path)
            checked_unit(facts, call_facts.get("unit"))
            if step in FRESH_STEPS:
                # The read of `open` always gives the folder under `lessons`.
                state = with_fresh_lessons(state, *fresh(labelled(state, "lessons")))

        # 2. put the step together and record it
        name, text = printed(step, state, facts, read_texts(STEPS_FOLDER), script)
        # A stop writes no run file and removes the run file of an earlier
        # run, so that a later call names `open`.
        if name == "stop" and os.path.exists(path):
            os.remove(path)
        elif name != "stop":
            write_run(path, state, {**facts, "last_step": name})
    except (StepError, OSError) as e:
        print("%s: %s" % (STAGE, e), file=sys.stderr)
        return 2

    # 3. print
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
