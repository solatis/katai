# 0026. A run is found by its unit, and its status is in the events

Date: 2026-12-08

## Context

In the first katai the stage of a unit was read from `Status:` lines at the
top of its files, which the owner chose over reading it from which files
exist (owner, 2026-12-07: "Status lines"). A session wrote most status lines
by hand, and a script wrote the others. Each stage kept a run file per
worktree, which a second session of the same stage overwrote. Every stage
had its own copy of the code that reads a plan's header.

The new katai keeps what happened as events in the log of its unit, and
builds where everything stands from them
([0005](0005-the-state-is-one-event-log-per-unit.md)).

## Decision

### The status of a work item

- **The status of a work item is in the event of the step that earns it, and
  no line of its plan holds it.** A work item is the piece of a unit that
  gets one plan, one branch and one pull request, and its ticket is its
  entry in the tracker (owner, 2026-12-17). A work item is `draft`,
  `approved`, `reviewed` or `merged`, a brief `seeded` or `planned`, and the
  lessons `waiting` or `recorded`, each at the step that the stages document
  names ([stages.md](../stages.md)). A work item has no status before the
  plan stage reaches the step that writes its plan.
- **The program writes the status in the event of the step that earns it.**
  Once the stages ask on the web
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
  it writes `approved` and `reviewed` only where, for the unit's run of that
  stage, the latest message of the review that the step asked for holds the
  owner's approval, or the session reports that the owner left the review out
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- **`withdraw-approval` writes `approved` without an approval of the owner**, for
  a repair that is a complicated one. The merge has this step for a failed check,
  a fault that a follow-up read found or a change that a reviewer asked for, and
  the build for a reviewed work item after a rebase or with a red head. It takes
  the approval of the pull request's review back, and the approval of the plan
  still stands. The withdrawal is a step of its own, because the program writes a
  status when a step is called. At the call of the merge's `fix-failed-checks`, or
  of the build's `implement`, nobody knows yet whether the repair is a small one,
  whose pull request keeps its approval
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- **The build's `report` writes `reviewed` without an approval for a pull
  request that was merged outside the stages.** Such a work item counts as
  reviewed, and the unit would else wait for the build without end.
- **A wrong status is set by a command, when the owner says so**, with
  `katai work-unit set-status` for the brief or the lessons and with
  `katai work-item set-status` for a work item. The owner runs it in a
  terminal, or tells a session in words to run it. The session that wrote this
  rule chose that a session may do it. It took that from the owner's words on
  leaving out a review, that the workflow "should not be too strict and follow
  a user's instructions on these kind of things"
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  A session never runs one by its own judgement,
  and the command says so in its help. Each is an event, which names the
  session where one ran it. A session may correct a status in a unit that
  another session holds, and the correction moves no holder, because the owner
  runs the command in a terminal too, where no session is.
