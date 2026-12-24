# 0026. The build explains how each pull request works in its one review

Date: 2026-12-06

## Context

A walk through the diff of a pull request goes chapter by chapter, and each
chapter opens with the decisions it rests on. The owner can read each
function in it and still not see how the change works as a whole. A walk
that the owner approves without a remark then says little about whether the
code was read.

In the owner's study of earlier reviews, the reviews that landed followed an
example from the owner's own domain through the code. A review built on an
invented example, such as a timetable in a repository that has none, did
not. The owner's goal for the review is "understanding the actual
implementation and how the code works", and not a list of decisions (owner,
2026-12-06).

An explanation that the owner approved on its own, before the diff was shown,
passed with no remark in 81% of 27 rounds.

## Decision

- The build shows one review per pull request, and the owner gives one
  approval: "How it works", a message that goes along with a walk through the
  diff in chapters (owner, 2026-12-18 and 2026-12-24). The owner reviews per
  pull request, so a decision that spans pull requests is told in each
  (owner, 2026-12-06).
- "How it works" follows one concrete input from the repository's own domain
  through the new code, from where the input enters to where it ends. At each
  place it passes, it shows a real snippet under its `path:line` at the
  pushed head and says in plain words what happens to the input there. It
  tells each decision of the plan and each consequence that the build found
  at the place where the input meets it, and ends with what the build found
  that the plan did not know (owner, 2026-12-06). A decision that shapes no
  code the input passes is left to the chapters.
- Where no single input passes the change, as for a change to stage texts,
  it follows the one call or command the owner would run. Where no input
  passes the change at all, it says so and walks the changed pieces in the
  order in which the code runs them.
- The build session writes it, because the session knows what the build
  found. The cold reader reads it before the owner sees it, through a kind of
  task of its own, `read-explanation`, and the session fixes each place where
  the reader stopped (owner, 2026-12-06). The read runs once.
- The chapters keep their lists of the owner's decisions and of the build's
  proposals (owner, 2026-12-06).
- A review that is shown again holds "How it works" for the new head: the
  session rewrites the places that the owner's reply or the changed code
  reaches. A reply that asks for changes to that text alone needs no commit
  and no CI.
- The run records per work item that it showed the review, so that the CI of
  a redirect goes back to the review of that work item.
- The text of "How it works" lies in the unit's folder, and the reader's
  task and answer lie in the unit's `checks/` folder
  ([0028](0028-each-unit-has-a-folder-of-its-own.md)). They stay after the
  merge, as every file of a unit stays
  ([0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md)).
- The task `read-explanation` takes the path of a file outside the checkout.
  Like the cold read of a change, it reports every row that says a text is
  wrong and at most about 8 rows that say a text is missing or weak. Both
  tasks end with one fragment that says so.

## Rejected alternatives

- Two reviews with two approvals, "How it works" first and the diff only
  after its approval, as the build had it before. Rejected by the owner
  (owner, 2026-12-18 and 2026-12-24): the approval of the first review
  mostly passed with no remark and cost a round trip per pull request.
- One entry per decision, the owner's first framing: it is a list of
  decisions again (owner, 2026-12-06).
- One "How it works" per unit: the owner reviews per pull request.
- Dropping the chapters' lists of decisions and proposals.
- The session alone, without a reader: the session that wrote the code does
  not catch a name it never explained. A fresh subagent as writer: it misses
  what the build found.
- An option of the task `read`: `change_parts.py`, which cuts a change into
  the parts of the cold read, refuses a path that names no file of the
  checkout, and the stops of `read` are those of changed code and changed
  documents, and not those of a text that follows one input through the
  code.
- A second round of the cold read over the fixed text: record 0025 found
  that a second round reads the answers to the first and never runs out of
  stops.

## Consequences

- Each pull request costs one more reader before its review.
- A decision can appear twice in one review, because the chapters keep their
  lists.
- Where the owner sends the explanation back, the chapters of the diff are
  shown again with it.
- A fix of a reader's row is not read again, so a fix can carry a new
  unexplained name, which the owner then meets.
- A session that cannot read the owner's review channel shows the review
  again.
- What the postmortem says about a review approved without remarks is left
  for later.
