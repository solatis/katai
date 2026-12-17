# 0032. A unit is a set of work items, and a work item has one ticket or none

Date: 2026-12-17

## Context

- The stages had two words: one for the piece of a unit that gets one plan,
  one branch and one pull request, and one for its entry in the tracker. The
  word for the piece was the one that GitHub uses for an entry of its own
  tracker, so it meant two things.
- Inside a stage, the option under the word for the piece took a plan's slug
  and not the number of a tracker's entry, so a reader of a command could not
  tell which of the two things it named.
- The owner found that a word that stays in the texts is copied into new
  work: "old terminology keeps leaking into new work i've noticed, due to
  LLMs' pattern mattching behavior" (owner, 2026-12-17).
- The owner asked that no replaced name stays anywhere.

## Decision

- A unit is the set of work items that the owner chose to do in one go.
- A work item is one piece of work: one subject, mergeable on its own, with
  one plan, one branch and one pull request (owner, 2026-12-17).
- A ticket is the tracker's entry for a work item, and a work item has one
  ticket, or none where the repository uses no tracker (owner, 2026-12-17).
- "Issue" names GitHub's own object, as in "GitHub issues", and a problem,
  and nothing of katai.
- Every option, header line and text of the stages uses the two words, such
  as `--work-item`, the plan's line `Ticket:` and the seed report's heading
  `# Work items`, and no old name keeps an alias or a reader of its old form
  (owner, 2026-12-17).

## Rejected alternatives

- "Issue" for the piece and "item" for its tracker entry, the words before.
  Rejected by the owner (2026-12-17): "i don't think that's particularly the
  right term, because other systems may call it ticket".
- "Change" and "changeset". Rejected by the owner (2026-12-17): a change
  would be smaller than a changeset, and a changeset "conflicts with
  commit".
- "Pull request". Rejected by the owner (2026-12-17), who gave no reason.
- "Topic", "increment" and "slice". Rejected by the owner (2026-12-17), who
  gave no reason.
- "Work package", "task" and "plan". Rejected by the owner (2026-12-17): the
  first "feels weird", a task "is too ambiguous", and a plan "is only a
  certain phase".

## Consequences

- A plan or a seed report written before 2026-12-17 carries a header line and
  a heading that no stage reads, so a unit in flight gets them moved by hand
  once. No stage reports the old form: a plan that carries it reads as a plan
  without a ticket.
- "Issue" stays in two senses, so a text says "GitHub issue" where it means
  GitHub's object.
