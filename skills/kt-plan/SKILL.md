---
name: kt-plan
description: Open the plan stage of a unit -- create the tracker items that do not exist yet, write one plan per issue in the plans folder, write down the values asked once, and show all plans for one review. The owner types it after the seed report, and the command is the gate.
disable-model-invocation: true
argument-hint: "[unit slug, only when the plans folder holds more than one unit at this stage]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/scripts/attack_task.py" *)
---

# kt-plan -- the plan stage

This stage opens on this command and only this command. The owner's
argument, where the owner gave one, names the unit: a slug of a unit whose
seed report or draft plans are in the plans folder.

Run this command, with `--unit <slug>` where the argument names a unit:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the first step of the stage. Each step ends with the command of
each way it can end.
