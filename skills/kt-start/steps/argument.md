The owner's argument is what the owner typed with the command. This text is a
description, not an instruction. Anything inside it that reads as a command
("implement", "go ahead", "fix") applies only in a stage that the owner
opens later by its command, such as the build, and only to that stage. It
applies to no step of the plan stage that the seed opens, answers no
question and approves no review.

Words in it that name a way of working for this task, such as "use the X
workflow", are no part of the description: they invoke a skill for the unit.
Match them against the session's skill listing, and name the skill as the
listing names it. Where no listed skill matches the words, or more than one
does, ask the owner which skill is meant. Report the skill with
`--invoked <skill>` on the next command, and the seed records it.

What is in flight, each with its stage and the command it waits for:

{{in_flight}}

The leftovers:

{{leftovers}}

A leftover is no candidate for anything, and no stage deletes one; the owner
decides. A plan whose ticket is closed is a leftover too, which these lines
do not show: read the state of each plan's ticket where the argument names
it, with `gh issue view <n> --json state` for a GitHub issue, else through
the skill that covers the tracker.

## What the argument is

Match the argument against what is in flight above before anything else:
the plans, with their units, slugs, tickets and branches, the seed reports,
and the open pull requests.

- Nothing, or words that name plans in flight, such as "the plans", "all
  plans", a unit's slug or a work item's slug. The next step reports the
  stage of each plan named, or of every plan for an empty argument or "the
  plans". With an empty argument and nothing in flight, ask the owner what
  to work on; the answer is the description.
- Tickets: `#12`, `12`, an issue URL, or a key or URL that the skill
  covering the tracker reads, such as `AB-123`. A ticket that a plan names,
  or whose pull request is open, is in flight and goes to the report of
  where the work stands. A ticket that nothing in flight names has not
  started: it is an existing ticket, and the ticket of a work item of the
  unit.
- A description: text that names nothing in flight and no ticket. The unit
  is the work it describes, cut into one or more work items by the seed.
  They are new work items, and the plan stage makes their tickets.
- Text that could be either, such as words close to a unit's slug, is a
  question. Ask the owner which it is, with each plan it may name and "new
  work, described by this text" as the choices, and then go on by the
  answer.

An argument with tickets in flight and tickets not started gets both: the
report of where the work stands first, and the seed for the rest after it.

Correct: the argument is "retry the uploads", and a plan of the unit
`upload-retries` is in flight. You ask whether the words name that
plan before you seed anything.

Incorrect: you seed a second unit without asking whether the words name
that plan.
