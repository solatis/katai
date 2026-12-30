# Where knowledge is written down

Read this before you write down a rule, a reason, a decision or the meaning
of a word, before you add or move a document, and before you add, rename or
remove a file in a folder that has an index. `documents.md` says how the text
of a document is written, and `comments.md` how a comment is.

Each rule has a title in bold. `SKILL.md` beside this file says which rule
holds where a repository states another one, which documents state a rule, and
how a departure cites a title. Where a document of the repository says where
its documents live, that holds in place of the places named below.

## The place

- **Knowledge stands once, close to what it concerns.** Where a type or an
  assertion can state it, write it there. Where `tests.md` asks for a test of
  it, write that test. For the rest, go down this table and take the first
  row that covers everything the knowledge is about.

  | It is about                                              | It stands in                                                                         |
  | -------------------------------------------------------- | ------------------------------------------------------------------------------------ |
  | one file that can hold no comment, such as a `.json`     | the `README.md` of its folder                                                        |
  | any other single file, or a part of it                   | a comment, at the place that `comments.md` gives                                     |
  | several files of one folder                              | the `README.md` of that folder                                                       |
  | several folders below one folder other than the root     | the `README.md` of the lowest folder that holds them all                             |
  | how parts of the project work together, as a description | the documentation folder, or the root instruction file where there is no such folder |
  | how to work in the project, as a rule                    | the root instruction file, which every session reads                                 |

  A choice between alternatives also gets a decision record where it reaches
  beyond one file and a later change could undo it without knowing why. The
  record holds what lost and what the choice costs. Where the repository
  keeps no records, write both beside the reason, at the place that the table
  gives.

  How something was before gets no place, because git keeps the history. A
  plan, a review and a conversation get none either. `documents.md` names the
  documents that keep history all the same. A reason or a rule that came up in
  a plan, a review or a conversation does get its place.

- **A rule of the project stands in the lowest folder that covers it.** A
  rule about more than one file stands in the `README.md` of the lowest folder
  that holds everything the rule concerns. Where only the root holds all of
  it, the rule stands in the root instruction file. A rule about a single file
  stands where the table puts it. The exception is a departure from a default
  of the standards. It stands in the README also where it concerns a single
  file, because a departure counts only in a document, as `SKILL.md` says.

  Demand no more than the author of the rule said. Add the reason and the
  exceptions that you know, as the rule
  "An instruction is complete without its record" asks. Change each sentence
  that says the opposite in the same commit.

  "Amounts are in cents" stands in the README of `billing/` where only that
  folder handles amounts. In the root file, every task would pay for it.

- **A reason stands at what it explains.** Write it down once, also where the
  owner gave it only in a conversation. The owner is the person that started
  the work. A condition that settles one proposal gets no sentence, such as
  "yes, if it is done before the release". A condition that holds from now
  on, such as "no new dependency in this folder", is a rule.

- **Knowledge is found from the root.** After you write something down, check
  the ways to it:
  - The indexes that the repository has lead to the file.
  - The "When to open" of its row says the task in the words that a reader
    would use, such as "changing how a failed payment is retried".
  - A search for the project's word finds the text.

- **Knowledge that moves leaves no copy.** Rewrite it for its new place, hold
  it against the code, and delete it at the old one, which keeps at most a
  pointer of one line. The one repetition is an instruction that rests on a
  decision record, by the rule
  "An instruction is complete without its record".

## A folder

