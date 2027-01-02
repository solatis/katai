# The stages of katai

This document says which stages katai has and in which order, what each
stage takes in and hands on, what each step does, reads, writes and asks,
in which ways each step can end, and where each question to the owner is
asked.

[The glossary](glossary.md) defines the words that katai uses everywhere, such
as owner, unit, work item, reader and finding. `overview.md` says how katai
asks the owner on the web. The stages are those of the map below. This
document adds these words:

- **A run** is the series of calls of `katai step` that a session makes
  for one stage and one unit. In the merge, the run merges every work item
  of its unit. A session that merges several units runs the `start` of
  each in turn, each with its own `--work-unit`. It holds the numbers
  already, or finds them in `katai work-unit list` from the owner's words.
- **The run state** is the values that a run keeps between its calls.
- **The merge order** is the order in which the pull requests of a unit lie
  on each other and are merged. They always form one stack in this order, also
  where no work item needs another's code
  ([0040](adr/0040-the-work-items-of-a-unit-form-one-stack.md)).
  - The brief lists the first order. Once the plans are there, their lines
    `Base:` hold the present one, and the session can change it there. The
    line names the branch that the pull request lies on, which is that of the
    work item below it or the unit's base.
  - A work item that needs the code of another one comes after it. The line
    `Needs:` of its plan names that other one.
  - The merge passes over a pull request that is not ready. That one holds
    back only those that need it, directly or through another one. Any other
    one above it can go ahead of it in the order.
- **The head** of a pull request is the last commit of its branch. A head
  is green where all its checks passed, and red where one failed. A check counts
  wherever it runs, as far as the host shows it or the session reports it. In
  the map below, two more heads count as green: that of a merged pull request,
  and that of an open one without a check. The head of a pull request that was
  closed without a merge does not count as green there. Where the setting `ci_provider` ("Settings", below)
  is `github` or `skill`, or `ci_skill` names a skill, and the host shows no
  check of an open pull request, katai first asks the session for the checks
  ([0031](adr/0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
- **A restack** puts a work item back on top of the one below it, after that one
  changed.
- **An open finding** is one for which something is still to be done. Whoever works
  on the work item closes each finding with a line that says what became of it. Where
  only the owner can settle it, the line says `question`, and the finding stays open
  until their answer is applied
  ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)).
- **The follow-up read** is the check that reads what changed since the other
  readers read. After a rebase onto a changed work item, it reads all commits of
  the rebased one.
- **A cleanup** is the repair of a small defect that was there before the
  unit, such as a false comment, a misleading name or a repeated function. A
  defect is small where one commit can hold its repair, there is one right way
  to do it, and nobody outside the repository has to change anything
  ([0030](adr/0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)).
- **The local note** is a repository's note of the facts of its workflow,
  which the agent edits freely. `architecture.md` shows where it lies.
- **The index and the README of a folder** are its `AGENTS.md`, the index
  that says which file to open for which task, and the `README.md` beside it,
  with the rules and reasons that the code does not show. A step that needs
  them says so, because not every agent loads them by itself. Where the
  repository keeps its instructions under another file name, the index has that
  name. Where a document of the repository says where its documents live, that
  holds ([0021](adr/0021-a-folder-has-an-index-and-a-readme.md)).