- **What a correction does to the unit depends on where the unit stands:**
  - A correction that completes the work of a unit in flight finishes the unit
    and ends its unfinished runs (owner, 2026-12-29, who picked "Finish the
    unit"). It does so also while the merge has not reported yet.
  - A correction in a finished unit is refused, and the refusal names the
    option `--reopen` (owner, 2026-12-29, who picked "Refuse the correction"
    and added "Give a hint on how to reopen the unit."). With `--reopen` the
    same command corrects the status and puts the unit back in flight (owner,
    2026-12-29, who picked "An option on the correction"). Any other status in
    a finished unit leaves open work, so a reopened unit always has something
    to do.
  - A correction in an archived unit changes the status and leaves the unit
    archived, also where its work is then done. The owner gave the unit up. A
    post, a `start` or the button on the web takes it back, and a correction does
    not.
- **A command that names the status that already holds corrects nothing.** It
  writes no correction, finishes nothing and reopens nothing, and it is not
  refused in a finished unit. So a command whose answer was lost can be run
  again as it was. Between the steps `complete` and `report` of the merge the
  work is done and the unit in flight, and such a command does not end the run
  of the merge.
- **`--reopen` is not refused where there is nothing to reopen**, as in a unit
  in flight, for the same reason.
- **The corrected status and what it does to the unit are one event**
  ([0005](0005-the-state-is-one-event-log-per-unit.md)). No crash can then
  leave a finished unit with open work, or a unit in flight whose correction
  completed its work. The ends of the runs are events of their own.
- **A correction leaves no unfinished run in a finished unit.** Where a crash
  cut off the end of a run after an earlier finish, the command ends that run
  before it reopens the unit, because the reopened unit would otherwise stand
  at the step of the old run. The command that names the status that already
  holds ends such a run too.
- **A unit whose brief has no status takes no correction.** No stage gave it a
  status that could be wrong. A mistyped number could otherwise give the unit
  of `setup` typed alone a brief, and nothing would archive that unit any more.
- **The event of a step also carries what the step changed about the unit.**
  It carries the whole list of the unit's work items, in the landing order of
  that moment, where it changed anything about them, and no list where it changed
  nothing (owner, 2026-12-22). The lines `Base:` of the plans hold the present
  order ([0040](0040-the-work-items-of-a-unit-form-one-stack.md)). An empty list
  says that the unit has no work item.
- **A work item that the latest list leaves out is no longer part of the
  unit** (owner, 2026-12-22).
- **A list names each slug once**, because the read model finds a work item by
  its slug. A line whose list names a slug twice cannot be read.
- **A ticket is text**, because a tracker other than GitHub has other keys,
  such as `ABC-12`.
- **The status of the brief and the status of the lessons are fields beside
  the list.** The event has each field only where the step earned that
  status.
- **The log holds no time of a status beside the time of its event.** The
  read model keeps each status that a work item, the brief and the lessons went
  through, with the time of the event that changed it to that status,
  because katai writes the header of the lessons, with lines such as
  `Seeded:` and `Plans approved:`, from the read model. A list that leaves a
  work item out, or names it without a status, clears its earlier statuses.

### A run

- **A run is found by its unit and its stage.** A call names both, the unit
  with `--work-unit`, and reaches the unit's run of that stage. A unit is
  named by its number, which it has from its first command. The session names it, and
  katai picks none
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
- **Every printed command of a stage's step names the unit by its number**,
  `--work-unit 41`, so a session that worked on two seeds reaches each, and so
  does a session that follows another after a clear.
- **The seed's `start` without `--work-unit` is what `katai-start` runs.** It
  starts a run and makes the unit at once, with a number and no title, and
  the session titles it at the step where the work is understood
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- **A run ends when another stage starts for its unit**, and not when its last
  step is printed (owner, 2026-12-26, who picked "When the unit moves on").
  The owner's reason is that this "allows for any interactions with katai in
  between the last step of a stage and the first step of the next stage to map
  to a stage", and that it "ensures a stage is always open".
- **The last step of finished work also finishes the unit and ends its
  runs**, because no stage starts there any more. The owner's words are "The
  final step of the final stage I think should be an exception, and would
  trigger a formal close of the entire work unit", and they picked "The merge
  writes an event of its own" (owner, 2026-12-26). The program writes it where
  a call prints a step that offers no command, the unit has a brief and it
  waits for no stage. This holds for every stage, and the program names none
  for it. The finish is written before the end of the runs. A crash between the
  two leaves the run unfinished. The last call run again then finds the run and ends
  it, unless that call was a `start`, which a finished unit refuses. A correction
  of a status that completes the work finishes the unit too, as the part on the
  status says.
- **The start of `setup` ends no run**, because the stage that led to it goes
  on after it. A unit then has two unfinished runs. For the same reason, a step
  of `setup` that offers only the command back to that stage finishes no unit.
- **A `start` that leads to `setup` always starts a new run of `setup`.** The
  `start` of another stage ends an unfinished run of `setup` in its unit, as it
  ends that of any other stage. The new run holds the options of the latest
  `start`, so `setup` leads back to that one and not to an earlier one.
- **A seed whose run ends without a brief keeps its unit and its number**,
  and the program archives the unit when the run ends (owner, 2026-12-20).
  The unit then stands only among the archived units, until the owner takes
  it back.
- **`setup` typed alone makes a unit in the same way, and the program
  archives it when its run ends** (owner, 2026-12-20). `setup` typed alone
  means that the owner typed the skill of `setup` and no other stage led to
  it. That unit holds no work item. A post of the stage `setup` and a view
  name it by its number with `--work-unit`, and a `start` that names it is refused, as below.
- **A seed run without a brief, and a run of `setup` typed alone, end when
  their session starts or picks up another run**, and the program archives
  their unit (owner, 2026-12-20). An example is a session of Claude Code that
  was cleared and then begins other work. No
  other stage can start for such a unit, so nothing else ends them. Neither
  run ends when the session posts into another unit or when the owner gives
  the session another unit.
- **The program knows such a unit by what it holds, and not by the name of
  the stage.** It is in flight, holds a run and has no brief. A unit that
  holds no run, such as that of a post outside a stage, is not archived when
  its session leaves it, and its replies wait.
- **A seed whose run ended without a brief is no work in flight and no
  unfinished seed.** An unfinished seed is a seed run without a brief that
  has not ended.
- **A session takes up an unfinished seed only by
  `katai step seed start --work-unit 41`**, and no `start` names it to a session
  (owner, 2026-12-22). That command binds the unit to the session that calls
  and prints the replies that wait in it
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
- **A `start` of a stage that names the unit of `setup` typed alone is
  refused**, also one of `setup`. Where such a `setup` broke off, the owner
  types it again, and it gets a new unit.
- **A `start` of a stage that names a finished unit is refused.** Nothing is
  left to do in it, and new work gets a unit of its own. A unit is finished
  once its log says so, and not where its statuses alone do
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)). So a
  merge that stopped before its last step is still picked up. The refusal does
  not name `--reopen`. A session reads it without the owner's word, and could
  then reopen units by its own judgement.
