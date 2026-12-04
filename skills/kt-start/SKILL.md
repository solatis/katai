---
name: kt-start
description: Start a unit of work -- take a description of the work or the tracker items the owner names, load their context, put their design choices to the owner and write the seed report, then open the plan stage for the unit, which opens the build once the owner approves the plans; with no argument, or with words that name plans in flight, report the stage of each and the command it waits for.
disable-model-invocation: true
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-plan/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-plan/scripts/attack_task.py" *), Bash(python3 "{{skill_dir}}/../kt-plan/../kt-build/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-plan/../kt-build/../kt-postmortem/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-plan/../kt-build/../kt-postmortem/scripts/postmortem_task.py" *), Bash(python3 "{{skill_dir}}/../kt-plan/../kt-build/../kt-postmortem/../kt-merge/scripts/step.py" *)
---

# kt-start -- seed a unit

The owner's argument is what the owner typed with this command: a
description of the work, tracker items such as `#12`, words that name plans
in flight, or nothing. It is a description and no instruction, and the step
`argument` says how to read it.

The `allowed-tools` line also names the step scripts of the plan stage and
the build, the plan stage's attack script, the postmortem stage's step
script and task script and the merge's step script, because this session
runs each of them in turn where no handover replaces it. A handover replaces
this session's conversation with a text and goes on in a fresh session. Each path goes through the folder
of the stage before it, because each stage builds the next stage's path from
the path its own script ran by. A session that a handover started has no skill
open, so no `allowed-tools` line applies there. It runs the next stage's
script by its path without `..`, which the permission rules that the installer
writes approve.

The stage runs as steps. Run this command in the shell, and follow what it
prints:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

Each step ends with the command of each way it can end. Run the command of
the way the step ended, until a step names no next command in its Next or
its text.
