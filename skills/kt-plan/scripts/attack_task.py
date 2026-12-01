#!/usr/bin/env python3
"""Write the attacker's task for one plan into a file.

    attack_task.py PLAN --out FILE

The task is `tasks/attack-plan.md` of this skill, with the plan's path, its
Outcome section and the folder of the standards filled in. The script then
prints the task's file, the subagent's name and the one line that the caller
passes to it, which starts the attacker with a fresh context.

A plan that cannot be read exits 2 with one line `attack_task: <reason>` on
stderr, writes no file and prints no line that starts a reader.
"""

import argparse
import os
import sys

# `fill` comes from the step script and `section_lines` from the reader, both
# in this folder, so that the skill holds each once.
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
    pass. Returns 2 with one line on stderr when the plan cannot be read.
    """
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        with open(args.plan, encoding="utf-8") as f:
            plan = f.read()
        with open(TASK) as f:
            task = f.read()
        outcome = "\n".join(outcome_of(plan) or []).strip("\n")
        text = fill(task, {"plan": args.plan, "outcome": outcome, "standards": STANDARDS})
        # The file is written only after the task is filled, so that a plan
        # that cannot be read leaves no task.
        with open(args.out, "w") as f:
            f.write(text)
    # A plan that is no UTF-8 raises a ValueError.
    except (OSError, ValueError, StepError) as e:
        print("attack_task: %s" % e, file=sys.stderr)
        return 2
    sys.stdout.write("task: %s\nsubagent: %s\nprompt: %s\n"
                     % (args.out, SUBAGENT, PROMPT.format(path=args.out)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
