# 0018. The stages run the checks that a measurement kept, and every finding of a check is closed with a trace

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

What a reader reports is a finding. A pass over a plan is one run
of the attack and the audits on it, and a plan gets a further pass where
its design changes. The initial readers of a work item, or of a pass over a
plan, are the readers of the checks that have to run once: the attack, the
audits and the cold reads per part of a change. A cold read of a message,
such as that of the explanation, is not among them.

Two checks are no reader. The linter is the command `katai lint`. The
readiness of a pull request says whether the pull request may be merged, from
its review, its checks, the linter and its base.

In the first katai the plan stage ran the linter, an attack and two audits
on each plan. The build ran an attack, three audits and two rounds of cold
reads on each change, and the merge refused a pull request whose audit
held an open finding. The checks of a change ran in a fixed order, in which
each reader waited until the findings of the one before were closed. The owner
asked for the opposite: "the checks need to happen as soon as possible and
the repairs need to happen as soon as possible, as parallel as possible",
and "we shouldn't do the planning for the agent, but let it do the planning
itself, and provide the building blocks to do so" (owner, 2026-12-27).

The design of the stages measured what each check found, over the 14 units
of the first katai that kept the saved answers of their readers. A finding
counts as real where it changed what the code does, or a plan's decision,
contract or scope.

A test on four saved plans compared three ways to run the two audits of a
plan (runs of 2026-12-27). Late audits start after the findings of the attack
are closed. Early audits start with the attack. The third way adds one more
reader to the early audits, for the lines that the closing changed. The
test counted the findings of substance: those that change what code or a
test does or what a public type holds, and each false statement that code
would rest on. It is another measure than the real findings above, which
count what changed the code or a plan's decision, contract or scope, and it
leaves out the findings on a name and on the form of a plan.

## Decision

- **Whoever works on the work item closes each finding of a reader's answer
  with one line**: `applied <sha>`, `applied in the plan`, `fixed <sha>`,
  `ticket`, `declined: <reason>` or `question`. One line may close many findings
  that close alike (owner, 2026-12-18). `applied` says that a commit made
  the change that the finding asks for, and `fixed` that a commit repaired the
  defect that the finding shows. `applied in the plan` is the form of both for
  a plan, which has no commit. `ticket` says that the defect is listed for
  the owner as a ticket to create.
- **Only a finding needs a closing line** (owner, 2027-01-01). What a reader
  tried and could not break, and a list that its task asked for, stand in the
  answer below the findings, under the heading `## Notes`. They have no number,
  count as no finding and ask for no line.
- **A reader submits its own answer**, by a command that its task names,
  which writes the answer into the unit's folder. The command takes the
  answer to a task of one work item. Two readers read for a whole unit and
  are the exception: the cold reader of the message that shows the plans,
  and the reader of the names. Each answers in its last message, and the
  session saves the answer. The reader of the names says what it takes each
  name for, and its answer has no findings.
- **A reader whose command is refused gives its findings in its last message.**
  Where the reader may not write, the session submits them. Where its
  session no longer holds the unit, the server refuses the session's own
  command as well ([0022](0022-a-unit-is-held-by-one-session.md)). That
  session stops, and the session that holds the unit runs the check again.
- **Findings are closed from the first answer on, and files may change while
  other readers still read.** That is safe because a reader reads a saved
  text, or a reader worktree at one commit
  ([0041](0041-each-work-item-has-a-worktree-of-its-own.md)). The command that
  prepares the checks makes that worktree, and nobody works in it.
- **A finding closed as `question` counts as open, and holds the review back,
  until it has a second closing line**, in any form but `question`. That
  line is
  `applied <sha>`, `fixed <sha>` or `applied in the plan` once the owner's
  answer is applied, `ticket` where the answer is to make one, and
  `declined: <reason>` where the answer leaves things as they are. An
  answer that was lost on its way would otherwise go unnoticed. For the
  table "Check / When it has to run" below, such a finding counts as closed by its
  first line, so that no check waits for the owner's answer.
- **A finding on whether a piece is needed closes before the other findings on that
  piece**, among the answers that are there. Nobody waits for a reader
  because of it. Where such a finding comes later and the piece goes, its
  closed findings go with it. Their repairs are then wasted, and nothing is
  wrong. In the test on four plans, the closing of the attack took out the
  text of 3 of the 50 findings of the early audits.
