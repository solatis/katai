# 0024. The postmortem is a stage of its own

Date: 2026-12-03

## Context

The merge stage ran the postmortem of a unit as the tail of its run: after
the last pull request of a unit, its steps `candidates`, `pick`, `draft`,
`record` and `after-unit` ran in the merge's run, with the merge's run file,
the file where a stage's `open` keeps what it read for the later calls of
the run, as their state. Since [0022](0022-a-stage-opens-the-next-stage-of-its-unit.md)
each stage opens the next stage of its unit, through a handover where the
install recorded a tool
([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)). The owner
asked that the chain run on to the postmortem the same way, and named the
skill `kt-postmortem` (owner, 2026-12-03).

## Decision

The postmortem is the fifth stage, the skill `kt-postmortem`, with its own
step script, frame, state read and run file. It holds the steps
`candidates`, `pick`, `draft`, `record` and `after`, the task of its reader
and the reader itself. What the record holds, and that the postmortem
changes no rule, stay as [0001](0001-postmortem-records-lessons.md) says.

- The merge keeps the removal of a completed unit's worktree, and then its
  step `hand-unit` hands the unit to the postmortem stage. The postmortem
  reads no code, and the removal acts on git, which no step of the
  postmortem does.
- The merge's step script writes `<unit>-handed.md` into the lessons folder
  when it prints the step `cleanup` of the unit's last plan, before the
  session deletes that plan. Once the plan is gone, no `open` of the merge
  finds the unit, so the handed file is what tells a cleared session that
  the unit waits for its postmortem, also where the session ends before
  `hand-unit`. Where `cleanup` keeps the plan, its next call carries
  `--kept yes`, and that call removes the file again, because the unit is
  not complete. The file's first line is `Unit: <unit>`, followed by the
  date and one line per branch of the unit.
- The record of a unit, `<unit>.md`, lies in the same folder, so the record
  of a unit such as `x-handed` has the name of a handed file of `x`. The
  postmortem therefore takes a file as a handed file, or as a candidates
  file, only where its first line is `Unit:` with the slug before the file's
  suffix. The reader's candidates open with that line, as the form in its
  task `postmortem-candidates.md` gives them.
- The merge hands over once, after its closing lines, with every unit that
  the run handed. Its step `closing` leads to its step `handover` where the
  run handed a unit, and that step opens the postmortem stage for the first
  handed unit. A handover replaces the session, so a handover at the first
  completed unit would cut off the pull requests that the run still lands.
- The postmortem's step `after` posts the unit's line for the owner: the
  path of the record with its counts of lessons and decisions, or the
  one-line answer that left the unit without a record. It then reads the
  lessons folder again. Of the units that wait, other than the run's, it
  leads to `open --unit <next>` for the first one whose candidates file
  holds no answer of the owner, or else it ends the stage. `open` keeps no
  facts of an earlier run, so the lessons folder is the list of the units
  left.
- The draft is the second pass of the reader, which writes the record from
  the owner's pick. Where it answers one line, `no draft` or `no record`,
  the unit keeps its handed file and its candidates file with the owner's
  answer, and `kt-postmortem <unit>` resumes it at the draft. Were `after`
  to lead to such a unit, two of them would form a cycle: the draft of each
  answers one line again, and its `after` leads to the other, which still
  waits. `after` therefore names such units, and the owner resumes each by
  typing `kt-postmortem <unit>`. Where the read of the lessons folder at
  `after` fails, `after` names the reason and ends the stage.
- The postmortem stage resumes from the lessons folder. A candidates file
  without `## Owner's answer` resumes at the pick. One whose answer holds
  the line `Picked: none` resumes at the record, which writes the record of
  no pick without the reader, and one whose answer picks lessons resumes at
  the draft. A unit without a candidates file starts at the candidates. A
  one-line answer of the draft keeps the candidates file and the handed
  file, so that `kt-postmortem <unit>` resumes at the draft. The handed file
  goes where the unit has no postmortem left to run: the step `record`
  deletes it, and so does the step `candidates` where its reader answers
  `no record`, because it found no remark of the owner on the unit.
- The postmortem stage reads its own state: the checkout, origin, the
  owner's login, the lessons folder and the owner's open pull requests whose
  branch starts with `rules-`. Its `state.py` holds a copy of the merge's
  reads of the checkout, origin and login, because a stage shares no code
  with another ([0011](0011-a-stage-reads-the-rules-it-acts-on.md)).
- The skill keeps `disable-model-invocation: true`, as the other stages do,
  and the merge reaches it by the path of its step script. Each skill whose
  session can reach the merge names the postmortem's two scripts in its
  `allowed-tools` lines.
- The reader of the postmortem is the subagent `kt-remark-reader`, which
  says that it reads the owner's remarks on a unit's reviews. The skill
  takes the name the owner types, and one name for two things would make
  the reader of a text ask which one is meant.

## Rejected alternatives

- A handover per unit, at its completion. Rejected: it cuts the merge run
  off before the pull requests it still lands.
- The unit named only on the command line of the handover. Rejected: a
  postmortem that the owner types in a cleared session reads only the disk,
  as record 0021 asks of every fact that the next stage needs.
- The handed file in the plans folder. Rejected: the plans folder holds the
  work in flight of the stages before the merge, and the lessons folder
  already holds the postmortem's files.
- The removal of the unit's worktree in the postmortem. Rejected: the
  postmortem would act on git, which none of its steps does.
- The units done recorded in the facts of the postmortem's run. A run file
  holds the State, what `open` read, and the facts, the values that the
  calls of the run add. Rejected: `open --unit <next>`
  starts a new run, which drops them.
- Reading the merge's run file for the repository's values. Rejected: the
  next `kt-merge open` in the checkout overwrites it, a `kt-postmortem`
  typed in another checkout finds another file, and the file belongs to
  another stage.
- `kt-postmortem-reader` and `kt-lessons` as the subagent's name. Rejected:
  the first is longer and says no more, and the second names the output,
  while the reader also answers `no record`.

## Consequences

- The owner has a fifth command, `kt-postmortem`, typed with the unit's
  slug where more than one unit waits.
- The lessons folder holds one more kind of file, `<unit>-handed.md`, from
  the merge until the unit's record.
- The postmortem of the first unit starts only after the whole merge run.
- A merge run that hands a unit and then waits for pull requests ends its
  turn at the step `wait`, and its closing lines tell the owner to type
  `kt-postmortem`. The unit's handed file stays in the lessons folder. When
  a watcher reports, the merge's `open` starts a new run, whose facts no
  longer name the units that the earlier run handed. That run therefore
  hands nothing over for the unit, and the owner opens its postmortem by
  typing `kt-postmortem`.
- A unit whose draft answered one line waits until the owner types
  `kt-postmortem <unit>`.
- A session cleared after the merge printed the `cleanup` of a unit's last
  plan and before the session deleted it or ran the next call leaves a
  handed file beside a plan that may still stay. The postmortem of that unit
  then runs before the unit is complete.
- `kt-start` with no argument lists work in flight from the plans and the
  pull requests, and shows no unit that waits for its postmortem.