- **A seed's `start` that names an archived seed unit without a brief starts
  a new seed run there** and takes the unit back from the archived units.
- **A `setup` that the `start` of another stage led to runs in that stage's
  unit.**
- **The codebase analysis makes no unit and keeps no state** (owner,
  2026-12-20).
- **A later stage's `start` without `--work-unit` is an error of the call**
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
  and katai looks for no unit that waits for that stage (owner, 2026-12-22).
- **A `start` that names a unit whose run of the stage is not finished picks
  that run up** and writes no event that starts a run
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- **A number reaches its unit for good.** Where the stage cannot run for the
  unit, `start` answers with a refusal, a template that gives the reason and
  names the stage that the unit waits for, as record 0010 says.
- **The last call of a run, sent again, prints the same step again**, with
  the frame where it stood there before, and writes no event of a step. So a
  command whose answer was lost can be run again. The states that the first call
  changed are not named again, because a call reports only what it changed itself
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)). A `start` run again picks the run up
  instead where it names the unit, and writes the event of its step each time.
  Record
  [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)
  says which other calls of the step that the run is at count as a repeat, and
  which are refused. A step that asked for a missing setting
  ([0019](0019-a-setting-has-a-scope.md)) is the exception. Where the setting
  was recorded meanwhile, the call prints the step's own text for the first time
  and writes the event of the step, as record 0010 says. The event of a
  step says that its text was given, and not that a session read it.
- **A repeat writes the finish of the unit and the end of its runs where a
  crash cut them off.** In a finished unit a call that repeats the last step of
  the called stage's last run still gets that step, because its answer can be
  lost too. Every other call is refused there. A repeat of `handover` is
  refused too, because a finished unit waits for no stage, so its text has no
  next stage to name. For the same reason it is refused in an archived unit whose
  work a correction completed.
- **A call of a step is refused where the unit has no unfinished run of the
  stage**, or where a crash left that run before its first step. The refusal
  names the `start` of the stage. The call is not taken as a `start`, because a
  step moves no unit and a `start` does
  ([0022](0022-a-unit-is-held-by-one-session.md)).
- **Where the recorded step of a run cannot be read back**, as after an update
  that renamed a value or made an option of the step required, a call of a step
  is an error that names the `start` of the stage. That `start` drops the
  recorded values, so it repairs the run. In the unit of `setup` typed alone it
  is refused, as above.

### The headers

