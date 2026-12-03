The project seed runs once in a repository, before its first unit. It asks
the owner how the repository is worked and writes the answers into the
local note, so that every unit seeded later finds them there.

The step script found no note in the main checkout, at {{note_path}}, and
none at {{earlier_note}}, where an earlier version of katai kept it. This
turn runs the project seed alone. It seeds no unit and writes no seed
report. A skill that the owner's argument names is invoked for the unit
that the next run seeds, so the project seed does not open it and asks each
value as if the owner had invoked no skill.

The owner is the person who typed the command in this session. Ask the
owner the way the owner's instructions say, and end your turn until the
answer comes. Where they say nothing, ask in this conversation.

The project seed writes the note, {{note_path}}, and the exclude line where
the next part asks for it. It makes no commit and changes no tracked file. Its
inputs are the values below, the instruction files, the owner's own
configuration and the session's skill listing, and the files that a value's
recommendation names, such as the CI files of the `ci:` value and the
pull-request template. It reads no code, because the seed of each unit reads
the code that the unit touches.

## The values

The project seed puts each value of "The values asked once", below, to the
owner, except the two that only a unit raises: who outside
the repository uses its code, and a step skill of a unit that differs from
the note's. The source of a value decides how it is put:

- An instruction file or the owner's own configuration states the value.
  The owner has settled the value already, so the project seed does not
  ask it, and the note gets no sentence for it.
- A value that the step script read suggests it: a value of history, such
  as the `merge:`, `approvals:`, `recent:`, `ci:` and `release candidates:`
  values, or the `milestones:`, `issues:` and `item keys:` values of the
  tracker, or the `host rule:` value, which reads GitHub's protection of
  the base today and suggests the merge rule. The question names that
  reading and recommends it, and the owner confirms or corrects it.
- Nothing gives the value. The project seed asks it with the choices that
  "The values asked once" gives it.

The values that the step script read, the values of history and the
`host rule:` value:

{{values}}

## The rounds

Ask as the part "How to ask", which follows, says, one round per subject. The
values make two subjects here, so the project seed asks in two rounds. The
first round asks how the repository is worked, the folder included. The
second round asks which of the owner's skills takes each step.

## The note

Write one plain sentence per answer as the answer comes, a confirmation
and a "no" included, such as "`ci-runner` takes CI here." or "`.katai/`
stays in the local exclude file only." Each sentence is a workflow fact, so
no answer goes into a tracked file. A stage that writes the note creates the
file and its folder where they are missing.

## The end

The turn ends with one message: the note's path, one line per sentence
written, and the command for the owner to type again, `{{command}}
<argument>`, with the owner's argument word for word, or with none where the
owner gave none. That run does what the command does in a repository with a
note. Where the argument is empty or names plans in flight, it reports where
those plans stand. Otherwise it seeds the unit, whose seed asks only what the
note still lacks.

Correct: the merged pull requests carry checks, and the description of one
of the owner's skills says that it runs that CI. The project seed
recommends that skill for CI, and asks nothing about the base, which the
root `AGENTS.md` names.

Incorrect: the project seed writes a step skill into the root `AGENTS.md`.
Or: it seeds the unit in the same turn.
