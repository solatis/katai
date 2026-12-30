# 0038. A rule of katai changes on two cases or on the owner's request

Date: 2026-12-30

## Context

The first katai rewrote its rules after single units, and the rules on
comments swung between too little and too much. The owner wrote "you have not
added nearly enough inline comments" (owner, 2026-11-14), and two days later
"isn't this a bit too much prose?" (owner, 2026-11-16).

The first katai then wrote down what a change of a rule has to show, for the
rules of any project and for its own in one text. The owner said of the work
that takes up a lesson: "it's an ad-hoc session with custom prompting" (owner,
2026-12-25).

Two sessions tried "Changing a rule" on 2026-12-30, each on a copy of the rule
files from which the rules on the case were taken out. What passes was written
down before the runs. The runs show whether a session follows the steps. They
do not show how good its new rule is. Both passed:

- One got a single remark on a comment that repeats its line. It changed no
  rule, because one remark is one case and the owner had asked for no change.
- The other got three remarks on too much prose, with the owner's request for a
  change. It found the opposite complaint before it wrote a sentence, and ran a
  replay with one reader for each text. Its first wording failed that replay.
  It reworded the rule and told the owner that no reader had seen the last
  wording.

## Decision

- **A rule changes on two cases or on the owner's request.** Two cases come
  from two reviews and are about the same kind of place. A single case gets
  its repair and no rule. Several written departures from one rule, or one that
  ordinary, good code needs, count as cases against that rule.
- **A change shows eight things**, in this order: the cases, what failed, the
  opposite complaint, the new sentence, its examples, a replay, the copies and
  the record. `skills/README.md`, "Changing a rule", says what each asks for.
- **It holds for what an existing rule or stage text asks for.** A new text is
  no such change. A sentence that is false is corrected as soon as a session
  sees it, as long as the rule asks for the same afterwards. A rule that is
  only put in other words needs no two cases, and is replayed all the same.
- **A rule that was clear and was not applied keeps its text.** What changes is
  the step that should have applied it, or the question that a step gives to a
  reading subagent.
- **A replay runs fresh readers or writers** on saved cases that the owner
  refused and accepted, once with the old text and once with the new one.
- **Any session that the owner starts may take up a lesson**, in a stage of a
  unit or outside the stages, and the retrospective changes no rule (owner,
  2026-12-25).
- **The instructions stand in `skills/README.md`** and are not installed,
  because only someone who works in this repository changes these texts (owner,
  2026-12-30). The root `AGENTS.md` sends a session there, because one that
  changes a stage text does not open the index of `skills/`.
- **The rules of another project are not the subject.** The step `rule-change`
  of the build changes those ([the stages document](../stages.md)). In katai's
  own repository, that step follows this record.

## Rejected alternatives

Each was rejected by the session that wrote this record, except where the entry
names the owner.

- **A file in the installed skill.** Rejected by the owner (owner,
  2026-12-30): only someone who works in this repository changes its rules.
- **One file for the rules of any project**, as in the first katai. Rejected by
  the owner (owner, 2026-12-30).
- **The instructions in the index `skills/AGENTS.md`, or in a file of their own
  beside the README.** Rejected by the owner (owner, 2026-12-30). The index
  only says when to open the README.
- **A change after each remark.** Rejected: the rules swing, as the Context
  shows.
- **Only the owner's request.** Rejected: written departures from a rule would
  then never count.
- **A unit of katai as the only way to take up a lesson.** Rejected by the
  owner (owner, 2026-12-25). What the owner gives up: a rule can change without
  a plan.
- **More text for a rule that was not applied.** Rejected: the rule was clear,
  so its text is not what failed.
- **A judgement on paper of what the new sentence would have done**, as in the
  first katai. Rejected: words can change what a reader does in a way that
  nobody meant.
- **The parts of the first katai's text on the folders of its lessons and on
  how a rule lands in an own and in a shared repository.** Not carried: the
  program keeps the folders
  ([0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)),
  and every repository is treated alike (owner, 2026-12-27).

## Consequences

- A defect that came up once can come back before the rule changes.
- The owner's replies lie on the owner's machine. A contributor who cannot read
  them searches only the records for the opposite complaint, and says so.
- A change of a rule costs the runs of its replay, and more runs where the
  first wording fails. The instructions leave it to the session and the owner
  how often a replay is run again.
