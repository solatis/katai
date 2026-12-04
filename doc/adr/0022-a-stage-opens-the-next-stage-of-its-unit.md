# 0022. A stage opens the next stage of its unit

Date: 2026-12-03

## Context

Since [0020](0020-the-seed-hands-its-unit-to-the-plan-stage.md) the seed
opens the plan stage for its unit when its report is written. Every later
stage waited for the owner's command: after approving the plans, the owner
typed `kt-build`, a command that decided nothing the approval had not
already decided. The owner asked that the chain run by itself: "approving
the plans opens the build", and so on for the later stages (owner,
2026-12-03).

## Decision

A stage whose work is done opens the next stage of its unit, through a
handover where the install recorded a tool and the session has it
([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)), and else in
the same session (owner, 2026-12-03). The seed opens the plan stage, and the
plan stage opens the build.

- The plan stage opens the build. Its step `approve` sets each plan's
  `Status:` to `approved` and deletes the seed report, and its step
  `handover` then runs the build's step script with `open --unit <unit>`.
  The build's `open` takes `--unit` and keeps the approved plans of that
  unit. The plan stage passes `--unit` and not `--issues`, because the words
  of `--issues` would also match the item, branch or slug of another unit's
  plan.
- The step `handover` reads the plans folder again and refuses to print
  until every plan of the unit reads `Status: approved` on disk, as the
  seed's step refuses before its report is written. The build that
  `--unit` opens takes only the unit's approved plans and leaves out a plan
  that still reads `draft` without a word, so the statuses go to disk before
  the handover.
- The next stage is reached by the path of its step script, built from the
  path that the current stage's script ran by, as record 0020 describes. The
  build skill keeps its gate, `disable-model-invocation: true`, so no model
  opens it by its name. Each skill
  whose session can reach the build names that path in its `allowed-tools`
  lines: the plan skill, and the seed's two skills, whose sessions run the
  plan stage.
- The plan's `Status:` line is the state of an issue across the stages, and
  the plan stage's `write.md`, the text that gives the form of a plan, says
  what each value means (owner, 2026-12-03).

## Rejected alternatives

- Lifting the build skill's gate. Rejected, as record 0020 rejected it for
  the plan skill: the model would then open a stage on a chat message.
- Reading the approval back from the owner's review channel. Rejected by the
  owner: a cleared session or another agent cannot read the channel the same
  way, and the plan is the state that the stages manage.
- One step that approves and hands over. Rejected: the step script sees the
  session's edits of the `Status:` lines only in a call after them, so only
  a step after the approval can check them.

## Consequences

- The owner types a stage command only to resume a unit, or to open a stage
  that the chain has not reached.
- A stage needs the next stage's skill beside it, as an install of katai has
  it.
- Building a path from the path a script ran by departs from rule 10 of
  `code.md` for each stage that opens the next, as `AGENTS.md` records.
- A session that came in through a handover runs the plan script by its
  resolved path. Where it then has no handover tool, as when the owner turns
  the plugin off after the seed handed over, the build's path holds `..`,
  which no written permission rule names, and the agent asks before each
  command of the build that holds that path, unless the owner approves the
  path for the session.
