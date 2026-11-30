# Shape each issue

The report explains the unit to the owner before it lists anything, so
settle its shape before writing. From what you read, decide for each issue:

1. The outcome: what a caller, a user or a maintainer can do or rely on
   when the issue is merged, and which features wait for a later issue.
2. The end state: what each piece that the issue reaches would be had this
   requirement been known when the piece was written, in plain sentences,
   one per piece that it ends, merges or leaves beside the new code. Write
   them first. Then the table of `code.md`, "The pieces a change meets",
   with a verdict in each row.
3. Its base: the repository's base, or the issue whose code it needs, which
   makes it a stacked branch on that issue's branch. Stack only when the
   code needs the other issue's commits, or when the owner would never merge
   one without the other; an independent issue can merge alone.
4. Each design choice it requires: the option you take, the alternative it
   beats, the reason, and what settles it. A choice an `owner` source
   settles carries that path. A choice that only `agent` sources settle, or
   that the sources leave open, goes to the owner in the challenge round
   below. What the owner answers is settled by the owner. What the owner
   leaves to you is a proposal: you still pick, you say that the pick is
   yours, and the approval of the plan review settles it. A choice that
   contradicts a settled decision, or that would make an issue materially
   different work, is not yours to make; it goes under Open questions.
5. Each constraint it must honor: a settled decision, a rule of the
   instruction files, or a gotcha of the tree, with its path and its
   provenance. A constraint binds a piece only where its condition holds
   for that piece, and the row of that piece cites it in its "because".
   The report folds each other constraint into a decision.

A choice two issues share, such as one error type for two commands, is
settled once, for the unit, and both issues carry it.

# Challenge round

The plans are written after this report, and they carry the approach the
owner wants, not the approach the documents happen to record. So before the
report, put the choices to the owner, while the context is loaded and
nothing is written.

What gets a question. A choice an issue's code rests on that is:

1. `agent` by provenance, including every detail of a design document that
   the unit would be the first to implement;
2. drift between sources, or between a source and the tree;
3. expensive to reverse once code exists: a wire shape, a name or a
   signature that a consumer outside the repository uses, a config key, a
   storage layout, a dependency, a package boundary;
4. one where an end state with fewer concepts exists and no source records
   why it lost;
5. a row of the table that rule 15 of `code.md` makes a question.

What gets no question: a choice marked `owner`, in the owner's words that
it quotes; a choice that a fact of the tree settles, though the existence
of a piece today settles no verdict; a choice that belongs to a later
issue; a choice between wordings. A question whose answer would not change
a commit of this unit is not asked.

## The values asked once

