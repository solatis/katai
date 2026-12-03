# 0020. The seed hands its unit to the plan stage

Date: 2026-12-02

## Context

The seed replied to the owner with its whole report and stopped until the
owner typed `kt-plan`. The owner read open questions that the plan stage
answers anyway, and then typed a command that decided nothing. The owner
asked that "after seed is done, it should immediately continue with planning
without the user having to type `kt-plan`", and found that several of the
report's open questions "are legitimate and need to be answered", but "can be
answered during planning phase" (owner, 2026-12-02).

## Decision

The seed writes its report to disk, and its step `handover` gives the owner
the report's path, one line per issue and one line per kind of leftover. A
leftover is something in the checkout that no plan owns, such as uncommitted
changes or a base behind origin. Then the session runs the plan stage's step
script with `open --unit <unit>`. From there the session follows the plan
stage's frame, the text that every step of that stage rests on (owner,
2026-12-02).

Where the install recorded a handover tool and the session has it, the seed
first hands its session over, and the fresh session shows the owner that
message and runs the plan script
([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)). Otherwise
the seed replies and runs the script in the same turn.

The plan skill keeps the gate that ADR-0017 describes, so no model opens it
by its name. The last step of the seed names the plan script by its path
instead, and the step `handover` reads the Issues section of the written
report, so it refuses to print before the report is on disk. The agent approves a command only where it opens with a path that
the skill's `allowed-tools` names, and `kt-start-next` runs the seed's
script as `<the folder of kt-start-next>/../kt-start/scripts/step.py`. The
plan script's path therefore keeps that prefix, `..` included, and the
seed's skills allow both scripts of the plan stage that a plan step runs.
The agent then approves the plan stage's commands as it approves the seed's.

The report keeps its Open questions section, as input of the plan stage. The
plan stage asks the owner each question that would make an issue materially
different work before it writes the plans, because a plan written on a guess
about such a choice is rewritten. Every other question goes into the plan of
the issue it concerns, or into the unit's first plan where it concerns no
single issue, with a recommendation. The review lists them, and its approval
settles them (owner, 2026-12-02).

The leftovers leave the report, and the reply names one line per kind of
leftover, with its count and its names, so that the owner sees a dirty or
stale checkout before approving the plans (owner, 2026-12-02). As before
this decision, the plan stage creates a missing tracker item first and
leaves an existing one alone (owner, 2026-12-02).

## Rejected alternatives

- The full report in the chat, without its open questions. Rejected by the
  owner: a long reply that no longer waits for the owner goes unread.
- Dropping the open questions from the report. Rejected by the owner: several
  are legitimate, and they belong to planning.
- Creating the tracker items after the review approves the plans. Rejected by
  the owner: a larger reorder of the plan stage that nobody asked for.
- Lifting the plan skill's gate. Rejected: the model would then open a stage
  on a chat message.
- A Next line of a seed step that names the plan script. Rejected: the
  seed's script builds the command of each Next line from its own path, so
  a Next line cannot name a script of another skill. The step `report` has a
  Next line to the seed's own step `handover`, whose text names the plan
  script.

## Consequences

- The plan stage is the owner's first look at the cut of the issues and at
  their commits, and the owner can no longer redirect the proposed commits
  before the plans exist.
- `kt-start` needs `kt-plan` beside it, as an install of katai has it.
- Under the seed, the agent still asks before it runs `check_steps.py` and
  `reader_task.py` of `kt-standards` in the plan stage, as it does when the
  owner types `kt-plan`.
- Where the handoff stops, such as when the session ends before the plan
  stage's first step, the owner types `kt-plan`, and `kt-start` with no
  argument lists the report as waiting for it.
- A wrong cut of the issues may leave tracker items that the owner closes by
  hand.
