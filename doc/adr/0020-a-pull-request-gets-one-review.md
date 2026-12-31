# 0020. A pull request gets one review with one approval, and its first part says how the change works

Date: 2026-12-18

## Context

In the first katai the build showed the owner two messages per pull
request. The first, "How it works", followed one input through the new
code. After the owner had approved it, the second showed the diff, and
the owner approved that too.

The approval of "How it works" passed with no remark in 81% of 27 rounds.

## Decision

- **The build shows one review of a pull request in one message**: how the
  change works, then the diff in chapters. The owner gives one approval
  (owner, 2026-12-18). Between the two stands each cleanup and each ticket to
  create that the plan did not show, where there is one
  ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)).
- **The first part keeps the title "How it works".**
- **That part gets one cold read before the message is shown.** In 18 runs
  such a read found 11 statements that the code contradicts and 65 that no
  snippet bears out. Record
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) holds
  the measurement.
- **The review of a work item is one document**,
  `<work-item>-review.md` in the folder `artifacts/` of the unit. The
  answer of its cold read is `checks/<work-item>-review-read.md` in the same
  folder.
- **An approval with remarks needs no second review.** The build applies
  the remarks.
- **The reviews are shown from the bottom of the stack up, one at a time**, each
  when its pull request is ready and green
  ([0040](0040-the-work-items-of-a-unit-form-one-stack.md),
  [0041](0041-each-work-item-has-a-worktree-of-its-own.md)). Whoever built the
  work item writes the text of its review and has it read while CI runs, because
  they know the code and nothing else of the work item is left to do then. They
  correct the text where a repair or a rebase changes what it says.
- **The review is shown again in two cases**: where the owner asked for
  changes, and where the approval was withdrawn. The merge withdraws it where a
  failed check needs a complicated repair, which the build then makes (owner,
  2026-12-25). It does the same for a fault that a follow-up read found, and for a
  change that another reviewer asked for and that the owner or the agent took
  over. The build withdraws it where a reviewed work item needs a complicated
  repair after a rebase or for a red head.
  A small repair or change needs no second review
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- **The owner may leave out the review of any pull request**, in their own
  words and case by case (owner, 2026-12-27), such as with the approval of the
  plans: "i don't need to approve each individual PR, you are free to continue
  without my explicit approval, as I already approved the high level outlines"
  (owner, 2026-12-25). The build then writes `<work-item>-review.md`, shows no
  review and gives the work item the status `reviewed`. `report` creates the
  tickets all the same, and its message names them and each cleanup that the
  plan did not show.
- **Another reviewer is asked only after the owner's approval** (owner,
  2026-12-27). The pull request opens as a draft, so that its checks run. The
  build's `report` marks it as ready and asks the reviewer that the settings
  name. The merge then waits for them, also where the host requires no review.
  The session that wrote this down chose what follows there: a request for
  changes stops the pull request, and a plain comment is shown to the owner. A
  requested change that is taken over is made like the repair of a failed check:
  the merge makes a small one, and the build a complicated one. The reviewer is
  then asked again. An agent that is confident takes such a change over
  itself and reports it. It asks the owner before it refuses one, because only the
  owner overrules the stop
  ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)).
- **A restack and a change of the landing order take no approval back.** A work
  item that is rebased onto a changed one gets a new head, stays `reviewed`, has
  its CI run again and gets the follow-up read of record
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md). The
  rules of the host of the pull requests decide whether a new head needs a
  new review: "If someone wants to re-require a review, it should be a rule
  in such a system, not katai" (owner, 2026-12-20). The follow-up read is a
  check by a reader and no second review by the owner.

## Rejected alternatives

- **The text of a review written by the session when it shows the review.** Rejected
  by the session that wrote this entry, because the session has not read the code
  where a developer built the work item.
- **A complicated repair in the build with the approval left in place.** Rejected by
  the same session, because the work item would stay `reviewed`. Nothing would then
  say that the owner still has to see the repair.
- **Two messages with two approvals**, the explanation first and the diff
  after its approval, as the first katai had it. Rejected by the owner
  with the design of the stages (owner, 2026-12-18): 20 review messages
  become 12 in the four units that the design replayed.
- **A review of every pull request, with no way around it**, and **no review
  for a pull request that katai takes for a mechanical one**. Rejected by the
  owner (owner, 2026-12-27), who decides case by case.
- **The other reviewer asked when the pull request opens**, as in the first
  katai, or **at the moment that a setting names**. Rejected by the owner
  (owner, 2026-12-27). Both reviews would run at the same time and the merge
  would wait less, but the reviewer would read code that the owner's remarks
  still change.

## Consequences

- The merge waits for the other reviewer, who starts only once the owner is
  done with every pull request of the unit.
- The one review costs rework in 2 of the 13 units of the first katai that
  had both messages. In those 2, the owner sent the explanation back more
  than once, and under one review each such round shows the chapters of
  the diff again.
