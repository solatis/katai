# 0016. The records of the first katai are inspiration, and each subject that still applies gets a record written from scratch

Date: 2026-12-08

## Context

The first katai has its decision records on its branch `main`. The new katai
starts on a branch without history
([0014](0014-the-new-katai-is-built-beside-the-old-one.md)), so none of them
is on it, and a reader of the new branch has to learn which of those
decisions still hold.

The records are of two kinds. Some decide how the first katai ran: its
step scripts, its installer, its agents, the handover, the unit folders and
the status lines. This design decides each of those again. The others are
rules of the stages: what the retrospective records, how the cold read
closes its rows, what the plan stage asks. Their subjects come back,
because the new katai has stages for the same work. Each of them cites
the files of its stage by their paths in the first katai's tree.

The owner decided what becomes of them: "They are used as inspiration, but
re-written from scratch (where applicable), re-imagined from scratch if you
will, in the new branch" (owner, 2026-12-08).

## Decision

No record of the first katai is copied or ported. Each is inspiration for
the new branch (owner, 2026-12-08), and has one of two verdicts in the
table below.

- **Written again**: a record of this branch decides its subject and
  stands in its place.
- **From scratch**: its subject is a rule of a stage or of the standards,
  which no record of this branch decides yet, or of which a record decides
  only the part that the row names. Where the subject, or the rest of it,
  still applies when its stage is built on this branch, the work item that
  builds the stage writes a record for it from scratch: it asks what the decision
  is in the new katai, with the old record as one source, and takes over no
  sentence unexamined. Where the subject no longer applies, no record is
  written, and this table says so then. That the work item of the stage
  writes it, and not the first commit of this branch, is this record's
  reading of "where applicable", because a rule of a stage is judged with
  the stage, or with a design of all the stages. The design of the stages
  judged a part of these subjects for every stage at once, from the units
  that the first katai ran, and records
  [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md),
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md),
  [0019](0019-a-setting-has-a-scope.md),
  [0020](0020-a-pull-request-gets-one-review.md) and
  [0027](0027-a-stage-text-is-a-template-without-conditions.md) decide that part (owner,
  2026-12-18).

The first column gives the number of each record on `main` and its subject,
in a short form of its title.

