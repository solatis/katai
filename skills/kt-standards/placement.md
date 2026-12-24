# Knowledge placement

Goal: every piece of knowledge lives once, at the most local place that still
covers everything it is about, and a reader can find it without knowing it
exists. The one repetition is an instruction in a directory's README that
rests on a decision record.

## The ladder

Place knowledge on the lowest rung that covers its subject. Lower wins.

| The knowledge is about ...                    | It lives in ...                                         |
| --------------------------------------------- | ------------------------------------------------------- |
| one expression, branch or constant            | a note at that line                                     |
| one step of a function, what it does and why  | that step's item in the function's walkthrough          |
| the approach of one function, the step order  | the opening of that function's walkthrough, in its body |
| what one function promises to callers         | the doc comment above that function                     |
| one type, or one file as a whole              | the comment on the type, or the file header comment     |
| several files in one directory                | that directory's `README.md`                            |
| several components                            | the documentation folder, per its `AGENTS.md`           |
| history, a plan, a review or the conversation | nowhere. Delete it; git keeps history                   |

The `AGENTS.md` of a directory is no rung. It is the index by which a reader
finds the rungs, as "The index and the README of a directory" says.

A step spans several lines, so the lowest rung that covers it is its item in
the walkthrough. The back-reference at the step holds no knowledge of its own
and is not a rung of the ladder.

Executable forms beat all prose rungs: if an assertion, a type, a schema or a
test fixture can state it, prefer that and keep at most one line of prose
saying why.

Where the stage printed `owner: shared`, a change writes only to some of these
rungs. "Where a reason lands" in `SKILL.md` says which.

## The index and the README of a directory

Two files describe a directory below the root of the repository. `AGENTS.md`
says which file to open for a task, and `README.md` says what a reader must
know to change the directory and cannot see in its code. They are apart so
that a reader pays for the short index on every task, and for the rules only
on a task that needs them. Where the repository's "Documentation strategy"
gives these files another form, the strategy decides. Two places are outside
this section. At the root, `AGENTS.md` also holds the strategy and the code
orientation, and `README.md` is for the users of the project. In the
documentation folder, `AGENTS.md` also holds the rules for the documents there.

`AGENTS.md` holds one sentence that says what the directory is, the Map, and
the commands that are run for this directory alone. The Map is a table with a
row for each file and each subdirectory, `README.md` included:

| File        | What                             | When to open                                                    |
| ----------- | -------------------------------- | --------------------------------------------------------------- |
| `README.md` | The rules of the store           | Before you change how a record is checked or written            |
| `writer.rs` | The task that writes the records | Changing how a record reaches the disk, debugging a lost record |
| `schema/`   | Generated from `store.proto`     | Never edit it. `make schema` writes it                          |

- "What" is a phrase that names what the file holds.
- "When to open" names the tasks that need the file, each with a verb. Test
  it with a task such as "refuse a record without a name": the column alone
  has to lead to the right files. "Working with the store" fits every task,
  so it leads nowhere.
- A rule, a reason or an account of how the code works is misplaced here. It
  goes to the README or, where it concerns one file, into that file.

Give a directory an `AGENTS.md` when you create the directory or work in it,
also where it holds a single file. This is encouraged and not required: a
directory without one is no finding, and the Map above it then has the row
that leads there. A Map that exists has to match its directory.

`README.md` holds the instructions, the invariants, the reasons and the
departures from a rule that concern the directory as a whole. It exists only
where there is such knowledge. Cut each sentence that a reader could learn from
the source files.

An instruction in a README says three things: what to do, what goes wrong
otherwise, and each exception that changes how to apply it. It is complete
when a reader who opens no other document can tell a change that it permits
from a similar change that it forbids. Where a decision record holds the
decision, the README repeats only that much and links the record for the
alternatives and the costs. The link's text has the record's number, because
a record's file name can change and its number does not. When the decision
changes, search the READMEs for the number, and hold each instruction that you
find against the record and against the code.

Correct: the README of `store/` says "Check a record before you send it to
the writer (`writer.rs`), and keep such checks out of the writer. It writes
one record at a time, so a slow check there delays every other write. The
writer's own check, which refuses to replace an existing file, stays. Two
requests can pass the same check at once, so a check that must hold for both
needs a lock before the writer. Alternatives and costs:
[record 12](../doc/adr/0012-one-writer-per-store.md)."

Incorrect: the README says "The writer checks nothing. Why: record 12." A
reader who follows it removes the check that protects existing files. Or: the
Map row of `writer.rs` explains in ten sentences how the writer works, and
every task in the directory pays for them.

## A document that changes

A document says what holds today. When what it describes changes, rewrite
each passage that the change touches from the new state, as if it had always
been so. Rule 13 of `comments.md` asks the same of a comment. A passage that
tells what was there before, with words such as "previously", "no longer",
"used to" or "was changed to", is history, and the ladder gives history no
rung.

