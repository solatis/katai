# 0031. A document says what holds today, and a change rewrites it as if it had always been so

Date: 2026-12-09

## Context

Three rules said parts of one thing. A comment is rewritten from the new
code, "as if the code had always worked this way" (rule 13 of
`skills/kt-standards/comments.md`). A change to a rule file leaves the rule
files reading "as if the rule had always been there" ("Changing a rule" in
`skills/kt-standards/rule-changes.md`). The ladder of
`skills/kt-standards/placement.md` gives history no rung, because git keeps
it. No rule said it for a document that a repository keeps, such as a decision
record or an instruction file.

A session that changed the decisions of one design several times within a day
wrote each change into the part of a record that states the decision: what the
record held first, and what replaced it. The rejected alternatives of the same
records already named most of those earlier forms, so a reader met each of
them twice, and had to read the decision as a story to find what holds. The
owner asked for a rule that says in so many words that this holds for the
documents of a project as it holds for a comment (owner, 2026-12-09).

## Decision

- A document says what holds today. A change to what it describes rewrites
  each passage that the change touches from the new state, as if it had always
  been so. A passage that tells what was there before is history, which has
  no rung on the ladder.
- The rule holds for every document that a repository keeps: an instruction
  file, a README, a guideline or a rule file, an architecture text and a
  decision record.
- A decision record has two places for what was there before. Its context
  says what the decision came from, and its rejected alternatives name an
  earlier form once, with who rejected it and why. Its decision says only what
  holds.
- The rule lives in `skills/kt-standards/placement.md`, in the part "A
  document that changes". The audit of comments and documents applies that
  file to each document in its scope, so the audit holds a changed document
  against the rule, and no stage needs a step for it.

## Rejected alternatives

- The rule as a further rule of `skills/kt-standards/prose.md`. Rejected: the
  rules there say how one sentence reads, and this rule says where the past of
  a document goes, which is the subject of the ladder.
- Rule 13 of `comments.md` widened to documents. Rejected: that file is read
  before code is written, and a session that only changes a document would
  not read it.
- A section in each document that lists its changes. Rejected: git holds what
  changed and when, and a list in the document is a second copy that the next
  change has to keep true.

## Consequences

- A reader of a document cannot see from the document what it said before.
  The commits show it.
- A changelog, release notes and any other file that a repository keeps for
  its history stay what the repository says they are.
- The audit reports a sentence about an earlier state in a changed document
  as misplaced knowledge, with the action `delete (history)`, or as a move
  into the rejected alternatives of a decision record.
