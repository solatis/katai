---
name: kt-build
description: Open the build stage -- per issue, in landing order, cut the branch, land the commits its approved plan lists with their comments and document rows, run the checks, push and open the pull request and watch its CI; then show one review per pull request, bottom of a stack first, post the build-stage message, and open the merge stage once every plan of the unit is reviewed and every head is green. The plan stage runs the build's step script after the owner approves the plans, and the owner types `kt-build` to resume a unit. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[item, branch or unit slug ... | all plans]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-merge/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-merge/../kt-postmortem/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-merge/../kt-postmortem/scripts/postmortem_task.py" *)
---

# kt-build -- the build stage

This stage opens on this command, or when the plan stage hands its approved
unit over, in its own session or through a handover. The plan stage runs
the step script with `--unit <slug>`, which takes the approved plans of that
unit. The owner's argument,
where the owner gave one, names the issues: an item, a branch, or a unit's
slug for all of its issues. Words that name every plan, such as "all plans",
take every plan of the plans folder. The issue of a plan that is neither
approved nor reviewed then stops, and the others go on. Without an argument
the run takes every plan that reads `Status: approved` or `Status: reviewed`.
The build writes `reviewed` when the owner approves the build review of the
plan's pull request. A reviewed issue is past the build,
unless its head ended red after the approval, which takes it back to its CI
and its review.

Run this command. Where the argument names issues, add
`--issues "<the item, branch or slug words>"` after `open`, and where it names
every plan, `--issues all`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the issues of the run and where each starts. Each step ends with
the command of each way it can end.

The `allowed-tools` line also names the merge's step script, because this
session runs the merge once the unit is ready, and the merge runs the
postmortem stage's step script and task script after its closing lines. Each
stage builds the next stage's path from the path its own script ran by, so
the merge's script runs as `<this skill>/../kt-merge/scripts/step.py` and the
postmortem's as `<this skill>/../kt-merge/../kt-postmortem/scripts/<script>`,
and the line names each path in that form.
