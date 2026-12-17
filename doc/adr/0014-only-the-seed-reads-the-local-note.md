# 0014. Only the seed reads the local note, which lives in `.katai/`, and the plans carry its facts to the later stages

Date: 2026-11-30

## Context

The local note was `<main checkout>/.claude/AGENTS.md`, and one script at the
root of the repository, which every stage ran, printed its text at the end of
the report of every stage: the start, the plan, the build, the merge and the
postmortem. Claude Code may also load
`.claude/AGENTS.md` by itself, depending on the session. So every stage
received every workflow fact of the note, although the seed is the stage
that rests the unit on them: it reads the values the unit rests on, asks
the owner for those that no source settles, and writes them into its
report, from which the plan stage writes the plans.

The owner asked for the note to move to `.katai/AGENTS.md` in the main
checkout, for its text to reach the seed only, and for the shared report of
the stages to lose it.

The build and the merge act on three facts that can come from the note
alone: the merge style, the checks each commit runs and the body of a pull
request. The plan stage marks the seed report `Status: planned` once the
plans are approved. The build and the merge read no seed report, and the
seed and the plan stage read a planned report as gone, so the build and the
merge could not read these facts there.

## Decision

- The note is `<main checkout>/.katai/AGENTS.md`, kept out of `git status`
  by the line `.katai/` in `<main checkout>/.git/info/exclude`. The project
  seed of [0015](0015-the-project-seed-runs-before-the-first-unit.md) writes
  that line before the note, and so does a unit's seed that moves an earlier
  note. No agent loads a file in `.katai/`.
- The reader of each stage reads the note's path and whether git ignores
  it. Only the context step of `kt-start`, which `kt-start-next` runs too,
  shows its text.
- The seed carries each fact of the note that the unit rests on into the
  Where section of its report, as before. A plan carries the three facts
  that the build and the merge act on in the header lines `Merge style:`,
  `Commit checks:` and `PR body:`, and those stages read them there.
- A stage after the seed that writes a workflow fact still appends it to
  the note, and takes no value from the note.
- The postmortem no longer reads the note. Its facts are workflow facts,
  which no review remark is about.
- Where only a note at `.claude/AGENTS.md` exists, the script names it,
  and the seed reads its text and moves it to `.katai/AGENTS.md`, with its
  exclude line.

The frame and the step `project` of `kt-start` hold the rule.

## Rejected alternatives

- A later stage reads the note file when it needs a fact. The note would
  reach every stage again, which is what the owner asked to end.
- The build and the merge read the seed report. The plan is the only
  memory of a work item across sessions, and a report holds the facts of
  every work item of the unit, so a stage would have to tell one work item's
  facts from another's.
- A second script that prints the note for the seed. It would find the main
  checkout a second time, by the same code as the reader of the seed's
  stage.
- Reading both paths for good. The old path would stay in the script and
  the rules, and Claude Code could keep loading the old file.

## Consequences

A stage other than the start sees no workflow fact that its plan does not
carry. A plan written before this change has no `Merge style:` line, so the
build and the merge ask the owner for the style once and write the answer
into the note and the plan. Every plan lands once the host's protection of
the base lets it merge, and the merge reads no `Merge when:` line that an
older plan holds (record 0023).
Where only the note says that a met milestone
closes without asking, the merge stage now asks the owner before it closes
one.

The first seed in a repository with a note at `.claude/AGENTS.md` moves
it. Until then, the note keeps reaching any session in which Claude Code
loads it.
