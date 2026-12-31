# 0018. The stages run the checks that a measurement kept, and every row of a check is closed with a trace

Date: 2026-12-18

## Context

A check is a reading of a plan or of a change by something other than the
session that wrote it. Most checks run as a reader, which is a subagent
that reads and changes no file of the repository:

- The attack assumes that each claim is false and builds the case that
  breaks it.
- An audit holds each line against the rules of code, of tests, or of
  comments and documents.
- A cold read knows no rule and no plan, and reports each place where it
  had to stop.
- The reconcile holds a change against its plan and lists each reason that
  the plan promised and the change does not state.
- The follow-up read reads what not every initial reader has seen. It looks
  for faults in the repairs, and that includes a comment that is false.

A reader answers with rows, one per finding. A pass over a plan is one run
of the attack and the audits on it, and a plan gets a further pass where
its design changes. The initial readers of a work item, or of a pass over a
plan, are the readers of the checks that are due once: the attack, the
audits and the cold reads per part of a change. A cold read of a message,
such as that of the explanation, is not among them.

Two checks are no reader. The linter is the command `katai lint`. The
readiness of a pull request says whether the pull request may land, from
its review, its checks, the linter and its base.

In the first katai the plan stage ran the linter, an attack and two audits
on each plan. The build ran an attack, three audits and two rounds of cold
reads on each change, and the merge refused a pull request whose audit
held an open row. The checks of a change ran in a fixed order, in which
each reader waited until the rows of the one before were closed. The owner
asked for the opposite: "the checks need to happen as soon as possible and
the repairs need to happen as soon as possible, as parallel as possible",
and "we shouldn't do the planning for the agent, but let it do the planning
itself, and provide the building blocks to do so" (owner, 2026-12-27).

The design of the stages measured what each check found, over the 14 units
of the first katai that kept the saved answers of their readers. A finding
counts as real where it changed what the code does, or a plan's decision,
contract or scope.

A test on four saved plans compared three ways to run the two audits of a
plan (runs of 2026-12-27). Late audits start after the rows of the attack
are closed. Early audits start with the attack. The third way adds one more
reader to the early audits, for the lines that the closing changed. The
test counted the findings of substance: those that change what code or a
test does or what a public type holds, and each false statement that code
would rest on. It is another measure than the real findings above, which
count what changed the code or a plan's decision, contract or scope, and it
leaves out the findings on a name and on the form of a plan.

## Decision

- **Whoever works on the work item closes each row of a reader's answer
  with one line**: `applied <sha>`, `applied in the plan`, `fixed <sha>`,
  `ticket`, `declined: <reason>` or `question`. One line may close many rows
  that close alike (owner, 2026-12-18). `applied` says that a commit made
  the change that the row asks for, and `fixed` that a commit repaired the
  defect that the row shows. `applied in the plan` is the form of both for
  a plan, which has no commit. `ticket` says that the defect is listed for
  the owner as a ticket to create.
- **A reader submits its own answer**, by a command that its task names,
  which writes the answer into the unit's folder. The command takes the
  answer to a task of one work item. Two readers read for a whole unit and
  are the exception: the cold reader of the message that shows the plans,
  and the reader of the names. Each answers in its last message, and the
  session saves the answer. The reader of the names reports no finding, so
  its answer has no rows.
- **A reader whose command is refused gives its rows in its last message.**
  Where the reader may not write, the session submits them. Where its
  session no longer holds the unit, the server refuses the session's own
  command as well ([0022](0022-a-unit-is-held-by-one-session.md)). That
  session stops, and the session that holds the unit runs the check again.
- **Rows are closed from the first answer on, and files may change while
  other readers still read.** That is safe because a reader reads a saved
  text, or a checkout at one commit. The command that prepares the checks
  makes that checkout for the readers, and nobody works in it.
- **A row closed as `question` counts as open, and holds the review back,
  until it has a second closing line**, in any form but `question`. That
  line is
  `applied <sha>`, `fixed <sha>` or `applied in the plan` once the owner's
  answer is applied, `ticket` where the answer is to make one, and
  `declined: <reason>` where the answer leaves things as they are. An
  answer that was lost on its way would otherwise go unnoticed. For the
  table of what is due, such a row counts as closed by its first line, so
  that no check waits for the owner's answer.
