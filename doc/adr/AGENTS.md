# doc/adr/

Decision records of katai: one file per decision, saying what was decided,
why, what lost and what it costs. A record describes the decision as it stands
today. When a decision changes, its record is rewritten in place, as if the
new decision had always been the one
([0031](0031-a-document-says-what-holds-today.md)). Its Decision then says only
what holds, and an earlier form of the decision stands once, under Rejected
alternatives, with who rejected it and why. Records are numbered in the order
the decisions were first made, and the number is how a skill or a comment
cites one.

Each record has the same parts: `Date`, then Context, Decision, Rejected
alternatives and Consequences. A part with nothing recorded says so.

A change to a rule of weight in a skill writes or rewrites its record in the
same commit, as "Changing a rule" in `skills/kt-standards/rule-changes.md` asks.

| Record                                                                       | Decision                                                                                                                            |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| [0001](0001-postmortem-records-lessons.md)                                   | The postmortem records lessons and changes no rule                                                                                  |
| [0002](0002-comments-say-what-the-code-does.md)                              | Comments say what the code does, in the words a colleague would use                                                                 |
| [0003](0003-output-is-bounded-by-kind.md)                                    | A stage's output is bounded by kind, and messages for the owner stand alone and hold only what the owner decides                    |
| [0004](0004-one-frame-for-every-standard.md)                                 | One skill holds the frame of every standard, and one agent per stance reads                                                         |
| [0005](0005-standards-for-code-and-tests.md)                                 | Code and tests have standards, and a test's kind is what it touches                                                                 |
| [0006](0006-an-attacker-for-plan-and-build.md)                               | An attacker tries to break the claims of each plan and each built change                                                            |
| [0007](0007-katai-holds-its-github-skill.md)                                 | katai holds its own github skill, and a skill the owner invoked overrules it                                                        |
| [0008](0008-the-seed-records-which-skill-takes-each-step.md)                 | The owner names a skill at the start, and the seed records which skill takes each step                                              |
| [0009](0009-what-a-stage-learns-goes-by-its-kind.md)                         | What a stage learns goes by its kind: workflow facts to the local note, code orientation to the root `AGENTS.md`                    |
| [0010](0010-katai-defaults-give-way-and-a-merge-style-is-asked-once.md)      | katai's defaults give way to the repository and the owner, and an unknown merge style is asked once                                 |
| [0011](0011-a-stage-reads-the-rules-it-acts-on.md)                           | A stage runs as steps, and each rule has one home                                                                                   |
| [0012](0012-scouts-find-places-for-the-seed.md)                              | Scouts find places for the seed, and the kind of question picks the scout and its role                                              |
| [0013](0013-a-change-ends-what-its-requirement-supersedes.md)                | A change ends what its requirement supersedes, and a piece stays beside new code only on a named ground                             |
| [0014](0014-only-the-seed-reads-the-local-note.md)                           | Only the seed reads the local note, which lives in `.katai/`, and the plans carry its facts to the later stages                     |
| [0015](0015-the-project-seed-runs-before-the-first-unit.md)                  | The project seed runs before the first unit, and the note records the owner's step skills                                           |
| [0016](0016-katai-serves-three-coding-agents.md)                             | katai serves Claude Code, Codex and pi, and its texts ask four things of each                                                       |
| [0017](0017-katai-is-installed-by-its-own-installer.md)                      | katai is installed by its own installer, by a profile per agent and one manifest                                                    |
| [0018](0018-each-subagent-runs-on-the-model-of-its-role.md)                  | Each subagent runs on the model of its role, which the session passes when it starts the subagent                                   |
| [0019](0019-the-build-works-in-a-worktree-of-its-unit.md)                    | The build works in one worktree per unit, which the step script sets up and the merge removes                                       |
| [0020](0020-the-seed-hands-its-unit-to-the-plan-stage.md)                    | The seed hands its unit to the plan stage, which asks the report's open questions                                                   |
| [0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)                | A stage hands its session over to a fresh one where the install recorded a handover tool                                            |
| [0022](0022-a-stage-opens-the-next-stage-of-its-unit.md)                     | A stage opens the next stage of its unit, by the path of its step script, and the plan's `Status:` line is the state of a work item |
| [0023](0023-the-merge-follows-the-host-s-merge-rule.md)                      | The merge follows the host's merge rule, and the owner may overrule a failed check                                                  |
| [0024](0024-the-postmortem-is-a-stage-of-its-own.md)                         | The postmortem is a stage of its own, between the build and the merge                                                               |
| [0025](0025-the-cold-read-closes-its-rows-by-tier.md)                        | The cold read closes its rows by tier, and a second round reads only fixes of code                                                  |
| [0026](0026-the-build-explains-each-pull-request-before-its-guide.md)        | The build explains how each pull request works, by one input through its code, before its guided review                             |
| [0027](0027-the-plan-stage-asks-its-open-questions.md)                       | The plan stage asks its open questions in a step, a marked review line is settled, and a code block opens with a sentence           |
| [0028](0028-each-unit-has-a-folder-of-its-own.md)                            | Each unit has a numbered folder of its own, with its stage files at the top and the readers' files in `checks/`                     |
| [0029](0029-a-unit-keeps-its-files-and-reads-its-stage-from-status-lines.md) | A unit keeps every file, and its stage is read from the status lines of its plans, seed report and record                           |
| [0030](0030-a-unit-keeps-every-version-of-its-files.md)                      | The step scripts keep every version of a unit's files, and a task script keeps the input its reader reads                           |
| [0031](0031-a-document-says-what-holds-today.md)                             | A document says what holds today, and a change rewrites it as if it had always been so                                              |
| [0032](0032-a-unit-is-a-set-of-work-items.md)                                | A unit is a set of work items, and a work item has one ticket or none                                                               |
| [0033](0033-a-directory-has-an-index-and-a-readme.md)                        | A directory's `AGENTS.md` is an index, and the `README.md` beside it holds the rules and reasons                                    |
