# 0001. The postmortem records lessons and changes no rule

Date: 2026-11-29

## Context

Once the owner approved the build review of each pull request of a unit, and
before its merge, the postmortem reads the owner's remarks on the unit's
reviews. It used to turn the recurring ones into proposals, ask the owner, and
land the accepted ones at once: a rules pull request against katai's clone or
the repository, or an edit to the owner's own configuration.

Two things went wrong with that. A rule rewritten after each unit is weighed
against one unit's remarks, and an agent that rewrites rules one unit at a
time over-corrects: the next unit's opposite complaint swings the sentence
back. And the merge stage runs in the repository the unit was built in, not
in katai, so a katai lesson landed from there edits katai from a session
that has no business changing it.

A record written straight from the postmortem has a third problem: it
carries every mark at one weight. The agent cannot tell a remark that
matters for the units to come from a passing one, and a batch reading of
many such records drowns the first in the second.

As first decided, the postmortem also read far beyond its unit. To find a
class and its opposite complaints, it read the records of every
repository's units and searched the owner's remarks in every project. To
find the sentence that covers a class, it read every katai skill, katai's
records and the owner's whole configuration. It did both in each of its two
passes. A record of a public repository could then quote the owner's words
from a private one, and each pass read tens of thousands of lines for a
unit whose marks fit on a page. Yet the owner's remarks already show what
recurs, and the review of each pull request head names the rule sentence
the build had followed.

A record of evidence and diagnosis alone says what went wrong and not what
would keep it from coming back. The owner knows that at the end of the
unit, as the owner knows which remark mattered. The later session would
have to work it out again from excerpts.

## Decision

The postmortem reads one unit and keeps its look at why short. It sums up
what went right and what went wrong, and it sorts the lessons that follow.
It reads the unit's marks, the unit's reviews, the commits that answered
them, and the file of each rule sentence a review named. A class shows in
this unit's marks: in two reviews or more, or in the owner's words that it
recurs. The look at why ends at the sentence the reviews named. Where they
named none, it ends at this repository's instruction files and, for a picked
lesson, at katai's text on the subject of its marks. The postmortem reads
no record of another unit and no remark made in another repository.

The postmortem runs in two passes. The first sorts every mark and returns
the candidate lessons, a class or a place each, with a one-sentence
assessment, under one line on what went right and one on what went wrong.
The postmortem stage asks the owner which to capture, as one checklist with no
recommendation and nothing picked in advance, and the owner may correct an
assessment in words.

The second pass takes the sort from the first and drafts the record from
the owner's pick. Each picked lesson holds its evidence and a before and
after: the marked excerpt at the reviewed head and the same excerpt after
the commit that answered it, the rule sentence that covers it, or the files
that were read and hold none, and its home. A picked class also holds what
failed and the opposite marks of the same unit. A lesson not picked is one
line.

A picked lesson also holds a direction where a clear one exists: one sentence
that says what the work would do instead, taken from the owner's words and the
after. A direction names no file, quotes no sentence to replace and sets no
number, so the draft holds no proposed rule text. A lesson gets no direction
where its marks could be answered by two changes that pull apart, or where an
opposite mark of the unit stands against the change. The postmortem stage
writes the draft to `postmortem.md` in the unit's folder,
`~/.local/state/katai/<host>/<owner>/<repo>/units/<number>-<unit>/`
([0028](0028-each-unit-has-a-folder-of-its-own.md)), as the second pass
returned it, and the owner does not review it (owner, 2026-12-02). The
pick decides which lessons the second pass works out in full. Where the second
pass answers one line instead of a draft, such as `no draft` where the owner's
answer is missing from `candidates.md`, the postmortem stage writes no
record. It keeps the candidates file, so that `kt-postmortem <unit>` runs the
second pass again from it (owner, 2026-12-02). The task files of both passes
stay in the unit's `checks/` folder, as every file of a unit stays
([0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md)).
The postmortem's step `after` names the line that the pass answered. The owner does not review the record,
so that line is the only place where the owner sees the one-line answer. The
postmortem stage asks nothing about rules.

