# Lessons and rule changes

This file is a rule file of the standards beside it. These read it whole:

- the step of `kt-build` that changes a rule;
- the postmortem stage;
- the subagent that reads the owner's remarks for the postmortem;
- a session in katai's own clone, at three moments: when the owner asks for
  a rule to change, before a rule file changes on a remark or a lesson, and
  before the session reads or writes the record of a unit.

## Lessons

- Each unit has a folder of its own, such as `units/0001-retry-backoff/`.
  Its name is the number that the seed gave the unit, a hyphen and the
  unit's slug. Each stage prints the path of the units folder on a line
  that starts with `units:`. A slug may come back in a later unit under a
  higher number, and the unit of a slug is the one with the highest number.
  The folder lies outside every checkout, and nothing in it is committed or
  pushed.
- The unit's folder keeps every file of the unit after its stage, so that a
  later analysis across units can read the whole history of each unit. No
  stage deletes a file of a unit. Every stage treats a plan whose status is
  `merged` as gone, and the seed and the plan stage treat a seed report
  whose status is `planned` as gone.
- The folder also keeps the earlier versions of the unit's files. At the
  start of each call for a unit, a stage's step script copies each file of
  the unit that changed since its last kept copy into
  `versions/<number>-<stage>-<step>/` of the unit's folder, under its path in
  the folder. `<step>` is the step that the call names, and the copy comes
  before that step acts, so the folder holds the files as the earlier steps
  left them. A call that finds no changed file makes no version folder. To
  see a file as it was at version `0005`, take the copy in the highest
  version folder up to `0005` that holds the file.
- A task script whose reader reads a file of the unit, such as a plan or How
  it works, keeps a copy of that file beside the task in `checks/`, as the
  reader read it. The postmortem saves the draft of the record as
  `checks/postmortem-draft.md`.
- The unit's record, `postmortem.md`, says by its `Status:` line where the
  postmortem of the unit stands. The build writes it with `Status: waiting`
  once every plan of the unit reads `Status: reviewed`, and the postmortem
  stage finds a waiting unit by that line. The postmortem writes the record
  over it with `Status: recorded`, also where its reader's candidates pass
  answers `no record`. A `no record` of the draft pass leaves the record
  waiting, so that a later run resumes it. A record without a `Status:` line
  reads as recorded.
- Beside the record, the folder holds `asked.md`, which lists the katai rule
  changes the owner asked for during the unit, as "Changing a rule" says,
  and `candidates.md`, which holds the postmortem's candidate lessons and
  the owner's pick. Both stay after the record is written.
- Once the owner approved the build review of each pull request of the unit,
  before its merge, the postmortem reads that unit alone. It sums up what went
  right and what went wrong, and sorts the owner's marks on the unit's reviews
  into candidate lessons, a class or a place each, with a one-sentence
  assessment. The postmortem stage asks the owner which to capture, as a
  checklist. The postmortem then drafts the record: each picked lesson with
  its evidence, a before and after taken from the work, the rule that covers
  it and its home, and for a class also what failed. The others are one
  line each. Where the owner picked lessons, the postmortem's draft is the
  record. The draft proposes no rule text.
- A picked lesson also carries a direction where a clear one exists: one
  sentence that says what the work would do instead, so that the defect
  does not come back. A direction names no file and no sentence to change.
  It is one unit's view, which the owner does not read before the record
  is written, and a later change that starts from it still meets every
  requirement of "Changing a rule".
- The owner curates, because the owner can tell what matters for the units
  to come, and a record that carries every mark at the same weight buries
  the lessons that do.
- No stage turns a record into a rule change, and keeping a lesson asks
  for none. A lesson is never committed into a repository. It is input for
  a later change of documentation, code or structure, and that change
  states a fact or an instruction. Reading the records of many units
  together, across repositories, belongs to a later improvement session,
  which is any session that the owner starts for it: a katai unit, or a
  session outside the stages. One unit's marks are too few to weigh a
  sentence against its opposite, and a rule rewritten after each unit swings
  between them.
- A record stays until the owner deletes it. It may quote the owner's words
  and the repository's names, because it stays on this machine. It quotes
  nothing of another unit or another repository.

## Changing a rule

A rule file is any file a stage reads as a rule: a file of katai, an
instruction file of the repository (its `AGENTS.md` files, the `README.md`
of a directory below its root, or the local note), a rule or skill file of
the owner's own configuration, or a decision record that states a rule the code follows. A change to a rule file meets
the requirements below, whoever asks for it: the owner in a review or the
owner in the chat. The owner's request settles that the rule
changes. The requirements still hold, because they show the owner what the
change costs before the owner approves it. A rule of the project that the
owner states in a review meets only those that the paragraph on such a rule
below names.

1. Evidence. The change quotes each remark behind it, with its date and the
   kind of place it was about: a doc comment, the top of a body, a line, a
   test, a plan sketch or a message. The change touches rules for that kind
   of place and for no other. The quotes go to the owner with the proposal
   and stay out of every commit.
2. A class. The remarks come from two reviews or more, or the owner's words
   say that the defect recurs, such as "again", "always" or "you keep". One
   review without such words is a place. A place gets its fix and no rule,
   unless the owner's words there state a rule of the project or a general
   preference for it, which is written as the paragraph on such a rule below
   says.
