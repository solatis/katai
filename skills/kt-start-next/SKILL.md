---
name: kt-start-next
description: Start the next unit of work -- find the candidates, from the active milestone's gap where the repository has open milestones and else from a work list the instruction files name and the owner's unstarted items, ask the owner which of them form the unit, then load their context, put their design choices to the owner and write the seed report, then open the plan stage for the unit, which opens the build once the owner approves the plans.
disable-model-invocation: true
allowed-tools: Bash(python3 "{{skill_dir}}/../kt-start/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-start/../kt-plan/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-start/../kt-plan/scripts/attack_task.py" *), Bash(python3 "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/../kt-postmortem/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/../kt-postmortem/scripts/postmortem_task.py" *), Bash(python3 "{{skill_dir}}/../kt-start/../kt-plan/../kt-build/../kt-postmortem/../kt-merge/scripts/step.py" *)
---

# kt-start-next -- seed the next unit, chosen with the owner

The owner's argument, when the owner gave one, names a way of working, such
as "use the X workflow", and nothing else. It invokes a skill for the unit.
Match the words against the session's skill listing, and name the skill as
the listing names it. Where no listed skill matches the words, or more than
one does, ask the owner which skill is meant.

The stage runs as the steps of `kt-start`, beside this skill. Run this
command in the shell, with `--invoked <skill>` added where the argument
names a way of working, and follow what it prints:

```
python3 "{{skill_dir}}/../kt-start/scripts/step.py" open --next yes
```

The `allowed-tools` line names the scripts through the folder of
`kt-start`, because this skill runs the seed's script there. It also names
the step scripts of the plan stage and the build, the plan stage's attack
script, the postmortem stage's step script and task script and the merge's
step script, because this session runs each of them in turn where no
handover replaces it, and each stage builds the next stage's path from the
path its own script ran by. A handover replaces this session's conversation with a
text and goes on in a fresh session. The step `handover` of each stage hands
over where the install recorded a handover tool and the session has it. A
session that a handover started has no skill open, so no `allowed-tools`
line applies there. It runs the next stage's script by its path without
`..`, which the permission rules that the installer writes approve.

Each step ends with the command of each way it can end. Run the command of
the way the step ended, until a step names no next command in its Next or
its text.
