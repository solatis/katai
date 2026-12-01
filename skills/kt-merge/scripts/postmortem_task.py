#!/usr/bin/env python3
"""Write the postmortem's task for one unit and one pass into a file.

    postmortem_task.py UNIT candidates|draft --out FILE

The task is put together from the parts in `tasks/` of this skill: the part
both passes share, the part of the pass, and the end. The values of the
repository, such as the lessons folder and whether the repository is the
owner's own, come from the run file of the merge stage in this checkout, so
the command holds the unit, the pass and the file only. The script then
prints the task's file, the subagent's name and the one line that the caller
passes to it, which starts the reader with a fresh context.

A call without a run of the merge in this checkout, or a task that cannot be
filled or written, exits 2 with one line `postmortem_task: <reason>` on
stderr and prints no line that starts a reader.
"""

import argparse
import os
import sys

# `fill`, `read_run` and the run file's place come from the step script in
# this folder, so that the skill holds each once.
from step import STANDARDS, StepError, checkout_top, fill, labelled, read_run, run_path

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
TASKS = os.path.join(os.path.dirname(SCRIPTS), "tasks")
SUBAGENT = "kt-postmortem"
PASSES = ("candidates", "draft")
# The one line a caller passes to the reader. It names the file and adds no
# word of the caller's, because the reader is useful only while it does not
# know what the session that built the code thinks matters.
PROMPT = "Read {path} and do what it says. Your last message is your answer."


def parts_of(which):
    """Return the part files of the postmortem's task for the pass."""
    # The shared part comes first in both passes, because it names the rule
    # file that the reader sorts and drafts by.
    return ["postmortem.md", "postmortem-%s.md" % which, "postmortem-end.md"]


def values_of(state, unit, which):
    """Return the values of the task's placeholders, from the State of the
    merge's run file."""
    checkout = labelled(state, "checkout")
    linked = checkout.partition(" (linked, main ")[2]
    rules = ["#%s (%s)" % (p["number"], p["head"]) for p in state.pulls or []
             if p["head"].startswith("rules-")]
    return {"unit": unit, "pass": which, "owner": labelled(state, "owner"),
            "main_checkout": linked[:-1] if linked else checkout.rpartition(" (main)")[0],
            "lessons_folder": labelled(state, "lessons"), "standards": STANDARDS,
            "rule_pulls": ", ".join(rules) or "none"}


def parse_args(argv):
    p = argparse.ArgumentParser(prog="postmortem_task.py",
                                description="Write the postmortem's task for one unit.")
    p.add_argument("unit")
    p.add_argument("which", choices=PASSES)
    p.add_argument("--out", required=True)
    return p.parse_args(argv)


def main(argv=None, cwd=None, home=None):
    """Write the postmortem's task for one unit and one pass into the file of
    `--out`, print what starts the reader, and return the exit status.

    What it prints is the task's file, the subagent's name and the one line to
    pass. Returns 2 with one line on stderr when the task cannot be written.
    """
    args = parse_args(sys.argv[1:] if argv is None else argv)
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    try:
        state, _ = read_run(run_path(checkout_top(cwd), home))
        text = ""
        for name in parts_of(args.which):
            with open(os.path.join(TASKS, name), encoding="utf-8") as f:
                text += f.read().strip("\n") + "\n\n"
        text = fill(text.rstrip("\n") + "\n", values_of(state, args.unit, args.which))
        # The file is opened only after the task is filled, so that a fill
        # that fails leaves no task.
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text)
    except (OSError, ValueError, StepError) as e:
        print("postmortem_task: %s" % e, file=sys.stderr)
        return 2
    sys.stdout.write("task: %s\nsubagent: %s\nprompt: %s\n"
                     % (args.out, SUBAGENT, PROMPT.format(path=args.out)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
