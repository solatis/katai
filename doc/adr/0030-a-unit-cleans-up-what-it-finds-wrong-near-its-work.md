# 0030. A unit cleans up what it finds wrong near its work

Date: 2026-12-27

## Context

A session that works on a unit reads existing code, comments, documents and
tickets, and some of them are wrong: a comment that the code contradicts, a
name that does not say what the thing is or does, two copies of one function.

The first katai held code and tests to the lines that a change adds or
rewrites, and in a repository that other people work in also comments and
documents. A finding on any other line was declined as "outside the change",
and a poor name in existing code was a sentence in a report. A repair of
existing files ran only when the owner asked for it, and it changed comments
and documents but no code. So the next unit could meet the same defect again.

The owner asked for the opposite: the workflow "needs to ensure it always
leaves the codebase in a better shape than it previously was", and "needs to
be eager to tackle (small) issues that don't directly fall into scope but
need to be fixed regardless. that's what a senior engineer would do". On who
decides, the owner wrote that it "can ask the user for confirmation on the
proposed changes. These can be things like renames, small refactorings, etc."
(owner, 2026-12-27).

## Decision

- **A unit repairs the small defects that it finds near its work** (owner,
  2026-12-27). Such a repair is a cleanup. The defect was there before the
  unit, and the unit's own work can be done without the cleanup. It is one
  of these:
  - a comment or a document that is false or missing, or that a reader who has
    only the code cannot follow, also a line in the `AGENTS.md` that lists the
    files of a folder;
  - a name that does not say what the thing is or does, or a second name for
    a thing that already has one: "it is ok to change other names, beyond the
    current scope, if it helps you make the current code quality better"
    (owner, 2026-12-25);
  - code that nothing reaches, or that repeats other code;
  - a function that has to be split or simplified before a reader can follow
    it;
  - a small error in what the program does, where it is certain what is
    right.
- **A cleanup is small**: one commit holds it, there is one right way to do
  it, and nobody outside the repository has to change anything. A larger
  defect becomes a ticket. Of one defect that a report had called a change of
  the design, the owner asked: "We want to file an issue for this and tackle
  it soon I assume?" (owner, 2026-12-27). Where an open ticket covers the
  defect already, it is added there, and defects of one kind share one ticket.
- **A defect that stands in the way of the unit's work is no cleanup.** Its
  repair is a work item of its own, on which the work item that needs it is
  stacked.
- **A ticket or a milestone whose text is no longer true is corrected too**,
  and a ticket of which nothing applies any more is closed. That is no
  cleanup, because no commit holds it.
- **Each entry names its evidence**, such as the line that contradicts the
  comment. These are no defects: a matter of taste, a name or a form that the
  owner or a rule of the repository settled, a mechanism that works and that
  the session would only have built in another way, and a weakness that nobody
  meets. Repeated code, and code that a reader cannot follow, are defects
  although they work.
- **A session does not search for defects.** It takes those that it meets in
  the files that it reads for the work. The code audit of a plan and of a
  change reports those in the files that it reads for its task. A defect that
  the session knows to occur in several places is repaired in all of them.
- **The owner confirms the cleanups with the plans.** The plan review lists
  each one with its place, what is wrong and what changes, and each ticket
  that katai would create or correct. An approval confirms the list, and a
  remark takes an entry out. No cleanup is a question of its own.
- **Each cleanup is a commit of its own** that holds nothing else, so that a
  reviewer can read it apart from the work and it can be taken back alone. It
  comes first in the first work item, in merge order, that changes one of
  its files. Where no work item changes them, it comes first in the work item
  that is merged first. So a cleanup is part of the pull request of the work and
  never a pull request of its own (owner, 2026-12-27), also where it changes
  what the program does.
- **A small defect that the build finds is cleaned up too**, in a commit
  after those of the plan. That is no deviation from the plan, so the build
  does not ask before the commit. The review of the pull request lists it
  before the diff, and the owner may have it taken out. A larger defect is
  listed there as a ticket to create.
- **Every repository is treated alike.** katai "should, by default, treat all
  projects equally and be equally eager to fix issues" (owner, 2026-12-27). It
  does not ask or guess whose a repository is. Only a rule that the repository
  states, its local note or an instruction of the owner can narrow what a unit
  cleans up there, such as to the files that the pull request changes already.
  A small defect that one of them keeps out is listed as a ticket to create.
- **In a repository that plans by milestones, the review shows each ticket to
  create with the milestone that it would get**, or with "none" and the reason.
- **The ticket of a larger defect is created after the approval**, and a
  ticket or a milestone whose text is no longer true is corrected then too, at
  the `report` of the stage whose review listed it. Where no ticket can be
  created, the message of `report` names the defect.
- **No defect that a stage noted is dropped in silence.** Each ends as a
  commit, as a ticket, as a line in the message of `report`, or as an entry
  that the owner took out. Such an entry stays in the list with that mark, so
  that no later step repairs it after all.
- **A finding of a check is never declined because its line lies outside the
  change.** It becomes a cleanup or a ticket, or it is declined for another
  reason.

What the unit's own work makes unused or false is no cleanup either. It is
part of the work and changes in the same pull request, such as code that the
work replaces, or a document that describes the old behavior.

## Rejected alternatives

Each was rejected by the session that wrote this record, except where the entry
names the owner.

- **A pull request of its own for the cleanups, or for those that change what
  the program does**, below the pull request of the work. Rejected by the owner
  (owner, 2026-12-27). It would keep the review of the work free of other
  changes, at the cost of one more review per unit.
- **Fewer cleanups in a repository that belongs to someone else**, where a
  colleague reviews the pull request against its ticket. Rejected by the owner
  (owner, 2026-12-27): katai's workflow should not know whose a repository is.
- **A finding outside the change stands in a report only**, as in the first
  katai. Nobody acts on a sentence in a report, so the defect stays and later
  code is written after its example.
- **A session of its own that cleans up now and then.** The defects gather
  until then, and that session has to read again what each unit had already
  read.
- **One question to the owner per cleanup.** Each question stops the session,
  and the owner has the plans to read anyway.
- **Every defect is repaired in the unit, whatever its size.** A large
  repair needs a design, and it would hold up the work that the owner asked
  for.
- **A search of the whole repository in every unit.** Its cost grows with the
  repository and not with the work.
- **Cleanups in the commits of the work itself.** The reviewer then cannot
  tell a rename from a change in what the program does.

## Consequences

- The plan review and the review of a pull request get longer by the list of
  the cleanups.
- A pull request can hold commits in files that have nothing to do with its
  ticket. Whoever reviews it on GitHub sees them there.
- What the cleanups cost in time was not measured. A unit in which the
  cleanups take longer than the work is the evidence to narrow "near its
  work".
- A cleanup of a name changes lines that another open branch may change too,
  so a rebase of that branch can meet a conflict.
- A ticket that the review shows with no milestone is found by the seed only
  after the owner gave it one, in a repository that plans by milestones.
