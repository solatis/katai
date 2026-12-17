# 0030. A unit keeps every version of its files

Date: 2026-12-07

## Context

Each unit keeps every file of its stages in its own folder
([0028](0028-each-unit-has-a-folder-of-its-own.md),
[0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md)).
Each file holds only its last version. The session writes a plan again after
a redirect, runs a check again and writes its answer over the first round,
and rewrites How it works after a remark. Within one step, the session fixes
a plan after its attack and its audits, and How it works after its cold read,
so the text that a reader read is gone before the step ends. The
postmortem's draft was held by no file, so a resumed postmortem ran its
reader again.

## Decision

- Every version of a unit's files is kept, so that a later analysis across
  units has the full context of where a unit went wrong (owner, 2026-12-07,
  who picked every version, as a third work item of the unit that this
  record comes from: "I think this is the right way, because then we later
  have full context to analyze where things went wrong.").
- The step scripts keep the versions, and the session names none (owner,
  2026-12-07: "could the script mechanically determine the filenames so the
  LLM does not have to decide this?"). Each call of a stage's step script
  for a unit first copies each file of the unit's folder that changed since
  its latest kept copy, or that has none, into
  `versions/<number>-<stage>-<step>/` of the unit's folder, under its path in
  the folder. `<step>` is the step that the call names. The copy comes
  before the call writes anything, such as the status that the build writes
  into a plan, and before the session acts on the step. So the folder holds
  the files as the earlier steps left them. The number has four digits or
  more and counts the version folders of the unit from `0001`. A call finds
  its unit in its run, and a call of the merge that names a work item and no
  unit takes the unit of the work item's plan.
- A version folder holds only the files that changed. A call that finds no
  changed file makes no version folder. To see a file as it was at version
  `0005`, an analysis takes the copy in the highest version folder up to
  `0005` that holds the file.
- A task script whose reader reads a file of the unit keeps a copy of that
  file beside the task, as the reader read it. The task script of the
  attack on a plan keeps the plan. The task script of an audit keeps the
  file the audit reads where that is one file, and else the plan it holds
  the change against. The task script of the cold read of How it works
  keeps its text. The copy's name is the task's name with `-input` in place
  of its last `-task`. A task that cannot be written leaves no copy either.
- The postmortem's step `draft` saves the reader's answer verbatim as
  `checks/postmortem-draft.md`, also where it is one line. A resumed
  postmortem whose candidates are picked and whose draft is saved goes on at
  the step `record`, because a second read would replace the reader's
  answer.
- The mechanism lives once, in `scripts/unit_versions.py` of `kt-standards`,
  and each stage's step script imports it from `../kt-standards/scripts`.
  The stage and the step are its arguments.

## Rejected alternatives

- Keeping the last version only. Rejected: it loses the rounds of the checks
  and the earlier plans and texts.
- Keeping the versions in the same change as the status lines. Rejected: it
  squeezes a second design into the change of the status lines.
- A rename of the earlier file by the task scripts before a check runs
  again. Rejected: the names of the answers are not uniform, as the cold
  reads of several parts share one answer and the postmortem's answers have
  other names.
- A version written by the session at each write. Rejected: it leaves the
  names to the model.
- Copying the whole unit folder at each step. Rejected: most steps change one
  or two files, so it keeps many copies of files that did not change.
- Splitting the steps so that each fix of a plan or of How it works starts a
  new step. Rejected: it changes the definitions of the plan stage and the
  build for the sake of the versions.
- Treating the record as the draft. Rejected: the record holds the draft
  only where the owner picked lessons, and a draft that ended in `no draft`
  would be lost.
- A copy of the mechanism in each of the five stages. Rejected: it keeps
  five copies of one rule, four of them reached by no test.

## Consequences

- The state folder grows by a copy of each changed file per step.
- Two writes of one file within one step keep only the second. The copies of
  the readers' inputs cover the writes that matter within a step.
- A call that cannot keep a version stops with one line, because a call that
  went on would lose the version.
- The analysis across units itself waits for a later unit.
