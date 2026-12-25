# 0013. A change ends what its requirement supersedes, and a piece stays beside new code only on a named ground

Date: 2026-11-30

## Context

Units built under katai and the workflows before it left new code beside
the code it superseded: a second entry point beside the one it replaced, a
handler copied from a sibling, a public function kept with no caller. The
leftover was decided when the design was written, mostly at the seed and
the plan, and with reasons. The forms asked what a change reuses and
introduces, and never what it ends. A sibling cited as the model was
copied. Changing existing code, its callers or its tests counted as a cost,
and "stays as it is" counted as a gain. A protective sentence, such as the
rule that a change does not remove a public name unless its plan says so,
gave a restructure that the agent had found a citable decline, and when one
reason was challenged another took its place. No check after the plan
looked at a superseded piece, because it has no changed line, and the
author closed the findings about it with a row it had written. What moved a
design was a request to weigh a named piece, and a rule that names a
checkable class and is cited at the decision.

## Decision

Rule 13 of `code.md` asks for the end state that the requirement implies,
with the fewest concepts, and says which pieces the requirement reaches.
Code that it does not reach keeps its shape, and a piece reached only
because it fails gets its repair and no new mechanism. A new piece that
serves no part of the requirement, that the owner did not ask for and that
meets no case the rule gives code waits, whether it is a feature, a check
or a mechanism. A case that the requirement does not name gets no code, one
refusal or warning, or its handling, by the harm that would follow without
it. The owner takes users and agents to behave where no data is lost or
damaged and no security rests on it, so a case that only odd use reaches
gets no code there, and two calls at once are not odd use.

Rule 15 ends a piece that a change supersedes or repeats, in that change or
in a stacked work item of the same unit. It is the one home of the four grounds
on which a piece stays: an outside consumer, the owner's sentence, another
author's code and an instruction-file sentence that the owner marked or
that a test needs. Pieces that differ in a value become one piece with an
argument, and a sharing that would switch the shared piece's steps is a
question. Every closure in katai cites rule 15 and copies none of it.

The section "The pieces a change meets" of `code.md` is the one form. Its
cell "after the change" states what other code serves the piece, and only a
piece that nothing else serves may be `changed`. The seed writes the table
as its Existing pieces, each plan's Design opens with it, and the build
lands it. The step check holds the table to its form, and runs before the
plan attack, so that the attacker reads every ground.

A row of the plan refutes no finding, except an owner row in the owner's
quoted words. The plan attack writes its own list of pieces from the
Outcome before it opens the plan, and the build attack looks for a piece
that the change left without callers or repeats. The plan review shows
each piece kept beside the new code as a proposal, with its ground, among
the decisions of the Rationale, so that the owner may overrule it, and
each piece the change ends under "Removed or renamed", with where its
callers go. A plan that keeps no piece says nothing about it in the review:
the attack's answer and the plan's `Searched:` line record the search, as
record 0003 says of the work of the checks.

A remark that names a frame reopens the shape, and a remark that names a
pattern is a search over the unit's own lines and pieces.

## Rejected alternatives

- A principle sentence, in katai or in the owner's configuration. Such
  sentences were in force during the units studied, were not cited where a
  piece was kept, and once served as a licence.
- A memory note. It loads in one project, and the one that held this
  principle was narrowed when it was written.
- A store of standing corrections printed into every stage. It holds each
  correction a second time beside the rule that covers it.
- A relation column chosen by the author, such as "takes over" or
  "changes". A piece that the change both edits and supersedes took the
  weaker relation, and the weaker relation allowed every verdict.
- A verdict for a resembling piece that stands on any named difference.
  Any two pieces differ in something, so the shared steps never appear.
- A decline by a line that shows that the new code cannot serve the old
  callers. That difference is what an argument carries, so the decline
  brought the swapped reason back.
- A check of the words "unchanged" or "as it is" alone. A finding closed
  by rewording leaves the pick. The step check holds a row to the verdicts
  of the form, and the cell "after the change" carries the claim that the
  attacker tests.
- Keeping the rule that a change does not remove a public name unless its
  plan says so, beside the grounds. It was the decline that the grounds
  replace.
- Holding every piece that a change edits to every rule of `code.md`. It is
  the repair that record 0004 rejects, and it would widen every change in a
  repository older than the standard.
- A designer agent at the seed that never reads the code, and an inventory
  written before the bodies in the seed's own context. Record 0006 says why
  the plan attack carries the second end state instead.
- Decisions about pieces as Rationale rows. A piece kept as "unchanged" is
  no decision in its author's eyes, so only a list of every piece the
  requirement reaches brings it to a row.

## Consequences

- The seed and the plan attack read rules 13 to 18 and the section of `code.md`, as records
  0004 and 0011 now say. The seed report's Code involved section becomes
  Existing pieces, and the Rationale's "gained" and "given up" become
  "cost".
- The owner is asked about a piece once in a unit. Who uses the code
  outside the repository is asked once per repository, and the answer is a
  workflow fact.
- A plan in flight fails the new step check until its Design holds its
  `Searched:` line and its table has the form.
- The examples of the form come from no unit that was replayed, so that a
  replay does not measure how well an example was copied.
- "Changing a rule" loses its pause, which kept a changed sentence as it
  was until one unit had been built under it. The pause held a sentence in
  place after its defect was known, and the earlier records no longer cite
  it.
