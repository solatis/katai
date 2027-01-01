# 0028. The names of the first katai, and what replaced them

Date: 2026-12-17

## Context

A design of the stages, made from measurements of the units that the first
katai ran, changes the steps and their names, among other things
([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
The owner approved it (owner, 2026-12-18). The step scripts of the first
katai also carried words of their own for what now is the step engine.

## Decision

- **A name is the field's term for its thing, or it says what the step
  does** (owner, 2026-12-18). This rule chose the names of the tables below,
  which the owner settled. For a new name for which the owner settled no
  word, record
  [0033](0033-a-plan-chooses-its-names-last-and-says-what-each-new-type-stored-value-setting-and-test-is-for.md)
  puts the project's word before the field's (owner, 2026-12-25).
- **The stages are named for what they do, and the skills for what the
  owner types** (owner, 2026-12-18). The stages are `setup`, `seed`,
  `plan`, `build`, `retrospective` and `merge`. For the stages, the owner
  types one of seven skills: `katai-setup`, `katai-start`, `katai-start-next`,
  `katai-plan`, `katai-build`, `katai-retrospective` and `katai-merge`.
  Each skill runs `katai step <stage> start`, and `katai-start-next` runs
  `katai step seed start --next yes`. The skill of a later stage runs it
  with `--work-unit <work-unit>`, which the session fills (owner, 2026-12-22).
  The skill `katai-setup` stays (owner, 2026-12-20).
- **The names of the steps, the files and the statuses are those of the
  stages document** ([stages.md](../stages.md)). Names that two stages share
  name the same act in both: `clarify`, `review`, `revise`, `report`,
  `select`, `withdraw-approval`. `draft` is in the plan and in the
  retrospective: in both, the first version of the stage's document is
  written. `verify` is in the plan alone, and `queue` in the merge alone.
- **A context is the set of values that something is given for one call and
  that does not change, and the word before it says who is given it**, as
  `StepContext` for a step. Values that
  were read because something is computed from them are an input, and the word before
  it says what is computed, as `CommandInput` for a `CommandContext`.

## Rejected alternatives

- **The words that the first katai's step scripts carried**: "fact" for a
  value of the run state and for what a stage read, "outcome" for a
  transition, "pick" for a transition's values, "applies" for a guard and
  "part" for a template. Rejected by the owner on 2026-12-17, who decided
  the names of record 0010 and wrote of the old ones: "These old names,
  copied from the wording of the work, are still in use elsewhere and need
  the same treatment". In a review of the same day the owner asked of one of
  them:
  "Why is a "fact" called a fact? Is that the answer to a question? Or what
  is it?"
- **"The table of steps"** for what a stage declares and for the code that
  reads it, and "state machine" alone or "transition table" in its place.
  Rejected by the owner on 2026-12-17, who picked "Stage definition and step
  engine". The phrase had named both things.
- **"Snapshot"** for what a stage reads from git, GitHub and katai's
  folders. Rejected by the owner on 2026-12-17, who picked "Repository state
  everywhere".
- **"Situation"** for what a test prints a step in. Rejected by the session
  that wrote record 0010, with no decision of the owner on the word:
  `StepContext` names the repository state, the run state and the capabilities
  that a step is printed for, and the code and record 0010 share one word.
- **The names of the first katai.** Rejected by the owner with the design
  (owner, 2026-12-18), by the rule of the Decision. The three tables give
  each name of the first katai, the name here and the reason.

The stages and the commands:

| The first katai                              | Here                                         | Reason                                                                                                                                                                                               |
| -------------------------------------------- | -------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the project seed (the seed's step `project`) | the stage `setup`, `katai-setup`             | The field's word for configuring something once. It is a stage of its own in the map of the stages document.                                                                                         |
| `start` beside "the seed"                    | the stage `seed` and the skill `katai-start` | The owner's choice. The stage is named for what it does. The skill is what they type to start work.                                                                                                  |
| `kt-start-next`                              | `katai-start-next`                           | The owner's choice. Its own skill, because what follows `katai-start` is read as a description of work.                                                                                              |
| `postmortem`, `kt-postmortem`                | `retrospective`, `katai-retrospective`       | The owner's choice. The field's word for the look back at finished work. A postmortem follows a failure.                                                                                             |
| `kt-plan`, `kt-build`, `kt-merge`            | `katai-plan`, `katai-build`, `katai-merge`   | The stages keep their names. The prefix is that of this branch.                                                                                                                                      |
| `open`                                       | `start`                                      | The owner's choice. The word an engineer expects for the first call of a run. It means one act with the skill `katai-start`: to start. The owner starts work, and a session starts a run of a stage. |
| `handover` (a step in four stages)           | `handover` (one step of the workflow)        | The word stays for what it is: the session is handed over.                                                                                                                                           |

The steps:

| The first katai                                                                                            | Stage            | Here                 | Reason                                                                                                                                                                             |
| ---------------------------------------------------------------------------------------------------------- | ---------------- | -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `stop`                                                                                                     | all              | none                 | A refusal with its reason is not a step.                                                                                                                                           |
| `models`                                                                                                   | seed             | none                 | A setting of the owner.                                                                                                                                                            |
| `project`                                                                                                  | seed             | `detect`, `confirm`  | What the two steps of `setup` do: read what the repository says, then have the owner confirm and fill the rest.                                                                    |
| `argument`                                                                                                 | seed             | `intake`             | The field's word for taking in a request and deciding what it is.                                                                                                                  |
| `resume`                                                                                                   | seed             | none                 | It resumed nothing. `intake` reports the work in flight.                                                                                                                           |
| `candidates`                                                                                               | seed             | `backlog`            | The field's word for work that is not started.                                                                                                                                     |
| `triage`                                                                                                   | seed             | `triage`             | The field's word. It stays.                                                                                                                                                        |
| `ask`                                                                                                      | seed             | `select`             | The owner selects the work.                                                                                                                                                        |
| `context`, `scouts`                                                                                        | seed             | `research`           | The field's word for reading before a plan. A context is what a step is given.                                                                                                     |
| `shape`                                                                                                    | seed             | `breakdown`          | The field's word for cutting work into pieces. "Shape" meant three things.                                                                                                         |
| `challenge` (seed), `questions` (plan)                                                                     | seed, plan       | `clarify`            | One name for one act in two stages: the field says clarification of requirements.                                                                                                  |
| `report`                                                                                                   | seed             | `brief`              | It writes the brief.                                                                                                                                                               |
| `unit`                                                                                                     | plan, postmortem | none                 | The session names the unit with `--work-unit`, and `start` lists no unit (owner, 2026-12-22).                                                                                      |
| `write`                                                                                                    | plan             | `draft`              | It writes plans whose status is `draft`.                                                                                                                                           |
| `answers`                                                                                                  | plan             | none                 | The program keeps a setting when it is answered. A change to the repository's own documents that the brief asks for is a commit of the first plan, which `draft` writes.           |
| `check`                                                                                                    | plan             | `verify`             | "Checks" is also GitHub's word for the results of CI.                                                                                                                              |
| `answer` (plan), `how-it-works-answer`, `answer` (build)                                                   | plan, build      | none                 | `review` takes the reply, and the transition says how it ended.                                                                                                                    |
| `redirect`                                                                                                 | plan, build      | `revise`             | It applies the changes that a review asked for.                                                                                                                                    |
| `approve`                                                                                                  | plan             | none                 | The program writes the status. The message is `report`.                                                                                                                            |
| `checks`, `work-items`, `push`, `ci`                                                                       | build            | none                 | `implement` holds the work of each, because all work items are in progress at one step. `katai work-item list`, `katai check prepare` and `katai work-item push` are its commands. |
| `merge-style`                                                                                              | build, merge     | none                 | A setting of the repository.                                                                                                                                                       |
| `branch`, `commits`                                                                                        | build            | `implement`          | It builds each work item, from its commits to a review that can be shown. `katai work-item start` makes the branch.                                                                |
| `how-it-works`, `review`                                                                                   | build            | `review`             | One review per pull request. Its first part keeps the title "How it works".                                                                                                        |
| `message` (build), `closing` (merge), `after` (postmortem), the "plan-stage message", the "closing lines"  | four stages      | `report`             | The stage reports to the owner. `summary` is taken on this branch by a unit's summary.                                                                                             |
| `candidates`                                                                                               | postmortem       | `collect`            | The reader collects candidate lessons.                                                                                                                                             |
| `pick`                                                                                                     | postmortem       | `select`             | The owner selects the lessons, as they select the work in the seed.                                                                                                                |
| `pulls`                                                                                                    | merge            | `queue`              | The field says merge queue.                                                                                                                                                        |
| `land`                                                                                                     | merge            | `merge-pull-request` | It merges one pull request. "Land" was a second word for that.                                                                                                                     |
| `outside`                                                                                                  | merge            | none                 | `merge-pull-request` finds the pull request merged and goes on.                                                                                                                    |
| `release-lines`                                                                                            | merge            | none                 | A unit merges into one branch ([0019](0019-a-setting-has-a-scope.md)).                                                                                                             |
| `builds`                                                                                                   | merge            | `trigger-ci`         | It makes sure the builds are started and watches nothing.                                                                                                                          |
| `ticket`                                                                                                   | merge            | `close-ticket`       | It closes the ticket. Other steps create them.                                                                                                                                     |
| `milestone`                                                                                                | merge            | `close-milestone`    | It closes the milestone.                                                                                                                                                           |
| `cleanup`                                                                                                  | merge            | `complete`           | It completes the work item: the status `merged`. It deleted nothing.                                                                                                               |
| `after`                                                                                                    | merge            | none                 | It only routed. `complete` routes on from a step that has work.                                                                                                                    |
| `worktree`                                                                                                 | merge            | `remove-worktree`    | It removes the worktrees of the unit, the reader worktrees too, and the branches.                                                                                                  |
| `unit-completed`                                                                                           | merge            | none                 | An event of the program.                                                                                                                                                           |
| `tickets`, `rules`, `review` (plan); `rule-change` (build); `draft`, `record` (postmortem); `wait` (merge) | their stages     | unchanged            | Each says what its step does. `record` is the verb. The noun "record", which meant two things, is gone.                                                                            |

The templates, the files and the statuses:

| The first katai                                                                                    | Here                                                  | Reason                                                                                                                                 |
| -------------------------------------------------------------------------------------------------- | ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| the template `handing`                                                                             | `delegate`                                            | The field's word for giving work to another. It no longer sits beside a step `handover` per stage.                                     |
| `plan-shape.md`                                                                                    | `plan-format.md`                                      | The form that a plan has. "Template" is the engine's word for a step's text.                                                           |
| `facts.md`, `asked-once.md`, "value asked once", "workflow fact"                                   | the template `missing-setting` and the word "setting" | One word, the one that this branch uses for what an owner sets. A setting has a scope.                                                 |
| the seed report, `seed.md`                                                                         | the brief, `brief.md`                                 | The field's word for what tells the next person what to do and why.                                                                    |
| `<work-item>-how-it-works.md`                                                                      | `<work-item>-review.md`                               | The review of a pull request is one document.                                                                                          |
| `candidates.md`                                                                                    | `lesson-candidates.md`                                | "Candidates" also meant candidate work in the seed.                                                                                    |
| `postmortem.md`, "the unit's record"                                                               | `lessons.md`, "the lessons"                           | It holds lessons. "Record" also meant a decision record.                                                                               |
| `checks/postmortem-draft.md`                                                                       | `checks/lessons-draft.md`                             | It follows the file that it drafts.                                                                                                    |
| "owner", "user" and "person" for one human                                                         | "owner"                                               | "user" can also mean the user of the program that the owner builds (owner, 2026-12-27).                                                |
| `asked.md`                                                                                         | `rule-changes.md`                                     | It lists the rule changes that a unit asked for.                                                                                       |
| "finding", "row" and "stop" for what a reader reports                                              | "finding"                                             | One word for one thing. A row is a line of a table, and an answer has none.                                                            |
| `<work-item>-audit.md`                                                                             | `<work-item>-reconcile.md`                            | What stays of that audit is the reconcile.                                                                                             |
| "the step check", `check_steps.py`                                                                 | the linter, `katai lint`                              | It is a linter.                                                                                                                        |
| "the entry check" of a pull request                                                                | the readiness of a pull request                       | It says whether the pull request is ready to be merged.                                                                                |
| `--reviewed`, `--kept`, `--kept-worktree`                                                          | none                                                  | The transition says it, and the program writes the status.                                                                             |
| the statuses `seeded`, `planned`, `draft`, `approved`, `reviewed`, `merged`, `waiting`, `recorded` | unchanged                                             | They are the states that an event records on this branch ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)). |

## Consequences

- These names concern the stages and are not settled:
  - "the guide" for two things
  - the plan sections "Knowledge" and "Where"
  - "mark" beside "remark"
  - "reader" for a subagent and for a script
  - `Invoked:`
