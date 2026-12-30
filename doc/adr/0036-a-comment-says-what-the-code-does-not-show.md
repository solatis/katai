# 0036. A comment says what the code does not show

Date: 2026-12-30

## Context

The first katai held comments to sixteen rules, sorted by what each is about:
the comment above a function, the steps at the top of a body, the notes, the
size of each, what may be named. The owner still refused comments that were
written under them. The refused ones fail by place:

- Above functions there was too much. A comment retold how the function works,
  and a caller had to look for what they needed.
- In long bodies and in tests there was too little. One of the three levels
  that a function could have allowed a body without any comment, and a session
  gave that level as its reason for leaving a match of 45 lines without one.
- Some sentences read like a specification or a paper, and the owner could not
  tell what they meant.

A study took 63 saved comments, of which the owner had accepted 11. Readers
held each comment against several texts of the rules, and every text also
flagged 4 to 6 of the 11 accepted ones.

A replay held `comments.md` against the first katai's files on 2026-12-30. For
nine saved pieces of code, the comments were taken out, and a fresh session
wrote them again from a list of what is known. Each piece ran once with each
set of files. What passes was written down before the first run, from the
comment that the owner had refused or accepted there and its accepted repair.

| The owner's verdict on the saved comment | Cases | `comments.md` passes | The first katai's files pass |
| ---------------------------------------- | ----- | -------------------- | ---------------------------- |
| too long                                 | 3     | 2                    | 1                            |
| too thin                                 | 3     | 2                    | 3                            |
| accepted                                 | 2     | 0                    | 0                            |
| gives no origin of a picked value        | 1     | 1                    | 1                            |

Four of the nine are ties that both sets pass, so they show no gain. Three
more fail with both sets. The new file is ahead in one case and behind in one.
All four failures of the new file are in the comment above the function. Three
are longer than the accepted one by more than half, and one took over an
unexplained word from the comments nearby. Two rules were then reworded:
"The comment above a function is for its caller" and
"A comment is in plain words".

## Decision

The rule file `comments.md` of the standards holds the rules. This record holds
what was decided and what became of each rule of the first katai.

- **The rules go by place**, because a session asks what belongs where it is
  about to write:
  - the top of a file says what the file is for
  - the comment above a function tells its caller what they would otherwise
    get wrong
  - the comment on a type, a field or a constant says which values it holds
    and where a value comes from
  - the top of a body says what no single line shows
  - a line gets a note where a reader would stop
  - a test tells its story at its lines
- **No size and no ratio.** A comment is as long as what its reader lacks, and
  pairs of examples show too much and too little.
- **At the top of a long body stands the numbered list of its steps alone**,
  without an opening (owner, 2026-12-30). A line above it is there only for
  something about the order as a whole. The list is a preference: "Don't be too
  pedantic about this, this is really just my personal preference on how
  comments are written" (owner, 2026-12-30). Prose that explains the approach
  serves as well, and no function is changed for it.
- **In a test the story stands in notes at its lines**, and no numbered list
  stands above it (owner, 2026-12-25).
- **A picked value says that it is a choice.** It gives a reason only where
  whoever picked it had one that is known: "i did not decide this" (owner,
  2026-11-26).
- **A comment names a ticket only at code that came in for a planned one**,
  because the rule "Code that nothing reaches is deleted" of `code.md` asks for
  that note.
- **No reader and no check holds a comment against the file.** A comment that
  stops a reader is found by the cold read, and any other by the owner
  ([0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)).

What became of the rules of the first katai's `comments.md`, `narrative.md` and
`narrative-languages.md`. A rule that the table does not name is carried.

