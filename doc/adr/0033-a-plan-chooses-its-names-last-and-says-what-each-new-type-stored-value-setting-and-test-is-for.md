# 0033. A plan chooses its names last, and says for each new type, stored value or setting and for each test what would be lost without it

Date: 2026-12-30

## Context

In the first katai a session chose each name while it wrote the plan, and
the code audit read the name beside its reason. In the saved runs that
audit flagged 1 of 17 names that the owner later rejected.

More rule text did not help. Four changed texts flagged 15 to 17 of 28
rejected names, against 14 with the text as it was. The text as it was
flagged those 14 in at least two of three runs. Ten of the 28 were flagged
by no text in any run, because each is a good word that is wrong for this
project.

A new type counted as free. Its row in a plan was the row of a new name,
and in one unit 7 of 8 such rows gave the cost as "none". A check that was
asked what the plan would be without a piece moved no needless type in 11
runs.

No text said that a test or a fix is not worth having. Of 16 findings
whose fix or test the owner later refused, the rules left none alone in a
replay.

The owner chose that one more reader per unit reads each new name without
its reason, and asked that every mismatch be shown: "all mismatches should
be shown, and reported "initial X, cold reader thought Y, name chosen Z""
(owner, 2026-12-25).

## Decision

- **The step `names` of the plan stage chooses the new names of all plans
  together**, after the checks and before the review
  ([stages.md](../stages.md), "The contract of each stage"). It takes each
  new name that crosses files. A name crosses files where something outside
  its own file refers to it, such as another file, a command line, a stored
  file or a document.
- **For each name the session says in one plain sentence what the thing
  is, without the name.** It searches the tree and the other plans for a
  word that is used already, and writes candidates that differ in the main
  word. A word from the ticket or the brief is a candidate and no answer.
- **For a new name, a word that the owner settled wins, then the project's
  word, then the field's** (owner, 2026-12-25: "The project's word first").
  Record
  [0028](0028-the-names-of-the-first-katai-and-what-replaced-them.md) holds
  the names that the owner settled with the design.
- **One reader reads the names once in a unit.** It gets each name with the
  kind of thing that it names, such as a type, a file or a step. It gets no
  plan and no description. It says what it takes each name for and proposes
  nothing. The session compares each answer with the sentence that it wrote
  before. Where the reader took the name for something else, the session's
  verdict is "differs", and where the reader could not say what the name
  stands for, it is "cannot tell". Both reopen the name: the session chooses
  again, and may keep the first name. No reader reads what it chooses then.
  "Partly", where the answer fits the sentence in part, reopens nothing.
- **The read runs in the first visit of the step that ends with
  `names chosen -> review` and has a name to read.** That is a name that
  this visit chose, or one that an earlier visit wrote into
  `checks/names.md` without an answer of the reader. The read runs just
  before the transition, over every name chosen until then. A visit that
  ends with
  `the design is in doubt -> clarify` starts no reader, and writes the names
  that it did choose into `checks/names.md` without an answer of the reader.
  A visit after the read takes only the names that are new since, and starts
  no reader, also where the design was drafted again in between.
- **The session writes what the reader took each name for, and the name
  chosen with its reason, into `checks/names.md`.** The file shows a later
  visit which names are chosen and whether the read ran. The reader of the
  names submits nothing and answers in its last message, as record
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) has it
  for a reader of a whole unit. The session writes each chosen name into
  the plans, and searches all plans of the unit for the name that it
  replaces.
- **The step has no guard.** Where the plans hold no new name that crosses
  files and that `checks/names.md` lacks, the step chooses nothing. Where no
  name of `checks/names.md` waits for the read either, it starts no reader,
  writes nothing and ends with `names chosen -> review`.
- **The step ends with `names chosen -> review`, or with
  `the design is in doubt -> clarify`** where a name cannot be chosen
  because the thing does two jobs or stands in the wrong place.
- **The message of the plan review leads with the new names, each with a
  why.** Below them stands one line for each name that the reader took for
  something else or could not tell: the first name, what the reader took it
  for, and the name chosen (owner, 2026-12-25). Where the session keeps the
  first name, the line says so and why. A name that the reader took partly
  for what it is gets no line.
- **Then come what the owner settled, what the plan proposes, the cleanups
  and the tickets for larger defects, the tests, and the findings on the
  code that are left alone.** A new piece appears once. Record
  [0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md) holds
  the cleanups and the tickets.
