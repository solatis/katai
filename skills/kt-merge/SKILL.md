---
name: kt-merge
description: Open the merge stage -- per pull request in landing order, land each one that its plan's merge rule accepts by its plan's merge style, wait for the checks and reviews that can still come, carry it to its release lines, close or report its tracker item, delete the plan, close the milestone it completes, and after the last pull request of a unit run the postmortem and write the lessons record, which changes no rule. The owner types it after reviewing the code, and the command is the owner's yes on the code.
disable-model-invocation: true
argument-hint: "[item, pull request or branch ...]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/scripts/postmortem_task.py" *)
---

# kt-merge -- the merge stage

This stage opens on this command and only this command. The owner's
argument, where the owner gave one, names the pull requests to merge by
item, pull request number or branch. Without an argument they are the open
pull requests of the plans, with the plans whose pull request merged outside
the stages.

Run this command. Where the argument names pull requests, add
`--issues "<the item, number or branch words>"` after `open`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints, in landing order, each pull request that this command merges,
ready, waiting or stopped with its reason. These pull requests are the run. Each step ends with the command of each way it can end.