| Record of the first katai                                                                                                   | Verdict                                                                                                                                                                                                                                                                                                                                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0001 The postmortem records lessons and changes no rule                                                                     | From scratch, with the retrospective                                                                                                                                                                                                                                                                                                                                                                      |
| 0002 Comments say what the code does                                                                                        | From scratch, with the standards                                                                                                                                                                                                                                                                                                                                                                          |
| 0003 A stage's output is bounded by kind, and messages for the owner stand alone                                            | From scratch, with the seed. A message for the owner is now a document that the session posts, or a line of the session                                                                                                                                                                                                                                                                                   |
| 0004 One skill holds the frame of every standard, and one agent per stance reads                                            | From scratch, with the standards                                                                                                                                                                                                                                                                                                                                                                          |
| 0005 Code and tests have standards                                                                                          | From scratch, with the standards                                                                                                                                                                                                                                                                                                                                                                          |
| 0006 An attacker tries to break the claims of each plan and each built change                                               | From scratch, with the plan stage. Record [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) keeps the attack on each plan and on each change                                                                                                                                                                                                                                              |
| 0007 katai holds its own github skill                                                                                       | From scratch, with the build                                                                                                                                                                                                                                                                                                                                                                              |
| 0008 The owner names a skill at the start, and the seed records which skill takes a step                                    | From scratch, with the seed. Which skill takes a kind of step is a setting, by record [0019](0019-a-setting-has-a-scope.md)                                                                                                                                                                                                                                                                               |
| 0009 What a stage learns goes by its kind                                                                                   | From scratch, with the seed                                                                                                                                                                                                                                                                                                                                                                               |
| 0010 katai's defaults give way, and an unknown merge style is asked once                                                    | From scratch, with `setup`. The merge style is a setting of the repository, by record [0019](0019-a-setting-has-a-scope.md)                                                                                                                                                                                                                                                                               |
| 0011 A stage runs as steps, and each rule has one home                                                                      | Written again as [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md) and [0027](0027-a-stage-text-is-a-template-without-conditions.md). The steps, the templates and the one home of a rule hold. "Nothing shared between the stages" ends, for the code and for the texts                                                                              |
| 0012 Scouts find places for the seed                                                                                        | From scratch, with the seed                                                                                                                                                                                                                                                                                                                                                                               |
| 0013 A change ends what its requirement supersedes                                                                          | From scratch, with the standards                                                                                                                                                                                                                                                                                                                                                                          |
| 0014 Only the seed reads the local note                                                                                     | Written again as [0019](0019-a-setting-has-a-scope.md). Each stage reads the settings that it declares, and a plan carries only a setting of its work item                                                                                                                                                                                                                                                |
| 0015 The project seed runs before the first unit                                                                            | Written again as a part of [0019](0019-a-setting-has-a-scope.md). `setup` is a stage of its own, which runs where a setting that is asked at `setup` is missing                                                                                                                                                                                                                                           |
| 0016 katai serves three coding agents and asks four things of each                                                          | Written again as [0003](0003-katai-serves-two-agents-and-adapts-to-each.md). pi is dropped, and a capability of one agent is used                                                                                                                                                                                                                                                                         |
| 0017 katai is installed by its own installer                                                                                | Written again as [0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md). The manifest, the conflict rule and the one question for the settings hold                                                                                                                                                                                                                                        |
| 0018 Each subagent runs on the model of its role                                                                            | From scratch, with `setup`. The model of a role is a setting of the user, by record [0019](0019-a-setting-has-a-scope.md)                                                                                                                                                                                                                                                                                 |
| 0019 The build works in one worktree per unit                                                                               | From scratch, with the build. The worktree lies in the new data folder                                                                                                                                                                                                                                                                                                                                    |
| 0020 The seed hands its unit to the plan stage                                                                              | Written again as a part of [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md), for the handover: one shared step hands each unit to the next stage. What the plan stage asks is from scratch, with the plan stage                                                                                                                                      |
| 0021 A stage hands its session over to a fresh one                                                                          | Written again as a part of [0003](0003-katai-serves-two-agents-and-adapts-to-each.md). The handover is a capability. The permission rules per script path end with [0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)                                                                                                                                                                  |
| 0022 A stage opens the next stage by the path of its step script, and the plan's `Status:` line is the state of a work item | Written again. A stage starts the next by a command ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)), and the state of a work item is the program's ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)). Its rules on when a unit is ready for each stage are the workflow's table ([stages.md](../stages.md), "The map") |
| 0023 The merge follows the host's merge rule                                                                                | From scratch, with the merge                                                                                                                                                                                                                                                                                                                                                                              |
| 0024 The postmortem is a stage of its own                                                                                   | Written again as a part of [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md). The retrospective is a stage of the workflow, between the build and the merge                                                                                                                                                                                           |
| 0025 The cold read closes its rows by tier                                                                                  | Written again as a part of [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md). Every row is closed with one line, and the second round of cold reads ends                                                                                                                                                                                                                                  |
| 0026 The build explains how each pull request works in its one review                                                       | Written again as [0020](0020-a-pull-request-gets-one-review.md). The explanation is the first part of the one review of a pull request                                                                                                                                                                                                                                                                    |
| 0027 The plan stage asks its open questions in a step, and a marked review line is settled                                  | From scratch, with the plan stage. A mark on a line is the typed answer of a proposal ([0008](0008-a-document-is-markdown-with-marked-parts.md))                                                                                                                                                                                                                                                          |
| 0028 Each unit has a numbered folder of its own                                                                             | Written again as a part of [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md). The folder, its number and `checks/` hold, in the new data folder                                                                                                                                                                                                                                |
| 0029 A unit keeps every file and reads its stage from status lines                                                          | Written again as a part of [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md) and [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md). A unit keeps every file. The status lines end. The header of the lessons holds, written by the program, and its line `Review channel:` becomes `Messages:`                                                        |
| 0030 The step scripts keep every version of a unit's files                                                                  | Written again as a part of [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md). The program keeps the versions, in the same folders                                                                                                                                                                                                                                              |
| 0031 A document says what holds today, and a change rewrites it as if it had always been so                                 | From scratch, with the standards. For the records of this branch, `AGENTS.md` beside this file has the rule                                                                                                                                                                                                                                                                                               |
| 0032 A unit is a set of work items, and a work item has one ticket or none                                                  | Written again as a part of [0005](0005-the-state-is-one-event-log-per-unit.md) and [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md). The words work item and ticket hold. A unit is now the numbered container of the work and its conversation, and may hold no work item                                                                                                      |
| 0033 A directory's `AGENTS.md` is an index, and the `README.md` beside it holds the rules and reasons                       | Written again as [0021](0021-a-folder-has-an-index-and-a-readme.md) for this repository. For the repositories that katai works in, from scratch with the standards                                                                                                                                                                                                                                        |

The rule of the first katai on what may go into it stands in the root
instruction file of this branch: katai is public, and a sentence belongs in
it only if a stranger with a GitHub repository could use it unchanged.

## Rejected alternatives

- The records of the first katai copied or ported as they are. Rejected by
  the owner: they are inspiration.
- Each of them written from scratch now, in the first commit of this
  branch. Rejected: a rule of a stage is judged with the stage or with a
  design of all the stages, and the first commit had neither. Its record
  would cite files that are not on this branch yet.
- No word on them. Rejected: a reader of this branch would not know that
  earlier decisions exist to draw on.

## Consequences

- Until its stage is built on this branch, the rule of a stage that no
  record of this branch decides is read from the first katai's texts, as
  one source, and the old record on `main` says why.
- The plan in milestones holds the record of each subject as work of the
  work item that builds its stage.
- A decision of the owner in an old record does not bind the new branch by
  itself. Where the new record departs from it, the work item asks the owner.
- The numbers of the first katai's records name nothing on this branch. A
  text of this branch cites the records of this branch.
- This record changes with each stage that is built: a row gets the number
  of the record that the work item wrote.