- **No finding closes without a trace**, because 11 of the cold reader's 13
  real findings read as minor.
- **"Outside the change" is no reason to decline a finding.** A defect on a line
  that the change does not touch becomes a cleanup or a ticket, or the finding is
  declined for another reason, such as that the owner took the defect out of
  the list ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)).
  The code audit of a plan and of a change also reports such defects in the
  files that it reads for its task.
- **These checks run**, at the steps that the stages document gives
  ([stages.md](../stages.md), "The contract of each stage"):

  | Stage        | Step                                                     | Check                                | On what                                                                                             | Measured value                                                                                                                                                                                                                                                        | Measured cost                                                                                                 |
  | ------------ | -------------------------------------------------------- | ------------------------------------ | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
  | plan         | `verify`                                                 | the linter                           | each plan, until it finds nothing                                                                   | not measurable: it keeps no record of what it found                                                                                                                                                                                                                   | seconds                                                                                                       |
  | plan         | `verify`                                                 | the attack                           | each plan                                                                                           | 9.7 real findings per run (50 runs), 95% applied                                                                                                                                                                                                                      | median 5.4 min per run                                                                                        |
  | plan         | `verify`                                                 | the code audit                       | each plan                                                                                           | 3.9 per run (48 runs)                                                                                                                                                                                                                                                 | median 2.1 min, beside the attack                                                                             |
  | plan         | `verify`                                                 | the tests audit                      | each plan                                                                                           | 4.1 per run (44 runs)                                                                                                                                                                                                                                                 | median 2.1 min, beside the attack                                                                             |
  | plan         | `verify`                                                 | the follow-up read                   | the lines of each plan that changed since the earliest text that an initial reader of the pass read | with it, early audits gave 23 of the 29 findings of substance that late audits had given on four plans, against 17 without it and 20 for a second run of the late audits                                                                                              | 1.1 to 2.5 min per plan. With the early audits it costs 40 to 56% more than two late audits                   |
  | plan         | `names`                                                  | one read of the names                | the new names of all plans, each with its kind, once in a unit                                      | the reader took the name for something else, or could not tell what it names, for 11 or 12 of 28 names that the owner had rejected and for 1 or 2 of 14 accepted ones, in three runs of a reader that also saw a line of code that uses the name, where there was one | one run of a reader per unit, which opens no file. Its time was not measured                                  |
  | plan         | `review`                                                 | one cold read of the review message  | the message that the owner reads, before it is shown                                                | in a test on three review messages that the owner could not follow, it stopped at 7 of the 11 passages that they had remarked on                                                                                                                                      | 78 seconds for three messages, and 61 findings to close                                                       |
  | build        | `implement`                                              | the attack                           | the change                                                                                          | 1.9 per run (21 runs)                                                                                                                                                                                                                                                 | median 4.5 min                                                                                                |
  | build        | `implement`                                              | the code audit                       | the change                                                                                          | 2.4 per run (16 runs)                                                                                                                                                                                                                                                 | median 2.1 min                                                                                                |
  | build        | `implement`                                              | the tests audit                      | the change                                                                                          | 1.2 per run (15 runs)                                                                                                                                                                                                                                                 | median 2.1 min                                                                                                |
  | build        | `implement`, `revise`                                    | the linter                           | the change, until it finds nothing, and again after each revise                                     | not measurable                                                                                                                                                                                                                                                        | seconds                                                                                                       |
  | build        | `implement`                                              | one cold read per part of the change | each part, side by side                                                                             | 13 real findings and 66 corrected false statements in 127 runs                                                                                                                                                                                                        | 29 reader minutes over 21 work items                                                                          |
  | build        | `implement`                                              | the follow-up read                   | the commits that are new since the reading it starts from                                           | one run by hand, on a repair with two planted faults: it found both and reported nothing else                                                                                                                                                                         | 46 seconds                                                                                                    |
  | build, merge | build `implement`, merge `queue` and `fix-failed-checks` | the follow-up read after a rebase    | every commit of a work item that was rebased onto a changed one                                     | one run by hand, on a work item that a change below it had broken: 3 findings, of which 2 were real                                                                                                                                                                   | 41 seconds                                                                                                    |
  | build        | `implement`                                              | the reconcile                        | the change against its plan                                                                         | It lands each reason that the plan promised. In one unit it found two answers of the owner that disagreed.                                                                                                                                                            | Part of the first katai's audit of comments and documents, which took 4.0 minutes. It was not measured apart. |
  | build        | `implement`                                              | one cold read of the explanation     | the part "How it works" of the review, before it is shown                                           | 11 statements that the code contradicts and 65 that no snippet bears out, in 18 runs                                                                                                                                                                                  | median 2.7 min per pull request, with its repairs                                                             |
  | merge        | `fix-failed-checks`                                      | the linter                           | the small repair of a failed check, before its push                                                 | not measurable                                                                                                                                                                                                                                                        | seconds                                                                                                       |
  | merge        | `queue`, `merge-pull-request`                            | the readiness of a pull request      | each open pull request: the review, the checks, the linter, the base                                | not measured                                                                                                                                                                                                                                                          | seconds                                                                                                       |

