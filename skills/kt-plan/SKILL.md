---
name: kt-plan
description: Open the plan stage of a unit -- create the tracker items that do not exist yet, write one plan per issue in the plans folder, write down the values asked once, and show all plans for one review. The seed runs the plan stage's step script after its report, and the owner types it to resume a unit. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[unit slug, only when the plans folder holds more than one unit at this stage]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/scripts/attack_task.py" *), Bash(python3 "{{skill_dir}}/../kt-build/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-build/../kt-postmortem/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-build/../kt-postmortem/scripts/postmortem_task.py" *), Bash(python3 "{{skill_dir}}/../kt-build/../kt-postmortem/../kt-merge/scripts/step.py" *)
---

# kt-plan -- the plan stage

This stage opens on this command, or when the seed hands its unit over
after its report, in its own session or through a handover. The owner's
argument, where the owner gave one, names the unit: a slug of a unit whose
seed report or draft plans are in the plans folder.

The `allowed-tools` line also names the step script of the build, the two
scripts of the postmortem stage and the step script of the merge, because
this session runs the build after the owner approves the plans, the build
runs the postmortem after the owner approves its reviews, and the postmortem
runs the merge when the unit's postmortem ends. The agent approves a command
whose text matches a pattern of that line. Each stage builds the next stage's
path from the path its own script ran by, so the build's script runs as
`<this skill>/../kt-build/scripts/step.py`, the postmortem's as
`<this skill>/../kt-build/../kt-postmortem/scripts/<script>`, and the
merge's as
`<this skill>/../kt-build/../kt-postmortem/../kt-merge/scripts/step.py`, and
the line names each path in that form.

Run this command, with `--unit <slug>` where the argument names a unit:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the first step of the stage. Each step ends with the command of
each way it can end.