- **The lessons keep their header for an analysis across units.** The
  program writes the lines `Unit:`, `Repository:`, `Work items:`, `Seeded:`,
  `Plans approved:`, `Reviewed:` and `Recorded:` from its read model when
  `lessons.md` is written, and the line `Messages:` with the file of each
  message of the unit, where the first katai's lessons named the
  conversations of a review channel. The program writes the file with its
  header when the lessons start to wait, and writes the header again when
  they are recorded. The session writes the body below the header, at the
  retrospective's step `record`.
- **A plan's header stays in the plan.** Its lines are what the plan stage
  decided, and the session writes them. One reader in the program checks
  them.
- **A plan's header has the lines `Branch:`, `Base:`, `Needs:` and `PR title:`,
  and every plan needs each.** The header holds only what belongs to one work
  item. `Needs:` holds the work items whose code this one uses, or `none`. The
  program does not know this line yet, and record
  [0040](0040-the-work-items-of-a-unit-form-one-stack.md) says when it does. The base is the one
  setting among the lines
  ([0019](0019-a-setting-has-a-scope.md)). The ticket of a work item is in
  the unit's events and not in the header.
- **A plan's header ends at the first heading**, a line that starts with
  `#`, and a blank line in it means nothing.
- **A plan's header is refused where one of its lines is wrong.** A line is
  wrong where it has no key or an unknown one, where an earlier line has the
  same key, and where its value is empty or no value of its key. The reader
  reports every error with its line, so that a session can mend them in one
  pass.

## Rejected alternatives

- **A seed's `start` that searches the worktree for an unfinished seed and
  names it to the session.** Rejected by the owner (2026-12-22). What they
  give up: a cleared session no longer learns of the seed that it left,
  unless the owner tells it in words.
- **A run that ends when its last step is printed.** Rejected by the owner
  (2026-12-26): what a session does after that step would belong to no stage.
- **A command by which a session reports that its run ended.** Rejected by the
  session that wrote the record, because a session can forget it.
- **"Issue" for the piece of a unit that gets one plan and one pull request,
  and "item" for its entry in the tracker.** Rejected by the owner on
  2026-12-17: "i don't think that's particularly the right term, because
  other systems may call it ticket".
- **"Pull request", "change" and "changeset" for the piece.** Rejected by
  the owner on 2026-12-17: a change would be smaller than a changeset, and a
  changeset "conflicts with commit". The owner gave no reason against "pull
  request".
- **"Topic", "increment" and "slice".** Rejected by the owner on 2026-12-17
  as not the right words, with no further reason.
- **"Work package", "task" and "plan".** Rejected by the owner on
  2026-12-17: the first "feels weird", a task "is too ambiguous", and a plan
  "is only a certain phase".
- **An event of its own for a work item that joins the unit**, which record
  0005 held. Rejected by the owner (2026-12-22), who picked "The whole list,
  inside the step's event". A crash between the event of the step and the
  event of the work item leaves the first without the second.
- **A list of only what changed about the work items.** Rejected by the
  owner with the same pick. Dropping a work item and changing the order
  would each need a field.
- **A time beside each status in the list.** Rejected by the session,
  because the log already has the time of each event, and the two could
  differ.
- **A status that only the owner can set, in a terminal.** The commands would
  refuse to run in a session. Rejected by the session that wrote this rule: the
  owner works through a session, often from another device, and the unit would
  wait until they reach a terminal.
- **A command that only reopens a finished unit.** Rejected by the owner, who
  picked the option on the correction (2026-12-29). After such a command a unit
  could stay in flight with nothing to do.
- **A unit that stays in flight after a correction completed its work.**
  Rejected by the owner, who picked "Finish the unit" (2026-12-29). The
  owner has no way yet to archive a unit, and a `start` archives only one
  without a brief, so such a unit would stay among the units in flight.
- **A refusal of `--reopen` where the unit is not finished.** Rejected by the
  session: the repeat of a command that worked would fail.
- **A second event for the finish or the reopening of a correction.** Rejected
  by the session: a crash between the two events would leave a state that only
  the same command repairs, and the program could not tell that repeat from a
  command that corrects nothing.
- **A repeat that names again what the first call changed**, from a list that
  the event of the step keeps. Rejected by the session that planned the report of
  the changes: the log would hold each change twice.
- **A failed call that names what it had changed by then.** Rejected by the same
  session: the answer with an error would need a second form, for a case that
  only a failed write or a defect brings about.
