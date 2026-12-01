# 0011. A stage reads the rules it acts on, and each rule has one home

Date: 2026-11-29

## Context

Every stage, the seed and both passes of the postmortem loaded
`skills/workflow/SKILL.md` whole, 563 lines, although `/kt:start` with no
argument and the postmortem act on a third of it. A plan stage read 2350
lines of katai text before it read the repository, and a build stage 2591,
or 2757 where it also read `checks.md`.

The same sentence stood in several files. The sentence that hands a step to
a skill stood in ten places, the sentence that says how to ask the owner in
eight, and "`owner: unknown` reads as shared" in six. A stage that loads
`kt:workflow` read each copy twice.

The read list of the plan and build stages left out rule files that their
work is audited against. The build wrote comments and names and read
neither `comments.md` nor `names.md`, and its audit then cited rule numbers
of those files. The guide's table told the plan stage to read
`narrative.md` before it sketches, and the plan's work is audited against
`code.md`, `names.md` and `tests.md`.

The build stage restated the procedure of `checks.md` with its own step
numbers, so "step 5" meant the audit in one file and the closing of the
readers' stops in the other.

## Decision

`skills/workflow/SKILL.md` holds what every stage reads: the owner, units and
issues, the printed lines, the plans, the three things that hold without a
read of `rule-changes.md`, asking and reviews, the output and the
lifecycle. Three side files beside it hold what only some stages act on, and
the list at the top of `SKILL.md` says which stage reads each:

- `in-flight.md`, "In flight and leftovers": `/kt:start` and
  `/kt:start-next`.
- `branches-and-steps.md`, "Branches and commits", "The tracker" and
  "Handing a step to a skill": `/kt:start-next`, the seed and the plan,
  build and merge stages.
- `names-and-facts.md`, "Names", "Where a fact goes" and "The local note":
  the seed and the plan stage, and any stage before it writes a workflow
  fact.

Each stage names the side files it reads in its first paragraph, by a path
that Claude Code writes in when it loads the stage.

A rule has one home. Where a stage loads the home, its text names the
section instead of copying the rule, such as "This is the tracker step of
`kt:workflow`, "Handing a step to a skill"." A copy stays only where its
reader acts without having loaded the home: the sentence that says how to
ask the owner stays in "Who writes" of `kt:standards`, which sessions
outside the stages load without `kt:workflow`, and the three things of
"Lessons and rule changes" stay in `kt:workflow`, because they hold in every
stage without a read of `rule-changes.md`.

An author reads each rule file that its work is held to, before the first
work of that subject, and no file more. "What a stage reads" in
`skills/kt-standards/SKILL.md` is the one read list, and the stage texts name
it:

- The plan stage, before it writes the first plan: `comments.md`,
  `prose.md`, `narrative.md`, `names.md`, `code.md`, `tests.md` and
  `placement.md`. Its audits hold the Design to `code.md` and `names.md`
  and the Tests part to `tests.md`, its step check holds the sketches to
  the numbering of `comments.md`, and the build's audit later holds the
  plan's claims to the cut pass of `narrative.md`. `narrative.md` also
  holds the levels, the plan table, the sizes and the examples in
  pseudocode, which are what a sketch is.
- The build stage, before the first commit of the session: every rule
  file, `narrative-languages.md` included, because its commits carry code,
  tests, comments and documents and its audits hold them to each file. It
  reads `checks.md` after the last code commit of its first issue.
- The seed, before it shapes the first issue: rules 13 to 18 and the
  section on pieces of `code.md`, whose table its Existing pieces section
  holds (record 0013).
- A reader reads what its task names. `kt:attack-plan` reads rules 13 to
  18 and the section on pieces of `code.md`, whose terms the plan's table
  uses.

`checks.md` holds the one procedure of the checks after a change, with the
one numbering. The build stage reads it and adds only what is its own:
where each answer is saved, the line that records how each finding was
closed, the forms of the commits of the checks, how the sections of the
audit are closed, when the owner is asked, and that the push waits until
every check has run.

The examples of `narrative.md` in languages moved into
`skills/kt-standards/narrative-languages.md`, which the build and the audit
read and the plan does not, because the plan sketches in pseudocode. The
repair of existing code and documents moved into
`skills/kt-standards/repair.md`, and the reconciling of a change against its
plan into `skills/kt-standards/tasks/audit-reconcile.md`, because no stage
repairs and only the audit reconciles.

## Rejected alternatives

- The build keeps the procedure, and `checks.md` refers to the build stage.
  The repair of existing code and sessions outside the stages follow
  `checks.md` without a stage, and they would have to read a stage's text.
- One side file per section of `kt:workflow`. Each stage would open more
  files for no fewer lines.
- A copy of a shared rule in each stage that uses it, at the point of use.
  Record 0003 rejected a rule in each stage skill, because the copies say
  the same in each, and a change to one of them becomes an edit in many
  files.
- The plan stage reads the whole of `narrative.md` as before. Its examples
  in languages are of code that the build writes, and the plan sketches in
  pseudocode.
- The plan stage reads no part of `narrative.md`. A plan would then lose
  the rule that a bare function gets a doc comment only where the
  language's convention wants one, the plan table that Hard limit 2 of the
  guide names, and the examples of the shapes it sketches.
- Every stage reads every rule file. Record 0005 rejected an audit run that
  reads every rule file, because its rows would be harder to close. The
  build reads every rule file as the author of all that its audits judge,
  and the plan, whose work is judged against fewer, reads fewer.
- Cutting the examples of the rule files to save lines. An example carries
  a distinction that the rule's sentence does not.
- Splitting `kt-github` into side files. It is loaded outside the stages by
  its description, and its section names are cited outside katai.

## Consequences

Measured as the lines of katai text a stage is told to read in a normal
run, at the commit of this record: `/kt:start` with no argument 704 to 500,
`/kt:plan` 2350 to 2294, `/kt:build` with `checks.md` 2757 to 2685,
`/kt:merge` about 1375 to 1260, and a postmortem pass 1026 to 782. In
bytes, which is closer to what a session pays, `kt:workflow` as every stage
reads it fell from 43 to 18 kilobytes, the plan stage by 5 percent and the
build stage by 8 percent.

The plan and the build read more rule files than before: `comments.md`,
`prose.md` and `names.md`, 224 lines, which their work is held to. That
cost is the reason their totals fell little. The seed reads all of
`kt:workflow` but `in-flight.md` for its own work, and its total stayed
near the same in lines.

A stage that skips a side file its text names misses the rules in it. The
first paragraph of each stage names the files, and the list at the top of
`kt:workflow` names who reads each.