- **The record gives the checks no order beyond what the table "Check / When it
  has to run" makes a check wait for** (owner, 2026-12-27). All initial readers
  of a change may run at once: the attack, the code audit, the tests audit and
  the cold reads per part. All readers of a plan may run at once, and so may the readers of several plans. The linter runs until it
  finds nothing and has no fixed place between the readers. The session
  plans the order itself.
- **The follow-up read is the reason why the audits may start before the
  findings of the attack are closed.** On the four plans the late audits had
  given 29 findings of substance. Early audits gave 17 of these, early
  audits with the follow-up read gave 23, and a second run of the late
  audits gave 20. So early audits with the follow-up read miss 6 of the 29,
  and a second run of the same late audits misses 9. The late audits and
  their second run together gave 11 findings on what the closing of the
  attack brought in, and each of the two runs gave 8 of them. The follow-up
  read gave 6 of the 11, and the early audits gave none. This was measured
  on plans only, and not yet on a change.
- **This table says when a check has to run.** The program reports it as a
  fact, and the session may ask for any other check by name.

  | Check                                                              | When it has to run                                                                                                                                                                                                                                                                                                                                                                              |
  | ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | the attack, the two audits and the cold reads of a change          | once per work item, and once more for a repair after a withdrawn approval                                                                                                                                                                                                                                                                                                                       |
  | the reconcile                                                      | once the findings of those are closed, and again when the text of the plan is no longer the one that it read                                                                                                                                                                                                                                                                                    |
  | the cold read of the explanation                                   | once, when the text of the review is written                                                                                                                                                                                                                                                                                                                                                    |
  | the follow-up read, for commits that not every initial reader read | once the findings of the initial readers are closed, where the work item has a commit that is new since the reading it starts from. After the repair of what a follow-up read found, no further one has to run, because the checks would otherwise never end. katai knows such a commit by the closing line that names it                                                                       |
  | the follow-up read, for a work item that was rebased               | after each rebase onto a changed work item, or where since the last reading a work item was merged into the unit's base that was not below this one. A work item that was cut from the unit's base gets one when it is first rebased onto the work item below it. The read covers all commits of the work item, also those that only got a new hash. A work item that nobody has read gets none |
  | the attack and the two audits of a plan                            | once per plan, and once more for a plan that the step `draft` of the plan stage wrote again. After a review that changed the design the session asks for them again by name                                                                                                                                                                                                                     |
  | the follow-up read of a plan                                       | once after each of these passes, when their findings are closed and the plan is not the earliest text that one of them read                                                                                                                                                                                                                                                                     |

- **The program learns what was asked and what was answered from the task and
  answer files in the unit's folder `checks/`.** A task names its check and
  the time at which it was prepared, and the closing lines stand in the answer.
  Nothing of this is stored a second time, because a second store could
  disagree with the files.
- **A follow-up read of a change covers what is new since one earlier
  reading.** katai takes the newest task of each initial check, and of these the
  earliest. The earlier reading is that one or the last follow-up read that was
  answered, whichever is later. What every initial reader has read again needs
  no follow-up read, and one initial reader that read again says nothing for the
  others. A follow-up read of a plan starts from the earliest of the
  newest tasks of the initial checks alone, because one follow-up read ends the
  pass.
