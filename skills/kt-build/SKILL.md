---
name: kt-build
description: Open the build stage -- per issue, in landing order, cut the branch, land the commits its approved plan lists with their comments and document rows, run the checks, push and open the pull request and watch its CI; then show one review per pull request, bottom of a stack first, and post the build-stage message. The owner types it after the plan stage, and the command is the gate.
disable-model-invocation: true
argument-hint: "[item, branch or unit slug ... | all plans]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *)
---

# kt-build -- the build stage

This stage opens on this command and only this command. The owner's
argument, where the owner gave one, names the issues: an item, a branch, or a
unit's slug for all of its issues, and words that name every plan, such as
"all plans", take every plan of the plans folder, and the issue of a plan
that is not approved stops while the others go on. Without an argument the issues are those of every approved
plan.

Run this command. Where the argument names issues, add
`--issues "<the item, branch or slug words>"` after `open`, and where it names
every plan, `--issues all`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the issues of the run and where each starts. Each step ends with
the command of each way it can end.
