# 0015. The project seed runs before the first unit, and the note records the owner's step skills

Date: 2026-11-30

## Context

Before this change, the seed of each unit asked the owner each value of
the repository that nothing settled, such as the merge style or how items
are made. It asked them in its challenge round, the round of questions it
puts to the owner before its report, and wrote the answers into the local
note ([0009](0009-what-a-stage-learns-goes-by-its-kind.md)). A value that the
history of the repository suggested, such as the merge style of the last
merged pull requests or the forms of their names, was taken without a
question, so the owner never saw a wrong reading.

The seed decided for each unit which skill takes the tracker, the pull
requests, CI and the merge
([0008](0008-the-seed-records-which-skill-takes-each-step.md)), and the next
unit decided again. The note was hidden from git by the line
`.katai/AGENTS.md` in the exclude file
([0014](0014-only-the-seed-reads-the-local-note.md)), and the script read
only that file, so a `.gitignore` line printed `(excluded no)`.

The owner asked for a project seed on the first start in a repository
without `.katai/`, which records which of the owner's skills takes each
step, offers a `.gitignore` entry with a commit, and names nothing of the
owner's own tools.

## Decision

- `repo_state.py --note` ends its output with the line
  `project seed: required` where the main checkout has no note and no
  earlier note. The marker is the file `.katai/AGENTS.md`, because an
  empty folder records no fact. The script decides when a project seed
  runs, so no stage judges it (owner, 2026-11-30). The line comes only with
  `--note`, after every other line, so the plan, build and merge stages
  never see it.
- On that line the stage loads `kt:seed`, and the seed runs
  `skills/seed/project.md` alone that turn. It writes the exclude line and
  the note, seeds no unit and ends with the command to type again.
- `skills/seed/challenge.md`, "The values asked once", is the one list of
  the values of a repository. The project seed asks each of them except
  the two that only a unit raises: who outside the repository uses its
  code, and a unit's step skill that differs from the note's. A unit's
  seed asks each value that the note lacks and nothing else settles, so a
  repository with an earlier note, a note from before this change or a
  project seed cut short still gets every value asked.
- The project seed confirms each value that history suggests, asks each
  value that nothing settles, and does not ask a value an instruction file
  states (owner, 2026-11-30).
- The note records which of the owner's skills takes each step here. The
  recorded skill gives way to a skill the owner invoked and wins over
  katai's defaults. A unit that uses another skill for a step says so and
  asks whether the note changes (owner, 2026-11-30).
- A skill whose description runs a whole way of working end to end, such
  as one that takes an item from its creation to its merge, is offered for
  no step, because the owner invokes such a skill by words for one unit.
- The exclude line is `.katai/`, written in every repository. The project
  seed asks whether `.katai/` also goes into the tracked `.gitignore`. A
  yes lands as a `chore` commit, the first of the next unit's first pull
  request (owner, 2026-11-30). The seed adds that commit only where the
  tracked `.gitignore` lacks the line and no plan of a unit that has not
  merged yet adds it.
- The script asks git with `git check-ignore` whether it ignores the note
  in the main checkout, so the exclude file, a `.gitignore` line and the
  global excludes all count.

## Rejected alternatives

- Always a `.gitignore` line. It puts katai's name into a file that other
  people keep.
- The exclude line only. It drops the owner's ask for a `.gitignore`
  entry.
- A pull request of its own for the `.gitignore` line, at once. It runs
  outside the stages and their checks.
- A push of the line onto the base. It skips review.
- A stop line in every stage where no note exists. It would stop
  `/kt:build` of a plan made before this change.
- Parsing `.gitignore` in the script. It repeats the pattern rules of git,
  which `git check-ignore` applies.
- Asking only the values that nothing settles. A guess from history would
  still reach every unit unseen.
- Confirming every value. It asks what the owner's own files already say.
- Step skills per unit only. The owner names the same skills again in
  every unit.
- A default way of working for every unit. It overrides the rule of
  [0008](0008-the-seed-records-which-skill-takes-each-step.md) that a whole
  workflow is invoked by words. That record rejects a binding of a skill by
  the origin of the repository, because it invokes the skill also where the
  owner did not name it. The note binds one skill per step, on the owner's
  own answer per step, and a unit that differs says so.
- The stage text deciding when the project seed runs. Each stage could
  judge it differently.
- The folder `.katai/` as the marker. An empty folder left by a failed run
  would count as seeded.
- A skill of its own for the project seed. It adds a skill, and its list
  of values would move away from the unit seed, which asks from the same
  list.

## Consequences

The first start in a repository needs the command a second time. A
repository with an earlier note, or with a note from before this change,
gets the values its note lacks from its next unit's seed. It runs no project
seed, so its units confirm no guess from history and ask only what nothing
settles. A plan made before this change still builds, because the plan,
build and merge stages do not pass `--note`.

A recorded step skill that the session's skill listing no longer holds
stops the unit at its seed until the owner answers whether the note
changes. Where the owner keeps the note, the unit's `steps:` line names
the skill that the order gives without the note's.