- **A commit is new where the earlier reading had none with the same changed
  lines**, and where no closing line of a follow-up read names one with the
  same changed lines. The changed lines are the text of the commit's diff
  without the lines around a change and without line numbers. They stay the
  same in a rebase, and the hash does not. Each commit is the partner of one
  other at most. So where the same edit was made once more at another place,
  that commit is new.
- **The task of a check of a change records what the work item lay on**: the
  commit at which it was cut, the branch below it, and each other started work
  item that does not lie above it. For such a work item the task holds the
  range of its commits that the branch had, or says that it was merged into
  the unit's base or that it was not in the branch. When the reader gets its
  task, git still knows all of this. Later the reflog, which is git's record of
  where a branch pointed before, can be gone.
- **To find the commit at which a work item was cut, katai looks at the other
  branches.** They are the unit's base and the branch of each work item that does
  not lie above this one. The commit is the latest one in the history of the work
  item that one of them has now or had before. For the unit's base, for the work
  items that the lines `Base:` put below and for those that were merged, katai
  also asks the reflog, so it finds the commit after such a branch was rewritten.
  Any other branch counts only with the commits that it has at the time. One that
  lay above and was moved has commits of this work item in its reflog, and the
  diff would then lack them. Where git has no such record, katai takes the merge
  base, and the input of the reader and the output of the command call it a
  guess. A guess can show too much. One case shows too little, and katai does
  not call it a guess. Where the order changed, and a work item that lay below
  is above now, was not rebased yet and has got a new commit, its diff shows
  that commit alone.
- **A work item below counts as changed where its old or its new commits hold
  one that has no partner with the same changed lines on the other side.**
  Where a branch or a commit that the task names is gone, the read has to run,
  and its input names the work item that could not be compared. One read too
  many does less harm than one that is missing.
- **A plan that `draft` wrote again counts as a new plan in the table**,
  because its design changed as a whole.
- **A work item is rebased when its commits are put onto another commit.**
  Three rebases put it onto a changed work item: a restack, a change of the
  merge order, and the first rebase of a work item that was cut from the
  unit's base onto the one below. A rebase because only the unit's base
  changed makes no check have to run, and CI tests it. A work item that was only
  rebased for that reason counts as not changed, so the work items that are
  put back on top of it get no check either.
- **No check of a plan has to run for a change that it gets after the findings
  of a pass were closed, such as an answer of the owner or a name that `names`
  chose.** Where code exists, the reconcile has to run again, because it holds
  the code against the plan.
- **A change of a plan's line `Base:` is no change of the plan**, because
  it does not say what is built.
- **The linter, the cold read of the message that shows the plans, the
  read of the names and the state of CI are not in the table.** The linter
  runs until it finds nothing, the two reads belong to the message and to
  the step `names`, and CI is no reader.
- **After the review of a pull request was shown, a check has to run only after
  a rebase onto a changed work item**, also where the text of the plan
  changed since. The stages document has only the linter run again after
  such a review ([stages.md](../stages.md), "build"). After a withdrawn approval
  the pull request counts as not shown, so the checks of the table have to run for
  the repair. A plan review that changes
  the design is no such review. The session asks for the attack and the
  audits of that plan again, and their follow-up read has to run after them.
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
- **Every finding is closed before the review.** A finding of the reconcile that
  only the owner can settle is one of the questions of the build's `implement`.
  After a rebase in the build that follows a review, the follow-up read can have to
  run again, and its findings are closed before the build ends. So no work item
  reaches the merge with an open finding. That read can have to run in the merge too,
  before the rebased work items are merged: where a repair puts the branches above
  it back on top, and where a work item goes ahead of another
  ([0040](0040-the-work-items-of-a-unit-form-one-stack.md)).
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

- **The second cold read of the build.** 16 runs and 138 findings, nothing
  real. It corrected 15 false statements, 8 of them written by the closing
  of the first round. The follow-up read of the Decision is another check.
  The second cold read read for clarity. The follow-up read looks for
  faults in the repairs, and that includes a comment that is false.
