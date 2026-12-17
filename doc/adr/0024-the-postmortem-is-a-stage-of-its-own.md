# 0024. The postmortem is a stage of its own

Date: 2026-12-03

## Context

The merge stage ran the postmortem of a unit as the tail of its run: after the
last pull request of a unit, its steps `candidates`, `pick`, `draft`, `record`
and `after-unit` ran in the merge's run and kept their values in the merge's
run file. A run file is where a stage keeps the repository state, which its
`open` read, and the run state, the values that the calls of the run add. Since
[0022](0022-a-stage-opens-the-next-stage-of-its-unit.md) each stage opens the
next stage of its unit, through a handover where the install recorded a tool
([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)). The owner
asked that the chain run on to the postmortem the same way, and named the
skill `kt-postmortem` (owner, 2026-12-03).

The postmortem was first made a stage after the merge, which the merge opened
after its closing lines. A merge run that handed a unit and then waited for
pull requests ended its turn at its step `wait`, and the run that a watcher's
report opened no longer knew the handed units, so the handover to the
postmortem was lost. The owner then decided "Postmortem before merge" (owner,
2026-12-03): the pull requests are already created by the time of the build
review; things may come up during build and testing, but those are usually
trivial issues, not postmortem-worthy, and postmortem material comes mostly
from the seed, the planning and the build review. In the owner's words: "The
risk that anything relevant comes up during postmortem is minimal, and it
makes the merge wait the official 'end', which is convenient, so this is a
good tradeoff."

## Decision

The postmortem is the fourth of the five stages, the skill `kt-postmortem`,
with its own step script, frame, read of the repository state and run file.
It holds the steps `candidates`, `pick`, `draft`, `record`, `after` and
`handover`, the task of its reader and the reader itself. What the record
holds, and that the postmortem changes no rule, stay as
[0001](0001-postmortem-records-lessons.md) says. The stages run in the order seed, plan, build, postmortem, merge.

- The build opens the postmortem of a unit once every plan of the unit reads
  `Status: reviewed` and every head is green, through its step `handover`.
  The postmortem opens the merge of the unit when the unit's postmortem
  ends. The merge's wait and its closing lines are the end of the chain, and
  the merge hands nothing over.
- The build's step script writes the unit's record, `postmortem.md`, with
  `Status: waiting` into the unit's folder, `units/<number>-<unit>/` of
  katai's state folder ([0028](0028-each-unit-has-a-folder-of-its-own.md)),
  when it prints its step `message` and every plan that the merge lands
  reads `Status: reviewed`, also where the CI runs of a pull request's head
  have not finished, and before it records the run. The merge lands only a
  reviewed plan, so every unit that the merge can land is marked before its
  merge, also one that the owner
  merges by a typed `kt-merge` while its runs still go. The waiting record
  holds its status, the unit, the date and one line per branch of the plans
  that the merge lands. A postmortem that the owner types in a cleared
  session finds the unit by this status
  ([0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md)).
- The build writes no waiting record where the unit's folder already holds
  its record. A `kt-build` typed after the mark comes to the message again
  for the reviewed unit, and a second mark would ask the owner for a second
  pick or replace the lessons. The message records that the postmortem ran
  only where the record reads `Status: recorded`, and the build's handover
  then says that the unit's postmortem already ran and that the
  postmortem goes on to the merge.
- The record, the candidates file and the asked file of a unit lie in the
  unit's own folder, so no file of one unit can have the name of a file of
  another, and no stage reads a file's first line to tell whose it is.
- The postmortem's step `after` writes the unit's line for the owner: the
  path of the record with its counts of lessons and decisions, or the
  one-line answer that left the unit without a record. After a one-line
  answer of the draft the line also names `kt-postmortem <unit>`, which
  resumes at the draft. `after` leads to the step `handover`, which opens the
  merge of the run's own unit with `open --unit <unit>`, in every way the
  postmortem ends. The merge needs nothing of the postmortem, so a draft that
  the reader could not write holds no merge back.
- The postmortem stage, opened for a named unit whose record does not read
  `Status: waiting`, prints its step `handover` and opens the merge of that
  unit where every plan of the unit reads `Status: reviewed`. A plan that
  reads `merged` counts as gone and is left out of that test. Such a unit
  has its record or its `no record` answer, or the build never marked it,
  and in each case the merge
  is the next stage. The merge stops on its own where the unit has no plan
  left. Where a plan of the unit reads another status, the unit's build is not
  done, so its next stage is the build, and the stage stops with the command
  `kt-build <unit>`. The merge would only stop each such plan as not reviewed.
  The stage reads the unit and the status of each plan for this. Opened with
  no unit where none waits, the stage stops, and a stop of the read, such as a
  units folder that cannot be read, stops it as well.
- The installer needs no change for the new skill, because it installs every
  `skills/kt-*` folder and writes the permission rules from the
  `allowed-tools` lines.
- The postmortem keeps one run file per checkout and unit. Two sessions that
  build two units of one repository hand both units over in one checkout,
  and each postmortem keeps its own run. `open` writes no run file where it
  asks which unit or stops without one, and the task script finds the run by
  the unit that it takes as its first argument.
- The merge reads nothing of the postmortem: a typed `kt-merge` lands the
  reviewed plans whether or not the unit's postmortem ran, and no stage holds
  back a command that the owner types. After the unit's last pull request
  the merge removes the unit's worktree, and its step `unit-completed`
  records the unit as completed in the run state, under `units_completed`,
  and goes on to the next completed unit, the wait or the closing lines. A
  run takes the step for every completed unit, also one without a worktree,
  for which it skips the step `worktree`.
