---
name: kt-build
description: Open the build stage -- per work item, in landing order, cut the branch, land the commits its approved plan lists with their comments and document rows, run the checks, push and open the pull request and watch its CI; then, per pull request, bottom of a stack first, show how it works and, after its approval, its guided review, post the build-stage message, and open the postmortem stage once every plan of the unit is reviewed and every head is green, which opens the merge after the unit's postmortem. The plan stage runs the build's step script after the owner approves the plans, and the owner types `kt-build` to resume a unit. No model opens it otherwise.
disable-model-invocation: true
argument-hint: "[ticket, branch or unit slug ... | all plans]"
allowed-tools: Bash(python3 "{{skill_dir}}/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-postmortem/scripts/step.py" *), Bash(python3 "{{skill_dir}}/../kt-postmortem/scripts/postmortem_task.py" *), Bash(python3 "{{skill_dir}}/../kt-postmortem/../kt-merge/scripts/step.py" *)
---

# kt-build -- the build stage

This stage opens on this command, or when the plan stage hands its approved
unit over, in its own session or through a handover. The plan stage runs
the step script with `--unit <slug>`, which takes the approved plans of that
unit. A work item is one piece of work of a unit, with one plan, one branch
and one pull request, and its ticket is the tracker's entry for it. The
owner's argument, where the owner gave one, names the work items: a ticket,
a branch, or a unit's slug for all of its work items. Words that
name every plan, such as "all plans", take every plan of every unit's
folder. The work item of a plan that is neither approved nor reviewed then
stops, and the others go on. Without an argument the run takes every plan
that reads `Status: approved` or `Status: reviewed`. The build writes
`reviewed` when the owner approves the build review of the plan's pull
request. A reviewed work item is past the build. A red head takes it back to
its CI and its review, whether the head turned red before or after the
approval.

Run this command. Where the argument names work items, add
`--selection "<the ticket, branch or slug words>"` after `open`, and where it
names every plan, `--selection all`:

```
python3 "{{skill_dir}}/scripts/step.py" open
```

It prints the work items of the run and where each starts. Each step ends with
the command of each way it can end.

Run each printed command exactly as printed, and never shorten a path that
holds `..`: the `allowed-tools` line approves the path in that form.
