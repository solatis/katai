# 0022. A stage opens the next stage of its unit

Date: 2026-12-03

## Context

Since [0020](0020-the-seed-hands-its-unit-to-the-plan-stage.md) the seed
opens the plan stage for its unit when its report is written. Every later
stage waited for the owner's command: after approving the plans, the owner
typed `kt-build`, a command that decided nothing the approval had not
already decided, and after approving the last build review the owner typed
`kt-merge` in the same way. The owner asked that the chain run by itself:
"approving the plans opens the build", and so on for the later stages
(owner, 2026-12-03).

## Decision

A stage whose work is done opens the next stage of its unit, through a
handover where the install recorded a tool and the session has it
([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)), and else in
the same session (owner, 2026-12-03). The seed opens the plan stage, the
plan stage opens the build, the build opens the postmortem stage, and the
postmortem opens the merge, as
[0024](0024-the-postmortem-is-a-stage-of-its-own.md) orders them.

- The plan stage opens the build. Its step `approve` sets each plan's
  `Status:` to `approved` and the seed report's to `planned`, and its step
  `handover` then runs the build's step script with `open --unit <unit>`.
  The build's `open` takes `--unit` and keeps the approved plans of that
  unit. The plan stage passes `--unit` and not `--selection`, because the
  words of `--selection` would also match the ticket, branch or slug of
  another unit's plan.
- The step `handover` reads the unit's folder again and refuses to print
  until every plan of the unit reads `Status: approved` on disk, as the
  seed's step refuses before its report is written. The build that
  `--unit` opens takes only the unit's approved plans and leaves out a plan
  that still reads `draft` without a word, so the statuses go to disk before
  the handover.
- The build opens the postmortem stage when the owner approved the build
  review of the unit's last pull request, every plan of the unit reads
  `Status: reviewed`, and the open pull request of each has a green head, or
  no checks where the repository has no CI. The build leaves out a plan whose
  pull request GitHub shows as merged, because it merged outside the stages.
  "The purpose of the merge phase would be the merge all the PRs that have
  been created during the build phase" (owner, 2026-12-03), so the unit's
  readiness is that of its merge. Only then does the build's step `message`
  lead to its step `handover`. That step runs the postmortem's step script
  with `open --unit <unit>`, and passes `--unit` for the same reason as the
  plan stage. Otherwise the build-stage message names each work item that holds
  the merge back, and the stage ends.
- The build's step script writes `Status: reviewed` itself. The commands of
  the step `answer` that follow an approval carry `--reviewed <work-item>`, and
  the call with that option writes the status into the plan's file and into
  the run's repository state before it prints. A call that shows the review of a
  reviewed plan again, as after a red run, sets the status back to
  `approved`, because the owner has not approved that review yet. The
  session runs the approval's command after the commits that apply the
  approval's remarks are pushed, so the status covers them.
- The merge lands only the pull requests whose plans read
  `Status: reviewed`, and a plan that reads anything else stops its pull
  request with a condition that no overrule passes. The status is the
  owner's yes on the code, and the merge no longer reads the approval back
  from the owner's review channel or asks for it in a cleared session.
- The status names no commit. The merge checks that GitHub's head of the
  pull request is the head of the local branch, and a commit pushed after
  the approval lands without a second review (owner, 2026-12-03).
- The build takes a reviewed plan as past the build, and builds and reviews it
  no more, unless the checks of its open pull request read red. Such a head
  takes its work item back to the CI of its head and to its review, which sets
  the status back to `approved`. Where at least one work item of a run is past
  the build and every other one is past it too or merged outside the stages,
  the run goes straight to the message. From there it goes to the postmortem
  only where every head is green, and else the message names the heads whose
  runs still go. A run whose work items all merged outside the stages ends at
  its first step, the list of the run's work items, which names the command of
  each.
  `kt-start` with no argument names `kt-postmortem <unit>` for a reviewed plan
  whose unit waits for its postmortem, which `kt-start` reads from the unit's
  record where the record reads `Status: waiting`, `kt-merge` for any other
  reviewed plan, and `kt-build` for one whose open pull request's checks
  read red. The plan stage
  counts a unit whose plans read `approved` or `reviewed` as through its
  stage.
- The next stage is reached by the path of its step script, built from the
  path that the current stage's script ran by, as record 0020 describes. The
  build, merge and postmortem skills keep their gate,
  `disable-model-invocation: true`, so no model opens them by their name.
  Each skill whose session can reach the next stage names that path in its
  `allowed-tools` lines. The plan skill and the seed's two skills name the
  build's path. The build skill, the plan skill and the seed's two skills
  name the postmortem's step script and task script through the build's
  folder, such as `<skills>/kt-plan/../kt-build/../kt-postmortem/scripts/step.py`
  in the plan skill. The postmortem skill, the build skill, the plan skill
  and the seed's two skills name the merge's step script through the
  postmortem's folder, such as
  `<skills>/kt-build/../kt-postmortem/../kt-merge/scripts/step.py` in the
  build skill.
- The postmortem stage opens the merge of its unit when the unit's
  postmortem ends. Its step `handover` runs the merge's step script with
  `open --unit <unit>`, as
  [0024](0024-the-postmortem-is-a-stage-of-its-own.md) says. The merge is the
  last stage of a unit and opens no other.
- The plan's `Status:` line is the state of a work item across the stages:
  `draft` when the plan stage writes the plan, `approved` when the owner
  approved the plans, and `reviewed` when the owner approved the build
  review of its pull request. Plans "are written and managed by" the plan
  stage, and each later stage reads the state from the plan (owner,
  2026-12-03). The plan stage's `write.md`, the text that gives the form of
  a plan, says what each value means.

## Rejected alternatives

- Lifting the build, merge or postmortem skill's gate. Rejected, as record
  0020 rejected it for the plan skill: the model would then open a stage on
  a chat message.
- Reading the approval back from the owner's review channel. Rejected by the
  owner: a cleared session or another agent cannot read the channel the same
  way, and the plan is the state that the stages manage.
- One step that approves and hands over. Rejected: the step script sees the
  session's edits of the `Status:` lines only in a call after them, so only
  a step after the approval can check them.
- `Status: reviewed <sha>`, which pins the approved head in the plan.
  Rejected by the owner as "too pedantic and will hurt flexibility / will
  increase friction" (owner, 2026-12-03).
- Opening the merge per work item as each build review is approved. Rejected by
  the owner: the merge lands the pull requests of the whole unit (owner,
  2026-12-03).
- The typed `kt-merge` as the owner's yes on the code beside the status.
  Rejected: two sources of the yes, and a merge that the build opens has no
  typed command.
- The session writing `Status: reviewed`, and the step `message` reading the
  plans again. Rejected: the build took only approved plans into its
  run, so after a fresh read the run held no reviewed plan. The call of the
  step `handover` then named a work item that was no work item of the run,
  and the step script refused it. The step script holds the run's repository
  state, so its step engine writes the status before it prints the step.

## Consequences

- The owner types a stage command only to resume a unit, or to open a stage
  that the chain has not reached. The merge opens through the chain, and no
  stage text offers a `kt-merge` for one reviewed work item while another
  work item of its unit still waits (owner, 2026-12-04).
- A work item whose review the owner approved waits for the rest of its unit
  before the postmortem and the merge open by themselves.
- A pull request that the owner reviewed outside the build stage stops in
  the merge until the build stage sets its plan's status.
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