- The draft is the second pass of the reader, which writes the record from
  the owner's pick. Where it answers one line, `no draft` or `no record`,
  the unit's record keeps `Status: waiting` and its candidates file keeps the
  owner's answer, and `kt-postmortem <unit>` resumes it at the draft. The
  candidates pass already found the owner's remarks, so a `no record` of the
  draft means that it could not reach them, and a later run may. The same
  answer of the candidates pass means that the unit has no remark at all,
  so it ends the wait, as the next item says.
- The postmortem stage resumes from the unit's folder. A candidates file
  without `## Owner's answer` resumes at the pick. One whose answer holds
  the line `Picked: none` resumes at the record, which writes the record of
  no pick without the reader, and one whose answer picks lessons resumes at
  the draft. A unit without a candidates file starts at the candidates. The
  record stops waiting where the unit has no postmortem left to run. The
  step `record` writes it with `Status: recorded`, and so does the step
  `candidates` where its reader answers `no record`, because it found no
  remark of the owner on the unit. That record holds the unit and the
  reader's line. No step deletes a file of the unit, so the candidates,
  `asked.md` and the task files of both passes stay in the unit's folder.
- The postmortem stage reads its own repository state: the checkout, origin, the
  owner's login, the units folder's path with the folder of each unit, the
  status of each of its plans and the names of its files, the owner's
  open pull requests whose branch starts with `rules-`, and the handover
  tools of the install's manifest, as the stage that hands over to the
  merge. Its `repo_state.py` holds a copy of the other stages' reads of the
  checkout, origin and login, because a stage shares no code with another
  ([0011](0011-a-stage-reads-the-rules-it-acts-on.md)).
- `kt-start` with no argument names `kt-postmortem <unit>` for a reviewed
  plan whose unit's record reads `Status: waiting`, and `kt-merge <ticket>`
  for any other reviewed plan. It also names `kt-postmortem <unit>` for a
  unit whose record still waits after its plans read `Status: merged`, as
  after a typed `kt-merge`. The unit of a plan is the unit of the folder it
  lies in, as the build reads it.
- The skill keeps `disable-model-invocation: true`, as the other stages do,
  and the build reaches it by the path of its step script, as the postmortem
  reaches the merge. Each skill whose session can reach the postmortem names
  the postmortem's two scripts through the build's folder, and the merge's
  script through the postmortem's folder, in its `allowed-tools` line.
- The reader of the postmortem is the subagent `kt-remark-reader`, which
  says that it reads the owner's remarks on a unit's reviews. The skill
  takes the name the owner types, and one name for two things would make
  the reader of a text ask which one is meant.

## Rejected alternatives

- The postmortem after the merge, opened by the merge after its closing
  lines. Rejected: a merge run that hands a unit and then waits for pull
  requests ends its turn at `wait`, and the run that a watcher's report
  opens no longer knows the handed units, so the handover to the postmortem
  is lost.
- The postmortem finding a waiting unit from the plans' `Status: reviewed`.
  Rejected: it needs its own mark for a unit whose candidates pass answered
  `no record`, and it loses a unit whose plans a typed `kt-merge` marked
  merged.
- The build writing the waiting record at its step `handover`. Rejected: a
  unit
  whose heads turn green after the message, and which the owner then merges
  by a typed `kt-merge`, is never marked, so its postmortem never runs.
- The merge writing the waiting record at the `cleanup` of the unit's last
  plan. Rejected: it marks a unit only after its merge, against the order of
  the stages, and makes two stages write one file.
- The stop of a named unit whose record does not wait. Rejected: it ends the
  chain before the merge, and `kt-start` names the postmortem again for the
  same cause.
- One run file per checkout. Rejected: the second of two units handed over
  in one checkout overwrites the first unit's run.
- The postmortem going on to another waiting unit at `after`. Rejected: its
  `after` would then open the merge of that other unit, and the units of the
  run would mix.
- Ending without the merge after a one-line draft. Rejected: a reader that
  cannot reach the review channel would hold the merge back until the owner
  sees it.
- The merge waiting until the unit's record no longer waits. Rejected: it is a
  second gate on the owner's yes, which `Status: reviewed` already is.
- The unit named only in the text of the handover. Rejected: a postmortem
  that the owner types in a cleared session reads only the disk, as record
  0021 asks of every fact that the next stage needs.
- The removal of the unit's worktree in the postmortem. Rejected: the
  postmortem would act on git, which none of its steps does, and the merge
  still needs the branches.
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
- The unit's record exists from the build's message on. It reads
  `Status: waiting` until the postmortem writes it with `Status: recorded`.
- A remark that the owner makes during the merge reaches no record.
- The postmortem can run while a head's runs still go.
- A unit whose candidates pass answered `no record` gets a record that
  reads `Status: recorded` with the reader's line, so a later build message
  marks it no more, and the reader does not run again for it.
- A misspelled slug typed with `kt-postmortem` names a unit with no folder,
  and the stage stops with one line that names the slug and the units
  folder, because every step of a unit names files in its folder.
- After a one-line answer of the draft, the merge lands before the record,
  and the unit's record reads `Status: waiting` until the owner types
  `kt-postmortem <unit>`.
- A unit merged before its postmortem keeps its waiting record until the
  owner types `kt-postmortem`, and the merge that its `after` opens stops
  with no plan in flight.
- `kt-start` with no argument names `kt-postmortem <unit>` for a reviewed
  plan of a waiting unit, and lists the files of each unit's folder for it.
