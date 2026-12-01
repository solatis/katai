#!/usr/bin/env python3
"""Write the attacker's task for one plan into a file.

    attack_task.py PLAN --out FILE

The task is `tasks/attack-plan.md` of this skill, with the plan's path, its
Outcome section and the folder of the standards filled in. The script then
prints the task's file, the subagent's name and the one line that the caller
passes to it, which starts the attacker with a fresh context.

A plan with no Outcome section gets a task whose Outcome is empty, and the
text of the task tells the attacker to open such a plan whole. A plan or a
task file that cannot be read, or a task that cannot be filled, exits 2 with
one line `attack_task: <reason>` on stderr, writes no task and prints no line
that starts a reader. A task that cannot be written exits 2 the same way.
"""

import argparse
import os
import sys

# `fill`, `StepError` and `STANDARDS` come from the step script and
# `section_lines` from the read of the state, `state.py`, both in this
# folder, so that the skill holds each once.
from state import section_lines
from step import STANDARDS, StepError, fill

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
TASK = os.path.join(os.path.dirname(SCRIPTS), "tasks", "attack-plan.md")
SUBAGENT = "kt-attacker"
# The one line a caller passes to the attacker. It names the file and adds no
# word of the caller's, because the attacker is useful only while it does not
# know what the author knows.
PROMPT = "Read {path} and do what it says. Your last message is your answer."


def outcome_of(plan):
    """Return the lines of the plan's Outcome section, or None where the plan
    has no such heading."""
    return section_lines(plan.splitlines(), "Outcome")


def parse_args(argv):
    p = argparse.ArgumentParser(prog="attack_task.py",
                                description="Write the attacker's task for one plan.")
    p.add_argument("plan")
    p.add_argument("--out", required=True)
    return p.parse_args(argv)


def main(argv=None):
    """Write the attacker's task for one plan into the file of `--out`, print
    what starts the reader, and return the exit status.

    What it prints is the task's file, the subagent's name and the one line to
    pass. Returns 2 with one line on stderr when the plan or the task cannot
    be read, filled or written.
    """
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        with open(args.plan, encoding="utf-8") as f:
            plan = f.read()
        with open(TASK, encoding="utf-8") as f:
            task = f.read()
        outcome = "\n".join(outcome_of(plan) or []).strip("\n")
        text = fill(task, {"plan": args.plan, "outcome": outcome, "standards": STANDARDS})
        # The file is opened only after the task is filled, so that a fill
        # that fails leaves no task.
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text)
    # A file that is no UTF-8 raises a ValueError.
    except (OSError, ValueError, StepError) as e:
        print("attack_task: %s" % e, file=sys.stderr)
        return 2
    sys.stdout.write("task: %s\nsubagent: %s\nprompt: %s\n"
                     % (args.out, SUBAGENT, PROMPT.format(path=args.out)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