- **A row on whether a piece is needed closes before the other rows on that
  piece**, among the answers that are there. Nobody waits for a reader
  because of it. Where such a row comes later and the piece goes, its
  closed rows go with it. Their repairs are then wasted, and nothing is
  wrong. In the test on four plans, the closing of the attack took out the
  text of 3 of the 50 findings of the early audits.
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

  | Stage        | Step                             | Check                                | On what                                                                                             | Measured value                                                                                                                                                                                                                                                        | Measured cost                                                                                                 |
  | ------------ | -------------------------------- | ------------------------------------ | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
  | plan         | `verify`                         | the linter                           | each plan, until it finds nothing                                                                   | not measurable: it keeps no record of what it found                                                                                                                                                                                                                   | seconds                                                                                                       |
  | plan         | `verify`                         | the attack                           | each plan                                                                                           | 9.7 real findings per run (50 runs), 95% applied                                                                                                                                                                                                                      | median 5.4 min per run                                                                                        |
  | plan         | `verify`                         | the code audit                       | each plan                                                                                           | 3.9 per run (48 runs)                                                                                                                                                                                                                                                 | median 2.1 min, beside the attack                                                                             |
  | plan         | `verify`                         | the tests audit                      | each plan                                                                                           | 4.1 per run (44 runs)                                                                                                                                                                                                                                                 | median 2.1 min, beside the attack                                                                             |
  | plan         | `verify`                         | the follow-up read                   | the lines of each plan that changed since the earliest text that an initial reader of the pass read | with it, early audits gave 23 of the 29 findings of substance that late audits had given on four plans, against 17 without it and 20 for a second run of the late audits                                                                                              | 1.1 to 2.5 min per plan. With the early audits it costs 40 to 56% more than two late audits                   |
  | plan         | `names`                          | one read of the names                | the new names of all plans, each with its kind, once in a unit                                      | the reader took the name for something else, or could not tell what it names, for 11 or 12 of 28 names that the owner had rejected and for 1 or 2 of 14 accepted ones, in three runs of a reader that also saw a line of code that uses the name, where there was one | one run of a reader per unit, which opens no file. Its time was not measured                                  |
  | plan         | `review`                         | one cold read of the review message  | the message that the owner reads, before it is shown                                                | in a test on three review messages that the owner could not follow, it stopped at 7 of the 11 passages that they had remarked on                                                                                                                                      | 78 seconds for three messages, and 61 rows to close                                                           |
  | build        | `verify`                         | the attack                           | the change                                                                                          | 1.9 per run (21 runs)                                                                                                                                                                                                                                                 | median 4.5 min                                                                                                |
  | build        | `verify`                         | the code audit                       | the change                                                                                          | 2.4 per run (16 runs)                                                                                                                                                                                                                                                 | median 2.1 min                                                                                                |
  | build        | `verify`                         | the tests audit                      | the change                                                                                          | 1.2 per run (15 runs)                                                                                                                                                                                                                                                 | median 2.1 min                                                                                                |
  | build        | `verify`, `revise`               | the linter                           | the change, until it finds nothing, and again after each revise                                     | not measurable                                                                                                                                                                                                                                                        | seconds                                                                                                       |
  | build        | `verify`                         | one cold read per part of the change | each part, side by side                                                                             | 13 real findings and 66 corrected false statements in 127 runs                                                                                                                                                                                                        | 29 reader minutes over 21 work items                                                                          |
  | build        | `verify`                         | the follow-up read                   | the commits after the earliest commit that an initial reader read                                   | not measured on a change                                                                                                                                                                                                                                              | not measured                                                                                                  |
  | build, merge | none: where the work item stands | the follow-up read after a rebase    | every commit of a work item that was rebased onto a changed one                                     | not measured on a change                                                                                                                                                                                                                                              | not measured                                                                                                  |
  | build        | `verify`                         | the reconcile                        | the change against its plan                                                                         | It lands each reason that the plan promised. In one unit it found two answers of the owner that disagreed.                                                                                                                                                            | Part of the first katai's audit of comments and documents, which took 4.0 minutes. It was not measured apart. |
  | build        | `review`                         | one cold read of the explanation     | the part "How it works" of the review, before it is shown                                           | 11 statements that the code contradicts and 65 that no snippet bears out, in 18 runs                                                                                                                                                                                  | median 2.7 min per pull request, with its repairs                                                             |
  | merge        | `fix-failed-checks`              | the linter                           | the small repair of a failed check, before its push                                                 | not measurable                                                                                                                                                                                                                                                        | seconds                                                                                                       |
  | merge        | `queue`, `land`                  | the readiness of a pull request      | each open pull request: the review, the checks, the linter, the base                                | not measured                                                                                                                                                                                                                                                          | seconds                                                                                                       |

- **The record gives the checks no order beyond what the table of what is
  due makes a check wait for** (owner, 2026-12-27). All
  initial readers of a change may run at once: the attack, the code audit,
  the tests audit and the cold reads per part. All readers of a plan may run
  at once, and so may the readers of several plans. The linter runs until it
  finds nothing and has no fixed place between the readers. The session
  plans the order itself.
