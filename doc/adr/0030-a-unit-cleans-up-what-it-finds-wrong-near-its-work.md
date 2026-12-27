# 0030. A unit cleans up what it finds wrong near its work

Date: 2026-12-27

## Context

A session that works on a unit reads existing code, comments, documents and
tickets, and some of them are wrong: a comment that the code contradicts, a
name that says something else than its thing, two copies of one function.
The first katai held a change to the lines that it touches. A finding on any
other line was declined as "outside the change", and a poor name in existing
code was a sentence in a report. The next unit met the same defect again.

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
  - a comment, a document or a row of an index that is false or missing;
  - a name that says something else than its thing, or a second name for a
    thing that has one;
  - code that nothing reaches, or that repeats other code;
  - a function that has to be split or simplified before a reader can follow
    it;
  - a small error in what the program does, where it is certain what is right;
  - a ticket or a milestone whose text is no longer true.
- **Each cleanup names its evidence**, such as the line that contradicts the
  comment. A matter of taste is no defect, and neither is a name or a form
  that the owner or a rule of the repository settled.
- **A session does not search for defects.** It takes those that it meets in
  the files that the unit reads or changes and in the documents that describe
  them.
- **A cleanup is small**: one commit holds it, there is one right way to do
  it, and nobody outside the repository has to change anything. A larger
  defect gets a ticket of its own. The owner asked of such a defect: "We want
  to file an issue for this and tackle it soon I assume?" (owner,
  2026-12-27). Where the repository has no tracker, the report of the stage
  names the defect.
- **The owner confirms the cleanups with the plans.** The plan review lists
  each one with its place, what is wrong and what changes, and each ticket
  that katai would create or correct. An approval confirms the list, and a
  remark takes an entry out. No cleanup is a question of its own.
- **Each cleanup is a commit of its own** that holds nothing else, so that a
  reviewer can read it apart from the work and it can be taken back alone. A
  cleanup in a file that a work item changes comes first in that work item.
  All others form one work item, which lands first, so that the rest of the
  unit builds on the clean code. A ticket is created or corrected after the
  approval, at the plan's `report`.
- **A defect that the build finds is cleaned up too**, in a commit after
  those of the plan. The review of the pull request lists it before the diff,
  and the owner may have it taken out. In a repository that is `shared`, the
  build does this only in files that the pull request changes already, and
  proposes a ticket for any other defect, because a colleague reviews the pull
  request against its ticket.
- **A row of a check is never declined because its line lies outside the
  change.** It becomes a cleanup or a ticket, or it is declined on another
  ground. The code audit of a plan and of a change also asks what is wrong
  beside the change.
- **No defect that a stage noted is dropped in silence.** The brief holds
  those of the seed, each plan holds those of its work item, and the review
  of a pull request holds those of the build. Each ends as a commit, as a
  ticket, or as an entry that the owner took out.

A piece of code that the unit's work replaces is no cleanup. Its end is part
of the work.

## Rejected alternatives

Each was rejected by the session that wrote this record.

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
- A unit can have one pull request more than its work needs.
- What the cleanups cost in time was not measured. A unit in which the
  cleanups take longer than the work is the evidence to narrow "near its
  work".
- A cleanup of a name changes lines that another open branch may change too,
  so that branch gets a conflict when it is put on top.