- **A finding on the code that is left alone is a true finding of a check
  of the plan that is closed `declined: <reason>` because no user or
  caller takes the step that its case needs** (owner, 2026-12-25: "Left
  alone unless the work is planned"). The message shows each in one plain
  line, so that the owner can overrule it. Such a finding on a test is not
  shown, and stays in `checks/`. Such a finding is no defect
  that record 0030 has a unit clean up or turn into a ticket, because nobody
  meets its case.
- **A plan holds a table of its new types, stored values and settings**
  (owner, 2026-12-30). A new function gets no row. A row says what the plan
  would be without the one that it names, what it would then lose, and the
  smaller form that would do. Where the plan would lose nothing, that one is
  not planned.
- **A plan holds a table of its tests.** A row says the failure that the
  test finds and who meets that failure.
- **The linter finds the two tables by their headings and columns**, which the
  entry on a plan in `doc/stages.md` gives.
- **Where a row of either table names something for which another piece of
  code, new or existing, has a similar name or task, the row says how the
  two differ** and why the other one does not serve.

## Rejected alternatives

Each was rejected by the session that wrote this record, on the measurement
that the entry gives, except where the entry names the owner.

- **More rule text on names.** Rejected: four changed texts flagged 15 to
  17 of the 28 rejected names, against 14 with the text as it was.
- **A name chosen while the plan is drafted**, and judged by the audit that
  reads it beside its reason. Rejected: that audit flagged 1 of the 17 names
  that the owner later rejected.
- **The step without a reader.** Rejected: the verdicts "differs" or
  "cannot tell" fell on 11 or 12 of 28 rejected names and on 1 or 2 of 14
  accepted ones, and the reader caught two of the ten that no rule text
  caught in any run.
- **The name alone, without the kind of thing that it names.** Rejected: a
  bare word such as `names` can be a step, a file or a field, and the reader
  would answer "cannot tell" for the wrong reason. The measured reader saw
  the kind too.
- **A line in the message for each name that the reader took partly for
  what it is.** Rejected: counted with the two verdicts above, "partly"
  fell on 8 to 10 of 14 names that the owner had chosen or approved.
- **A reader at every visit of the step.** Rejected by the owner's pick of
  one more reader per unit (owner, 2026-12-25). The owner had found before
  that "there are too many cold readers" (owner, 2026-12-18).
- **A possible second reading as a finding**, where the reader took the
  name for what it is and a second reading of it is possible. Rejected: it
  fell on 9 of 14 names that the owner had chosen or approved.
- **The field's word before the project's, for a new name.** Rejected by
  the owner (owner, 2026-12-25), who had held the project's own terms
  against the field's word in one case on that day. What the owner gives
  up: a term that an engineer from outside knows at once.
- **A guard on the step.** Rejected: a guard is computed by the program
  from the settings and the state of the run, and whether a plan holds a new
  name that crosses files is a judgement of the session.
- **The question "what would the plan be without this piece" asked by a
  check alone.** Rejected: it moved no needless type in 11 runs. Two
  sentences in a rule file, which said that what exists already counts as
  less than a new piece, moved none in 5 runs. A row of the plan removed
  one needless type in 2 of 3 runs and another in 3 of 3. That row said
  that a piece which the plan would not miss is not planned.
- **A row for each new function too.** Rejected by the owner (owner,
  2026-12-30): in a replay such a row also dropped small helpers with one
  caller, about a third of what it dropped.
- **Mismatches that the session repairs and does not show.** Rejected by
  the owner (owner, 2026-12-25), who judges such a name themselves: "this
  allows me to catch weird names and/or ask questions to better understand
  the architecture" (owner, 2026-12-30).

## Consequences

- The step and the reader never ran together in a replay. The step alone
  halved the names that two judges called a defect, from 24 and 25 to 12 of
  221, and one change in six made a name worse.
- The measured reader saw more than this one: with each name the kind of
  thing and, where there was one, a line of code that uses the name. Another
  judge compared its answer with what the thing is, and here the session
  that chose the name compares.
- A name that the brief brings is settled before the plan stage. In the
  replay the step left a rejected word alone because the brief used it.
  Such a name has to be caught where the brief is written.
- Twelve of the 28 rejected names were caught neither by the rule text as
  it was nor by the reader. The text caught 14 in at least two of three
  runs, and the reader caught two more. The twelve need the project's own
  words or the owner's taste.
- The order of the three sources of a word was not tested.
- The row also drops types, stored values and settings that the owner would
  keep: 1 to 9 further ones per plan in the replay, and which one goes
  differs between two runs. The plan review is where the owner puts one
  back. The tested row was that of a new type. It also said that the cost
  of such a row is never "none", which the table of a plan does not say.
- No replay ran on the table of tests.
- A name that a later visit adds is read by no reader, and neither are the
  names of a design that was drafted again after the read.