The values of a repository that every unit rests on (`context.md`, "The
values the unit rests on") are asked once and written into the local note.
The project seed (`project.md`) puts them to the owner before the
repository's first unit, all but who outside the repository uses its code
and a unit's step skill that differs from the note's, which only a unit
raises. A unit's seed asks each value of the list that no instruction
file, sentence of the local note, skill whose description covers the
value's step, or plan in flight gives, and that the printed lines do not
settle on their own. A `release candidates:` line, for example, names a
branch but does not say whether it takes merges. Where the printed lines
show history's answer, it is the recommendation. The step skills are the
exception to the covering skill: their item below says when they are
asked. "Where the answers go"
says where each answer is written, so that no later unit asks it again.

- The base, where the instruction files name none. The recommendation is
  the branch the `base:` line names.
- The merge style, where neither the instruction files nor the skill the
  owner invoked name one. The choices are squash, fast-forward and merge
  commit, in that order. The recommendation is the style the `merge:` line
  counts most, and there is none where it counts no pull request. A unit's
  seed asks it only where the `merge style:` line, which names the style
  that more than half of those pull requests show, reads `unknown`.
- Each release candidate that the instruction files and the covering skills
  do not name. One question per candidate, with three choices in this
  order: "takes every merge", "only when named at the plan review" and
  "never". History's answer comes from the candidate's count and its last
  date on the `release candidates:` line.
- The checks each commit runs, where the instruction files name no command.
  The recommendation is what CI runs, as the files of the `ci:` line show.
- The reviewer, where neither the instruction files nor the skill that
  covers pull requests names one and the `approvals:` line shows approvers.
  The recommendation is the most frequent approver, and "nobody" is a
  choice. Where the line shows no approver, there is no reviewer and nothing
  is asked.
- How items are made, where `item keys:` shows another tracker's keys and
  no skill covers that tracker. The choices are "the owner makes each item
  and gives its key at the plan stage" and "no item, the plan is the item",
  and the recommendation follows the counts on the `item keys:` line.
- The forms of names, where only the `recent:` lines give them
  (`kt:workflow`, "Names"). The choices are the form that history shows and
  the default form.
- The pull request body, where no source of the list in `kt:workflow`,
  "Branches and commits", names one. The choices are an empty body and,
  where the repository has one, its pull-request template.
- Where `/kt:start-next` finds candidates, where the instruction files do
  not say it. The choices are katai's default, which is the goals of the
  open milestone or else the open items of the tracker, and a source the
  owner names, such as a file.
- Whether `.katai/` goes into the tracked `.gitignore`, where the local
  note does not say it. The local exclude line
  hides `.katai/` from git in this clone only, and a line in the tracked
  `.gitignore` hides it in every clone. The choices are "keep the local
  exclude line" and "add `.katai/` to `.gitignore` in the next unit's first
  pull request".
- Which skill takes each step, one question per step whose candidates go
  beyond katai's default (`kt:workflow`, "Handing a step to a skill"). A
  candidate is a skill whose description covers that step for what the
  repository uses, as the printed lines show it. A skill whose description
  runs a whole way of working end to end is offered for no step, because
  the owner invokes such a skill by words for one unit. The question names
  each candidate as the skill listing names it, and "no skill" is a choice.
- A step skill of the unit that differs from the note's, because the owner
  invoked a skill that covers the step, or because the session's listing
  does not hold the note's skill. The question says what the note records,
  what this unit uses and why, and asks whether the note changes. The
  choices are "keep the note" and "record `<skill>` for this step". The
  unit's `steps:` line carries this unit's skill either way.
- Who outside the repository uses its code, where a row would end or keep
  a public piece and neither the instruction files nor the tree say. The
  choices are "nothing outside uses it", "these surfaces", each named, and
  "every public name".
- Any other value a later step needs that nothing gives.

In `/kt:start-next`, `milestones.md` may have asked the order of the
milestones already. That answer is carried into the report like the others
and is not asked again.

## How to ask

Ask the owner every open question, one question per choice. Group the
questions by subject, one round per subject: the questions of a subject go
out together, and the next round and the report wait for their answers.
The values asked once are a subject of their own.

The context you loaded is not in front of the owner. So the question text
carries the context in the order of `kt:workflow`, "Asking and reviews",
before it asks anything: what the thing is and what it does today, in
plain words ("a client reads the feed one page at a time, and each answer
carries a cursor the client sends back for the next page"); what the issue
changes about it and why that raises a choice ("this issue adds the first
cursor, and every client stores it, so its form is fixed now"); then the
question. An identifier appears only after the sentence that explains it,
in parentheses, so that the owner can find it in the code. The question
runs three to six sentences; a one-line question is a sign that the
context was left out.

The choices follow the same rule. Each choice is a label in plain words,
not in identifiers ("the last item's id", not "next_cursor() -> u64"),
followed by what it does, what it costs and what it keeps open, naming an
identifier only after saying what it is. The choices are: the approach the
sources record, named by its path; the end state of Shape each issue,
where it differs; a third where a real one exists. Each choice names the
pieces it ends and those it leaves beside the new code. What rule 15 of
`code.md` says keeps nothing is no cost of a choice and no reason of a
recommendation. Keep them in that
order, with your recommendation after them as "Asking and reviews" places
it. The owner can always answer in words of their own.

## Where the answers go

Each answer is the owner's decision as of today's date, and the report
carries it as `settled by owner, <date>`: a design answer in its Decisions
entry, an answer about an existing piece in that piece's row, and a value
in its Where line. The plan's Rationale repeats a design answer under
"settled by" in the same words, so that the build can land it marked the
same way. A value is a workflow fact (`kt:workflow`, "Where a fact goes"):
write it into the local note as its answer comes, as "The local note" there
says, so that a unit seeded next reads it. The answer about which skill
takes a step goes into the note too. Where a unit uses another skill for a
step than the note records, its `steps:` line carries the unit's skill, and
the note changes only where the owner answers so when the seed asks about
that difference. A choice the owner left to you is `proposal` and keeps your
recommendation. An answer that gives an issue a new direction reshapes it
before the report is written: run Shape each issue again for what the
answer touches, and ask what the new shape raises.

A question the owner defers goes under Open questions, and "Lifecycle" in
`kt:workflow` says how the plan review settles it.

Correct: `doc/architecture.md` says the feed is "paged by a cursor", no
document says what the cursor holds, and the unit adds the first paged
endpoint. The question says: a client reads the feed one page at a time;
each answer carries a cursor that the client sends back for the next page;
this issue adds the first cursor, so its form is fixed for every client
now; the architecture document says only that the feed is paged by a
cursor; should the cursor be the last item's id or an opaque offset? The
owner picks the id; the Decisions entry says `settled by owner, <date>`,
and the plan's Rationale repeats it.

Correct: the `release candidates:` line shows
`release-2.x (9 in 90 days, last <date>)`, and no instruction file names it.
The question says what the branch is and what its count shows, and offers
"takes every merge", "only when named at the plan review" and "never", in
that order, with "takes every merge" recommended after them because 9 of the
base's commits reached it in 90 days. The owner answers "never", and the
Where line says `release-2.x: never, settled by owner, <date>`.

Incorrect: the id is chosen because it sounded right, and the owner learns
the cursor's form from the diff. Or: the question is "Should `next_cursor()`
return `u64` or `String`?", so the owner has to open the code to learn what
the cursor is. Or: three of the questions are about an issue the owner did
not choose. Or: the id is listed first with the recommendation in its
label, so the order says which one you want before the owner has read the
alternatives. Or: the answer about `release-2.x` waits in a plan for a
`docs` commit, and a second unit seeded before that commit lands asks it
again.