- **The audit of the wording of comments and documents.** 21 runs and 402
  findings. Of 40 sampled findings, 22 changed only the form and 10 added text. It
  is the slowest reader of the build, at 91 reader minutes over 21 work
  items. In 15 cases it wanted to cut a comment that a cold read had asked
  for.
- **The gate of the merge on the audit's file.** It moves into the build
  with the reconcile, where the findings are closed before the review.

Dropping the second cold read and the audit of the wording, the two that
ran as readers, takes 5.3 to 8.7 minutes off the median build pass of 21.5
minutes per work item, less the time of the reconcile that stays and of
the follow-up read, which took less than a minute in each of two runs on a
small change.

Six options were tried and failed:

| Option                                                            | Why it failed                                                                                                                                      |
| ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| no cold read in the build                                         | It loses 9 real findings that no other check had and leaves 73 false statements in comments, 24 about behaviour. The owner would have caught none. |
| the attack on each comment as a claim, in place of the cold reads | The attack takes each comment as a claim since 2026-12-01. It found 58 false sentences of its own and none of the 81 that the cold reads found.    |
| one cold read of the whole change                                 | No unit ever ran it. The real findings came from changes of 1,391 lines and more, and the only evidence holds to about 300 lines.                  |
| the plan's decisions put to the owner before the checks           | It avoids about 3 of 11 second passes, 24 minutes, and adds a stop in every unit with a median of 15 proposals per plan.                           |
| after a redirect, only the checks whose input changed             | Every part of a plan changed in every redirect that kept its versions. It saves about one minute.                                                  |
| the reader marks each finding as a defect or as wording           | About 1% of the findings that read as minor were real, and those held 11 of the cold reader's 13 real findings.                                    |

The 73 false statements of the first row are the 81 that the cold reads
corrected, without the 8 that the closing of the first round wrote.

Eight alternatives were rejected after the design of the stages:

- **A closing form `held`**, for a claim that the attack tried and could not
  break, so that every entry of an answer has a closing line. Rejected by the
  owner (owner, 2027-01-01). With findings alone to close, the count of the
  open ones says how much work is left.
- **A fixed order of the build checks**, which this record held: the attack
  on the change once, before every other check, then the two audits, the
  linter, the cold reads per part and their closing, the reconcile and the
  linter again. Rejected by the owner (owner, 2026-12-27), with the two
  sentences of the Context. What the owner gives up: each reader read the
  repairs of the one before, which only the follow-up read does now. There were
  11 findings on what the closing of the attack brought in. Late audits found 8
  of them, and the follow-up read found 6.
- **The session saves the answer of each reader**, which this record held.
  Rejected by the session that wrote this entry: such an answer waits until
  the session has time for it, and is lost where the session ends first. It
  stays the way of a reader that may not write, and of the two readers of a
  whole unit.
- **Every finding closed before the push**, which this record held, with the
  sentence that the merge reads no saved answer. Rejected by the session
  that wrote this entry, because after a rebase the follow-up read has to run
  after the push, in the build and in the merge. Findings are therefore closed there too.
- **Early audits of a plan with no follow-up read.** Rejected by the
  session that wrote this entry, on the measurement of 2026-12-27: 17 of 29
  findings of substance, and none of the 11 on what the closing of the
  attack brought in.
- **An event for each task that names its check**, from which the program
  would learn what was asked. Rejected by the session that wrote this entry,
  because a session can delete or repeat a task, and the event would not know.
- **A search for what the work item lay on before its rebase when the
  follow-up read is prepared**, in place of the lines in the earlier task that
  record it. Rejected by the session that wrote this entry, because the
  search needs the reflog of a branch that may have been rewritten or removed since.
- **A comparison of the work items below by the hash of their head, by git's
  own `--cherry-pick` or by `git patch-id`**, in place of the changed lines of their commits.
  The comparison says whether a rebase needs a follow-up read. Rejected by the
  session that wrote this entry. The hash changes with every rebase, so a read
  would have to run after each rebase onto a newer base. `--cherry-pick` also
  compares the lines around a change, so other work on the base within three
  lines of it would count. `git patch-id` gives one id to a commit that adds the
  same bytes as `a.png` and `b.png` and to one that adds them as `a.png` and
  `c.png` (runs on 2027-01-01 with git 2.98.0).

## Consequences