- **The follow-up read is the reason why the audits may start before the
  rows of the attack are closed.** On the four plans the late audits had
  given 29 findings of substance. Early audits gave 17 of these, early
  audits with the follow-up read gave 23, and a second run of the late
  audits gave 20. So early audits with the follow-up read miss 6 of the 29,
  and a second run of the same late audits misses 9. The late audits and
  their second run together gave 11 findings on what the closing of the
  attack brought in, and each of the two runs gave 8 of them. The follow-up
  read gave 6 of the 11, and the early audits gave none. This was measured
  on plans only, and not yet on a change.
- **A check is due as this table says.** The program reports what is due as
  a fact, and the session may ask for any other check by name.

  | Check                                                              | Due                                                                                                                                                                                                                                        |
  | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
  | the attack, the two audits and the cold reads of a change          | once per work item                                                                                                                                                                                                                         |
  | the reconcile                                                      | once the rows of those are closed, and again when the text of the plan is no longer the one that it read                                                                                                                                   |
  | the cold read of the explanation                                   | once, when the text of the review is written                                                                                                                                                                                               |
  | the follow-up read, for commits that not every initial reader read | once the rows of the initial readers are closed, where a commit follows the earliest one that they read. Commits that a closing line of a follow-up read names make no further one due, because the checks would otherwise never end       |
  | the follow-up read, for a work item that was rebased               | after each rebase onto a changed work item. A work item that was cut from the unit's base gets one when it is first rebased onto the work item below it. The read covers all commits of the work item, also those that only got a new hash |
  | the attack and the two audits of a plan                            | once per plan, and once more for a plan that `draft` wrote again. After a review that changed the design the session asks for them again by name                                                                                           |
  | the follow-up read of a plan                                       | once after each of these passes, when their rows are closed and the plan is not the earliest text that one of them read                                                                                                                    |

- **The follow-up read for commits reads from the earliest commit that an
  initial reader of the work item read**, so that it covers each commit that
  one of them did not read. The follow-up read of a plan reads from the
  earliest text that was saved for an initial reader of the pass, for the
  same reason.
- **A plan that `draft` wrote again counts as a new plan in the table**,
  because its design changed as a whole.
- **A work item is rebased when its commits are put onto another commit.**
  Three rebases put it onto a changed work item: a restack, a change of the
  landing order, and the first rebase of a work item that was cut from the
  unit's base onto the one below. A rebase because only the unit's base
  changed makes no check due, and CI tests it. A work item that was only
  rebased for that reason counts as not changed, so the work items that are
  put back on top of it get no check either.
- **A change of a plan after the rows of a pass were closed, such as an
  answer of the owner or a name that `names` chose, makes no check of the
  plan due.** It makes the reconcile due again where code exists, because
  the reconcile holds the code against the plan.
- **A change of a plan's line `Base:` is no change of the plan**, because
  it does not say what is built.
- **The linter, the cold read of the message that shows the plans, the
  read of the names and the state of CI are not in the table.** The linter
  runs until it finds nothing, the two reads belong to the message and to
  the step `names`, and CI is no reader.
- **After the review of a pull request was shown, only a rebase onto a
  changed work item makes a check due**, also where the text of the plan
  changed since. The stages document has only the linter run again after
  such a review ([stages.md](../stages.md), "build"). A repair after a
  withdrawn approval counts as not shown. A plan review that changes
  the design is no such review. The session asks for the attack and the
  audits of that plan again, and their follow-up read is due after them.
- **The plan checks run again in full after a review that changes the
  design.** Such a second pass found as much as a first one: 9.0 against
  10.5 real findings per run of the attack. The session asks for them again
  by name. The read of the names is the exception. It runs once in a unit
  ([0033](0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)).
- **The attack on a built change takes each comment as a claim, and the
  cold reads stay beside it.** The attack found 58 false sentences of its
  own and none of the 81 that the cold reads found. The 81 are the false
  statements that the first katai's two rounds of cold reads corrected, 66
  in the first round and 15 in the second.
- **Every row is closed before the review.** A row of the reconcile that
  only the owner can settle is one of the questions of `verify`. So no work
  item reaches the merge with an open row. A rebase in the merge, where a
  repair puts the branches above it back on top, makes the follow-up read
  due there too, before those work items land.
- **The plan review message gets one cold read before it is shown**,
  because 5 review rounds were lost to text that the owner could not
  follow.
- **The retrospective runs no check.** Its reader is no check of another's
  work: it does the stage's own work, which is to collect the candidate
  lessons and to draft the lessons.
- **The reconcile is a task of its own**, split from the audit of comments
  and documents.

