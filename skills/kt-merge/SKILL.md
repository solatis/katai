---
name: kt-merge
description: Open the merge stage -- per pull request in landing order, land each one that the host's merge rule accepts by its plan's merge style, wait for the checks and reviews that can still come, carry it to its release lines, close or report its ticket, mark the plan merged, close the milestone it completes, and after the last pull request of a unit remove its worktree. The postmortem stage runs its step script when the postmortem of a unit ends, once the owner has approved every build review of the unit and every head of the unit is green, and the owner types it to resume a merge. The owner's yes on the code is each plan's `Status: reviewed`. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[ticket, pull request or branch ...]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *)
---

# kt-merge -- the merge stage

This stage opens on this command, or when the postmortem stage hands the unit
over at the end of its postmortem, in the postmortem's session or through a
handover to a fresh session. The postmortem stage runs the step script with
`--unit <slug>`, which takes the pull requests of that unit. The owner's
argument, where the owner gave one, names the pull requests to merge by
ticket, pull request number or branch. Without an argument they are the open
pull requests of the plans. A plan whose pull request merged outside the
stages is of the run only where the argument names it.

Run this command. Where the argument names pull requests, add
`--selection "<the ticket, number or branch words>"` after `open`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints, in landing order, each pull request that this command merges,
ready, waiting or stopped with its reason. These pull requests are the
run. Each step ends with the command of each way it can end.
