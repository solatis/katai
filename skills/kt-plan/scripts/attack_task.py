#!/usr/bin/env python3
"""Write the attacker's task for one plan into a file.

    attack_task.py PLAN --out FILE

The task is `tasks/attack-plan.md` of this skill, with the plan's path, its
Outcome section and the folder of the standards filled in. Beside the task
the script writes a copy of the plan, named as the task with `-input` in
place of its last `-task`, because the session fixes the plan after the
attack and the answer speaks of the plan as it was. The script then
prints the task's file, the subagent's name, the model line of the judge
role and the one line that the caller passes to it, which starts the
attacker with a fresh context.

A plan with no Outcome section gets a task whose Outcome is empty, and the
text of the task tells the attacker to open such a plan whole. A plan or a
task file that cannot be read, or a task that cannot be filled, exits 2 with
one line `attack_task: <reason>` on stderr, writes no task and prints no line
that starts a reader. A file of models that cannot be read, or a task that
cannot be written, exits 2 the same way.
"""

import argparse
import os
import sys

# `fill`, `StepError` and `STANDARDS` come from the step script and
# `section_lines` from the read of the state, `state.py`, both in this
# folder, so that the skill holds each once.
from state import section_lines
from step import STANDARDS, StepError, fill

# `state` put the scripts folder of kt-standards on the path, so
# `reader_task` and `role_models` are imported from there.
from reader_task import dispatch_lines, write_task  # noqa: E402
from role_models import RoleError, read_model_line  # noqa: E402

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
TASK = os.path.join(os.path.dirname(SCRIPTS), "tasks", "attack-plan.md")
SUBAGENT = "kt-attacker"
# The attacker judges a plan, so it runs on the model of the judge role
# (ADR-0018).
ROLE = "judge"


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


def main(argv=None, home=None):
    """Write the attacker's task for one plan into the file of `--out`, print
    what starts the reader, and return the exit status.

    What it prints is the task's file, the subagent's name, the model line and
    the one line to pass. home is the folder below which the models of the
    roles are read, the user's home where it is None. Returns 2 with one line
    on stderr when the plan, the task or the models cannot be read, or the
    task cannot be filled or written.
    """
    args = parse_args(sys.argv[1:] if argv is None else argv)
    home = os.path.expanduser("~") if home is None else home
    try:
        with open(args.plan, encoding="utf-8") as f:
            plan = f.read()
        with open(TASK, encoding="utf-8") as f:
            task = f.read()
        outcome = "\n".join(outcome_of(plan) or []).strip("\n")
        text = fill(task, {"plan": args.plan, "outcome": outcome, "standards": STANDARDS})
        lines = dispatch_lines(SUBAGENT, read_model_line(ROLE, home), args.out)
        # The task is written only after it is filled and the model line is
        # read, so that a failure of either writes no file. The copy of the
        # plan beside it keeps the text the attacker read.
        write_task(args.out, text, args.plan)
    # A file that is no UTF-8 raises a ValueError.
    except (OSError, ValueError, StepError, RoleError) as e:
        print("attack_task: %s" % e, file=sys.stderr)
        return 2
    sys.stdout.write(lines)
    return 0


if __name__ == "__main__":
    sys.exit(main())
