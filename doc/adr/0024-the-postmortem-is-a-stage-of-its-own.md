# 0024. The postmortem is a stage of its own

Date: 2026-12-03

## Context

The merge stage ran the postmortem of a unit as the tail of its run: after
the last pull request of a unit, its steps `candidates`, `pick`, `draft`,
`record` and `after-unit` ran in the merge's run, with the merge's run file
as their state. Since [0022](0022-a-stage-opens-the-next-stage-of-its-unit.md)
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
  when it prints `hand-unit`, before the run file records the unit as
  handed. Its first line is `Unit: <unit>`, followed by the date and one
  line per branch of the unit. The plans of the unit are deleted by then,
  so the handed file is what tells a cleared session that the unit waits
  for its postmortem. A file counts as a handed file, or as a candidates
  file, only where its `Unit:` line names the slug of its name, because the
  record `<unit>.md` of a unit such as `x-handed` lies in the same folder.
- The merge hands over once, after its closing lines, with every unit that
  the run handed. Its step `closing` leads to its step `handover` where the
  run handed a unit, and that step opens the postmortem stage for the first
  handed unit. A handover replaces the session, so a handover at the first
  completed unit would cut off the pull requests that the run still lands.
- The postmortem's step `after` reads the lessons folder again before it
  prints, and leads to `open --unit <next>` for a waiting unit other than
  the run's, or ends the stage. `open` keeps no facts of an earlier run, so
  the lessons folder is the list of the units left. Each unit's line for the
  owner is posted at its `after`.
- The postmortem stage resumes from the lessons folder. A candidates file
  without `## Owner's answer` resumes at the pick, one with it at the draft,
  and a unit without one starts at the candidates. A one-line answer of the
  draft keeps the candidates file and the handed file, so that
  `kt-postmortem <unit>` resumes at the draft. The step `record`, and the
  `no record` answer of the candidates, delete the handed file.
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
- The units done recorded in the facts of the postmortem's run. Rejected:
  `open --unit <next>` starts a new run, which drops them.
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
  `kt-postmortem`. The run that a watcher's report opens again starts its
  facts anew, so it hands nothing over for that unit.
- Where the draft answers one line for two waiting units in turn, the step
  `after` of each leads to the other, and the reader runs again each time.
- `kt-start` with no argument lists work in flight from the plans and the
  pull requests, and shows no unit that waits for its postmortem.
