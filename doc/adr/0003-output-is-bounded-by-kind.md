# 0003. A stage's output is bounded by kind, and messages for the owner stand alone

Date: 2026-11-28

## Context

A stage fixes the form of its messages: the seed report, the plan-stage
message, the build-stage message, the closing lines of the merge, and the
answers of the four skills that check a change and the postmortem. Nothing
bounded the text a session writes between tool calls. A build lands many
commits and runs several checks, and a session tends to announce each step,
repeat what a tool printed and restate the plan it follows. That text costs
tokens, and the owner has to read past it to find the messages that matter.

The opposite defect matters as much. "Asking and reviews" asks that a
question carries its context, because the owner reads it cold. The owner
also does not read the whole session, so a message that leans on something
said earlier in it fails in the same way as a question without context.

## Decision

The frame of each stage skill has an "Output" section.
It names two kinds of text and treats them differently.

Text between tool calls is nothing, or one line that says what was found or
decided. It does not announce a step, repeat a tool's output, or restate
the printed lines, a plan, the seed report or a skill's text.

A message for the owner is read on its own. It repeats what the owner needs
to follow it, and it leaves out the rest. A message whose form a stage
fixes holds that form and nothing around it.

A stage's files are for the sessions and subagents that read them later,
and the owner does not read them. A message for the owner holds what the
owner decides, may overrule or must act on, in plain words, and not the work
that led to it. The checks of a plan or a change save their answers with how
each finding was closed, and a review shows a check only through what it
left for the owner: a declined row of an audit, or a finding of the attack
declined on another ground than a line of the program or a passing test, or a
finding set aside because nobody takes the step it needs, which the review
shows as a proposal or under "Not acted on", or a saved answer that is
missing. What a check fixed, its counts, its searches and its last lines stay
in its file. The review of a plan makes one exception: a name that the
audit's second look found poorly chosen says what became of it, also where
the session replaced it, because the owner wants to see each such name
(owner, 2026-12-25).

A file is read once, and again only when it changed.

A code block in a message for the owner opens with a sentence that says what
it shows, as record [0027](0027-the-plan-stage-asks-its-open-questions.md)
says.

The section shortens nothing that another rule asks for: a question keeps
its context, a review its lists, a plan its sections and a comment its
reason.

## Rejected alternatives

- A cap on the words or lines of a message. Rejected: a cap is a quantity
  where the defect is a kind, and a cap on a question or a review cuts the
  context the owner needs.
- One instruction to be concise everywhere. Rejected: it does not tell
  narration from a message the owner reads cold, and it brings back the
  question without context.
- A rule in each stage skill. Rejected: the stages already fix the forms of
  their messages, and the text between tool calls is the same in each.
- A review that shows every finding of each check with its closure, the
  last line of each step check and the counts of each reader round, so that
  the review proves the checks ran. Rejected: the owner reviews the names
  under "New names" and the decisions under "Settled by you" and "Proposed
  here", and reads past the rest. The saved answers already prove that the
  checks ran, since a check counts as run only when its saved answer exists.
- No rule, on the ground that the fixed forms are enough. Rejected: the
  fixed forms bound the messages and leave the narration unbounded.

## Consequences

- A session shows less of its progress between tool calls. The tool calls
  and the stage's messages carry it.
- A message for the owner may repeat a fact from earlier in the session.
  That repetition is wanted.
- Apart from a name that the audit's second look found poorly chosen, the
  owner sees a check's finding only when the session declined it or set it
  aside because nobody takes the step it needs, and sees no finding of the
  attack that a line of the program or a passing test refutes. A finding fixed
  or refuted wrongly shows in the code and the tests of the review, and not in
  a line of the check.
- The rule has no check. Whether it holds shows in the owner's remarks on
  later units.