A lesson stays in the record of its unit and is never committed into a
repository. It is input for a later change of documentation, code or
structure, and that change states a fact or an instruction. No stage turns
a record into a rule change. Reading the records of many units together,
across repositories, belongs to a later improvement session, which is any
session that the owner starts for it: a katai unit, or a session outside the
stages (owner, 2026-12-25). A katai rule changes only from a session in
katai's clone. Where the owner asks for a katai change from another
repository, the request goes into `asked.md` in the unit's folder and the
postmortem carries it into the record.

## Rejected alternatives

- Propose and land at merge time, as before. Rejected for the over-correction
  and the cross-repository edit above.
- Record only katai lessons and keep landing lessons for the repository and
  the owner's configuration at merge time. Rejected: the over-correction does
  not depend on where the sentence lives.
- Record proposed sentences beside the evidence. Rejected: a sentence written
  from one unit anchors the later batch reading on that unit's view. A
  direction is weaker than such a sentence and still anchors that reading.
  The decision takes that trade, because a direction comes from the owner's
  words and the after, and the later session weighs the directions of many
  records against each other.
- Give a direction with each candidate. Rejected: the owner would weigh a
  lesson by how easy its fix looks, and the work is spent on lessons the
  owner does not pick.
- Give every picked lesson a direction. Rejected: where the evidence does
  not point at one change, the direction is a guess, and the later session
  starts from it.
- A stage that reads the records and proposes a batch. Not built: the later
  improvement session is any session that the owner starts for it.
- Write the record uncurated and let the batch reading weigh it. Rejected:
  the reader of a batch no longer remembers which remark mattered, and the
  owner who made it does, at the end of the unit.
- Draft every lesson in full and let the owner keep or drop each one.
  Rejected: the owner would review the before and after of lessons that do
  not matter, which is the noise the pick removes, and the work of taking
  them is spent for nothing.
- Drop the lessons the owner does not pick. Rejected: a minor
  place that recurs in later units is the evidence of a class, and one line
  keeps it at little noise.
- Show the draft for review before the record is written. Rejected by the
  owner, who found that after the pick the draft needs no review (owner,
  2026-12-02).
- Lead a one-line answer of the second pass back to the pick. Rejected: a
  missing candidates file leaves the pick nothing to offer, and an answer
  that the second pass cannot read would loop the pick and the draft
  without end.
- Write the one-line answer of the second pass as the record. Rejected: a
  record that reads `Status: recorded` ends the unit's wait for its
  postmortem, so a rerun of the second pass from the owner's pick would no
  longer start.
- Let the postmortem propose a pick. Rejected: a weight shown first is the
  weight the owner starts from.
- Find classes and opposite complaints in the records and remarks of every
  repository. Rejected: one repository's record would quote another, which
  may be private, and the reading across units belongs to the later
  improvement session.
- Read every rule file of katai and of the owner's configuration to find
  the sentence that covers a class. Rejected: a search through every rule
  file is the deep look that belongs to the later session.
- Read only this repository's instruction files where the reviews named no
  sentence. Rejected: a lesson that concerns katai then read as covered by no
  rule, also where a rule of katai covers it.
- Commit a lesson into the repository's instruction files. Rejected: a
  lesson is the evidence of one unit, and a repository keeps the fact or
  the instruction that a later change draws from it.

## Consequences

- A postmortem asks no question about rules, and no rules pull request
  comes out of it. It asks one checklist of lessons, and no question to the
  owner follows it.
- Where the second pass answers one line, the postmortem stage still opens
  the merge of the unit, and the owner runs the postmortem again with
  `kt-postmortem <unit>`, also after the merge. The record of such a unit
  then comes after its merge
  ([0024](0024-the-postmortem-is-a-stage-of-its-own.md)).
- A postmortem reads one unit, so its cost does not grow with the number of
  repositories, records or installed skills.
- A class that spans units shows only when the later session reads the
  records together, so a defect may recur for a few units before its rule
  changes.
- A class whose reviews named the wrong sentence keeps that sentence in its
  record, because the postmortem searches no further.
- A record carries one unit's view of the fix, and the owner does not read
  its directions before the record is written. The later session starts
  from the record, so it tends to follow a direction more than the evidence
  beside it, as the rejected alternative of proposed sentences says.
- A record quotes the owner's words and its own repository's names. It
  stays on the machine and quotes no other repository, and a katai change
  written from it is stated in general words.
- No lesson reaches a commit, so a repository's tracked files hold facts and
  instructions and no history of reviews.
