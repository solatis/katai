---
name: kt-postmortem
description: Open the postmortem stage of a merged unit -- a reader turns the owner's remarks on the unit's reviews into candidate lessons, the owner picks which to keep, the reader drafts the unit's record of the picked lessons, and the session writes that record into the lessons folder, which katai keeps outside the repository. The postmortem changes no rule. The merge runs its step script after the closing lines of a run that handed a unit, where no pull request is left waiting, and the owner types it to resume a postmortem. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[unit slug, only when more than one unit waits for its postmortem]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/scripts/postmortem_task.py" *)
---

# kt-postmortem -- the postmortem stage

This stage opens on this command, or when the merge hands it the units whose
last pull request it landed, in the merge's session or through a handover to a
fresh session. The merge runs the step script with `--unit <slug>`. The
owner's argument, where the owner gave one, is the slug of the unit, which the
stage needs only where more than one unit waits for its postmortem.

Run this command. Where the argument names a unit, add `--unit <slug>` after
`open`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the step where the unit's postmortem stands, and each step ends
with the command of each way it can end.