- **The linter** is the command `katai lint`. It reads a plan, a Markdown
  document, the comments of source code or the index of a folder, and reports
  each place that breaks a rule which a program can check, such as the form of a
  plan's sections or the numbering of the steps in a comment. A call names files
  and folders, as `katai lint doc/overview.md src`, and the command sees the kind
  of each file by itself. `katai lint --diff <base>` checks what changed since the
  branch left `<base>`, also before a commit. It exits 0 where it found nothing,
  1 where it found something, and 2 where it could not do its work
  ([0004](adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  For an index:
  - It reports a row without a file, and a file without a row. The rows are
    those of the first table with the columns `File`, `What` and
    `When to open`. A file of instructions without such a table is no index, so
    a repository that documents its folders in another way needs no setting.
  - Only a file that git tracks or would add counts, so that a new file and its
    row can be checked before the commit. The index itself needs no row.
  - A file of a subfolder without an index counts as a file of the nearest
    index above it.
  - A subfolder that holds only the tests of a listed file and has an index of
    its own needs no row.
  - It finds the index under the name that the repository's instruction files
    have.
  - It does not check the `AGENTS.md` of the root or of the documentation
    folder, because the rule on an index does not hold for these two. A file
    that has only one of these two above it needs no row.
  - A folder without an index breaks no rule.

The decision records hold the reasons:
[0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)
for the step engine,
[0027](adr/0027-a-stage-text-is-a-template-without-conditions.md) for the
texts,
[0028](adr/0028-the-names-of-the-first-katai-and-what-replaced-them.md) for
the names,
[0024](adr/0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)
for the unit's folder,
[0026](adr/0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)
for the statuses,
[0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md) for
the checks, [0019](adr/0019-a-setting-has-a-scope.md) for the settings,
[0020](adr/0020-a-pull-request-gets-one-review.md) for the one review of a
pull request and
[0030](adr/0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md) for
the cleanups.

## The map

The program holds this table once. It is the workflow: the order of the
stages, and for each status of a unit the stage that the unit waits for.

| #   | Stage           | Purpose                                                                                            | Starts when                                                                                                                                                                                                                                                                         | Hands to the next stage                                                                                                                  |
| --- | --------------- | -------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| 0   | `setup`         | Records the settings that the stages read: the repository's, once, and an owner's that is missing. | A stage starts and a setting that is settled at `setup` is missing. Or the owner types it.                                                                                                                                                                                          | The settings. It then goes back to the stage that was started.                                                                           |
| 1   | `seed`          | Turns the owner's words into work items whose open choices are settled.                            | The owner types `katai-start` with a piece of work, or `katai-start-next` for work from the backlog.                                                                                                                                                                                | The brief, `brief.md`, with the status `seeded`.                                                                                         |
| 2   | `plan`          | Writes one plan per work item, checks it, and gets the owner's approval.                           | The brief is `seeded`. Or it is `planned`, and the unit has no work item, or one without an approved plan.                                                                                                                                                                          | One plan per work item with the status `approved`. The brief is `planned`.                                                               |
| 3   | `build`         | Builds each work item on its branch, opens its pull request, and gets the owner's review.          | Every work item is at least `approved`, and one of these holds. The lessons are not written yet. The lessons are `waiting`, and a work item that is not `merged` still lacks the owner's review or a green head. The lessons are `recorded`, and a work item is back at `approved`. | One pull request per work item, `reviewed`, with green CI. The lessons are `waiting`. After a repair: the work item is `reviewed` again. |
| 4   | `retrospective` | Records the lessons of the unit from the owner's remarks on its reviews.                           | The lessons are `waiting`, and every work item is `merged`, or `reviewed` with a green head.                                                                                                                                                                                        | `lessons.md` with the status `recorded`.                                                                                                 |
| 5   | `merge`         | Merges each pull request and closes its ticket.                                                    | The lessons are `recorded`, every work item is `reviewed` or `merged`, and one is not yet `merged`, whatever the checks say.                                                                                                                                                        | Every work item is `merged`, and nothing follows. For a complicated repair: a work item back at `approved`.                              |

```
setup (once per repository, and again where a setting is missing)
  |
seed --> plan --> build --> retrospective --> merge
 brief    plans    pull requests   lessons      merged
                   |  ^                        |  ^
                   |  +- a complicated repair -+  |
                   +--- the repair is reviewed ---+
```

A stage hands its unit to the next one by the transition "next stage". The
next stage is the one that the statuses of the unit and the checks of its
pull requests call for when the stage ends, and no stage has a fixed next
one. After a repair, for example, the build hands the unit to the merge and
not to the retrospective. The program reads the next stage from the
workflow and prints `handover`, the one step that every stage but `setup`
shares (below). No stage text names another stage. Where a
text has to say which stage a unit waits for, the program fills it in from
the table.

Where the conditions of two stages hold for a unit, it waits
for the earlier one. For example, a unit whose work items are all
`reviewed` and one of whose heads is red waits for the build before its
lessons are recorded, and for the merge after it. A unit whose session
ended before the build's `report` has no lessons yet, so it waits for the
build, which writes them as `waiting`.

The owner types one of seven skills, one per stage and one more for the
backlog: `katai-setup`, `katai-start`, `katai-start-next`, `katai-plan`,
`katai-build`, `katai-retrospective` and `katai-merge`. Each runs
`katai step <stage> start`. `katai-start-next` runs it with `--next yes`.
The skill of a later stage runs it with `--work-unit <work-unit>`, which the
session fills with the unit's number. The owner starts work with `katai-start`,
which runs the stage `seed`. From the seed on, each stage starts the next
one by itself, so the owner types a later skill only to pick a unit up
again, in a resumed session or with words that say which. The owner tracks no
number. The session has it from what it was given, such as the handover
note, the last line of a pushed text or a printed command. After a crash
the owner tells a new session in words what to restart, and the session
finds the number with `katai work-unit list`.

`start` is also the command word that starts a run of any stage, or picks
it up. Only a session types it. It computes the first step from the status
of the unit that `--work-unit` names, its files and its events:

- Without `--work-unit`, the seed starts a run and makes its unit at once,
  as a numbered unit with no title. `setup` typed alone makes a unit in the
  same way, and a `setup` that another stage led to runs in that stage's
  unit. A seed's `start` with `--work-unit` takes up the seed of that unit. A
  later stage's `start` without `--work-unit` is an error of the call. No
  `start` finds a unit that waits or offers a list of them.
- It ends the unfinished runs of the other stages in its unit. A run goes on
  after its last step until then, so what a session does between two stages
  belongs to the earlier one. Only the `start` of `setup` ends no run, because
  the stage that led to it goes on afterwards. The run of the last stage ends
  with its last step, where the work of the unit is done.
- It makes the session let go of the unit that it held before. Where that is
  the unit of a seed without a brief or of `setup` typed alone, its run ends
  and the program archives it.
- It says above its step what it did to each unit, such as the run that it ended
  or the unit that it archived. So does every later call of a step.
- Where the stage cannot run, it refuses with a template of its refusals,
  which gives the reason. Where the unit waits for a stage, the refusal also
  names that stage and has the session tell the owner. The session does not
  start that stage itself. A
  finished unit and the unit of `setup` typed alone take no stage, and a text
  that all stages share says so. It has the session tell the owner too. A
  refusal is not a step.
- Where a setting that is settled at `setup` is missing, it runs `setup`
  first. It records the start of its own run before that of `setup`, so
  the events of a unit that a seed made show the seed's run while `setup`
  runs. Where the stage itself cannot run, it refuses as above and does not
  run `setup`. Where the first step of `setup` is not built, the `start` is
  refused and records nothing.
- Where a review of the run waits for the owner or has their reply, it goes
  to that `review` step. The build is the exception. Its `start` goes to
  `implement`, because other work goes on beside the review. The list at
  `implement` names each such review.

## The contract of each stage

In the tables, "reads" and "writes" name artifacts, statuses, settings, git,
and what lies on a code host or in a tracker. katai itself reads the state of a
pull request there, which is whether it is open, closed or merged, how its
checks stand and which branch it targets. It asks the session for what it cannot
read ([0031](adr/0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
The agent reads tickets, milestones, reviews, comments and the output of a
failed check, also where a cell does not say so. An artifact lies in the folder `artifacts/` of the unit, at one path in every stage,
and an agent writes to no other folder of the unit. A step that asks for a
message prints the path of the file that the session writes, and the server
keeps the posted document in `messages/`. The program writes every status,
when the step that earns it is called. A session sets one only to correct it,
by a command and where the owner says so in words
([0026](adr/0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)). What else
each call of a step does is in `architecture.md`, "One step, from the call
to the print". The tables do not repeat that.

The folder `artifacts/` is open to every stage. Each stage has to write its
required output, which is its "Output" below. Beyond that a stage may
write any other file into the folder, and every later stage may read and
change every artifact, also one that an earlier stage wrote. The program
keeps each version that stood at a step, and the event of the step says how
every artifact stood. So the "reads" and "writes" of the tables are what a
step needs, and they forbid nothing. A step refuses to go on where an
artifact that it requires is missing (owner, 2026-12-22).

The frame of a stage is the introduction to a run, and stands above its first
step. A call of that step with the options of the `start` that led there
prints it again. So does a `start` that
picks the run up, where the program cannot tell that the session still holds
the frame
([0029](adr/0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
The frame has two parts: one that every stage shares, written once, and one
that only that stage has. The shared part says how to read a step and run
its commands, which worktree, repository and unit the run is for, where the
local note and the unit's artifacts lie, who the owner is, which decisions the
session makes itself, and what it writes between commands.

Where another session held the unit last, a `start` prints a notice below the
frame. The notice names that session, the time of its last entry in the unit's
log, its last step there and the folder in which it ran that step. It also says
that subagents of that session may still be at work, and what to look at before
a branch of the unit is changed. A `start` that the same session repeats, and a
repeated call of the first step, print the frame without the notice, because the
new session holds the unit by then
([0022](adr/0022-a-unit-is-held-by-one-session.md)).

A transition is written as `label -> destination`. The program prints
each transition of a step whose condition holds, in the order of the cell,
and the session takes the first one that fits how the step ended. A step
with a guard is skipped where the guard fails, and the run
goes to the next step in the order of the table.

These templates, which a step or a command prints, are shared by every stage and
written once:

- `missing-setting`: how a step has the session settle one setting that is
  missing. The session takes a value that it is confident of and tells the owner,
  or asks the owner. The template gives the command `katai settings set`, which
  keeps the value for the repository (the questions to the owner, below).
- `delegate`: how a step gives its work to a skill that the owner invoked
  or that the settings name, with the values in words.
- `missing-pull-request-state`: how katai asks the session for the state of a
  pull request that it could not read. The command prints it in place of the
  step, and the run stays where it is.

Until the stages ask on the web, a step says "ask the owner" and "show
this for review", and the session takes the transition that fits the owner's
answer. Nothing below depends on the web, because `review` takes the
owner's reply the same way whether it arrives on the web or in the
session.

### The cleanups

A unit leaves the code, the documents and the tickets that it meets in better
shape than it found them. Three stages have a part in that
([0030](adr/0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)):

- **The seed** notes each defect that it meets while it reads, with its place
  and its evidence, and `brief.md` lists them. `breakdown` puts each cleanup
  into the first work item, in merge order, that changes one of its files,
  or into the one that is merged first where no work item changes them. No cleanup
  gets a pull request of its own. A defect that has to be repaired before the
  work can be done is no cleanup but a work item of its own, below the one that
  needs it. A defect that is too large for a cleanup is listed as a ticket to
  create, or under the open ticket that covers it already. A ticket or a
  milestone whose text is no longer true is listed as one to correct, or to
  close where nothing of it applies any more.
- **The plan** adds to that list what the planner and the checks find, by the
  same rule. It gives each cleanup a commit of its own, before the commits of
  the work. The owner confirms the list with the plan review. An entry that
  the owner takes out stays in the list, marked as taken out. No later step
  repairs it, and where a check finds it again, the finding is declined for that
  reason. `report` creates and corrects the tickets.
- **The build** makes the planned cleanups first. It repairs each small
  defect that it finds itself in a commit of its own, after the commits of
  the plan. That is no deviation from the plan, so it does not ask before the
  commit. `<work-item>-review.md` lists these cleanups, each defect that is
  too large for one as a ticket to create, and each ticket or milestone whose
  text is no longer true as one to correct. The owner confirms them with the
  review of the pull request and may take an entry out in the same way.
  `report` creates and corrects the tickets. A repair that writes
  `<work-item>-review.md` again keeps the marks and the ticket numbers of its
  list, so that a second `report` creates no ticket twice.

katai treats every repository alike. It does not ask or guess whose a
repository is. Only a rule that the repository states, its local note or an
instruction of the owner can narrow what a unit repairs there. A small defect
that one of them keeps out is listed as a ticket to create.

Where no ticket can be created, because the ticket tracker is `none`, or is
`other` and no skill is named, the message of `report` names the defect. The message also names each ticket that the step
created, corrected or closed, by its number and its title.

Where the repository plans by milestones, each ticket to create stands in the
review with the milestone that it would get, or with "none" and the reason. The
owner confirms or changes it there, and `report` creates the ticket in it.

Work that a plan or an answer of the owner leaves for later is no defect, but
it goes the same way. The step that learns of it adds it to the list in
`brief.md`, or in the build to the one in `<work-item>-review.md`, as a ticket
to create or under the open ticket or the milestone that will do it. The
review shows it, and `report` writes it there after the approval. A plan that alone holds such work is read by nobody after
the merge.

### The shared rules

The stages share three sets of rules. The first says when the session answers a
question itself and how it asks the owner, the second how it writes to the owner,
and the third how it closes the findings of a check
([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)). The
introduction to a run holds the rule on asking in short, for the steps that do not
print that set
([0032](adr/0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)).
The definition of a step lists the sets that the step
needs, and the step prints them below its own texts
([0027](adr/0027-a-stage-text-is-a-template-without-conditions.md)).
A step that asks the owner anything, or that shows something and waits for
the owner's answer, has the sets on asking and on writing. A step that only
tells the owner something has the one on writing. A step that has checks made
and closes their findings has the one on closing findings, beside the others
that it needs. Any other step has none.

| Stage         | Asking and writing                                                                                  | Writing only                 | Closing findings             | None                                         |
| ------------- | --------------------------------------------------------------------------------------------------- | ---------------------------- | ---------------------------- | -------------------------------------------- |
| setup         | `confirm`                                                                                           | none                         | none                         | `detect`                                     |
| seed          | `intake`, `backlog`, `select`, `research`, `clarify`                                                | none                         | none                         | `triage`, `breakdown`, `brief`               |
| plan          | `tickets`, `clarify`, `review`                                                                      | `report`                     | `verify`                     | `rules`, `draft`, `names`, `revise`          |
| build         | `implement`, `review`                                                                               | `report`                     | `implement`                  | `revise`, `rule-change`, `withdraw-approval` |
| retrospective | `select`                                                                                            | `report`                     | none                         | `collect`, `draft`, `record`                 |
| merge         | `queue`, `merge-pull-request`, `trigger-ci`, `close-ticket`, `close-milestone`, `fix-failed-checks` | `complete`, `wait`, `report` | `queue`, `fix-failed-checks` | `remove-worktree`, `withdraw-approval`       |
| every stage   | none                                                                                                | none                         | none                         | `handover`                                   |

### setup

| Step      | Does                                                                                                                                                        | Reads                                                                                            | Writes                                                                         | Asks the owner                                                                                        | Transitions                                                                    |
| --------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `detect`  | Reads what the repository itself says about each setting.                                                                                                   | git; the code host and the tracker, which the agent reads; the instruction files; the local note | run state: what was found                                                      | nothing                                                                                               | `read -> confirm`                                                              |
| `confirm` | Shows what was found, takes each value that the session is confident of, and asks for the rest: the values first, then the skills that take a kind of step. | run state                                                                                        | the settings, each at its scope; the local note; the exclude file of the clone | each setting that is settled at `setup`, is missing and has no value that the session is confident of | `recorded, a stage was started -> that stage`; `recorded, typed alone -> ends` |

- Input: a repository, and the settings that the started stage declares.
- Output: the settings, which every later stage reads.
- Handover: none. The run goes back to the `start` that led here.
- `confirm` also hides the folder `.katai/` from git in the exclude file of the
  clone, and says so without a question
  ([0019](adr/0019-a-setting-has-a-scope.md)).

### seed

| Step        | Does                                                                                                                                                                                                                                                                                              | Reads                                                                                                                                                                               | Writes                                                                                                                                             | Asks the owner                                                                                                                                                                                                                                                              | Transitions                                                                                                                                                 |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `intake`    | Reads what the owner typed and decides what it names: a description, tickets, or work in flight. For work in flight, and with nothing typed, it reports where each unit stands, from `katai work-unit list`, and a unit in flight is taken up by the `start` of its stage with its `--work-unit`. | the argument; the statuses of the units; tickets, which the agent reads                                                                                                             | run state: the kind of the unit, and the skill that the owner's words name                                                                         | whether the owner's words name work in flight or new work, where they fit both; which skill, where the words name two; the missing setting of a skill, where the words name none and no setting gives one; what to work on, where nothing is typed and nothing is in flight | `a description -> research`; `tickets -> research`; `work in flight and new tickets -> research`; `only work in flight, or nothing typed -> ends`           |
| `backlog`   | Finds candidate work in the lowest open milestone, or in the open tickets. It closes a milestone that is met, as the setting says.                                                                                                                                                                | milestones and tickets, which the agent reads; the settings                                                                                                                         | run state: the candidates and their source; a closed milestone                                                                                     | the order of the milestones, where no setting gives it; whether to close a met milestone, where the setting says to ask; what to work on, where it finds nothing; which skill reads the tickets, where the ticket tracker is `skill` and none is named                      | `the last open milestone was closed -> backlog`; `goals of a milestone -> research`; `tickets -> triage`; `nothing found, the owner named work -> research` |
| `triage`    | Sizes the candidates and drops those that cannot start.                                                                                                                                                                                                                                           | run state: the candidates; the code                                                                                                                                                 | run state                                                                                                                                          | nothing                                                                                                                                                                                                                                                                     | `ready -> select`                                                                                                                                           |
| `select`    | The owner chooses which candidates form the unit.                                                                                                                                                                                                                                                 | run state: the candidates                                                                                                                                                           | run state: the chosen work                                                                                                                         | which candidates form the unit                                                                                                                                                                                                                                              | `goals chosen -> breakdown`; `tickets chosen -> research`; `the source was wrong -> backlog`; `none chosen -> ends`                                         |
| `research`  | Loads what the unit rests on: the tickets, the code, and what subagents find where the session sends them. It notes each defect that it meets on the way, for the cleanups.                                                                                                                       | run state: the kind and the chosen work; tickets; the code; the index and the README of each folder that the unit touches and of each folder above it; the settings; the local note | run state: what was loaded                                                                                                                         | the title and the ask of a ticket that cannot be read; which skill reads the tickets, where the ticket tracker is `skill` and none is named                                                                                                                                 | `loaded, for goals of a milestone -> triage`; `loaded -> breakdown`                                                                                         |
| `breakdown` | Cuts the work into work items, each with its end state, the pieces of code that it meets and its cleanups. It puts them into one stack, in merge order.                                                                                                                                           | run state: what was loaded                                                                                                                                                          | run state: the work items                                                                                                                          | nothing                                                                                                                                                                                                                                                                     | `cut -> clarify`                                                                                                                                            |
| `clarify`   | Settles each open choice. The session decides those that it is confident of, and puts the others to the owner with what each option costs and gives. One message holds the questions and the session's own decisions, each with its reason.                                                       | run state: the work items                                                                                                                                                           | `brief.md`: what the owner says on how a later step or stage is to run. The session keeps each decision, with who made it, until `brief` writes it | the design choices of the unit; its base branch, where it may differ from that of the repository                                                                                                                                                                            | `a new direction -> breakdown`; `settled -> brief`                                                                                                          |
| `brief`     | Writes the brief.                                                                                                                                                                                                                                                                                 | run state; the decisions that the session kept since `clarify`                                                                                                                      | `brief.md`, status `seeded`                                                                                                                        | nothing                                                                                                                                                                                                                                                                     | `written -> next stage`                                                                                                                                     |

- `backlog` is the first step where the owner typed `katai-start-next`.
- Where the work repairs a failure, `research` first finds the cause from
  evidence, such as a run that shows the failure and the line that brings it
  about. The brief names the cause and that evidence. Where the cause stays
  unknown, the brief says so and what was ruled out, and `clarify` settles
  whether the unit first makes the failure visible, such as by a line in a log,
  or waits for more evidence. A guess is never written as the cause.
- A work item has one subject, can merge on its own and is small enough to be
  reviewed in one sitting. Small mechanical changes of one kind form one work
  item, also where each has a ticket of its own. The work item then has the
  first of these tickets, and `brief.md` names the others beside it.
- Where `clarify` asks how to solve a problem that well-known software of the
  same kind has solved, that way is one of the choices.
- Input: the owner's words, or the backlog.
- Output: `brief.md`: the work items, the decisions with who settled each,
  the code that the work meets, the defects found on the way, the skill that
  the owner invoked, the settings that hold for this unit only, and what the
  owner said about how the unit runs, such as a review to leave out. The owner
  does not review the brief. It stays on disk.
- Handover: to `plan`.

### plan

| Step      | Does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Reads                                                                                                                                                                                                                                                                                        | Writes                                                                                                                                                                                                                                                | Asks the owner                                                                                  | Transitions                                                                                                                                                               |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tickets` | Creates the ticket of each work item that has none. Guard: the settings name a tracker.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `brief.md`; the settings; the tracker, which the agent reads                                                                                                                                                                                                                                 | tickets; their numbers in `brief.md`                                                                                                                                                                                                                  | which skill creates them, where the ticket tracker is `skill` and none is named                 | `created -> rules`                                                                                                                                                        |
| `rules`   | Reads the rule files of the standards and the repository's own rules, and notes where two rules of the repository disagree.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | the rule files, the instruction files of the repository and of the owner, the index and the README of each folder that the unit touches and of each folder above it, the local note, the repository's other documents that state rules for those who change it, such as a contributing guide | run state: the conflicts                                                                                                                                                                                                                              | nothing                                                                                         | `read -> clarify`                                                                                                                                                         |
| `clarify` | Settles what the planner, which is the session that writes the plans, is unsure of, and asks the owner what it is not confident of. It is reached before the plans are written, again after each pass of the checks at `verify`, where `names` finds the design in doubt, and where `review` ends with `a question is open`.                                                                                                                                                                                                                                                                                          | `brief.md`; the plans; `checks/`; the code; tickets and pull requests, which the agent reads; run state: the conflicts                                                                                                                                                                       | the answers in `brief.md` or in a plan, each with who gave it; the list of defects in `brief.md`                                                                                                                                                      | open questions of the brief, rules of the repository that disagree, choices that differ in cost | `a work item was added -> tickets`; `a work item has no plan -> draft`; `the shape changes -> draft`; `a plan is not checked -> verify`; `every plan is checked -> names` |
| `draft`   | Writes one plan per work item, with each of its cleanups as a commit of its own. The header of a plan has the line `Needs:`, with the work items whose code it uses, or `none`, because the seed cannot tell the need reliably ([0040](adr/0040-the-work-items-of-a-unit-form-one-stack.md)). A plan names the `README.md` that takes each reason about a folder, and the index row of each file that a commit adds, renames or removes. Where the brief asks for a change to the repository's own documents, such as the orientation in its root instruction file, the first plan carries it as a commit of its own. | `brief.md`; the code; the rule files; tickets and pull requests, which the agent reads                                                                                                                                                                                                       | `<work-item>-plan.md`, status `draft`; the list of defects in `brief.md`; a setting of the work item in the plan's header                                                                                                                             | nothing                                                                                         | `written -> verify`                                                                                                                                                       |
| `verify`  | Runs the checks of a plan, among them the follow-up read of what their repairs changed, and closes their findings ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)). The code audit also reports a rule or a reason in an index row that the plan writes.                                                                                                                                                                                                                                                                                                                                       | the plans, the list of defects in `brief.md`, the index and the README of each folder that a plan touches and of each folder above it                                                                                                                                                        | `checks/`; the plans; the list of defects in `brief.md`                                                                                                                                                                                               | nothing here: what a check leaves open goes to `clarify`                                        | `findings closed -> clarify`                                                                                                                                              |
| `names`   | Chooses the new names of all plans together. One reader, who gets each name with its kind and no plan, says once in a unit what it takes each name for. The step has no guard ([0033](adr/0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)).                                                                                                                                                                                                                                                                                                                   | the plans; `brief.md`; the code; `checks/names.md`                                                                                                                                                                                                                                           | `checks/names.md`: what the reader took each name for, and the name chosen with its reason; the plans                                                                                                                                                 | nothing                                                                                         | `names chosen -> review`; `the design is in doubt -> clarify`                                                                                                             |
| `review`  | Shows all plans of the unit in one message, after one cold read of that message. When the owner has replied, it takes the reply.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | the plans, the list of defects in `brief.md`, `checks/`, the owner's reply                                                                                                                                                                                                                   | the review message; `checks/plan-review-read.md`; status `approved` for each plan, on an approval with no remark or where the owner left the review out                                                                                               | the plan review                                                                                 | `approved -> report`; `approved with remarks -> revise`; `changes requested -> revise`; `a question is open -> clarify`                                                   |
| `revise`  | Applies the owner's remarks to the plans, and marks each defect that the owner took out of the list. Where the owner drops the documentation strategy that the first plan proposes, it writes into the local note that the repository wants none.                                                                                                                                                                                                                                                                                                                                                                     | the reply; the plans; `brief.md`; the code; tickets and pull requests, which the agent reads                                                                                                                                                                                                 | the plans; the list of defects with its marks and the work items in `brief.md`; a setting, where a remark corrects one; the local note, where the owner wants no documentation strategy; status `approved`, where the owner had approved with remarks | nothing                                                                                         | `applied, the owner had approved -> report`; `a work item was added -> tickets`; `the design changed -> verify`; `no design change -> names`                              |
| `report`  | Tells the owner what was approved. It first creates each ticket of the approved list that has no number yet, and corrects each ticket and milestone that the list names as no longer true. It leaves out what the owner took out. Where no ticket can be created, its message names the defect instead.                                                                                                                                                                                                                                                                                                               | the plans, the list of defects in `brief.md`, the settings                                                                                                                                                                                                                                   | tickets, with the number of each new one in `brief.md`; a message; the brief becomes `planned`                                                                                                                                                        | nothing                                                                                         | `reported -> next stage`                                                                                                                                                  |

- Input: `brief.md`, `seeded`.
- Output: one `approved` plan per work item, and its ticket.
- Handover: to `build`.
- Where a rule that the repository states differs from a rule of the
  standards, the repository's rule holds (owner, 2026-12-27). The plan, the
  build and their checks follow it, and no step asks about it. An instruction
  that the owner gave their agent for every repository wins over the standards
  too, and gives way to a rule of the repository
  ([0019](adr/0019-a-setting-has-a-scope.md)). Where two rules
  of the repository disagree, `clarify` settles which one holds. It asks the owner
  where it is not confident, and always where its answer would end a rule that the
  owner gave. The answer ends
  the other one, which a commit of the plan corrects, so no later unit meets
  the same conflict.
- The review message leads with the new names of each plan, each with a
  why. Below them stands one line for each name that the reader of `names`
  took for something else or could not tell, from `checks/names.md` where
  `names` wrote one: the first name, what the reader took it for, and the
  name chosen. Then come what the owner settled, what the plan proposes with
  its tradeoff, the cleanups and the tickets for larger defects, the tests,
  and the findings on the code that are left alone, a line each. A new piece
  appears once. The message carries no open question: `clarify` asks those
  first
  ([0033](adr/0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)).
- `names` takes each new name that crosses files, for all plans of the unit
  at once. A word that the owner settled wins, then the project's word, then
  the field's. The reader gets each name with the kind of thing that it
  names, and no plan and no description. It runs once in a unit: in the
  first visit that ends with `names chosen -> review` and has a name to
  read, which that visit or an earlier one chose. A later visit takes only
  the names that are new since and starts no reader, also after a review
  that changes the design. Where the plans hold no such name that
  `checks/names.md` lacks, and no name of that file waits for the read, the
  step starts no reader, writes nothing and ends with
  `names chosen -> review`
  ([0033](adr/0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)).
- A plan holds two tables, each below a heading of its own, in this order. The
  first stands below `## New types, stored values and settings` with the columns
  `Name`, `Without it`, `What is lost` and `Smaller form`. For each new type,
  stored value or setting, a row says what the plan would be without it, what it
  would then lose, and the smaller form that would do. The second stands below
  `## Tests` with the columns `Test`, `The failure that it finds` and
  `Who meets it`. For each test, a row says the failure that it finds and who
  meets that failure. Where there is nothing to list, the line `None.` stands in
  place of the table. Where a row of either table names
  something for which another piece of code, new or existing, has a similar
  name or task, the row says how the two differ and why the other one does
  not serve
  ([0033](adr/0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)).
- Where no document of the repository says where its documents live, the
  first plan of the unit proposes such a documentation strategy, with the rule
  on the index and the README of a folder, as a commit of its own. It proposes
  none where the repository or its local note says that it wants none
  ([0021](adr/0021-a-folder-has-an-index-and-a-readme.md)).
- A plan is checked when no check of it has to run, none still runs, and each
  finding is closed. A finding with the closing line `question` waits for the owner,
  and a second closing line, which says what became of it, closes it. `verify`
  starts the follow-up read of a plan when the findings of its attack and its
  audits are closed, and may end with `findings closed -> clarify` before that
  read has answered. So the read may still run while the session is at
  `clarify`. Until it has answered and its findings are closed, `clarify` offers
  `a plan is not checked -> verify` and not
  `every plan is checked -> names`
  ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)).
- The session picks the transition of `review` from what the reply says.
  An approval whose remark reopens the design is `changes requested`. So
  `approved with remarks` never changes the design, and needs no second
  review. A remark that takes a cleanup or a ticket out of the list does not
  reopen the design.
- A review that changes the design runs the checks of that plan again in
  full.
- Where a decision of the unit ends an older one, the step that writes it into
  a plan searches for the older one in the repository, the open tickets and
  the milestones. That is `draft`, and also `clarify` and `revise` where the
  plan is written already. The next message to the owner names the older
  decision that ends. A text of the repository changes in the commit that
  carries the decision. A ticket or a milestone joins the list in `brief.md`
  as one to correct, or to close where nothing of it applies any more.

### build

All work items of the unit are in progress at `implement`. The session plans
which of them it builds, in which order and with which agents
([0041](adr/0041-each-work-item-has-a-worktree-of-its-own.md)). A review is
shown when its work item is ready and the one below it is reviewed, one at a
time ([0040](adr/0040-the-work-items-of-a-unit-form-one-stack.md)).

| Step                | Does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Reads                                                                                                                                                                                                         | Writes                                                                                                                                                                                                                                                                                                                 | Asks the owner                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Transitions                                                                                                                                                                                                                                                                           |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `implement`         | Holds every work item of the unit. It opens with the list of `katai work-item list`: where each work item stands, what it lacks, how its CI stands, and each review that waits for the owner or has their reply. Whoever builds a work item, which is the session or a developer, the subagent that writes code, starts it by `katai work-item start`. The task that this command prints says how to write the plan's commits, with their comments and documents. Before the first change in a folder, the builder opens the index and the README of that folder and of each folder above it, and each file whose "When to open" fits. A commit that adds, renames or removes a file updates its row. The builder cleans up each small defect that they find on the way, in a commit of its own. They run the checks of the change by `katai check prepare` and close their findings ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)). The code audit also reports a rule or a reason that stands in an index. They push the branch and open its draft by `katai work-item push`, and start or watch the checks of the pushed head. While CI runs, they write the review and have its explanation read. They repair a red head, and rebase the work items above a changed one. Where a `start` led to the step and the unit has a worktree, the step says to look for a process that still runs in one before anything is changed there. | the plans; `brief.md`; the code; the index and the README of each folder that a change touches and of each folder above it; the rule files; the local note; git; the state of the pull requests; the settings | a worktree and a branch per work item, with its commits; the pull requests; `checks/`; `<work-item>-review.md`, with its list of defects; `checks/<work-item>-review-read.md`; the plan, where the code deviates from it or an answer of the owner changes it; the lines `Base:`, where the order changes              | what to do with changes in a worktree that no commit holds; a deviation that changes the design of the plan, before its commit; a reason that it would have to invent; a fake of a subsystem that no row of the plan names; the findings that only the owner can close, in one message per work item; what to do where the base is red, CI has an outage or a rebase conflicts; how the CI is started, or which skill does it, where it needs that and no setting says so | `a review is ready to show -> review`; `the owner replied to a review -> review`; `the repair of a reviewed work item is a complicated one -> withdraw-approval`; `every work item is reviewed, and all are green or the lessons are recorded -> report`; `a watch reported -> start` |
| `withdraw-approval` | Takes the owner's approval of the pull request back, as the merge's step of that name does. The session takes this way where the follow-up read after a rebase, or a red head, asks for a repair that changes the design of the plan.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | the finding or the failed check, the plan                                                                                                                                                                     | status `approved` for the work item                                                                                                                                                                                                                                                                                    | nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `withdrawn -> implement`                                                                                                                                                                                                                                                              |
| `review`            | Names above its text each check that has to run, each open finding, a CI that is not green and a work item below that is not reviewed yet. Where there is none, or the owner left it out, the step shows one review of the pull request in one message: how the change works, then each cleanup and each ticket that the plan did not show, then the diff in chapters. With `--read-reply yes` it shows nothing: the session reads the owner's reply and picks the transition that fits it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | the diff, the plan, `brief.md`, `<work-item>-review.md`, `checks/`, the state of the pull request, the owner's reply                                                                                          | the message; status `reviewed`, on an approval with no remark or where the owner left the review out                                                                                                                                                                                                                   | the review of the pull request; what to do with each comment of another reviewer                                                                                                                                                                                                                                                                                                                                                                                          | `shown -> implement`; `the review is not ready to show -> implement`; `the owner left the review out -> implement`. With `--read-reply yes`: `a rule has to change -> rule-change`; `approved with remarks -> revise`; `changes requested -> revise`; `approved -> implement`         |
| `revise`            | Applies the owner's remarks: commits, the linter, the push by `katai work-item push`. It marks each entry that the owner took out of the list, a cleanup or a ticket, and takes back the commit of each such cleanup.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | the reply, the code, the index and the README of each folder in which the step changes code or a rule and of each folder above it                                                                             | commits; the marks in `<work-item>-review.md`; status `reviewed`, where the owner had approved with remarks and the head is pushed                                                                                                                                                                                     | nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `applied -> implement`                                                                                                                                                                                                                                                                |
| `rule-change`       | Changes a rule of the repository, as the owner's remark asks, or notes one that lies outside the repository.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | the reply, the rule files, the index and the README of each folder in which the step changes code or a rule and of each folder above it                                                                       | a commit, or a line in `rule-changes.md`                                                                                                                                                                                                                                                                               | nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `changed in the repository -> implement`; `noted for outside -> implement`                                                                                                                                                                                                            |
| `report`            | Tells the owner where each pull request of the run stands, and where its reviews are. It looks once more for what `review` names, such as a check that has to run, and its message says what is still missing. It first marks each `reviewed` pull request that is still a draft as ready for review, and asks the reviewer that the settings name. It creates each ticket of the reviews that has no number yet, and corrects each ticket and milestone that they list as no longer true. It leaves out what the owner took out. Where the owner left a review out, its message also names each cleanup that the plan did not show. Where no ticket can be created, or the pull request was merged before its review was approved, its message names the defect instead.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | the pull requests, the plans, `<work-item>-review.md`, the settings                                                                                                                                           | tickets, with the number of each in `<work-item>-review.md`; where the review stands, in the same file; a message; status `reviewed` for a work item whose pull request was merged outside the stages; `lessons.md` with status `waiting`, once every work item is `reviewed` and where the lessons are not `recorded` | nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `every work item is reviewed, and all are green or the lessons are recorded -> next stage`; `otherwise -> ends`                                                                                                                                                                       |

- Input: the `approved` plans. For a repair, also the merge's handover
  note, which says what failed and why.
- Output: one pull request per work item, `reviewed` and green, and
  `lessons.md` with the status `waiting`. A repair leaves the lessons as
  they are recorded.
- Handover: to `retrospective`, or, after a repair, to `merge`. Where a
  head turned red after `report` and the lessons are not recorded, the
  handover starts the build again.
- A folder is encouraged to get an index where the change creates it, gives
  it a README with rules, or works in it while other folders of the repository
  have one. None is required to have one
  ([0021](adr/0021-a-folder-has-an-index-and-a-readme.md)).
- `implement` offers `a review is ready to show` only while no other review
  waits. `the owner replied to a review` leads to `review --read-reply yes`.
- `review` refuses nothing, because the owner may leave out any check
  ([0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  Where something is missing and the owner did not leave it out, the session
  takes `the review is not ready to show`.
- The call that says `shown` is an event of the unit, so a session that takes
  over does not show the review again.
- `implement` is one of the steps at which the stage reads the pull requests
  again. Whoever pushes a head starts a watch, which is a command that ends when
  the checks of that head have ended. A session that only waits for CI goes on by
  `a watch reported -> start`, because a repeated call prints the state of the
  first one
  ([0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
- With recorded lessons the build ends when every work item is reviewed, also
  with a red head or a CI that still runs. The unit then waits for the merge
  whatever its checks say
  ([0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
  and the `start` of the build is refused. A session that ended while CI ran could
  otherwise neither go on nor start again. Before the lessons are recorded, a base
  that stays red keeps the run at `implement` until the owner says what to do.
- With or without recorded lessons, `implement` offers the way to `report` only
  where no follow-up read of a work item has to run and no finding of one is open,
  unless the owner left the read out. After a rebase that follows a review, that read
  can have to run while CI is green already.
- A question holds up only the work items that depend on its answer. The others
  go on.
- Before anybody repairs a red head, starts its checks again or asks about an
  outage, they read the log of the failed check, where there is one, and
  compare with the last run of the same check on the base, where the base has
  one. The merge's `fix-failed-checks` does the same.
- The agent that works on a work item repairs it. After that agent's report the
  session repairs it, or gives it to an agent again.
- After `revise` and `rule-change` the work item is at `implement` again. Where
  the owner asked for changes, its review is shown again once it is ready. Where
  they approved with remarks, it is not.
- After a review only the linter runs again. Two cases are the exception. A
  repair after a withdrawn approval gets all checks of the change, because it is
  new code that no review has seen. A work item that was rebased onto a changed
  one gets the follow-up read, which reads all of its commits
  ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)).
- A small repair that this read leads to is named in the message of `report`. For
  a complicated one the session takes the approval back by `withdraw-approval`
  before it changes code. The repair then gets all checks and a review of its own,
  also where another session makes it
  ([0020](adr/0020-a-pull-request-gets-one-review.md)).
- A reviewer is asked only after the owner's approval, so that nobody reads
  code that a remark of the owner still changes (owner, 2026-12-27). Where the
  owner left the review out, the reviewer is asked at the same step. `report`
  asks, because the remarks on every pull request are applied by then. It asks
  nobody whose approval the host still counts, and nobody where the setting
  names no reviewer. Where the host has no drafts, `katai work-item push` opens an
  ordinary pull request and asks nobody
  ([0020](adr/0020-a-pull-request-gets-one-review.md)).
- A comment of another reviewer that is there before the owner's review, such
  as one on the draft, is settled at `review`, unless that is done already. The
  session decides what it is confident of and reports it, and puts the rest to the
  owner. It also asks before it refuses a request for changes.
- A build that starts with recorded lessons is a repair, because an approval was
  withdrawn. The merge withdrew it where a check failed, a follow-up read found a
  fault or a change that a reviewer asked for was taken over. The build withdrew it
  where an earlier session of the repair found that a reviewed work item needs a
  complicated repair too. The build's `start` says so from the events of the unit,
  so a new session learns it too.
- A work item whose approval the merge or the build withdrew is listed as
  "approval withdrawn" until it is reviewed again. Its repair is made, checked
  and pushed at `implement`, and a session that takes over after a crash goes on
  there.
- A complicated repair departs from the plan, so the build asks the owner
  about it at `implement`, as about every deviation that changes the design of
  the plan. The answer goes into the plan before any code changes, and the plan
  gets no review of its own. The owner reviews the pull request again. A small
  deviation needs no question, and the build reports it.
- A work item whose pull request is already merged counts as built and
  reviewed, and its head counts as green, also where a check had failed.
  `report` gives it the status `reviewed`, because the unit would else wait
  for the build without end.
- A restack and a change of the merge order give a work item a new head and
  take no approval back. A `reviewed` work item stays `reviewed`. Its CI runs
  again, and the follow-up read reads its commits, also those that only got a new
  hash
  ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)).
  Whether a new head needs a new review is a rule of the host of the pull
  requests, and katai asks for no review a second time
  ([0020](adr/0020-a-pull-request-gets-one-review.md)).
- A reply that asks for a rule change leads to `rule-change` once. The session
  takes the rest of the same reply by `review --read-reply yes`, and the program
  no longer offers `a rule has to change` for it.

#### When the build is interrupted

- **An agent or the session ends.** Its commits and its saved files stay.
  `katai work-item start` says where the work item stands, to whoever goes on.
- **The session died.** A command that it had started can still run for minutes.
  `implement`, to which the `start` leads, therefore says to look for a process in
  each worktree first. It says so also to the same session after a resume, which
  gets no notice on an earlier session.
- **Another session takes the unit.** `start` names the earlier session. An agent of
  the earlier session may still be at work. Its next command that starts or pushes
  a work item, prepares a check or submits an answer is refused, and its task tells
  it to end then ([0022](adr/0022-a-unit-is-held-by-one-session.md)).
- **A rebase is left open.** `katai work-item list` and `katai work-item start`
  name it with the way to finish it. `katai check prepare` and
  `katai work-item push` refuse.
- **A rebase meets a conflict.** Whoever rebases solves it. They ask the owner only
  where the two work items want different behavior and no plan says which. katai
  sets no union merge driver, with which git keeps the lines of both sides, for a
  file that conflicts often, such as an index. Such a driver was tried on 11 merges
  from earlier units, in each of which two work items had changed the same index.
  In 8 of them it gave a wrong table and showed no conflict.
- **An answer of the owner arrives.** The session writes it into the plan of each
  work item that it concerns first, and gives it to an agent after that. An
  answer that only an agent or a session knows is lost when that one ends. Once the
  plan has changed, the reconcile, which is the check of the change against its plan,
  has to run again, except for a work item with the status `reviewed`
  ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)).
- **A check changes what another work item builds on.** The session tells whoever
  builds the other one to stop, or to go on and rebase later. A developer reports a
  changed contract at once.
- **The owner remarks on a lower work item.** Those above it are rebased onto it,
  and each gets the follow-up read after a rebase.
- **A question on a lower work item stays open.** It holds up only the work items
  that need the lower one. A work item above it that does not need it can go ahead
  in the merge order, also after a review was shown
  ([0040](adr/0040-the-work-items-of-a-unit-form-one-stack.md)). One review still
  waits at a time.

### retrospective

| Step      | Does                                                                        | Reads                                                          | Writes                                       | Asks the owner                                | Transitions                                               |
| --------- | --------------------------------------------------------------------------- | -------------------------------------------------------------- | -------------------------------------------- | --------------------------------------------- | --------------------------------------------------------- |
| `collect` | A reader gathers candidate lessons from the owner's remarks on the reviews. | the unit, the plans, the reviews, `checks/`, `rule-changes.md` | `lesson-candidates.md`                       | nothing                                       | `candidates found -> select`; `none found -> record`      |
| `select`  | The owner chooses the lessons to keep.                                      | `lesson-candidates.md`                                         | the owner's choice in `lesson-candidates.md` | which lessons to keep, with no recommendation | `some chosen -> draft`; `none chosen -> record`           |
| `draft`   | The reader drafts the lessons that the owner chose.                         | `lesson-candidates.md`, the unit                               | `checks/lessons-draft.md`                    | nothing                                       | `drafted -> record`; `the reader gave no draft -> report` |
| `record`  | Writes the lessons.                                                         | the draft; `lesson-candidates.md`, where no lesson was chosen  | `lessons.md`, status `recorded`              | nothing                                       | `recorded -> report`                                      |
| `report`  | Tells the owner how the retrospective ended.                                | `lessons.md`                                                   | a message                                    | nothing                                       | `recorded -> next stage`; `still waiting -> ends`         |

- Input: `lessons.md` with the status `waiting`, and the unit.
- Output: `lessons.md` with the status `recorded`. The owner does not
  review it.
- Handover: to `merge`.
- The stage changes no rule. A chosen lesson waits in `lessons.md` in the
  folder `artifacts/`. Any session that the owner starts may take it up, in a
  stage of a unit or outside the stages
  ([0038](adr/0038-a-rule-of-katai-changes-on-two-cases-or-the-owners-request.md)).
- Until the stages ask on the web, the unit holds no remark, and
  the session gives the reader of `collect` the owner's remarks from where
  it showed the reviews.
- `start` picks the step from the files: `record` where the reader found
  no candidate, where the owner chose none or where a draft is saved,
  `select` where the candidates have no choice yet, and `draft` where the
  owner chose some. For a unit whose lessons do not wait, `start` refuses and
  names the stage that the unit waits for, as it does for every stage.

### merge

`merge-pull-request` to `complete` run per pull request, in merge order, for each one
that is ready.

| Step                 | Does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Reads                                                                                                                                                                                                            | Writes                                                                                                                                                          | Asks the owner                                                                                                                                                                                                                   | Transitions                                                                                                                                                                                                                                                                                                                                           |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `queue`              | Reads the merge order from the lines `Base:` of the plans and lists the pull requests of the run in it. It says for each one whether it is ready, waits for a work item that it needs, waits only for its place in the order, waits for CI, a follow-up read or a reviewer, or is stopped, and why. It shows each comment of a reviewer that is not answered yet.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | the plans; `brief.md`; `checks/`; the state of the pull requests; the reviews and comments, which the agent reads; the settings; the linter                                                                      | `brief.md`: each requested change that was taken over, and by whom; `checks/`; where the order changes, the lines `Base:` and the heads of the rebased branches | what to do with a request for changes, and always before it refuses one; what to do where a rebase conflicts; the findings of a follow-up read that only the owner can settle. The owner may overrule a stop in their own words. | `the owner overruled a stop or a wait -> start`; `the owner picked some -> start`; `the first one is ready -> merge-pull-request`; `a check failed -> fix-failed-checks`; `a follow-up read found a fault -> fix-failed-checks`; `a requested change was taken over -> fix-failed-checks`; `none is ready, one waits -> wait`; `none waits -> report` |
| `merge-pull-request` | Reads the order again, and merges the pull request by the merge style of its setting. Where it is already merged into the base branch of the unit, the step says so and goes on. A person can also merge a pull request into the branch of another work item, or the host can mark it as merged there. It then counts as merged into the base once that other work item is merged after it, because its code comes with that one. Where the other one was merged before, the code is not on the base. The step then says so, and the pull request counts as stopped. Where the merge style gives the commits new hashes, as a squash does, the session brings the work item above onto the base of the unit. It fetches the base by `katai work-item start`, which for a work item that has its branch and its worktree makes neither, rebases by the command that `katai work-item list` prints, or works the rebase out from the facts that the list gives where katai is not sure of it, and pushes. CI tests that work item, and no follow-up read has to run, because only the base moved. | the plans; the state of the pull request, read again; the reviews and comments, which the agent reads; the settings; the linter                                                                                  | the merge; the base branch of the merged work item, in the plan of the work item that lies on it; the head of that one, where it is rebased                     | which skill merges it, where the merge style is `skill` and none is named; what to do where a rebase conflicts                                                                                                                   | `merged -> trigger-ci`; `it was merged outside the stages -> trigger-ci`; `stopped or waiting, another is ready -> merge-pull-request`; `a check failed -> fix-failed-checks`; `a follow-up read found a fault -> fix-failed-checks`; `a requested change was taken over -> fix-failed-checks`; `one waits -> wait`; `none waits -> report`           |
| `trigger-ci`         | Makes sure that the builds of what was merged are started on the base.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | the settings                                                                                                                                                                                                     | nothing in the unit                                                                                                                                             | how the CI is started, or which skill does it, where it needs that and no setting says so                                                                                                                                        | `done -> close-ticket`                                                                                                                                                                                                                                                                                                                                |
| `close-ticket`       | Closes the ticket, and each other ticket that `brief.md` names for the work item, or reports on them. Guard: the work item has a ticket.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | the tickets, `brief.md`, the settings                                                                                                                                                                            | the ticket                                                                                                                                                      | which skill closes it, where the ticket tracker is `skill` and none is named                                                                                                                                                     | `closed -> close-milestone`                                                                                                                                                                                                                                                                                                                           |
| `close-milestone`    | Closes the milestone where this was its last open ticket. Guard: the ticket has a milestone.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | the milestone, the settings                                                                                                                                                                                      | the milestone                                                                                                                                                   | whether to close it, where the setting says to ask                                                                                                                                                                               | `done -> complete`                                                                                                                                                                                                                                                                                                                                    |
| `complete`           | Says what was done for the work item and what was left.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | the pull request, the events of the run                                                                                                                                                                          | status `merged` for the work item                                                                                                                               | nothing                                                                                                                                                                                                                          | `another is ready -> merge-pull-request`; `a check failed -> fix-failed-checks`; `a follow-up read found a fault -> fix-failed-checks`; `a requested change was taken over -> fix-failed-checks`; `the unit is complete, and a worktree, a reader worktree or a branch of it is left -> remove-worktree`; `one waits -> wait`; `none waits -> report` |
| `remove-worktree`    | katai removes every worktree of the unit, which is complete, every reader worktree of it, and the local branches ([0041](adr/0041-each-work-item-has-a-worktree-of-its-own.md), [0042](adr/0042-katai-runs-the-routine-git-actions.md)). It uses no `--force`, so git keeps one with uncommitted files. It deletes a pushed branch of the unit only where the branch still ends at the commit that was merged, no open pull request has it as its base and no rule of the repository keeps it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | git; the code host, which the agent reads                                                                                                                                                                        | removes the worktrees of both kinds and the branches                                                                                                            | nothing                                                                                                                                                                                                                          | `one waits -> wait`; `none waits -> report`                                                                                                                                                                                                                                                                                                           |
| `fix-failed-checks`  | Finds why a check failed, repairs a fault that a follow-up read found, or makes the change that a reviewer asked for and that the session or the owner took over. It makes a small repair itself, which is one that keeps the design of the plan, runs the linter, pushes by `katai work-item push`, and puts the branches above it back on top. Where a reviewer asked for the change, it asks them for a new review. For a complicated repair it changes no code and no plan. Before a complicated repair it names each reviewed and green work item that waits only for its place in the order. The session lets each of them go ahead and be merged, because the whole unit waits for the build afterwards. Only then does the step offer the way to `withdraw-approval`.                                                                                                                                                                                                                                                                                                                   | the failed check, the finding of the follow-up read or the reviewer's comment; the plans; the code; the index and the README of each folder in which the step changes code or a rule and of each folder above it | commits; `checks/`; the heads of the branches above; the lines `Base:`, where the order changes; the request to the reviewer                                    | what to do where the base is red, CI has an outage or a rebase conflicts; the findings of a follow-up read that only the owner can settle                                                                                        | `the repair is a complicated one -> withdraw-approval`; `repaired, or the checks run again -> wait`; `it is left for now -> report`                                                                                                                                                                                                                   |
| `withdraw-approval`  | Takes the owner's approval of the pull request back, so that the build makes the repair. The session collects which check failed, which fault the follow-up read found, which conflict it met or which change the reviewer asked for, the cause, what was decided about it and by whom, and why the repair is a complicated one, for the handover note.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | the failed check, the finding of the follow-up read or the reviewer's comment; the plan                                                                                                                          | status `approved` for the work item                                                                                                                             | nothing                                                                                                                                                                                                                          | `withdrawn -> next stage`                                                                                                                                                                                                                                                                                                                             |
| `wait`               | Reports what was merged so far and starts the watches of the pull requests that wait.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | the pull requests                                                                                                                                                                                                | a message; the watches                                                                                                                                          | nothing                                                                                                                                                                                                                          | `a watch reported -> start`; `the owner overruled a stop or a wait -> start`                                                                                                                                                                                                                                                                          |
| `report`             | Tells the owner what was merged, what waits, and what is stopped. Where the work of the unit is done, nothing is stopped, so the step offers no command and the program finishes the unit.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | the pull requests, the plans; git and the code host, for what `remove-worktree` left                                                                                                                             | a message                                                                                                                                                       | nothing                                                                                                                                                                                                                          | `the owner overruled a stop or a wait -> start`; `otherwise -> ends`                                                                                                                                                                                                                                                                                  |

- Input: the `reviewed` work items of one unit, which the `start` names.
- Output: each work item `merged`, its tickets closed, the worktrees and the
  branches gone. A worktree or a branch that `remove-worktree` may not remove,
  and a pushed branch that the host refuses to delete, stays, and `report`
  names it. A branch that is gone already needs nothing.
- Handover: to `build` after `withdraw-approval`, and else none, because
  the merge is the last stage.
- Record [0040](adr/0040-the-work-items-of-a-unit-form-one-stack.md) says when
  a pull request is ready to be merged, and how one goes ahead of another.
- A session lets a work item go ahead at `queue` or at `fix-failed-checks`, and
  the run then goes to `wait`. Where the one below only waits a short time, such
  as for CI, the session decides whether going ahead is worth it, because each
  rebase costs minutes.
- `fix-failed-checks` offers the way to `withdraw-approval` only when no reviewed
  work item can still go ahead and be merged. By then each of them is merged, or its
  rebase ended in a red CI or a fault. While the rebased ones wait for CI or for their
  follow-up read, the session takes the way to `wait`.
- A work item that was rebased onto a changed one is ready again when its CI is
  green, no follow-up read has to run and no finding of one is open. The session has
  the read made at `queue` or at `fix-failed-checks`. A repair that the read asks for
  goes the way of a failed check, by `a follow-up read found a fault`. After a
  rebase that was made only because the base branch moved, the merge relies on CI.
- A small repair needs no new review, and the work item stays `reviewed`.
  For a complicated one the work item goes back to `approved`, because the
  approval of its plan still stands, and the owner reviews the pull request
  again after the build's repair.
- The comments of a reviewer arrive while the merge runs, because the build
  asks for them last. A pull request whose reviewer was asked waits for their
  review, also where the host requires none. A request for changes stops it
  until the change is made and the reviewer is asked again, and from then on it
  waits for the new review. The owner may overrule the stop and the wait in
  their own words. A plain comment is only shown. A requested change that the
  session or the owner takes over goes the way of a failed check: the
  merge makes a small one itself at `fix-failed-checks`, and a complicated one
  goes back to the build.
- After `withdraw-approval` the whole unit waits for the build, also its
  other pull requests. Those that were ready are merged by then, because
  the run takes `merge-pull-request` before `fix-failed-checks`. Each one that waited only for
  its place in the order was rebased at `fix-failed-checks` and is merged too,
  unless its rebase met a red CI or a fault. One that still waits for a reviewer
  waits with the unit. The merge that follows the repair takes up the rest.
- `start` leads to `queue`, except where a pull request was merged and
  `complete` has not run for its work item, as the next point says.
- `complete` has no guard, so every work item whose pull request was merged reaches it, whichever
  of the steps before it are skipped. A work item is `merged` only there. Until
  then its pull request counts as merged, as the row of `merge-pull-request` says, and the work
  item is still in flight. Where a run ends in between, `start` prints the last
  step that the unit's events hold for that work item again. The event of a step
  says that its text was given and not that its work was done. Both `start` and
  `merge-pull-request` read the pull request again, so `complete` never writes `merged` for a
  pull request that is still open.
- The merge asks no question about a finding of a check. Those are settled in
  the build. A finding of the follow-up read after a rebase in the merge is the
  exception, and it is asked at `queue` or at `fix-failed-checks`. That read has
  to run where a repair puts the branches above it back on top, and where a work item goes
  ahead
  ([0018](adr/0018-the-stages-run-the-checks-that-a-measurement-kept.md)).

### The handover

The handover is one step, defined once and used wherever one stage leads to
another, also from the merge back to the build and from the build to the
merge after a repair. It always starts a fresh session where the agent can
hand over.

| Step       | Does                                                                                                                                                                                                                                                                                                                                         | Reads            | Writes                                                                | Asks the owner | Transitions                                                                                |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------- | --------------------------------------------------------------------- | -------------- | ------------------------------------------------------------------------------------------ |
| `handover` | Has the session check that each fact that a later stage needs stands in the file of the unit where that stage reads it, write what is missing, and then write a handover note for the next session. It then starts the next stage with the unit's `--work-unit`, in a fresh session where the agent can hand over, and else in the same one. | the unit's files | the unit's files; the handover note; the unit goes to the new session | nothing        | none: the text ends with the next stage's `start`, which names the unit with `--work-unit` |

A step writes a fact that a later stage needs into the file where that stage
reads it as soon as it learns the fact, because a session can be cleared
before the stage ends. A decision of the owner is such a fact, and so is an
answer that the session gave itself, marked as its own. Where the file is a plan
that the owner approved, the fact is marked as added after the approval. The
answers in the seed's `clarify`, the owner's and the session's own, are the one
exception. The session keeps them in its context until `brief` writes the file
(owner, 2026-12-27, for the owner's answers).

The next session reads the handover note as its first prompt. The note says
which files of the unit to read first, which decisions of the owner the next
stage builds on, which views turned out to be wrong, and where the talk with
the owner stands. The decisions and the wrong views stand in the unit's file
too, a wrong view beside the decision that replaced it. After
`withdraw-approval` the note also says what failed or what a reviewer asked
for, and why. A session without the note finds that out from the failed check,
from the reviewer's comment, or by a rebase that meets the same conflict.
Where the talk with the owner stands, it reads in the unit's messages and
their replies. No other fact stands only in the note, because a session that
was cleared, or that the owner starts by hand, gets none.

What only one boundary needs is done in the last step of the stage before it.
The seed completes the brief in `brief`. The build's `report` writes into each
`<work-item>-review.md` where that review and the owner's remarks on it
stand, because the retrospective reads them.

## The questions to the owner

The tables of this document name each question that a step can meet. The session
first looks for the answer. It answers what it is confident of and reports that to
the owner, and asks the rest
([0032](adr/0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)).
The tables below mark the questions that only the owner answers. A session asks
those also where it is confident. It also asks before any other answer that
deviates from what the owner decided or approved, except a small deviation from an
approved plan, which it makes and reports.

A question is asked once, at the step that the tables below name. Where a
row names two steps, a case reaches one of them: a run of the seed starts
at `intake` or at `backlog`, a milestone is met at one step, and a red base
is met in the build or in the merge.

The answer to a setting that a step finds missing is kept for the repository,
so no later unit asks again (owner, 2026-12-25). This holds for a value that the
session found itself too. It tells the owner that value before it records it. A
value for one unit comes from the owner's words at the start, or from a question of
the seed about that unit, such as its base branch. Such a question is about that
unit alone, so its answer goes into `brief.md`. A model is settled at `setup` and
kept in the owner's settings file.

An answer on how the owner works in the repository that is no setting goes
into the local note, by the step that got it, so that no later unit asks it
again. The introduction to a run therefore names the path of the note, and a
session reads the note before it asks. An answer about this unit alone goes
into its brief or its plan, and a remark that asks for a change of a rule goes
to `rule-change`. Where an answer departs from the note, the session asks
whether the note changes or the answer holds for this unit alone.

The owner may also change how a unit runs, in their own words, such as by
leaving out the review of some of its pull requests (owner, 2026-12-27). The
session does so without a question. Where the instruction concerns a later step
or stage, it goes into `brief.md`, which a session reads for it when it starts
or picks up a stage
([0010](adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).

### Settings

A setting has a scope. Where two scopes give a value, the narrower one
wins: the work item, then the unit, then the repository, then the owner.

| Scope      | Kept in                                   |
| ---------- | ----------------------------------------- |
| owner      | the owner's settings file                 |
| repository | `.katai/config.yaml` of its main worktree |
| unit       | `brief.md`                                |
| work item  | the header of its plan                    |

Each stage declares the typed settings that it reads. `start` checks
those that the table gives as settled at `setup`, and runs `setup` first
where one of them is missing at every scope. A setting that a step only
finds it needs in the middle of a stage is settled at that step, with the
`missing-setting` template, and `start` does not check it. The step then
prints this template in place of its own text, and its only transition leads
back to itself. The session records the setting and then calls the step
again, by the command that the step printed. That second call prints the
step's own text. It adds no line to the unit's log, because the run is at this
step already and the step printed that call.

| Setting                                                                             | Key                                                                                               | Type                                                                 | Scopes                      | Settled at                                                                                                                           | Read by                                        |
| ----------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------- |
| the model of each role of a subagent                                                | `explore_model`, `trace_model`, `judge_model`, `developer_model`                                  | a model and an optional effort, as `opus high`                       | owner                       | `setup`                                                                                                                              | every stage that starts a subagent of the role |
| the base branch                                                                     | `base_branch`                                                                                     | a branch                                                             | repository, unit, work item | `setup`; seed `clarify` for a unit; set by plan `draft` for a work item                                                              | plan, build, merge                             |
| the merge style                                                                     | `merge_style`                                                                                     | `squash`, `fast-forward`, `merge-commit`, or `skill`                 | repository                  | `setup`                                                                                                                              | build, merge                                   |
| who checks a pull request                                                           | `ci_provider`                                                                                     | `github`, `local` for checks that the agent runs, `skill`, or `none` | repository                  | `setup`                                                                                                                              | build, merge                                   |
| how the CI is started                                                               | `ci_trigger_instructions`                                                                         | prose                                                                | repository                  | build `implement` or merge `trigger-ci`, where it has to start the CI                                                                | build, merge                                   |
| where the tickets are                                                               | `ticket_tracker`                                                                                  | `github`, `skill`, `other` for another tracker, or `none`            | repository                  | `setup`                                                                                                                              | seed, plan, build, merge                       |
| whether a met milestone is closed                                                   | `milestone_close_policy`                                                                          | `always`, `ask`, or `never`                                          | repository                  | `setup`                                                                                                                              | seed, merge                                    |
| the reviewer, the form of names, the text of a pull request, the checks of a commit | `pull_request_reviewer`, `git_naming_convention`, `pull_request_body_format`, `pre_commit_checks` | prose                                                                | repository                  | `setup`                                                                                                                              | plan, build, merge                             |
| the skill that takes a tracker, pull-request, CI or merge step                      | `ticket_tracker_skill`, `pull_request_skill`, `ci_skill`, `merge_skill`                           | a skill, or `none`                                                   | repository, unit            | `setup`; seed `intake` for a unit, from the skill that the owner's words name; a step that finds the word `skill` and no skill named | seed, plan, build, merge                       |
| the order of the milestones                                                         | `milestone_order`                                                                                 | prose                                                                | repository                  | seed `backlog`                                                                                                                       | seed                                           |

- The base branch of a work item is the branch that its pull request
  targets. A work item that stands above another one in the stack has the branch of
  that one as its base until that one is merged. This also holds where it does not
  need the code of that one
  ([0040](adr/0040-the-work-items-of-a-unit-form-one-stack.md)). The branch
  that a unit ends in is the base branch of the unit, else of the repository.
- The merge style is a setting of the repository. No step asks for it per
  work item.
- A value of the wrong type, or at a scope that the setting may not have, is
  an error, and no wider scope is asked in its place.
- Every repository has an answer to a setting that is settled at `setup`,
  because `start` runs `setup` as long as the setting is missing. Where the
  repository has nothing, the answer says so, as `none` or, in prose,
  "nobody".
- A skill that is named for a kind of step takes that step, whatever the word
  of the merge style, the CI or the ticket tracker says. The word `skill`
  says that the repository has no way of its own. A step that finds the word
  `skill` and no skill named has the session settle which one, with the
  `missing-setting` template.
- The word `other` says that the tickets are in a tracker other than GitHub
  and that no step asks for a skill. Where no skill is named, `close-ticket`
  reports such a ticket and leaves it open.
- A model is missing where the owner's settings give none for the agent of the
  calling session. An owner who wants the subagents of a role to run on the
  model of the session answers `session`.

### Questions about a unit

| Question                                                  | Step                         | Asked                                                                                                                                                             |
| --------------------------------------------------------- | ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| whether the owner's words name work in flight or new work | seed `intake`                | once per run, where the words fit both                                                                                                                            |
| which skill the owner's words name                        | seed `intake`                | once per run, where they name two; the answer holds for the unit                                                                                                  |
| what to work on                                           | seed `intake` or `backlog`   | once per run, where nothing is typed and nothing is in flight, or where `backlog` finds nothing                                                                   |
| which candidates form the unit                            | seed `select`                | once per unit; only the owner answers it                                                                                                                          |
| the title and the ask of a ticket that cannot be read     | seed `research`              | per ticket                                                                                                                                                        |
| the design choices of the work                            | seed `clarify`               | once per unit, one question per choice                                                                                                                            |
| what the planner is unsure of                             | plan `clarify`               | per unit, before the plans, after each pass of the checks at `verify`, where `names` finds the design in doubt, and where `review` ends with `a question is open` |
| the plan review                                           | plan `review`                | once per unit, and again after changes that the owner asked for; only the owner answers it                                                                        |
| which lessons to keep                                     | retrospective `select`       | once per unit; only the owner answers it, and the step recommends nothing                                                                                         |
| whether the local note changes                            | the step that got the answer | where an answer departs from the note                                                                                                                             |

### Questions about a work item or a pull request

| Question                                                                                                                                                | Step                                                                                                                     | Asked                                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| what to do with changes in a worktree that no commit holds                                                                                              | build `implement`                                                                                                        | once per worktree that has such changes; only the owner answers it                                                                                                                      |
| a deviation that changes the design of the plan, a reason that the session would have to invent, or a fake of a subsystem that no row of the plan names | build `implement`                                                                                                        | per case, before the commit; only the owner answers it                                                                                                                                  |
| the findings of the checks that only the owner can settle, which the session closes as `question`                                                       | build `implement`. For a finding of the follow-up read after a rebase in the merge: merge `queue` or `fix-failed-checks` | one message per work item; only the owner answers it                                                                                                                                    |
| a red base, an outage, a rebase that conflicts                                                                                                          | build `implement`, merge `fix-failed-checks`; for a rebase that conflicts, also merge `queue` and `merge-pull-request`   | per case                                                                                                                                                                                |
| what to do with another reviewer's comment                                                                                                              | build `review`, merge `queue`                                                                                            | per comment before the review is shown, and in the merge per request for changes; only the owner refuses a request for changes                                                          |
| the review of the pull request                                                                                                                          | build `review`                                                                                                           | once per pull request, again after changes that the owner asked for, and again after a repair for which the merge or the build withdrew the owner's approval; only the owner answers it |
| whether to close a met milestone, where the setting says to ask                                                                                         | seed `backlog`, merge `close-milestone`                                                                                  | per milestone, at the step that meets it; only the owner answers it                                                                                                                     |

The owner is never asked whether to merge. They may overrule a pull request
that is stopped or that waits for a reviewer, in their own words, at `queue`,
`wait` and `report` of the merge.
