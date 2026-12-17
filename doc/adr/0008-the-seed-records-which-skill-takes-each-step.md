# 0008. The owner names a skill at the start, and the seed records which skill takes each step

Date: 2026-11-29

## Context

The owner chooses a way of working for a task by naming it with the command
that starts the work, such as
`/kt:start fix the retry bug. use the X workflow`. The start stage read
those words as part of the description, and no later stage saw them. A
plan, build or merge stage in a cleared session had no line that named the
skill.

Each stage also chose again, from the skill descriptions of its own
session, which skill takes the tracker, the pull requests, CI and the merge.
Two stages of one unit could read the same descriptions differently, and a
tie between two skills was asked in each stage that met it. A skill that
took a step was given the names of katai's plan header lines, so it had to
know katai's files.

## Decision

Words in the argument of `kt-start` or `kt-start-next` that name a way of
working invoke a skill for the unit. The stage matches them against the
skill listing, names the skill as the listing does, and reports it to the
step script with `--invoked`. The seed opens that skill to read its forms of
names and the values it gives, and runs none of its steps.

The seed decides once for the unit which skill takes each of the four steps,
in the order that [0007](0007-katai-holds-its-github-skill.md) fixes. That
order ranks a step skill that the local note records below the skill the
owner invoked and above katai's defaults, as
[0015](0015-the-project-seed-runs-before-the-first-unit.md) decides. The
seed report's `invoked:` and `steps:` lines record the invoked skill and the
decision, and each plan copies them as its `Invoked:` and `Steps:` header
lines. A later stage reads the `steps:` line and decides nothing again from
the descriptions. A tie is asked once, at the seed, and its answer goes into
the local note.

A stage hands a step with its values in words: the ticket, the branch, the
base, the title, the lines it lands on, the reviewer. The skill needs no
katai file, header line or command. The seed writes no rule of the invoked
skill into the local note or an instruction file, because the next unit may
run without that skill.

## Rejected alternatives

- Binding a skill to a repository by its origin in the owner's
  configuration. It invokes the whole skill for every task there, also
  where the owner did not name it. The step skills of the local note are
  the owner's answers per step, and a unit whose skill for a step differs
  from the note's says so and asks whether the note changes, as
  [0015](0015-the-project-seed-runs-before-the-first-unit.md) decides.
- Asking for the way of working in each stage. The owner names it once, at
  the start, and a cleared session would ask again.
- Recording only the invoked skill, and letting each stage pick the steps
  from the descriptions. Each session reads the descriptions again, and two
  readings can differ.
- Handing a step with the names of the plan's header lines. The skill would
  have to know katai's plan, and a rename in katai would break it with no
  check that sees it.

## Consequences

Each plan has two header lines more. A stage in a cleared session hands
each step to the skill its line names, and stops where the session does not
list that skill.

An outside skill that takes steps from a stage needs a way to run one step
with values it is given, and needs to know nothing of katai.

The answer to a tie goes into the local note, so the next unit does not
ask it again.
