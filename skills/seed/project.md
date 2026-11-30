# Seed the project

The project seed runs once in a repository, before its first unit. It asks
the owner how the repository is worked and writes the answers into the
local note, so that every unit seeded later finds them there.

`repo_state.py --note` ends its output with the line `project seed:
required` where the main checkout has no `.katai/AGENTS.md` and no
`.claude/AGENTS.md`, where an earlier version of katai kept the note. On
that line the stage loads `kt:seed`, and the seed reads this file and runs
it alone this turn. It seeds no unit, writes no seed report and follows none
of the instructions of the stage's own skill. A skill that the owner's
argument names is invoked for the unit that the next run seeds, so the
project seed does not load it and asks each value as if the owner had
invoked no skill.

The project seed writes two things. First it adds the line `.katai/` to
`<main checkout>/.git/info/exclude`, and then it writes the note,
`<main checkout>/.katai/AGENTS.md`, as `kt:workflow`, "The local note",
says. It makes no commit and changes no tracked file. Its inputs are the
printed lines, the instruction files, the owner's own configuration and
the session's skill listing, and the files that a value's recommendation
names, such as the CI files of the `ci:` line and the pull-request
template. It reads no code, because the seed of each unit reads the code
that the unit touches.

## The values

The project seed puts each value of `challenge.md`, "The values asked
once", to the owner, except the two that only a unit raises: who outside
the repository uses its code, and a step skill of a unit that differs from
the note's. The source of a value decides how it is put:

- An instruction file or the owner's own configuration states the value.
  The owner has settled the value already, so the project seed does not
  ask it, and the note gets no sentence for it.
- A printed line of history suggests the value, such as the `merge:`,
  `approvals:`, `recent:`, `ci:` and `release candidates:` lines, or the
  `milestones:`, `issues:` and `item keys:` lines of the tracker.
  The question names that reading and recommends it, and the owner
  confirms or corrects it.
- Nothing gives the value. The project seed asks it with the choices that
  `challenge.md` gives it.

## How to ask

Ask as `challenge.md`, "How to ask", says, one round per subject. The
values make two subjects here, so the project seed asks in two rounds. The
first round asks how the repository is worked, the folder included. The
second round asks which of the owner's skills takes each step.

## The note

Write one plain sentence per answer as the answer comes, a confirmation
and a "no" included, such as "`ci-runner` takes CI here." or "`.katai/`
stays in the local exclude file only." Each sentence is a workflow fact
(`kt:workflow`, "Where a fact goes"), so no answer goes into a tracked
file.

## The end

The turn ends with one message: the note's path, one line per sentence
written, and the command for the owner to type again, `/kt:start
<argument>` or `/kt:start-next <argument>`, with the owner's argument word
for word, or with none where the owner gave none. That run does what the
command does in a repository with a note. Where the argument is empty or
names plans in flight, it reports where those plans stand. Otherwise it
seeds the unit, whose seed asks only what the note still lacks.

Correct: the merged pull requests carry checks, and the description of one
of the owner's skills says that it runs that CI. The project seed
recommends that skill for CI, and asks nothing about the base, which the
root `AGENTS.md` names.

Incorrect: the project seed writes a step skill into the root `AGENTS.md`.
Or: it seeds the unit in the same turn.
