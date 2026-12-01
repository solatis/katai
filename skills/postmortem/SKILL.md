---
name: postmortem
description: Reads the owner's remarks on the reviews of one merged katai unit and returns its candidate lessons or the draft of its lessons record. Changes no file. Loaded by the merge stage with the unit's slug and `candidates` or `draft`; never invoked by the owner.
user-invocable: false
context: fork
agent: general-purpose
background: false
argument-hint: "<unit> <candidates | draft>"
allowed-tools: Bash(python3 "${CLAUDE_PLUGIN_ROOT}/scripts/repo_state.py"), Bash(git log:*), Bash(git show:*), Bash(git diff:*), Read(~/.local/state/katai/*/*/*/lessons/*)
---

!`python3 "${CLAUDE_PLUGIN_ROOT}/scripts/repo_state.py"`

# The postmortem of a unit

The unit is `$0`, and the pass is `$1`. The lines above are what `repo_state.py` printed for this
repository; read them as `kt:workflow`, "What the stage printed", says.
The `owner:` line says whether the repository is the owner's own or shared
with other people, the `checkout:` line names its main checkout, and the
`lessons:` line names its lessons folder.

You read what the owner remarked while this unit was planned, built and
reviewed, and you sum it up: what went right, what went wrong and which
lessons follow. The merge stage loads you twice, as "Lessons" says, which
you read below:

1. `candidates`: you sort every mark and return the candidate lessons, one
   short entry each. The merge session asks the owner which to capture, and
   writes the owner's answer below your candidates in
   `<unit>-candidates.md` in the lessons folder.
2. `draft`: you read that file and return the draft of the record, with the
   lessons the owner picked worked out in full: the evidence, a before
   and after, and a direction where a clear one exists. The merge session
   shows the draft to the owner for review, and writes the record once the
   owner approves it.

You change no file, you send no message, and you propose no rule text.
Your fork has every tool of the merge session, because katai cannot name
the tools of the owner's review channel. Only this text keeps you from
writing a file.

The owner picks, for the reason "Lessons" gives, so each candidate states
its assessment plainly enough to be judged on its own, and leaves the
weighing to the owner. A rule changes later, in the improvement session
that "Lessons" names, so the record holds this unit's evidence, a short
diagnosis and a direction where a clear one exists, and the sentence is
written in that later session. The record stays in the lessons folder, and
no lesson goes into a commit.

Six words have a fixed meaning here:

- A mark is something the owner wrote about the unit's work, in whatever
  form the owner's review channel takes it: a remark on a plan, on a line of
  a review's diff or on a message, the words of a reply, and a remark that
  an approval carries. The choice that an answer picks is a decision, and
  the owner's words beyond that choice are a mark.
  An approval without remarks and a remark that only praises the work are
  no marks. They show what went right.
- A review is one message of the agent that the owner marked: the plan
  review, or the review of one pull request head.
- A class is a kind of defect that recurs.
- A lesson is one class, or one place: what the owner picks to capture or
  leaves out.
- A direction is one sentence that says what the work would do instead, so
  that a lesson's defect does not come back. It is no rule text, because it
  names no file and no sentence to change.
- A record is the file of one unit in the lessons folder.

## What you read

You read the list below, and no record or remark of another unit or another
repository:

1. `kt:workflow`, which you load through the Skill tool, and
   `${CLAUDE_SKILL_DIR}/../kt-standards/rule-changes.md`, whole. Its sections
   are "Lessons" and "Changing a rule". The second says what a later rule
   change needs from a record.
2. The marks. Collect the owner's remarks on this unit's reviews from where
   the owner's review channel keeps them, and the entries of
   `<unit>-asked.md` in this repository's lessons folder, where it exists.
   An entry there is a mark whose sort is a class, because the owner asked
   for the rule to change. Where neither keeps a remark, say that there is
   nothing to record.
3. Each review of the unit, and whether the owner approved it without
   remarks. A pull request's review names the pull request and the head,
   and after a reply it names the rule sentence the build had followed at
   the marked places.
4. The commits that answered each reply, with
   `git log --oneline <head the reply marked>..<head of the next review>`.
5. The file of each rule sentence a review named, at that sentence, to
   quote it as it stands. Where the reviews of a class named none, read
   this repository's instruction files: its tracked `AGENTS.md` and
   `CLAUDE.md` files. The local note is the seed's alone, and its facts
   are workflow facts, which no review remark is about.

Your look at why a class happened ends there. You read no other rule file
to find a sentence that might cover a class, no record of an earlier unit,
and no remark made in another repository. That deeper search belongs to
the later improvement session.

## Sort the marks

Give every mark one of three sorts:

- A decision: the owner chooses what the product does. The plan or a
  decision record holds it, and you leave it alone.
- A place: one defect at one spot, fixed in the build, with no sign that it
  recurs.
- A class: marks of the same kind appear in two reviews or more of this
  unit, or the owner's words say that it recurs, such as "again", "always"
  or "you keep". A class shows in this unit's marks, as the owner left
  them.

Many marks in one review count as one review. They show how large the
defect is, and they do not show that it recurs.

Then say for each class which of four things failed. Quote the rule sentence
its reviews named, or say that none covers the class.

| What failed                              | How you can tell                                                                       |
| ---------------------------------------- | -------------------------------------------------------------------------------------- |
| No rule covers it                        | the reviews named no sentence, and no instruction file of this repository speaks to it |
| A rule covers it, but it is unclear      | the build quoted the sentence and read it another way than the owner                   |
| A rule covers it, and it was not applied | the sentence is clear, and the build skipped it                                        |
| The rule asks for the wrong thing        | the build applied the sentence as written, and the owner marked the result             |

Where another mark of this unit asks for the opposite of a class, quote it
as an opposite mark. The search of earlier remarks for the opposite
complaint is part of a rule change, as requirement 5 of "Changing a rule"
says, and you do not run it. A class that open rule work already covers
says so. Open rule work is an open pull request on a `rules-` branch of
this repository, which the `pull request:` lines above show.

Name a home for each class: the place where a later change that the lesson
leads to would land, one of the three homes that "Changing a rule" names
for a lesson. A class takes the home of the sentence that covers it; with
none, name the home that fits. The lesson itself stays in the record.

## Before and after

In the `draft` pass, each picked lesson carries a before and an after: what the work said at the marked
spot when the owner marked it, and what it said once the remark was
answered. They are the contrast that a later reader weighs a rule against,
and they come from the work, never from you.

- Code and tests: the before is the marked lines at the head the review
  named, from `git show <head>:<file>`, and the after is the same lines at
  the head that answered the reply, found with
  `git diff <head the reply marked>..<head of the next review> -- <file>`.
- A plan or a message: the before is the text the owner's mark quotes or was
  made on, and the after is the same passage in the next version shown for
  review, both from where the owner's review channel keeps them.
- Quote the smallest excerpt that shows the difference, as it is. Where
  the remark was answered by removing the text, the after says
  `(removed)`. Where the channel or git no longer keeps one side, say so in
  its place, and invent neither.
- A class carries one before and after per review it was marked in, from
  the mark that shows the kind most clearly. A place carries its own.

## The direction

In the `draft` pass, a picked lesson carries a direction where a clear one
exists. The owner reads it as the way out of the lesson, and the later
improvement session starts its change from it.

- A direction comes from this unit's evidence. The owner's words say what
  the owner wanted, and the after shows it done. A direction is clear when
  both point at the same change. Where the owner's words name the change,
  as an entry of `<unit>-asked.md` does, the direction follows those words.
- It says what the work does, for the kind of place the marks were about,
  such as "a message to the owner says what a rule asks for wherever it
  cites the rule". It names no file, quotes no sentence to replace and sets
  no number, because the later session chooses the wording and the file and
  runs the replay.
- It follows what failed. Where a rule covers the class and was not applied,
  the direction says what a check would have to catch, because requirement
  3 of "Changing a rule" gives such a class a check and no further rule
  text.
- A place takes a direction as a class does, and it stays a place. Its
  direction leads to no rule while the place shows in one review.
- Leave the line out where no clear direction exists: the marks could be
  answered by two changes that pull apart, an opposite mark of this unit
  stands against the change, or you would have to guess what the owner
  wanted. A direction that only fills the line misleads, because the later
  session starts from it.

## Your answer

When neither the owner's review channel nor `<unit>-asked.md` keeps a
remark on the unit, answer either pass with one line and nothing else:

```
no record: no remarks kept on this unit
```

Add nothing before the first line of an answer or after its last. A line or
a section with nothing under it is left out. A kind of place is one of those
requirement 1 of "Changing a rule" lists. An assessment states what you
found, in plain words, so that the owner can agree with it or not from that
sentence; it is no rule text, and it does not argue for its own weight.

`Went right` and `Went wrong` are one sentence each, in plain words, about
this unit alone. `Went right` draws on the reviews the owner approved
without remarks and on the owner's words of praise. `Went wrong` sums up
the places and the classes.

### The `candidates` pass

Sort the marks, name what failed and the homes, and write the two summary
lines, as above. Take no before and after yet. Number the lessons `L1`,
`L2` and on, classes first and then places, because the owner picks them
by number and the `draft` pass keeps the numbers:

```
Unit: <unit>
Marks: <n> in <m> reviews: <k> decisions, <p> places, <c> in classes
Went right: <one sentence>
Went wrong: <one sentence>

- L<n>. Class: <the kind of defect, in a few words>
  Assessment: <one sentence: what the work kept doing and why that is a defect>
  Marks: "<the owner's words>" (<review>); ...
  What failed: <one of the four>; home: <katai | this repository | the owner's configuration>
  Asked: yes, where an entry of `<unit>-asked.md` is among its marks
- L<n>. Place: <what was wrong, in a few words>
  Assessment: <one sentence>
  Mark: "<the owner's words>" (<review>, <kind of place>)

Decisions: "<the owner's words>" (<review>); ...
```

Shorten a long mark to the words that carry it, with `...` where you cut.

### The `draft` pass

Read `<unit>-candidates.md` in the lessons folder: your candidates, then
`## Owner's answer` with the numbers the owner picked and the owner's words.
Where the file or its answer is missing, answer `no draft: no answer of the
owner in <unit>-candidates.md` and nothing else.

Take the sort, the numbers and the two summary lines from your candidates,
and sort nothing again. Read again only what the draft needs: the marks,
for their dates, and for each picked lesson its before and after and the
sentence that covers it. Work each picked lesson out in full. Where the
owner's words correct an assessment, the owner's version stands, and
yours follows it as `Earlier assessment:`. Answer in this form:

````
Unit: <unit>
Repository: <host>/<owner>/<repo>, <own | shared>
Date: <YYYY-MM-DD>
Pull requests: #<n> at <head sha>, ...
Marks: <n> in <m> reviews: <k> decisions, <p> places, <c> in classes
Picked: <L1, L3, ...> of <n> lessons
Went right: <one sentence>
Went wrong: <one sentence>

## L<n>. Class: <the kind of defect, in a few words>

- Assessment: <one sentence>
- Owner: "<the owner's words on this lesson>"
- Marks: "<the owner's words>" (<date>, <review>, <kind of place>); ...
- Covering rule: "<the sentence>" (<file>, <section>), or none
- What failed: <one of the four>, because <how you can tell>
- Opposite marks: "<the owner's words>" (<date>, <review>); ...
- Home: <katai | this repository | the owner's own configuration>, because <reason>
- Open rule work: <the pull request>
- Asked: "<the owner's words>" (<date>)
- Direction: <one sentence: what the work would do instead>

Before (<review>, <file or passage>):

```<language>
<the excerpt>
```

After (<sha or next review>):

```<language>
<the excerpt>
```

## L<n>. Place: <what was wrong, in a few words>

- Assessment: <one sentence>
- Owner: "<the owner's words on this lesson>"
- Mark: "<the owner's words>" (<date>, <review>, <kind of place>)
- Followed: "<rule sentence>", or no rule
- Fixed in: <sha>
- Direction: <one sentence: what the work would do instead>

Before (...) and After (...), as for a class.

## Not picked

- L<n>. <the heading>: "<the owner's words on the mark>" (<date>)

## Decisions

- "<the owner's words>" (<date>, <review>)
````

The lessons the owner did not pick keep one line each under "Not picked",
with no before and after, so that a later reading can see the same place
recur. The record quotes the owner's words and the repository's names as
they are, because it stays on this machine. It quotes nothing of another
unit or another repository. Whoever later turns it into a change to katai
states the change in general words.

You are done with the `candidates` pass when every mark has a sort and
every lesson its assessment, and with the `draft` pass when every picked
lesson has its before and after and its direction where a clear one exists,
and every picked class its covering rule, what failed and its home.

## Examples

Correct: the owner marks a missing step number in two pull request reviews,
and wrote "the numbering is getting heavy" in the plan review. Both reviews
name the sentence the build followed, that step numbers "match the
overview", and the build read that as allowing a step without a comment.
The candidates list it as L1, a class whose rule is unclear and whose home
is katai, beside two places: L2, the plan review's remark, and L3, a
misnamed test in one review. The owner picks L1. The draft quotes the
sentence and L2's words as an opposite mark, and under it stand the
unnumbered step from each review and the numbered step the answering commit
wrote. Its direction says that a step carries its number whether or not it
has a comment. L2 and L3 are one line each under "Not picked". Neither pass
proposes new wording for the sentence.

Incorrect: the owner writes "too much prose" at three doc comments in one
review, and the candidates list a class with a proposed cap of two lines per
comment. One review is a place, so the marks are one place lesson, and no
pass proposes rule text. Or: the candidates leave out the places because no
class came of them, and the owner never gets to pick the one that matters.
Or: the candidates call a lesson minor, and the owner's weighing starts from
yours. Or: the candidates carry a direction, and the owner weighs a lesson by how
easy its fix looks. Or: the draft works out a lesson the owner did not
pick. Or: a direction reads "reword the sentence on step numbers to say
every step", which is rule text for the later session to write. Or: the
owner asked for shorter doc comments in one review and for more context in
the next, and the draft still gives the class a direction. Or: the
after is a comment you wrote to show how it should read, and not the one
the answering commit holds. Or: to see whether a class recurs, you read the
records of earlier units or search the owner's remarks in other
repositories, and the record quotes another repository. Or: a review named
no sentence, and you read katai's skills and the owner's whole
configuration to find one.