## Rejected alternatives

The three checks that go and the six options that failed stand first
below. They were rejected with the design of the stages, which the owner
approved (owner, 2026-12-18). Each entry after them says who rejected it.

Three checks of the first katai go:

- **The second cold read of the build.** 16 runs and 138 rows, nothing
  real. It corrected 15 false statements, 8 of them written by the closing
  of the first round. The follow-up read of the Decision is another check.
  The second cold read read for clarity. The follow-up read looks for
  faults in the repairs, and that includes a comment that is false.
- **The audit of the wording of comments and documents.** 21 runs and 402
  rows. Of 40 sampled rows, 22 changed only the form and 10 added text. It
  is the slowest reader of the build, at 91 reader minutes over 21 work
  items. In 15 cases it wanted to cut a comment that a cold read had asked
  for.
- **The gate of the merge on the audit's file.** It moves into the build
  with the reconcile, where the rows are closed before the review.

Dropping the second cold read and the audit of the wording, the two that
ran as readers, takes 5.3 to 8.7 minutes off the median build pass of 21.5
minutes per work item, less the time of the reconcile that stays and of
the follow-up read, which was not measured on a change.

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

Four alternatives were rejected after the design of the stages:

- **A fixed order of the build checks**, which this record held: the attack
  on the change once, before every other check, then the two audits, the
  linter, the cold reads per part and their closing, the reconcile and the
  linter again. Rejected by the owner (owner, 2026-12-27), with the two
  sentences of the Context. What the owner gives up: each reader read the
  repairs of the one before, which only the follow-up read does now. Late
  audits found 8 of the 11 findings on what the closing of the attack
  brought in, and the follow-up read 6.
- **The session saves the answer of each reader**, which this record held.
  Rejected by the session that wrote this entry: such an answer waits until
  the session has time for it, and is lost where the session ends first. It
  stays the way of a reader that may not write, and of the two readers of a
  whole unit.
- **Every row closed before `open-pr`**, which this record held, with the
  sentence that the merge reads no saved answer. Rejected by the session
  that wrote this entry: a rebase makes the follow-up read due after
  `open-pr`, in the build and in the merge, so rows are closed there too.
- **Early audits of a plan with no follow-up read.** Rejected by the
  session that wrote this entry, on the measurement of 2026-12-27: 17 of 29
  findings of substance, and none of the 11 on what the closing of the
  attack brought in.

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
- The stages document gives the follow-up read after a rebase no step,
  neither in the build nor in the merge. Later work items arrange the steps
  of both stages and give it one. Until they land, the session asks the
  program for that check by its name, and no document says what a fault
  that it finds on a `reviewed` work item means for its approval. No
  transition waits for that read either.
- A commit that follows the follow-up read before the review, such as a
  repair of a red head, makes a further one due by the table where no
  closing line of a follow-up read names it. That read has no step either.
- Two of the three rebases onto a changed work item have no step yet. No
  step changes the landing order, and none cuts a work item from the unit's
  base and rebases it later. They come with the work item that lets the
  build arrange its work items.
- After a rebase the commit that an initial reader read is no ancestor of
  the head. How a later follow-up read then finds where to read from is
  decided with the command that prepares the checks.
- What is due turns on closing lines and on which check was prepared. A
  closing line is no event, and the event of the command that prepares the
  checks names no check. The work item that builds the report of what is
  due decides how the program learns both.
- A saved text of a plan has no commit
  ([0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)),
  and the event of the command that prepares the checks always names one.
  Which commit that event carries for the checks of a plan is decided with
  the command.
- No follow-up read has run on a change, neither for repairs nor after a
  rebase. A work item whose follow-up read finds nothing in several units
  is the evidence to drop it there.
- Early audits with a follow-up read are three runs against two, and cost
  40 to 56% more than two late audits. Where the session waits for the
  follow-up read, the time gained is about half a minute per plan.
- The two clear misses of the follow-up read had their fault outside the
  changed lines. Its task therefore also names what was taken out, and each
  function and test that a changed line speaks of. That larger input was
  not tested.
- Repairs of the follow-up read's own rows are read by the session and by
  no reader.
- A reader needs a command that it may run and a folder of the unit that it
  may write. In Claude Code 2.1.358 the command of a subagent carried the id
  of its session, also the new id after the session was cleared (runs of
  2026-12-27). In Codex 0.178.0 a subagent in the sandbox ran a command of katai
  that reached the server, and it handed its notes to a script that stood in for
  the command and wrote them into the folder of a unit (run on 2026-12-31). The
  work item that builds the command verifies it by a run in each agent.
- The checkout that the readers of a change read is made by the command
  that prepares the checks, and where it lies is decided with that command.
