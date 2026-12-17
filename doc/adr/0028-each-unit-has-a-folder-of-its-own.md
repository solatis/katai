# 0028. Each unit has a folder of its own

Date: 2026-12-07

## Context

The stages kept the files of every unit of a repository in two flat folders
of katai's state folder. `plans/` held the seed reports, the plans, "How it
works" and the tasks and answers of every reader, each file named with its
unit or work item as a prefix. `lessons/` held the postmortem's records and the
files that lead to them. A listing of `plans/` mixed the files of every unit
in flight. A unit is in flight until its plans have merged and its
postmortem no longer waits. A file of one unit could also take the name of
another unit's file, as the record of a unit named `x-handed` was named like
the handed file of unit `x`. The stages read the first line of a handed
file, a candidates file and a record to tell them apart.

A plan named its unit in its `Unit:` header line, and a seed report in the
`unit:` line of its Where section. A slug could not come back in a later
unit, because the later unit's files would take the earlier unit's names.

The owner asked whether the postmortem's record holds lessons at all, "does
it really hold lessons? shouldn't the postmortem be more factual", and asked
for numbered units, "maybe we should start numbering units? katai could
quite easily determine the unit itself" (owner, 2026-12-07).

## Decision

- Each unit has a folder of its own,
  `<state>/<host>/<owner>/<repo>/units/<number>-<unit>/`. The files that the
  stages act on and show the owner lie at its top, and the task and the
  answer of every reader lie in its `checks/` folder (owner, 2026-12-07:
  "Plans at the top, checks below").
- The folder's name opens with a number of four digits. The seed's step
  script claims the folder when it prints the step `report`: it lists
  `units/`, creates the folder under the highest number plus one, starting
  at `0001`. A seed of the same slug that took that number first makes the
  create fail, and the seed takes the next number. A seed of another slug
  creates a folder of another name, so after the create the seed lists
  `units/` again, and where another folder has its number, it gives its
  folder up and takes a later number. The run
  records the claimed folder, so a resumed seed writes into the folder it
  began, and a reshape that changes the unit's slug renames the folder and
  keeps its number. A claim past `9999` fails, because a fifth digit would
  give a name that no stage reads. Every stage reads only the folder with
  the highest number of each slug, and the owner names a unit by its slug.
- A file of the unit as a whole has no prefix: `seed.md`, `candidates.md`,
  `asked.md` and `postmortem.md`. The record also marks a unit that waits
  for its postmortem, by its `Status:` line
  ([0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md)).
  A file of one work item keeps the work item's slug as its prefix, such as
  `<work-item>-plan.md`, `<work-item>-how-it-works.md` and
  `checks/<work-item>-plan-attack.md` (owner, 2026-12-07, approved in the
  review).
- The postmortem's record is `postmortem.md`. The record states what went
  right and what went wrong in the unit, each picked mark with its evidence
  and at most one sentence of direction, and no rule text.
- The repository-wide `lessons/` folder ends, and the record and its files
  lie in the unit's folder (owner, 2026-12-07: "Into the unit folder"). The
  check that the first line of a handed file, a candidates file or a record
  names its unit ends with it.
- A plan's unit and a seed report's unit are the slug of the folder they lie
  in. The `Unit:` line of a plan and the `unit:` line of a seed report end.
- Unit slugs and work item slugs share one name space while they are in
  flight. The seed checks each new slug, of the unit or of a work item,
  against the units in flight, the work items of every seed report in flight
  and the plans
  in flight, beside the branches. A slug of a finished unit may come back,
  and its unit gets a new folder under a new number.
- The scripts that write a reader's task create the folder of their `--out`
  path, because the first task of a unit lands in `checks/`, which no earlier
  step creates (owner, 2026-12-07: "yes, this should be mechanical").
- The files of the flat folders are moved once, by hand, after the change is
  installed. No code of katai reads the old layout (owner, 2026-12-07: "You
  do a manual one-time move -- nobody except me uses katai at the moment, so
  it's a one-time move, and it means we don't need to think about backwards
  compatibility").

## Rejected alternatives

- `record/` and `work/` subfolders. Rejected: every file the owner reads
  would lie one level deeper.
- A folder per work item. Rejected: it splits the files of one unit, and the
  seed report and the record have no home in it.
- Every slug of a repository taken for good. Rejected: the owner wants a slug
  to come back in a later unit.
- Numbering by the date. Rejected: two units of one day share it.
- Numbering from the repository state that the seed read at its start.
  Rejected: a seed that ran meanwhile has made that repository state stale.
- Keeping the `<unit>-` prefix inside the folder, and the record as
  `<unit>.md`. Rejected: each name repeats the folder's name.
- `lessons.md` as the record's name. Rejected: the record states facts and
  holds no lesson in the sense of a rule. `record.md` does not say what the
  record holds.
- Keeping `lessons/`. Rejected: a file of one unit could again take the name
  of a file of another unit.
- Keeping the `Unit:` and `unit:` lines beside the folder. Rejected: they are
  a second home of the unit that can disagree with the folder, and a seed
  report whose line names another unit would send the plan stage to the
  wrong folder.
- Choosing a plan by its unit and its slug in every stage, in place of one
  name space for the slugs in flight. Rejected: it changes every reader of a
  plan by its slug, and two units could still hold two branches of one name.
- A `mkdir -p` in each step text before its first task. Rejected: every text
  that starts a reader would repeat it.
- A move of the old files by the installer or by the seed. Rejected: it
  carries the old layout in code that runs once.

## Consequences

- A listing of `units/` shows the units in the order their seed reports were
  written, and a listing of one unit shows the files the owner reads.
- A file copied out of its folder no longer says its unit.
- An analysis that wants every record of a repository walks
  `units/*/postmortem.md`.
- The step `report` of the seed creates a folder as well as printing.
- The seed reads the work item slugs of every seed report in flight.
- Each stage keeps its own copy of the folder's and the files' names, as
  [0011](0011-a-stage-reads-the-rules-it-acts-on.md) asks, and a test pins
  each copy to the stage that writes the file.
- The owner moves the files of the flat folders by hand. A stage that runs
  before the move sees no unit in flight.
