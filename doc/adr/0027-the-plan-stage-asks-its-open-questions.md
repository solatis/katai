# 0027. The plan stage asks its open questions in a step of its own

Date: 2026-12-06

## Context

The plan review listed open questions, each with a recommendation, for the
approval to settle. In three plan reviews in a row, the review of katai's
unit `installer-applies-settings` (2026-12-05) and two reviews in another
repository (2026-12-05 and 2026-12-06), the review listed open
questions that the plan had settled or that the owner had to answer, and the
owner objected each time. The check step already said that a question is
asked "now", and the list still came back, because nothing in the order of
the steps made the session ask before it showed the review.

The owner wants the planner to ask only where it is unsure and the choices
make a difference, and said that "it doesn't need to be very pedantic". The
owner also said that "open questions" has no real place in a plan or a
review (owner, 2026-12-06).

In the third review, the owner marked single proposals as approved, and the
next review showed them as proposals again. A code example in the same
review sat under a line that it did not illustrate.

## Decision

- The plan stage asks its questions in a step of its own, `questions`, in
  the stage's definition, and the review is printed only after it (owner,
  2026-12-06).
- The step asks only where the planner is unsure and the choices differ in
  what the work item delivers or costs. Every other choice is a Rationale row
  marked `proposal`, which the review shows under "Proposed here" and the
  approval settles. A plan has no section of open questions, and the review
  has no list of them (owner, 2026-12-06). The row of a new name that
  crosses the system stands under "New names" instead (owner, 2026-12-17).
- A question about the work that the owner skips, in the seed or in the plan
  stage, is asked again in the next round until the owner answers it (owner,
  2026-12-06). The seed's question about the model of a subagent role keeps
  its default: a role the owner skips keeps the session's model, as record
  0018 says, and is not asked again (owner, 2026-12-06).
- The step runs at two places. After the step `rules`, before any plan is
  written, it asks the seed report's open questions, the rule conflicts that
  `rules` noted and the choices that writing the plans raises, so that the
  owner gets one round before the plans and not two. After the step `check`,
  it asks what the checks left for the owner. The session tells the two
  places apart by whether every work item of the unit has a plan, and one
  text, `steps/questions.md`, holds both.
- The step's transitions lead to `write` while a work item has no plan, to
  `review` once every plan is checked, to `write` for an answer that changes
  the shape of a plan, to `check` for one that changes a checked plan and
  not its shape, and to `tickets` for one that adds a work item. The shape of a
  plan is its end state and its table of the pieces it meets. An answer
  that changes the Design, the Rationale or the Tests part runs the attack
  and the audits again, as a redirect does.
- Before any plan exists, the step writes each answer into the seed report's
  Decisions, and the step `tickets` writes each ticket it makes into the
  report's Work items entry and makes none for an entry that names one. A
  cleared session then neither asks again nor makes a ticket twice. The step
  first reads the owner's review channel for answers to the questions that a
  session already sent.
- When the stage resumes at draft plans, and a question of the plans waits
  or no review was sent, the text that the step `review` prints for a
  resumed stage leads to the step.
- A remark that approves one line of a plan review or a build review, such
  as a mark on it, settles the proposal that the line shows as the owner's
  decision, with the date, and the next review shows it among the owner's
  decisions (owner, 2026-12-06). The rule stands in the frames of the plan
  stage and the build, and names no product for showing a review.
- A mark settles three kinds of line. On a proposal row of the Rationale,
  the row becomes the owner's. On a piece that the plan keeps beside the new
  code, the reason for keeping it, which its row in the plan's table of
  pieces names, becomes `owner:`. On a finding of a check that was declined,
  or set aside because nobody takes the step, the line in the check's file
  ends with `| owner, <date>`. A line that reports a value or a
  verdict that a rule fixes, such as the place of a value or a piece that
  the change ends, holds no proposal, and a mark on it changes nothing.
- A code block in any message for the owner, in every stage, opens with a
  sentence directly above it that says what the block shows, and, where the
  block shows code that a caller writes, who writes such code (owner,
  2026-12-06). The rule is a bullet of the Output section of each stage's
  frame, which record 0003 describes. A drawing of bytes or a snippet of the
  pull request's own code has no other author, so its sentence says only
  what it shows.

## Rejected alternatives

- Text alone in the check step and the review step: tried, and the list of
  open questions came back.
- A list of open questions that the approval settles: the approval then
  settles the owner's questions by silence.
- Asking the owner every choice: pedantic, by the owner's words.
- Making a skipped question a proposal, or stopping the stage at it:
  rejected by the owner, who chose to ask it again (owner, 2026-12-06).
- One place of the step, after the checks: a plan written on a guess about
  an open question is rewritten.
- The step `rules` asking its conflicts in a round of its own: two rounds
  in a row, each of which ends the turn.
- Two entries of the step in the definition, one per place: a redirect that
  adds a work item to a unit with plans fits neither entry's transitions.
- Holding the answers and the tickets in the conversation until the plans are
  written: a cleared session that resumes at `tickets` makes each ticket
  again.
- `open` printing `questions` at draft plans: the review's templates would then
  need a second way to tell a resumed run from a redirect.
- Only the approval of the whole review settles anything: the owner's marks
  on single proposals then come back as proposals.
- Settling every marked line: a line that reports a value or a verdict has
  no decision that the owner's mark could change.
- The sentence above a code block in the text of the plan review alone: the
  build's "How it works" and the other stages show code too.

## Consequences

- Where questions exist, the plan stage costs one more round trip with the
  owner, before the plans and again after the checks.
- A question that the owner keeps skipping holds the stage.
- A proposal that the owner overlooks in the review is settled by the
  approval.
- The seed report changes after the seed, because the plan stage writes the
  answers and the tickets into it.
- The files of the checks in the unit's `checks/` folder take a fourth form of
  closure, a decline that the owner settled.
- The step `review` always prints the command that leads to `questions`,
  also when no stage resumed. Its words say that it is for a resumed stage,
  so that a session that reached the review from `questions` does not go
  back there.
