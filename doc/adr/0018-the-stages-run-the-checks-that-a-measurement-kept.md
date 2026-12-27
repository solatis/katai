# 0018. The stages run the checks that a measurement kept, and every row of a check is closed with a trace

Date: 2026-12-18

## Context

A check is a reading of a plan or of a change by something other than the
session that wrote it. Most checks run as a reader, which is a subagent
that reads and changes no file:

- The attack assumes that each claim is false and builds the case that
  breaks it.
- An audit holds each line against the rules of code, of tests, or of
  comments and documents.
- A cold read knows no rule and no plan, and reports each place where it
  had to stop.
- The reconcile holds a change against its plan and lists each reason that
  the plan promised and the change does not state.

A reader answers with rows, one per finding, and the session saves the
answer. Two checks are no reader. The linter is the command `katai lint`.
The readiness of a pull request says whether the pull request may land,
from its review, its checks on GitHub, the linter and its base.

In the first katai the plan stage ran the linter, an attack and two audits
on each plan. The build ran an attack, three audits and two rounds of cold
reads on each change, and the merge refused a pull request whose audit
held an open row.

The design of the stages measured what each check found, over the 14 units
of the first katai that kept the saved answers of their readers. A finding
counts as real where it changed what the code does, or a plan's decision,
contract or scope.

## Decision

- **The session closes each row of a reader's saved answer with one
  line**: `applied <sha>`, `fixed <sha>`, `ticket`, `declined: <reason>` or
  `question`. One line may close many rows that close alike (owner,
  2026-12-18). `applied` says that a commit made the change that the row
  asks for, and `fixed` that a commit repaired the defect that the row
  shows. `ticket` says that the defect is listed for the owner as a ticket to
  create.
- **No row closes without a trace**, because 11 of the cold reader's 13
  real findings came from rows that read as minor.
- **"Outside the change" is no reason to decline a row.** A defect on a line
  that the change does not touch becomes a cleanup or a ticket, or the row is
  declined for another reason, such as that the owner took the defect out of
  the list ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)).
  The code audit of a plan and of a change also reports such defects in the
  files that it reads for its task.
- **These checks run**, at the steps that the stages document gives
  ([stages.md](../stages.md), "The contract of each stage"):

  | Stage | Step                | Check                                | On what                                                              | Measured value                                                                                                                   | Measured cost                                                                                                 |
  | ----- | ------------------- | ------------------------------------ | -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
  | plan  | `verify`            | the linter                           | each plan, until it finds nothing                                    | not measurable: it keeps no record of what it found                                                                              | seconds                                                                                                       |
  | plan  | `verify`            | the attack                           | each plan                                                            | 9.7 real findings per run (50 runs), 95% applied                                                                                 | median 5.4 min per run                                                                                        |
  | plan  | `verify`            | the code audit                       | each plan                                                            | 3.9 per run (48 runs)                                                                                                            | median 2.1 min, beside the attack                                                                             |
  | plan  | `verify`            | the tests audit                      | each plan                                                            | 4.1 per run (44 runs)                                                                                                            | median 2.1 min, beside the attack                                                                             |
  | plan  | `review`            | one cold read of the review message  | the message that the owner reads, before it is shown                 | in a test on three review messages that the owner could not follow, it stopped at 7 of the 11 passages that they had remarked on | 78 seconds for three messages, and 61 rows to close                                                           |
  | build | `verify`            | the attack                           | the change, once, before every other check                           | 1.9 per run (21 runs)                                                                                                            | median 4.5 min                                                                                                |
  | build | `verify`            | the code audit                       | the change                                                           | 2.4 per run (16 runs)                                                                                                            | median 2.1 min                                                                                                |
  | build | `verify`            | the tests audit                      | the change                                                           | 1.2 per run (15 runs)                                                                                                            | median 2.1 min                                                                                                |
  | build | `verify`, `revise`  | the linter                           | the change, until it finds nothing, and again after each revise      | not measurable                                                                                                                   | seconds                                                                                                       |
  | build | `verify`            | one cold read per part of the change | each part, side by side                                              | 13 real findings and 66 corrected false statements in 127 runs                                                                   | 29 reader minutes over 21 work items                                                                          |
  | build | `verify`            | the reconcile                        | the change against its plan                                          | It lands each reason that the plan promised. In one unit it found two answers of the owner that disagreed.                       | Part of the first katai's audit of comments and documents, which took 4.0 minutes. It was not measured apart. |
  | build | `review`            | one cold read of the explanation     | the part "How it works" of the review, before it is shown            | 11 statements that the code contradicts and 65 that no snippet bears out, in 18 runs                                             | median 2.7 min per pull request, with its repairs                                                             |
  | merge | `fix-failed-checks` | the linter                           | the small repair of a failed check, before its push                  | not measurable                                                                                                                   | seconds                                                                                                       |
  | merge | `queue`, `land`     | the readiness of a pull request      | each open pull request: the review, the checks, the linter, the base | not measured                                                                                                                     | seconds                                                                                                       |

