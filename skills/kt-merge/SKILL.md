---
name: kt-merge
description: Open the merge stage -- per pull request in landing order, land each one that its plan's merge rule accepts by its plan's merge style, wait for the checks and reviews that can still come, carry it to its release lines, close or report its tracker item, delete the plan, close the milestone it completes, and after the last pull request of a unit remove its worktree and hand it to the postmortem stage, which it opens after the closing lines. The build runs its step script once the owner has approved every build review of a unit and every head of the unit is green, and the owner types it to resume a merge. The owner's yes on the code is each plan's `Status: reviewed`. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[item, pull request or branch ...]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-postmortem/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-postmortem/scripts/postmortem_task.py" *)
---

# kt-merge -- the merge stage

This stage opens on this command, or when the build hands its reviewed unit
over, in the build's session or through a handover to a fresh session. The
build runs the step script with `--unit <slug>`, which takes the pull requests
of that unit. The owner's argument, where the owner gave one, names the pull
requests to merge by item, pull request number or branch. Without an argument
they are the open pull requests of the plans, with the plans whose pull
request merged outside the stages.

Run this command. Where the argument names pull requests, add
`--issues "<the item, number or branch words>"` after `open`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints, in landing order, each pull request that this command merges,
ready, waiting or stopped with its reason. These pull requests are the
run. Each step ends with the command of each way it can end.
