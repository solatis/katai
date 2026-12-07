# 0029. A unit keeps its files and reads its stage from status lines

Date: 2026-12-07

## Context

Each unit has a folder of its own
([0028](0028-each-unit-has-a-folder-of-its-own.md)). The stages deleted the
unit's files at fixed moments. The plan stage deleted the seed report and
the task files of its checks when the owner approved the plans. The merge
deleted a plan and its check files once the issue landed. When the
postmortem wrote the record, it deleted its handed file, its candidates, its
task and `asked.md`. `asked.md` lists the rule changes the owner asked for
during the unit. Which files still existed said where a unit stood, and the
build marked a unit as waiting for its postmortem by writing `handed.md`.

The owner wants an analysis across units later, which needs every unit's
whole history, and asked that everything stay (owner, 2026-12-07:
"Everything"). The owner also asked that the record carry the metadata such
an analysis needs, including a reference to the review conversations, and
that the reader infer it rather than have it spelled out (owner,
2026-12-07: "the postmortem file should keep relevant metadata as well ...
it also contains a reference to the ... conversation that was used ... This
is something that the LLM should _infer_, not something that should be
spelled out directly").

## Decision

- No stage deletes a file of a unit. The seed report, the plans, How it
  works, the record, the candidates, the asked file and the tasks and
  answers of the readers in `checks/` stay in the unit's folder after the
  unit is merged, each at its last version (owner, 2026-12-07:
  "Everything").
- The earlier versions of a file that a stage writes over, such as the first
  round of a check that runs again, are the work of a later change of its
  own, because they reach every task script and their names are not uniform
  (owner, 2026-12-07: "Every version, as a third issue").
- The postmortem's two reader passes write their tasks to two files,
  `checks/postmortem-candidates-task.md` and `checks/postmortem-draft-task.md`,
  because one path let the draft's task replace the candidates' task (owner,
  2026-12-07, approved in the review).
- A unit's stage is read from status lines, not from which files exist
  (owner, 2026-12-07: "Status lines"). Each status is written at the moment
  when a stage deleted a file or wrote a marker file before, so every stage
  still acts at the same point of a unit. The
  writer of each status is the stage that deleted or wrote the file before
  (owner, 2026-12-07, approved in the review):
  - A plan's `Status:` goes `draft`, `approved`, `reviewed`, and ends at
    `merged`, which the merge writes where it deleted the plan.
  - The seed report opens with `Status: seeded` and `Seeded: <date>`, which
    the seed writes. The plan stage's approval writes `Status: planned` and
    `Plans approved: <date>` where it deleted the report.
  - The record, `postmortem.md`, replaces the handed file. The build writes
    it with `Status: waiting`, the unit, the date and one line per branch
    where it wrote the handed file. The postmortem writes the record with
    `Status: recorded`. Where its reader answers `no record`, the record
    holds `Status: recorded`, the unit and the reader's line.
- The seed report carries its dates on lines of their own beside its status,
  so that a reader of `Status:` changes nothing and the record's header can
  name them (owner, 2026-12-07, approved in the review).
- Every stage's reader of plans drops a plan that reads `merged`, and the
  seed's and the plan stage's readers drop a seed report that reads
  `planned`. A stage then sees the same plans and reports as when the file
  was deleted (owner, 2026-12-07, approved in the review).
- A unit is in flight while one of its plans does not read `merged`, while
  its seed report reads `seeded`, or while its record reads `waiting`. A
  unit merged before its postmortem is listed as waiting for its
  postmortem, as before (owner, 2026-12-07, approved in the review).
- The merge writes `Status: merged` only where it deleted the plan before:
  the issue's audit exists and each finding of its "Unlanded from the plan"
  section has an `applied` or `declined` line. A plan whose reasons did not
  land stays in flight, where the owner sees it (owner, 2026-12-07, approved
  in the review).
- The build tells two facts of the record apart. Any record of the unit
  keeps the build from marking the unit again, and only a record that reads
  `recorded` says that the postmortem already ran (owner, 2026-12-07,
  approved in the review).
- A record without a `Status:` line reads as `recorded` in every stage,
  because it was written before records had a status and holds a finished
  postmortem.
- A slug of a finished unit may come back. The later unit gets a new
  numbered folder from the seed, so it writes over none of the kept files,
  and its build reads the record in its own folder (owner, 2026-12-07:
  "maybe we should start numbering units?").
- The record opens with header lines for an analysis across units:
  `Status:`, `Unit:`, `Repository:`, `Issues:` with each issue's item,
  branch, pull request and the SHA of the pull request's head commit,
  `Seeded:`, `Plans approved:`,
  `Reviewed:`, `Recorded:`, and `Review channel:` with the reference of each
  review conversation of the unit. katai names the reference only as the
  review channel's reference, and the reader fills it from the
  conversations it read (owner, 2026-12-07, the goal quoted above, and the
  exact lines approved in the review).

## Rejected alternatives

- Keeping only the records and the plans. Rejected: it loses the readers'
  answers and the owner's picks, which show how a unit went.
- Keeping the earlier versions in the same change as the status lines.
  Rejected: it squeezes a second design into the change of the status lines.
- One task file per run of the postmortem. Rejected: it keeps only the last
  pass.
- A unit file with a `Stage:` line. Rejected: it repeats the plans' lines and
  can disagree with them.
- A SQLite index of the units. Rejected: each of the stages, which share no
  code ([0011](0011-a-stage-reads-the-rules-it-acts-on.md)), would carry it,
  nobody reads it with `cat`, and it duplicates the files.
- Dated statuses such as `Status: merged 2026-12-07`. Rejected: every reader
  of `Status:` would have to parse them.
- Inferring the seed's and the approval's dates from the review channel.
  Rejected: the channel may not keep them.
- Teaching each consumer of the plans the new statuses. Rejected: it touches
  every list of six stages, and one that forgets it shows a merged plan as in
  flight.
- Reading a unit as in flight until its record reads `recorded`. Rejected: a
  unit whose postmortem was never asked for would stay in flight forever.
- Writing `merged` at every merge. Rejected: it hides a plan whose reasons
  were lost.
- A `Status:` line in the handed file beside the record. Rejected: it keeps
  two files for one state.
- One fact of the record for both "marked" and "the postmortem ran".
  Rejected: it either marks a unit twice or says that a waiting postmortem
  ran.
- Reading a record without a status as no record, which lets the build write
  a waiting record over it, or as waiting, which asks for a postmortem that
  ran. Rejected for both reasons.
- Naming the product of the review channel in the record's form. Rejected:
  katai's texts name no product.
- A separate metadata file. Rejected: it splits the record.

## Consequences

- The state folder grows with every unit, and nothing in katai cleans it.
- Each reader of plans and seed reports skips the final statuses, and a
  stage that wants the merged plans, such as a later analysis, reads the
  files itself.
- A merged plan with open audit rows stays in flight until the owner settles
  them.
- A record that reads `waiting` holds no lessons yet.
- A review conversation that the reader did not read has no reference in the
  record's header.
- Until the earlier versions are kept, a check that runs again writes over
  its earlier round.
- The plans of a repository left in flight before this change keep their
  status, and the owner gives them `merged` by hand where they merged.
- The analysis across units itself waits for a later unit.