- The closing line of a finding could be an event of the unit, so that the web
  shows what each check gave. No saving was shown, and it needs a command
  that closes many findings at once. It belongs to the design of the web view.
- A reader on another agent's model, where two agents are installed, would
  need a measurement of its own. In one unit an outside audit by Codex
  found six defects after the plan checks had passed, which is one case.
- The linter keeps no record of what it found, so its place rests on its
  low cost. A count per run would settle it.
- The readiness of a pull request and the reconcile were not measured
  apart.
- Whoever deletes a task file makes its check have to run again.
- A follow-up read that nobody needs has to run in these cases, because katai
  cannot tell them from a real change:
  - A work item below was rebased onto newer work on the base and then merged
    by a fast-forward or a merge commit. git then no longer says where its
    commits started. Each work item above it gets such a read.
  - Commits of a work item below were folded together, and the result is the
    same.
  - A work item was merged outside katai, and its status was written only
    later.
  - A commit took out one of several equal lines that follow each other. After
    a rebase git can name another of them as the one that was removed.
  - All findings of a pass over a plan were declined, and the plan changed
    later for another reason. No file says when a finding was closed.
- katai sees that a work item was merged, and not whether the branch of another
  one has its code, because a squash does not show in git. Where the merged one
  was built beside the other one and not below it, the follow-up read is wrong in
  two cases. The owner keeps both (owner, 2027-01-01: "Do nothing"), because they
  need work items side by side, and a session can ask for the read by its name:
  - It was merged before the other one was first read, and the other one is
    rebased later. No read has to run, although the code below is new.
  - The other one was rebased onto other work, and this one was merged after
    that. One read has to run for nothing, and after the later rebase that brings
    the code none has to run.
- A repair of what a follow-up read found counts as a new commit once git has
  removed the commit that the closing line names.
- Between the moment at which the review of a pull request is shown and its
  approval, the program reports what has to run as before the review. It
  learns of the showing only once the build writes an event for it.
- A saved text of a plan has no commit
  ([0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)),
  and the event of the command that prepares the checks always names one. For
  the checks of a plan it names the commit of the unit's base branch at which
  the readers read the code. So the event does not say which text of the plan
  was read. The saved text beside the task does.
- The follow-up read has run twice on a change, both times by hand in a small
  scratch repository with Claude Code 2.1.358 (2027-01-01). In the first run
  the lower of two work items began to return percent, and the upper one still
  multiplied by 100. `git range-diff` showed the commits of the upper one as
  equal. The reader found that factor and a limit that was still a share. Its
  third finding was a question about a function that stood there before the
  rebase. In the second run a repair followed the first reader. Its docstring
  was false, and it took out a constant that an unchanged file still imported.
  The reader found both, although the permissions of its session kept it from
  the rule files of the standards. These faults were planted, so the runs show that the
  input reaches the reader, and not how often a real repair is wrong. Where the
  follow-up read of a change finds nothing in several units, that is the
  evidence to drop it there.
- Early audits with a follow-up read are three runs against two, and cost
  40 to 56% more than two late audits. Where the session waits for the
  follow-up read, the time gained is about half a minute per plan.
- The two clear misses of the follow-up read had their fault outside the
  changed lines. Its task therefore also names what was taken out, and each
  function and test that a changed line speaks of. Only the two
  runs by hand above used that larger input, and no run compared it with the
  smaller one.
- Repairs of the follow-up read's own findings are read by the session and by
  no reader.
- A reader needs a command that it may run and a folder of the unit that it
  may write. In Claude Code 2.1.358 the command of a subagent carried the id
  of its session, also the new id after the session was cleared (runs of
  2026-12-27). On 2027-01-01 a subagent in Claude Code 2.1.358 and one in Codex
  0.178.0 each handed in a finding with a backtick, a dollar sign and quotes by
  `katai check submit-answer`. The file held the finding as it was written, and
  the event named the session that held the unit. In Claude Code the rule
  `Bash(katai:*)` let the command run without a question. The sandbox
  `workspace-write` of Codex had to allow two things: writes in katai's data
  folder, by `writable_roots`, and the network, by `network_access`. With only
  one of the two the command failed with its one line, and the answer was not
  saved (the same day, by `codex sandbox`). `katai install` offers both settings
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