- **The plan checks run again in full after a review that changes the
  design.** Such a second pass found as much as a first one: 9.0 against
  10.5 real findings per run of the attack.
- **The build checks of `verify` run in this order**: the attack, the two
  audits, the linter, the cold reads per part and their closing, the
  reconcile, the linter again.
- **The attack on a built change takes each comment as a claim, and the
  cold reads stay beside it.** The attack found 58 false sentences of its
  own and none of the 81 that the cold reads found. The 81 are the false
  statements that the first katai's two rounds of cold reads corrected, 66
  in the first round and 15 in the second.
- **The session closes every row before `open-pr`.** A row of the
  reconcile that only the owner can settle is one of the questions of
  `verify`. So no plan reaches the merge with an open row, and the merge
  reads no saved answer.
- **The plan review message gets one cold read before it is shown**,
  because 5 review rounds were lost to text that the owner could not
  follow.
- **The retrospective runs no check.** Its reader is no check of another's
  work: it does the stage's own work, which is to collect the candidate
  lessons and to draft the lessons.
- **The reconcile is a task of its own**, split from the audit of comments
  and documents.

## Rejected alternatives

Each alternative below was rejected with the design of the stages, which
the owner approved (owner, 2026-12-18).

Three checks of the first katai go:

- **The second cold read of the build.** 16 runs and 138 rows, nothing
  real. It corrected 15 false statements, 8 of them written by the closing
  of the first round.
- **The audit of the wording of comments and documents.** 21 runs and 402
  rows. Of 40 sampled rows, 22 changed only the form and 10 added text. It
  is the slowest reader of the build, at 91 reader minutes over 21 work
  items. In 15 cases it wanted to cut a comment that a cold read had asked
  for.
- **The gate of the merge on the audit's file.** It moves into the build
  with the reconcile, where the rows are closed before the review.

Dropping the second cold read and the audit of the wording, the two that
ran as readers, takes 5.3 to 8.7 minutes off the median build pass of 21.5
minutes per work item, less the time of the reconcile that stays.

Six options were tried and failed:

| Option                                                            | Why it failed                                                                                                                                      |
| ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| no cold read in the build                                         | It loses 9 real findings that no other check had and leaves 73 false statements in comments, 24 about behaviour. The owner would have caught none. |
| the attack on each comment as a claim, in place of the cold reads | The attack takes each comment as a claim since 2026-12-01. It found 58 false sentences of its own and none of the 81 that the cold reads found.    |
| one cold read of the whole change                                 | No unit ever ran it. The real findings came from changes of 1,391 lines and more, and the only evidence holds to about 300 lines.                  |
| the plan's decisions put to the owner before the checks           | It avoids about 3 of 11 second passes, 24 minutes, and adds a stop in every unit with a median of 15 proposals per plan.                           |
| after a redirect, only the checks whose input changed             | Every part of a plan changed in every redirect that kept its versions. It saves about one minute.                                                  |
| the reader marks each row as a defect or as wording               | About 1% of the rows that read as minor were real, and those held 11 of the cold reader's 13 real findings.                                        |

The 73 false statements of the first row are the 81 that the cold reads
corrected, without the 8 that the closing of the first round wrote.

## Consequences

- The closing line of a row could be an event of the unit, so that the web
  shows what each check gave. No saving was shown, and it needs a command
  that closes many rows at once. It belongs to the design of the web view.
- A reader on another agent's model, where two agents are installed, would
  need a measurement of its own. In one unit an outside audit by Codex
  found six defects after the plan checks had passed, which is one case.
- The linter keeps no record of what it found, so its place rests on its
  low cost. A count per run would settle it.
- The readiness of a pull request and the reconcile were not measured
  apart.