| Rule of the first katai                                                                                                                       | What became of it                                                                                                                         | Why                                                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `comments.md` 1, the comment above a function in one to three sentences                                                                       | Changed: no size, and it says which arguments are valid, their units and what comes before the call                                       | A comment of nine lines was written although this size held, and a caller needs the additions                         |
| `comments.md` 2, each function gets the first of three levels that fits: a walkthrough of its steps, notes at lines, or bare, with no comment | Changed: a function that forwards needs no note, a line gets one where a reader stops, and a body gets its steps where no line shows them | The level "bare" was the reason for leaving hard code without a note                                                  |
| `comments.md` 3, the opening of a numbered list, and an item for each step                                                                    | Changed: a line above the list says only something about the order as a whole, and the list is a preference                               | The opening mostly repeated the comment above the function                                                            |
| `comments.md` 6, the number of each item comes back once in the body, in a fixed form and above any note there                                | Changed: the number comes back at the line where the step starts, with a few words                                                        | A preference needs no form that a script can check                                                                    |
| `comments.md` 10, a normal size for each kind of comment                                                                                      | Changed: no size, and a long comment has paragraphs or a list                                                                             | A size cuts the comment that a caller needs, and does not stop one that says too much                                 |
| `comments.md` 11, a numbered list in a test where a later step relies on an earlier one                                                       | Dropped                                                                                                                                   | The owner had each of these lists moved to the lines (owner, 2026-12-26)                                              |
| `comments.md` 12, a constant says where it came from                                                                                          | Changed: a picked value says that it is a choice, and an unknown origin is left out                                                       | A session otherwise invents a reason                                                                                  |
| `comments.md` 13, no ticket                                                                                                                   | Changed: one exception, at code that came in for a planned ticket                                                                         | `code.md` asks for that note                                                                                          |
| `comments.md` 13, a change to one step means that the whole list is written anew, before the old list is read again                           | Changed: a comment that the change makes false is written anew from the new code                                                          | The rest of the list can still be true                                                                                |
| `comments.md` 14, each unknown reason is a question to the owner                                                                              | Changed: an unknown reason is left out, and asked for only where the next reader could break something without it                         | Most unknown reasons are not worth the owner's time                                                                   |
| `comments.md` 16, a record is cited as `ADR-<n>`                                                                                              | Changed: by its number, in the form that the project uses                                                                                 | The form is the project's                                                                                             |
| `narrative.md`, the table with a row for each function before anything is written                                                             | Dropped                                                                                                                                   | The table was for planning the comments and for checking them, and no check reads their wording                       |
| `narrative.md`, a list of about seven steps means that the function is split                                                                  | Dropped                                                                                                                                   | `comments.md` counts nothing, and the rule "A function works at one level" of `code.md` says when a function is split |
| `narrative.md`, three passes of reading back, for truth, cuts and gaps                                                                        | Changed: one step, which holds each sentence against the code                                                                             | The cuts are the rules themselves, and the cold read finds the gaps                                                   |
| `narrative.md` and `narrative-languages.md`, the examples, in files of their own                                                              | Changed: each pair of examples stands below its rule                                                                                      | A session reads a rule and its example together                                                                       |

## Rejected alternatives

Each was rejected by the session that wrote this record, except where the entry
names the owner.

- **An opening sentence above the list of steps**, as in the first katai.
  Rejected by the owner (owner, 2026-12-30): it mostly repeats the comment above
  the function.
- **The list of steps as a requirement.** Rejected: the owner calls it a
  preference, and code that the owner accepts explains itself in prose.
- **A size for each kind of comment.** Rejected: a comment of nine lines
  was written although the size was three sentences, and a cap cuts the comment
  that a caller needs.
- **The three levels.** Rejected for the reason in the table.
- **A numbered list above a test whose steps depend on each other.** Rejected
  by the owner (owner, 2026-12-26). A later step says at its line what it relies
  on.
- **An audit of comments.** Rejected: every text that was tried also flagged
  comments that the owner had accepted, and record
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) dropped the
  audit of the wording.
- **A controlled language with a fixed dictionary.** Rejected, as in the first
  katai: it changes the voice of every sentence to repair a few kinds of
  sentence.
- **A list of banned words.** Rejected, as in the first katai: a word such as
  "holds" is right in some sentences, and a list invites a swap of one word.

## Consequences

- The replay shows no overall gain over the first katai's files: each set
  passes five of nine cases. It is small, with one run for each case and set.
- No session ran with the reworded rules on the comment above a function. The
  owner chose to run no second round (owner, 2026-12-30).
- A comment that breaks the file and stops no reader is found by the owner
  alone. Comments that the owner refuses in several reviews, for a reason that
  the file names, are the evidence that brings a check back.
- Two functions of one repository may explain themselves in two forms.
- A session has no number to hold a long comment against.
- How the sentences of a comment read stands in two rule files: in short in
  `comments.md` and in full in `documents.md`. Whoever changes one of the two
  changes the other.
- The note that names a ticket goes stale where the ticket closes and the code
  still has no caller. The rule of `code.md` then deletes the code with its
  note.
- The cases of the replay are the owner's and lie outside the repository. A
  later change of the file can repeat the replay only there.
