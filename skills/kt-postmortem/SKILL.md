---
name: kt-postmortem
description: Open the postmortem stage of a reviewed unit -- a reader turns the owner's remarks on the unit's reviews into candidate lessons, the owner picks which to keep, the reader drafts the unit's record of the picked lessons, and the session writes that record into the lessons folder, which katai keeps outside the repository; then open the merge stage for the unit. The postmortem changes no rule. The build runs its step script once the owner has approved every build review of a unit and every head of the unit is green, before the merge, and the owner types it to resume a postmortem. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[unit slug, only when more than one unit waits for its postmortem]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/scripts/postmortem_task.py" *), Bash(python3 "{{skill_dir}}/../kt-merge/scripts/step.py" *)
---

# kt-postmortem -- the postmortem stage

This stage opens on this command, or when the build hands it the unit whose
build reviews the owner approved, in the build's session or through a
handover to a fresh session. The build runs the step script with
`--unit <slug>`. The owner's argument, where the owner gave one, is the slug
of the unit, which the stage needs only where more than one unit waits for
its postmortem.

Run this command. Where the argument names a unit, add `--unit <slug>` after
`open`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the step where the unit's postmortem stands, and each step ends
with the command of each way it can end.

The `allowed-tools` line also names the merge's step script, because this
session runs the merge when the unit's postmortem ends. Each stage builds the
next stage's path from the path its own script ran by, so the merge's script
runs as `<this skill>/../kt-merge/scripts/step.py`, and the line names it in
that form.
