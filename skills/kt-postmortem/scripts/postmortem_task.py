#!/usr/bin/env python3
"""Write the postmortem's task for one unit and one pass into a file.

    postmortem_task.py UNIT candidates|draft --out FILE

The task is put together from the parts in `tasks/` of this skill: the part
both passes share, the part of the pass, and the end. The values of the
repository, such as the lessons folder and whether the repository is the
owner's own, come from the run file of the postmortem stage for the unit
in this checkout, the file in katai's state folder where the stage's `open`
keeps what it read. The command therefore holds the unit, the pass and the file
only.

The script then prints four lines, which start the reader with a fresh
context:

- the path of the task's file;
- the name of the subagent;
- the model line of the judge role, which names, for each installed agent,
  the model that the agent runs its judging subagents on;
- the prompt that the session passes to the subagent.

A call without a run of the postmortem stage for the unit in this checkout, a file of
models that cannot be read, or a task that cannot be filled or written,
exits 2 with one line `postmortem_task: <reason>` on stderr and prints no
line that starts a reader.
"""

import argparse
import os
import sys

# `fill`, `read_run`, the run file's place and STANDARDS come from the step
# script in this folder, so that the skill holds each once. The step script
# takes STANDARDS from state.py.
from step import STANDARDS, StepError, checkout_top, fill, labelled, read_run, run_path

# The skill beside this one has the same relative path in the clone and in
# an install (AGENTS.md, Layout), so `role_models` and `reader_task` of
# kt-standards are imported from its scripts folder.
sys.path.insert(0, os.path.join(STANDARDS, "scripts"))
from reader_task import dispatch_lines  # noqa: E402
from role_models import RoleError, read_model_line  # noqa: E402

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
TASKS = os.path.join(os.path.dirname(SCRIPTS), "tasks")
SUBAGENT = "kt-remark-reader"
PASSES = ("candidates", "draft")
# The postmortem judges the owner's remarks on a unit's reviews, so it runs on
# the model of the judge role (ADR-0018).
ROLE = "judge"


def parts_of(pass_name):
    """Return the part files of the postmortem's task for the pass."""
    # The shared part comes first in both passes, because it names the rule
    # file that the reader sorts and drafts by.
    return ["postmortem.md", "postmortem-%s.md" % pass_name, "postmortem-end.md"]


def main_checkout(state):
    """Return the main checkout of the repository, which the reader opens."""
    # The line reads `<top> (main)` or `<top> (linked, main <main>)`.
    value = labelled(state, "checkout")
    linked = value.partition(" (linked, main ")[2]
    return linked[:-1] if linked else value.rpartition(" (main)")[0]


def values_of(state, unit, pass_name):
    """Return the values of the task's placeholders, from the State of the
    postmortem's run file."""
    # The rules pull requests are the owner's open pull requests whose branch
    # starts with `rules-`, which carry a change of a rule. Where the read
    # could not list them, `read_state` put `unknown (<reason>)` under the
    # label `rule pull requests`, and the task gives that line, so that the
    # reader does not take the list as empty.
    rules = (", ".join(state.rule_pulls) or "none") if state.rule_pulls is not None \
        else labelled(state, "rule pull requests")
    return {"unit": unit, "pass": pass_name, "owner": labelled(state, "owner"),
            "main_checkout": main_checkout(state),
            "lessons_folder": labelled(state, "lessons"), "standards": STANDARDS,
            "rule_pulls": rules}


def parse_args(argv):
    p = argparse.ArgumentParser(prog="postmortem_task.py",
                                description="Write the postmortem's task for one unit.")
    p.add_argument("unit")
    p.add_argument("pass_name", choices=PASSES)
    p.add_argument("--out", required=True)
    return p.parse_args(argv)


def main(argv=None, cwd=None, home=None):
    """Write the postmortem's task for one unit and one pass into the file of
    `--out`, print what starts the reader, and return the exit status.

    Returns 2 with one line on stderr when the run file, the file of models
    or the parts of the task cannot be read, or the task cannot be filled or
    written.
    """
    args = parse_args(sys.argv[1:] if argv is None else argv)
    cwd = cwd or os.getcwd()
    home = home or os.path.expanduser("~")
    try:
        state, _ = read_run(run_path(checkout_top(cwd), args.unit, home))
        text = ""
        for name in parts_of(args.pass_name):
            with open(os.path.join(TASKS, name), encoding="utf-8") as f:
                text += f.read().strip("\n") + "\n\n"
        text = fill(text.rstrip("\n") + "\n", values_of(state, args.unit, args.pass_name))
        lines = dispatch_lines(SUBAGENT, read_model_line(ROLE, home), args.out)
        # The file is opened only after the task is filled and the model line
        # is read, so that a failure of either writes no task file.
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text)
    except (OSError, ValueError, StepError, RoleError) as e:
        print("postmortem_task: %s" % e, file=sys.stderr)
        return 2
    sys.stdout.write(lines)
    return 0


if __name__ == "__main__":
    sys.exit(main())