This holds for every document that a repository keeps: an instruction file
such as `AGENTS.md`, a README, a guideline or a rule file, an architecture
text and a decision record.

- A decision record has two places for what was there before. Its context
  says what the decision came from. Its rejected alternatives name an
  earlier form of the decision once, with who rejected it and why. The part
  that states the decision says only what holds.
- A file that a repository keeps for its history, such as a changelog, is
  what the repository says it is.

Correct: a record's decision says "The server sends the page over the
stream", and its rejected alternatives say "A page that asks again every
second. Rejected by the owner: it loads a server that nothing changed on."

Incorrect: the decision says "The server now sends the page over the stream.
This record first had the page ask again every second, which a review
replaced."

## Finding misplaced knowledge

Walk the documentation top-down and ask of every paragraph, table row and
bullet: "what is the smallest piece of code this is about?"

- The documentation folder: whatever its `AGENTS.md` calls misplaced, by its
  own rules (a routing table, an eviction rule, a budget). Typically sections
  describing a component's internals once that component has a directory, and
  decisions whose code home now exists.
- The `AGENTS.md` of a directory: whatever is no index, as "The index and the
  README of a directory" says. Invariants and reasons go to the `README.md`
  beside it. Map rows are fine; essays about a row's subject are not.
- The `README.md` of a directory: anything about a single file or function
  (algorithm descriptions, field-by-field explanations, "function X does Y
  because Z", edge-case lists), and what the code already shows.
- Commit-message-like notes, leftover plan or TODO files.
- Any document: a passage that tells what the code, a rule or a decision was
  before, as "A document that changes" says.
- File header comments that explain one function in that file.
- Doc comments above a function that explain implementation a caller does
  not need. Implementation notes move inside the body.

Then walk the code bottom-up for the reverse problem, which is rarer:
comments that state cross-file or cross-component facts (protocol rules,
shared invariants, vocabulary definitions). Those move up to the `README.md`
or documentation-folder rung, and the comment becomes a one-line pointer.

Record every finding as one row of the placement plan before changing
anything:

| passage (file:lines) | is about | rung | action | verified against |
| -------------------- | -------- | ---- | ------ | ---------------- |

- is about: the smallest piece of code the passage concerns.
- rung: where the ladder says it belongs.
- action: `move to <file:symbol>`, `pointer`, `delete (duplicate of ...)`,
  `delete (history)`, `keep`, or `report (contradicts code)`.
- verified against: the `file:line` that confirms the passage is true of the
  code today. Empty means unverified, and unverified passages are not moved;
  their action becomes `report`.

## Moving

1. Rewrite for the destination. A paragraph from a design document does not
   become a good comment by pasting it. Keep the facts and the reasons a
   reader of that code needs, drop the rest, and phrase each as a statement
   about the line or the step it explains. A reason lands on the rung of its
   subject.
2. Verify against the code while moving. Documentation that describes
   behavior the code does not have is not moved; it is reported under "Needs a
   human" with both versions quoted, because either could be the wrong one.
3. Delete the source passage. If the source needs to keep the topic visible,
   leave a pointer of one line at most: what, and which file. An instruction
   in a README that rests on a decision record repeats more than that, as
   "The index and the README of a directory" says.
4. Shape the result per `narrative.md`, within the sizes that rule 10 of
   `comments.md` gives. Text above the signature is
   for callers. Text on how a function works goes into the walkthrough inside
   the body, when the function qualifies for one.
5. After writing the destination comment, read it back as a list of separate
   claims and check each one against the code directly below it. Fix or
   delete any claim the code does not bear out.

## Discoverability

Knowledge in a comment or a README is only useful if a reader who does not
know it exists can get to it. After every move, check all three:

1. Reachable by walking. Starting at the root `AGENTS.md` and following Map
   tables down, the reader arrives at the file. Each subdirectory has a row in
   the nearest Map above it, and the file has a row in the Map of its
   directory, or its directory has one where it has no `AGENTS.md`.
2. The Map row advertises it. The row's "When to open" cell names the topic
   in the words a reader would use ("how failed uploads are retried", not
   "network helpers"). Update the cell when knowledge moves in. One short
   phrase per topic; the row is an index entry, not a summary.
3. Findable by search. The comment uses the project vocabulary, as the
   documentation folder defines it, for the concepts it touches, spelled the
   same way, so a text search for the term lands on it. If the code uses a
   different identifier than the vocabulary term, mention the term once.

Also repair what you pass on the way: directories missing from the Map above
them, Map rows pointing at files that no longer exist, files without a row in
the Map of their directory.

## Budgets and checks

While here, run every check the documentation folder's `AGENTS.md` lists
(budgets, greps for words or numbers it forbids) and confirm the section
order it prescribes for component `AGENTS.md` files. Overruns are fixed by
moving knowledge down the ladder, never by splitting a document into more
documents. What cannot be fixed by moving goes in the report. Read each
sentence in scope against `prose.md`, and list each sentence that
breaks one of its rules under "Wording".
