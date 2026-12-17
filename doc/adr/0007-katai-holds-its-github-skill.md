# 0007. katai holds its own github skill, and a skill the owner invoked overrules it

Date: 2026-11-29

## Context

A stage hands four steps to a skill: the tracker, the pull requests, CI and
the merge. It picked the skill by its description, and katai held no skill
of its own for any of them. Two skills could cover the same step, such as a
skill for pull requests and a skill for a whole way of working, and nothing
said which one takes it. The pick could then differ between the build and
the merge.

The skill that gave the commands for pull requests lived outside katai.
It made the temporary worktree of a release line outside katai's folder for
the repository, so two repositories of different owners with the same name
and the same release line met at one path. It squashed with
`--delete-branch`, which deletes a stacked parent's branch in the same call
as the merge, before its child is retargeted. The merge stage's squash file
had its own command without that option, and no sentence said which of the
two runs.

## Decision

The github skill is part of katai, as `kt-github`. It covers the pull
requests and the commands of the merge in every repository. The stages load
it for those steps, and the model loads it when pull-request work comes up
outside a stage.

A watch of checks or reviews runs in the background where the agent can run a
command there and is told when it ends. pi has no background command, and no
wake of the session at a command's end was found in Codex's source, so there
the watch runs in the foreground with a `CHECKPOINT` below the agent's limit
for one command, and the session runs it again while it exits 3. The
`CHECKPOINT` is the number of seconds after which a watch script exits 3. Both
watch scripts already end with exit 3 and resume by the same argument.

Where two skills cover the same step, one of them takes it in this order: a
skill the owner invoked for this task, then `kt-github` for the pull
requests and the merge, then for the tracker and CI the skill whose
description covers what the repository uses. Where two skills tie at the
last place, the seed asks the owner. The section "Handing a step to a skill"
of each stage that hands a step over holds the rule, and
[0008](0008-the-seed-records-which-skill-takes-each-step.md) records where
the pick is kept.

Each command has one home. `kt-github` holds the squash command and the
commands of a pick onto a release line, with the worktree's path in
katai's folder for the repository and its removal. The style files and the
merge stage hold the order of the steps and the stops, and refer to it.

## Rejected alternatives

- Keeping the pick by description alone. It leaves the tie to the model,
  and the model may pick differently in two stages of the same unit.
- Letting any outside skill whose description covers pull requests take
  them from `kt-github`. A skill would then take over a step that the owner
  did not ask it to take, only because its description matches.
- A watch that runs only in the background, which two of katai's three
  agents cannot run.
- Keeping a copy of each command in the style files. Two copies drift, and
  the drift of the squash command is what this record started from.

## Consequences

A build and a merge read one more skill, `kt-github`, before their first
pull-request step.

An outside workflow skill that covers pull requests takes them only when
the owner invoked it for the task. It may refer to `kt-github` for the
commands, by its name "the github skill".

A tie between two skills for the tracker or CI is asked once in a
repository, by the project seed or by the seed of the first unit that
meets it, and the local note keeps the answer, as
[0008](0008-the-seed-records-which-skill-takes-each-step.md) and
[0015](0015-the-project-seed-runs-before-the-first-unit.md) decide.