- **An index leads to files, and a README holds the rules.** Every task reads
  the index of a folder, and only a task that needs the rules reads the
  README.

  The `AGENTS.md` of the folder is the index. It holds one sentence on what
  the folder is, the commands that are run for this folder alone, and a table
  with a row for each file and each subfolder:

  | File        | What                         | When to open                                                         |
  | ----------- | ---------------------------- | -------------------------------------------------------------------- |
  | `README.md` | The rules of the payments    | Changing how a payment is checked or stored                          |
  | `retry.py`  | Sends a failed payment again | Changing when a payment is tried again, finding a payment sent twice |
  | `bank/`     | The clients of the banks     | Adding a bank                                                        |

  For the index and its rows:
  - A commit that adds, renames or removes a file changes its row.
  - "When to open" names tasks, each with a verb. "Working with payments"
    fits every task, so it leads nowhere.
  - A rule, a reason or an account of how the code works stands in the README
    or in the file that it concerns, and not in the index.
  - The files of a subfolder without an index are listed by their path in the
    nearest index above it. The root's `AGENTS.md` needs no such list.
  - A subfolder that holds only the tests of a listed file gets no row where
    it has an index of its own.

  The `README.md` beside it holds the rules, the reasons and the departures
  that the code does not show. It exists only where there are any. It counts
  as an instruction file, so a departure that it states holds.

  An index is encouraged, also for a folder with a single file, where your
  change does one of these:
  - It creates the folder.
  - It gives the folder a `README.md` with rules, which nobody finds without
    an index.
  - It works in the folder, and the repository has indexes in other folders.

  None is required, and a folder without one is no defect.

  In three places the `AGENTS.md` holds the rules too:
  - In the root and in the documentation folder, because every reader there
    needs them.
  - In a folder whose `README.md` is for the users of the project, such as
    the public page of a package.
  - In a folder whose `AGENTS.md` holds its rules already. Add yours there, so
    that the rules of one folder stay together.

  Where the repository keeps its instructions under another file name than
  `AGENTS.md`, its indexes have that name.

- **An instruction is complete without its record.** An instruction in a
  README says what to do and, as far as they are known, what goes wrong
  otherwise and each exception. It is complete when a reader who opens no
  other document can tell a change that it permits from a similar one that it
  forbids. Where a decision record holds the alternatives and the costs, link
  it by its number.

  Right: "Check a payment before you hand it to the sender, and keep such
  checks out of the sender. It sends one payment at a time, so a slow check
  there delays all others. Its own check, which refuses a payment that was
  sent before, stays. Alternatives and costs: record 12."

  Wrong: "The sender checks nothing. Why: record 12." A reader who follows it
  removes the check that stops a payment from being sent twice.

## Words and decisions

- **A settled word stands in "Words of the project".** Where the owner
  settles what a thing is called, write it into that part of the root
  instruction file, or into the document that defines the project's words
  where there is one. The entry says the word, what it means and which word
  it replaces: "**Order**: what a customer buys at once, from the cart until
  after it is sent. Replaces: purchase."

- **A decision record has one subject.** Its name says that subject. Look for
  a record on the subject first, and change that one where it exists. A
  record says what holds. It says the rest as far as it is known, and leaves
  out what is not:
  - Who chose it. A choice stands as the owner's only where the owner's own
    words make it.
  - The reason. Take out a reason that turns out to be wrong.
  - The cost that was accepted.
  - What lost, and why. An alternative that nobody weighed is not named.
  - What is left out or is good enough for now, and what would bring it up
    again.

  A property that merely happens to hold is no decision.

- **A record is never the only home of a rule.** Write the rule also where
  those who have to follow it look, such as in the README of the folder. A
  session that changes the code opens that README, and it opens a record only
  where something sends it there.

## What no document says

- **No document names the work at hand.** An instruction file, a record or a
  description of the design names no milestone, no ticket and no plan,
  because the sentence is out of date once the work is done. It may say what
  is missing and what would bring it.

  Right: "The export has no paging. It needs paging once a customer has more
  than 10,000 orders." Wrong: "Paging comes with ticket 214." A note at
  code that came in for a planned ticket is a comment, and `comments.md`
  allows it.

- **No text speaks of the work with katai.** katai is the program whose stages
  lead a session through its work. No text of the project names a stage, a
  step or a command of katai as the way in which something came about or has
  to be done. A reader of the project does not have to know
  katai. "Approved in the plan review" breaks the rule. The rule does not
  hold for `.katai/config.yaml`, which is katai's own file.