- **A command that takes a status away**, such as a word `none`. Rejected by
  the session: no case is known that needs it, and a unit whose brief lost its
  status would be archived when its session starts another run.
- **The other lines of the first katai's header, such as the merge style and
  the reviewer.** Rejected by the session: they are settings of the
  repository, and a copy in each plan goes stale when the setting changes.
- **A line `Ticket:` in a plan's header.** Rejected by the session: the
  unit's events have the ticket, and where the two differ, nothing says
  which one holds.
- **An end of a plan's header at the first blank line.** Rejected by the
  session: a line `Base: old` below a blank one would have no effect, and
  nothing would say so.
- **A block of YAML between `---` lines as a plan's header.** Rejected by the
  session: it is a second form for three lines of text.
- **Passing over an unknown key of a plan's header**, as the first katai did.
  Rejected by the session: a line such as `Reviewer:` would have no effect,
  and nothing would say so.

## Consequences

- The record of the first katai on status lines ends, and so does the
  sentence of each frame that tells a session to edit a status. The owner
  decided status lines one day before this record, against reading the stage
  from which files exist, and approved the exact header lines of the
  lessons. This record moves the states out of the files and renames one of
  those lines, `Review channel:`, to `Messages:`. Asked, the owner picked the
  program as the home of the state (owner, 2026-12-08).
- Between two stages, a unit shows the last step of the earlier one, because
  its run has not ended.
- A `start` that itself finished the unit is refused when it is run again. Its
  text can then be had only by a call of the step with the options of the
  `start`, which the refusal does not say. Where a crash came between the
  finish and the end of the run, the refused `start` leaves that run
  unfinished. No stage has a first step that is also its last one.
- A `start` that names no unit makes a new unit each time, also where it is
  run again because its answer was lost. Where the first one took its unit
  and started its run, the second one ends that run and the program archives
  the unit. Where a crash came before the run started, the first unit stays in
  flight with no run.
- Two seeds in one worktree each have a unit and a run of their own, where
  the first katai's second seed overwrote the first one's run file.
- A Codex session that was cleared in the middle of a seed has a new id that
  the program cannot tie to the old one. Its `start` without `--work-unit` makes
  a new seed unit, and katai names no unfinished seed to it (owner,
  2026-12-22). The session takes the old seed up only by
  `katai step seed start --work-unit 41`, with a number that it was given or that
  it found in `katai work-unit list` from the owner's words. Taking it up ends
  the new seed run, and the program archives that run's unit. Without the
  number the old seed stays, with its replies waiting, until a session takes
  it up or the owner archives it. A `setup` typed alone that such a session
  left stays until the owner archives its unit.
- katai cannot tell whether the owner asked for a status that a session sets.
  A session that takes a remark for such an order writes a wrong status, and
  the event shows which session did it.
- A mistyped correction can finish a unit. The same command with the right
  status and `--reopen` takes that back, and the runs that ended stay ended.
- A reopened unit has no unfinished run, so work in it goes on with the `start`
  of a stage.
- No command takes a status away. So where a correction by mistake gives a first
  status to a work item or to the lessons, they can only get another one. A brief
  without a status takes no correction, so this cannot happen to it.
- An earlier session can leave a subagent behind that still works on the unit.
  Such a subagent can correct a status too, because the command does not check
  which session holds the unit.
- A run no longer belongs to a worktree's path alone. Two sessions that call
  steps of one unit write one run, and each event names the session that
  called. The program cannot tell a late command of an earlier visit of a
  step from a command of the visit that runs, so two such sessions can
  cross, as two sessions of one stage did in the first katai.
- The program checks the options of a step's call by their types. It still
  trusts the session on how a step ended, because the step that the next
  call names is the session's report.
- A step that changes one work item repeats all the others in its event. A
  work item that a later list leaves out is gone from the read model, and only
  the log still shows it.
- A misspelled key in a plan's header gives two errors, the unknown key and
  the missing one.
- An older katai refuses a plan whose header has a line that only a newer one
  knows.
- The reader of a plan's header does not compare the base with the branch, so
  a base that is the plan's own branch passes. GitHub refuses such a pull
  request.
