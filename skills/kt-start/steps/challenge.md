## Challenge round

The plans are written after this report, and they carry the approach the
owner wants, not the approach the documents happen to record. So before the
report, put the choices to the owner, while the context is loaded and
nothing is written.

What gets a question. A choice a work item's code rests on that is:

1. `agent` by provenance, including every detail of a design document that
   the unit would be the first to implement;
2. drift between sources, or between a source and the tree;
3. expensive to reverse once code exists: a wire shape, a name or a
   signature that a consumer outside the repository uses, a config key, a
   storage layout, a dependency, a package boundary;
4. one where an end state with fewer concepts exists and no source records
   why it lost;
5. a row of the table that rule 15 of `{{standards}}/code.md` makes a
   question.

What gets no question: a choice marked `owner`, in the owner's words that
it quotes; a choice that a fact of the tree settles, though the existence
of a piece today settles no verdict; a choice that belongs to a later work
item; a choice between wordings. A question whose answer would not change
a commit of this unit is not asked.

## Where the answers go

Each answer is the owner's decision as of today's date, and the report carries
it as `settled by owner, <date>`: a design answer in its Decisions entry, an
answer about an existing piece in that piece's row, and a value in its Where
line. The plan's Rationale repeats a design answer under "settled by" in the
same words, so that the build can land it marked the same way. The words of a
design answer settle the design. A word of the answer becomes a name of the
plan only where the question put that name to the owner, and a name that the
question uses only in an example is not chosen by the answer. Every other
name is a new name of the plan, and it gets the row of a new name where it
crosses the system. A value is a
workflow fact ("Where a fact goes", below): write it into the local note as
its answer comes, as "The local note" below says, so that a unit seeded next
reads it. The answer about which skill takes a step goes into the note too.
Where a unit uses another skill for a step than the note records, its `steps:`
line carries the unit's skill, and the note changes only where the owner
answers so when the seed asks about that difference. A choice the owner left
to you is `proposal` and keeps your recommendation. An answer that gives a
work item a new direction reshapes it before the report is written: run
Shape each work item again for what the answer touches, and ask what the new
shape raises.

A question the owner defers to the planning goes under Open questions, and
the plan stage asks it in its step `questions` before it writes the plans.

Correct: `doc/architecture.md` says the feed is "paged by a cursor", no
document says what the cursor holds, and the unit adds the first paged
endpoint. The question says: a client reads the feed one page at a time;
each answer carries a cursor that the client sends back for the next page;
this work item adds the first cursor, so its form is fixed for every client
now; the architecture document says only that the feed is paged by a
cursor; should the cursor be the last item's id or an opaque offset? The
owner picks the id; the Decisions entry says `settled by owner, <date>`,
and the plan's Rationale repeats it.

Correct: the `release candidates:` value shows
`release-2.x (9 in 90 days, last <date>)`, and no instruction file names it.
The question says what the branch is and what its count shows, and offers
"takes every merge", "only when named at the plan review" and "never", in
that order, with "takes every merge" recommended after them because 9 of the
base's commits reached it in 90 days. The owner answers "never", and the
Where line says `release-2.x: never, settled by owner, <date>`.

Incorrect: the id is chosen because it sounded right, and the owner learns
the cursor's form from the diff. Or: the question is "Should `next_cursor()`
return `u64` or `String`?", so the owner has to open the code to learn what
the cursor is. Or: three of the questions are about a work item the owner
did not choose. Or: the id is listed first with the recommendation in its
label, so the order says which one you want before the owner has read the
alternatives. Or: the answer about `release-2.x` waits in a plan for a
`docs` commit, and a second unit seeded before that commit lands asks it
again.
