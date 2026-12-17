## The tracker

The ticket of a work item is made by the plan stage, and only there,
as its tracker step ("Handing a step to a skill"). Where no skill takes
that step, the tracker evidence of the repository state decides, in this
order:

1. Another tracker: `ticket keys:` shows keys such as `AB-<n>` in the branch
   names or titles of merged pull requests. Make no ticket yourself. How
   tickets are made here is a value asked once: the instruction files or the
   local note may say it, and otherwise the seed asks the owner, in the
   project seed or in a unit's challenge round, and the plan stage follows
   the answer.
2. GitHub issues: `milestones:` shows an open milestone, or `issues:` shows
   issues opened or closed in the last 90 days. The plan stage makes one
   GitHub issue per work item that has none.
3. No tracker: the evidence shows neither. No ticket is made, the plan is
   the ticket, and its `Ticket:` line says `none`.

katai creates a GitHub issue nowhere else, so that a wrong reading of the
tracker cannot create a stray ticket.

## Handing a step to a skill

A stage says what has to happen, and a skill may say how it happens. Four
steps can be handed over: the tracker, the pull requests, CI and the merge.
A stage text names each of these steps where it comes and refers here, and
at each one this holds:

"If a skill covers this repository's <tracker | pull requests | CI |
merge>, use it for this step. The stage keeps the order of the steps and
the gates; the skill supplies how the step is done."

A skill covers a step when the unit's steps line names it for that step:
the `steps:` line of the seed report, and after it the `Steps:` line of
each plan. A later stage reads that line and decides nothing again from
the skill descriptions. A skill the line names that this session does not
list is a stop; the owner decides.

Before that line exists, `kt-start`, `kt-start-next` and the seed decide
it once for the unit, and the seed report records it. One skill takes each
step, in this order:

1. A skill the owner invoked for the unit, by naming a way of working with
   the command that started it, as `kt-start` reads the argument. The
   seed report's `invoked:` line and the plan's `Invoked:` line name it. It
   takes each step that its description covers, also a step that
   `kt-github` covers, because a skill the owner chose overrules a default
   of katai.
2. The skill the local note records for the step in this repository.
   Where the note records that no skill of the owner takes the step,
   katai's own way takes it: `kt-github` for the pull requests and the
   merge, and no skill for the tracker and CI. A step that the note says
   nothing about goes on to the next item.
3. `kt-github`, katai's own skill, for the pull requests and the merge in
   every repository.
4. For the tracker and CI, the skill whose description says that it does
   that kind of step for what this repository uses, as the values show
   it: the tracker of the tracker evidence, or the CI of the `ci:` value.
   The seed puts the choice of that skill to the owner, also where one
   skill covers the step, as "The values asked once" says, and writes the
   answer into the local note.

Where the unit's skill for a step differs from the one the note records,
because the owner invoked a skill that covers the step or because the
session's listing does not hold the note's skill, the seed says so and asks
whether the note changes ("The values asked once").

A stage opens the skill that takes a step by its name before the
first of its steps. It says which step it hands, and gives in words the
values that the seed report and the plan fixed for it, such as the ticket and
whether the unit made it, the title, the slug, the branch, the base, the
reviewer, the pull request and the lines the change lands on. The skill
uses them and makes none of its own. It needs to know no katai file,
header line or command, so the stage names none: it says "the branch
`upload-retries` onto `main`", not "the plan's `Branch:` and `Base:`".

`none` on the steps line means that no skill takes the step, and the stage
does it itself:

- The tracker, as "The tracker" says.
- CI, with `gh pr checks <n> --watch` in the background, where `ci:` names
  a CI.

The merge follows the merge stage's style file, and the skill that takes it
supplies the commands of that style.

The plan's `Steps:` line names which skill takes each step, such as
`tracker <skill>`, `pull requests kt-github` or `CI none`, and the plan
review shows it, so a wrong hand-off meets the owner before any code. The
stages' later messages do not repeat it.
