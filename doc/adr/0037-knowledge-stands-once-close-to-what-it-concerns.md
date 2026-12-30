# 0037. Knowledge stands once, close to what it concerns, and a document reads as if it had always been so

Date: 2026-12-30

## Context

The first katai had a file on the sentences of comments and documents, and one
on the place of knowledge. The second was written for a session that repairs
the documents of a whole repository: it walked through all of them and listed
each passage in a wrong place. A session that has one reason to write down
needs a shorter answer.

The owner asked for two things:

- "AGENTS.md instructions as "close" as possible to where it's relevant"
  (owner, 2026-12-25).
- "capturing "invisible knowledge", i.e. why something was decided or done, is
  very important" (owner, 2026-12-25).

One session tried the files on 2026-12-30, in a scratch repository of an
invented shop. It got the folder of the standards and eight things to write
down: rules on one folder, on two folders and on the whole project, a
departure, a fact about a `.json` file, a settled word, a reason for one
function and a changed decision. No rule file was named to it. It opened
`documents.md` and `knowledge.md`, put each thing at its place, and rewrote
the record of the changed decision in place. What passes was written down
before the run, and the session passed.

## Decision

The rule files `documents.md` and `knowledge.md` of the standards hold the
rules. This record holds what was decided and what became of each rule of the
first katai.

- **Knowledge has one home, close to what it concerns.** A table of
  `knowledge.md` goes from a single file to the whole project, and the first
  row that covers everything the knowledge is about gives the place.
- **A rule of a project stands in the README of the lowest folder that holds
  everything it concerns**, and in the root instruction file where only the
  root does.
- **Why something is done or was decided is written once, at the thing that it
  explains**, also where the owner said it only in a conversation.
- **A text that changes is rewritten in place**, as if it had always been so.
  A decision record keeps its context and its rejected alternatives, and a
  document whose subject is the change, such as a changelog, says what was
  before.
- **A record has one subject and is never the only home of a rule.** A session
  that changes the code opens the README of the folder, and it opens a record
  only where something sends it there.
- **No document names the work at hand.** A milestone, a ticket or a plan is
  out of date once the work is done. A document may say what is missing and
  what would bring it.
- **No text of a project speaks of the work with katai.** A reader of the
  project does not have to know katai. The rule forbids a stage, a step or a
  command of katai as the way in which something came about or has to be done,
  so a project whose subject is such a program is not hit.
- **Which documents state a rule stands in `SKILL.md`**, because every session
  has to know which rule wins. `knowledge.md` says where a new rule is written.

The index and the README of a folder are the subject of
[0021](0021-a-folder-has-an-index-and-a-readme.md), and the comments of the code
that of [0036](0036-a-comment-says-what-the-code-does-not-show.md).

What became of the rules of the first katai's `prose.md` and `placement.md`. A
rule that the table does not name is carried.

| Rule of the first katai                                                                               | What became of it                                                                                                                                                                | Why                                                                                                                                       |
| ----------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `prose.md`, one set of rules for the sentences of comments and documents                              | Changed: `documents.md` has them in full, and `comments.md` in short                                                                                                             | A session that writes only code does not open `documents.md`                                                                              |
| `placement.md`, five rungs for a line, a step, a function, a type and a file                          | Changed: one row for a single file, which leads to `comments.md`                                                                                                                 | `comments.md` goes by place and says which one                                                                                            |
| `placement.md`, several components go to the documentation folder                                     | Changed: several folders below one folder go to its README, how the parts work together to the documentation folder, and how to work in the project to the root instruction file | A rule on two folders otherwise stood far from both                                                                                       |
| `placement.md`, a type, an assertion or a test states it where it can, with one line of prose at most | Changed: it gets a test only where `tests.md` asks for one, and the prose has no size                                                                                            | A test for each sentence is more than `tests.md` asks for                                                                                 |
| `placement.md`, a repository that the owner shares takes only some of the places                      | Dropped                                                                                                                                                                          | Every repository is treated alike (owner, 2026-12-27)                                                                                     |
| `placement.md`, an index for each folder that is created or worked in                                 | Changed: also for one that gets a README with rules, and for one that is worked in only where other folders have an index                                                        | A small fix in a repository without indexes otherwise adds one, and nobody finds a README to which no index leads                         |
| `placement.md`, the index above has a row for a subfolder without an index                            | Changed: it lists the files of that subfolder                                                                                                                                    | The files are otherwise listed nowhere                                                                                                    |
| `placement.md`, only a changelog keeps history beside the records                                     | Changed: each document whose subject is the change itself does                                                                                                                   | An upgrade guide has to say what was before                                                                                               |
| `placement.md`, the walk through all documents for misplaced knowledge, with its table of findings    | Dropped                                                                                                                                                                          | It is the work of a repair, and not of whoever writes something down                                                                      |
| `placement.md`, a passage that the code contradicts is not moved and goes into a report               | Changed: what moves is held against the code                                                                                                                                     | The report was part of the repair                                                                                                         |
| `placement.md`, a moved text follows the sizes of a comment                                           | Dropped                                                                                                                                                                          | A comment has no size ([0036](0036-a-comment-says-what-the-code-does-not-show.md))                                                        |
| `placement.md`, repair the rows of the index that you pass                                            | Dropped                                                                                                                                                                          | Another rule covers it: a unit cleans up what it finds near its work ([0030](0030-a-unit-cleans-up-what-it-finds-wrong-near-its-work.md)) |
| `placement.md`, the size limits and the checks of the documentation folder                            | Dropped                                                                                                                                                                          | They are the work of a repair, and a size limit cuts what a reader needs                                                                  |

## Rejected alternatives

Each was rejected by the session that wrote this record.

- **One list of rules in the root instruction file.** Rejected: every task
  pays for all of them.
- **A reason that stays in the plan or in the conversation.** Rejected: it is
  discussed again later.
- **A part of record
  [0034](0034-the-standards-are-defaults-and-each-rule-has-a-title.md).**
  Rejected: its subject is the form of the standards, and a record has one
  subject.
- **"Single source of truth" as the whole rule.** Rejected: it says nothing of
  the place.
- **`prose.md` and `placement.md` as the names of the files.** Rejected: the
  first says how something is written and leaves open what, and the second
  leaves open what is placed.
- **No sentence on what is left for later in a document**, as the wider reading
  of the rule on the work at hand. Rejected: a record could no longer say what
  it leaves open.
- **An exception by name for katai's own repository** in the rule on the work
  with katai. Rejected: no stranger could use that sentence.

## Consequences

- The trial is one session with one task, and none ran with the first katai's
  files beside it. It shows that the files can be found and followed, and no
  gain over the older ones.
- A rule that comes to concern a second folder has to move.
- The code and the documents hold more sentences than before.
- Until the switch, the rules on the place of knowledge stand in the root
  `AGENTS.md` of this repository too, and those on rewriting a record in the
  `AGENTS.md` beside this file.
