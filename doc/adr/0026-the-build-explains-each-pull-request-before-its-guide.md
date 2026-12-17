# 0026. The build explains how each pull request works before its guided review

Date: 2026-12-06

## Context

The guided review of a pull request walks its diff chapter by chapter, and
each chapter opens with the decisions it rests on. The owner can read each
function in it and still not see how the change works as a whole. A guide
that the owner approves without a remark then says little about whether the
code was read.

In the owner's study of earlier reviews, the reviews that landed followed an
example from the owner's own domain through the code. A review built on an
invented example, such as a timetable in a repository that has none, did
not. The owner's goal for the new review is "understanding the actual
implementation and how the code works", and not a list of decisions (owner,
2026-12-06).

## Decision

- Before the guided review of each pull request, the build shows a review of
  its own, titled "How it works" (owner, 2026-12-06). It is shown once per
  pull request, because the owner reviews per pull request, so a decision
  that spans pull requests is told in each (owner, 2026-12-06).
- "How it works" follows one concrete input from the repository's own domain
  through the new code, from where the input enters to where it ends. At each
  place it passes, it shows a real snippet under its `path:line` at the
  pushed head and says in plain words what happens to the input there. It
  tells each decision of the plan and each consequence that the build found
  at the place where the input meets it, and ends with what the build found
  that the plan did not know (owner, 2026-12-06). A decision that shapes no
  code the input passes is left to the guide.
- Where no single input passes the change, as for a change to stage texts,
  it follows the one call or command the owner would run. Where no input
  passes the change at all, it says so and walks the changed pieces in the
  order in which the code runs them.
- The build session writes it, because the session knows what the build
  found. The cold reader reads it before the owner sees it, through a kind of
  task of its own, `read-explanation`, and the session fixes each place where
  the reader stopped (owner, 2026-12-06). The read runs once.
- The guide goes out only after the owner approved "How it works" (owner,
  2026-12-06). The guide keeps its lists of the owner's decisions and of the
  build's proposals (owner, 2026-12-06).
- The run records per work item which of the two reviews it showed last, and a
  redirect goes back to that review. A redirect of "How it works" that
  changes code runs the pull request's CI and shows "How it works" again. A
  redirect of the guide goes back to the guide.
- A rule change that the owner writes into an answer to "How it works" runs
  as one written into an answer to the guide. A rule outside the repository
  is no code that an input passes, so it gets no "How it works" of its own,
  and the work item goes back to the review that the answer came from.
- The text of "How it works" lies in the unit's folder, and the reader's
  task and answer lie in the unit's `checks/` folder
  ([0028](0028-each-unit-has-a-folder-of-its-own.md)). They stay after the
  merge, as every file of a unit stays
  ([0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md)).
  The approval is read back
  from the owner's review channel, as every approval is, and no plan status
  records it.
- The task `read-explanation` takes the path of a file outside the checkout.
  Like the cold read of a change, it reports every row that says a text is
  wrong and at most about 8 rows that say a text is missing or weak. Both
  tasks end with one fragment that says so.

## Rejected alternatives

- One entry per decision, the owner's first framing: it is a list of
  decisions again (owner, 2026-12-06).
- Making "How it works" the guide's first chapter, or sending it ahead of the
  guide without waiting: the owner wanted a review of its own (owner,
  2026-12-06).
- One "How it works" per unit: the owner reviews per pull request.
- Dropping the guide's lists of decisions and proposals.
- The session alone, without a reader: the session that wrote the code does
  not catch a name it never explained. A fresh subagent as writer: it misses
  what the build found.
- A plan status between `approved` and `reviewed` for the approval: the merge
  and the postmortem read `Status: reviewed` alone, and a new status would
  reach both. A file that records the approval: it would be a second record
  of what the owner's review channel holds.
- Showing "How it works" again after every redirect: after a redirect of the
  guide, the owner would read a walk through the code that did not change.
- An option of the task `read`: `change_parts.py`, which cuts a change into
  the parts of the cold read, refuses a path that names no file of the
  checkout, and the stops of `read` are those of changed code and changed
  documents, and not those of a text that follows one input through the
  code.
- One value of the run state for the review shown last, for the whole run:
  with one work item at its guide and the next still at its CI, a redirect
  of the guide would show the next work item's guide before its "How it
  works".
- A second round of the cold read over the fixed text: record 0025 found
  that a second round reads the answers to the first and never runs out of
  stops.

## Consequences

- Each pull request costs one more round trip with the owner and one more
  reader before its guide.
- A decision can appear in both reviews, because the guide keeps its lists.
- When the owner's remarks on the guide change code that the input passes,
  the build shows the guide again and not "How it works", so the approved
  "How it works" no longer matches the new head.
- A fix of a reader's row is not read again, so a fix can carry a new
  unexplained name, which the owner then meets.
- A session that cannot read the owner's review channel shows "How it works"
  again.
- What the postmortem says about a guide approved without remarks is left
  for later.