3. What failed. It is one of four things. No rule covers the class. A rule
   covers it and is unclear. A rule covers it and was not applied. The rule
   asks for the wrong thing. A rule that was not applied gets a check that
   cannot be skipped: a script, a line that the harness runs, or a question
   of the cold reader. It gets no further rule text.
4. The sentences. The change quotes each sentence before and after, with
   its file and section. It rewrites or removes each sentence that the new
   rule makes redundant or contradicts, so that the files read as if the
   rule had always been there, and it changes no other sentence.
5. The replay. For each remark, the change says what the new sentence would
   have produced at that place. Then it searches the owner's earlier
   remarks in this repository for the opposite complaint, in the records of
   its units and through the owner's review channel, with two or three
   wordings, and quotes up to three of them. It says why the new sentence
   does not provoke them, or it states the trade. A search across
   repositories belongs to the later improvement session that "Lessons"
   names.
6. Kind before quantity. A sentence that sets or removes a number, a share
   or a cap, or that says "most", "many" or "few", gives way to a sentence
   about the kind of thing and where it goes. A quantity stays only with its
   reason beside it.
7. The decision records. A rule of weight has a decision record, and its
   "Rejected alternatives" say what lost and why. A change that brings back
   a rejected alternative names it and answers that reason. A change to
   such a rule rewrites its record in the same commit. katai's rules have
   their records in katai's `doc/adr/`. A repository without records, and
   the owner's own configuration, have none, and the proposal says so.

No stage asks the owner for a rule change. The owner picks the lessons
of the unit, and then the postmortem drafts them, as "Lessons" says, and
a rule changes only when the owner asks for it or, for a rule of the
project or a general preference for it, states it in a review, as the next
paragraph says. During a review the work fixes what each remark reaches, as
"Remarks and rules" in the frame of each stage says, and asks for no rule
change. When the owner writes that a rule changes now, it changes in that
build, in a commit of its own, except a rule of katai, which changes only
from a session in katai's own clone. What the owner wants of the work becomes
a rule only through this section, as a fact or an instruction. A lesson stays
in the record of its unit. A memory note may point at the rule, and it holds
no lesson of its own.

The owner's words in a review can be a rule of the project, or a general
preference for it, as "Remarks and rules" in the frame of the plan tells it.
Such a rule is the owner's decision about the repository, and it needs no
further request. The stage writes it into the repository's own files with the
work item. Of the requirements above the fourth holds for it, and of the
fifth the search for an earlier remark of the owner that says the opposite;
where one exists, the review quotes it under the rule. The next review shows
the owner its sentence. This covers no rule of katai, nothing in the owner's
own configuration and no lesson of a postmortem.

A lesson leads to a change in one of three homes. A lesson that holds
unchanged for any repository, such as code standards, planning style or the
workflow, leads to a change to katai. A lesson about this repository's code,
build, layout or people leads to a sentence in this repository's
instruction file, or to a change of its documentation, code or structure.
A lesson about how the owner works across repositories leads to a change to
the owner's own configuration. A lesson takes the home of the sentence that
covers it; with none, the proposal names its home and the owner's answer
may move it.

How a rule change lands, once the owner asks for it:

- katai. A stage in another repository never edits katai. Where the owner
  asks there for a katai rule to change, add the owner's words, dated, to
  `asked.md` in the unit's folder, and say so in the stage's
  message. The postmortem carries them into the unit's record. The change
  itself is made in a session in katai's clone, as the clone's `AGENTS.md`
  says, and is stated in general words that quote nothing from the
  repositories the records came from: no file name, no code and no other
  person's remark, because katai is public and those repositories may be
  private.
- The owner's own repository. A commit to its tracked instruction files and
  its decision records, on the branch of the build where the owner asked
  during a build, else on a branch `rules-<name>` with its own pull request
  and review, landed by the repository's merge style.
- A shared repository. A sentence about the code, its build, its layout or its
  conventions lands as in the owner's own repository, in a pull request that
  the repository's other reviewers see. Like code orientation, it names
  nothing of katai and asks nobody to use katai, a coding assistant or a way
  of keeping tickets. A sentence about the owner's workflow is a workflow
  fact. Write it into the local note, `.katai/AGENTS.md` in the main
  checkout, as "Where a fact goes" in the steps of each stage says, and show
  it in the closing message, with no commit and no record.
- The owner's own configuration. Edit the accepted sentence into its file
  and show the diff in the closing message.

The owner's request is a yes to the change's text, not to a commit, so a
rule change that lands as a commit gets its own review.

Correct: the owner remarks on a missing step number in two reviews. After the
build reviews, the postmortem drafts the class, the sentence that the build
had read another way, and the unnumbered and numbered steps, after the owner
picked it. Its direction says that a step carries its number whether or not it
has a comment. Nobody asks about the rule, and the record stays in the unit's
folder. Some units later, an improvement session in katai's clone reads the
records together, finds the same class in two other repositories, and rewords
the one sentence, with its decision record.

Incorrect: the owner writes "too much prose" at three doc comments in one
review, and the session caps every comment at two lines in the next commit.
One review is a place, the cap reaches comments the remarks were not about,
and the sentence sets a quantity. Or: the postmortem's record names a class
whose home is katai, and the postmortem session opens a rules pull request
against katai's clone from the repository whose unit it ran.
