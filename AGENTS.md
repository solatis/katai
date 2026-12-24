# katai

katai is a staged workflow for coding agents, which `install.py` installs
into Claude Code, Codex and pi. `README.md` says what it does for a user.
This file is for agents that change katai itself.

## Layout

- `install.py` installs each folder `skills/kt-*` into a coding agent, and
  records what it wrote in one manifest. Its profile of each agent says where
  the agent reads skills and subagents, and in which form. It also holds the
  agent's default model for each role of the subagents (explore, trace and
  judge, record 0018), which each install records in the manifest. For
  Claude Code it also writes the permission rules of the skills'
  `allowed-tools` lines into the agent's settings and offers the handover
  plugin, and the manifest records the rules and the plugin's tool (record
  0017). It also lists the settings that each agent still needs, and asks
  once for the whole run whether to apply them. The manifest records each
  key that it wrote, and an uninstall asks whether to take them back (record
  0017). A skill's folder has the name the skill is installed and typed
  under, so that a script that reaches another skill by `../kt-<name>/`
  finds it in the clone and in an install. The installer fills the skill's installed path in for
  `{{skill_dir}}` in each `SKILL.md`. The tests of `install.py` are in
  `test_install.py` beside it, and they install Codex, which needs
  `tomlkit`: `uv run --python ">=3.11" --with tomlkit python3 -m unittest`
  at the root. The tests import `tomllib`, which needs Python 3.11, and `uv`
  may pick an older Python without `--python`.
- `e2e/` holds the one test that starts `install.py` as a program:
  `python3 -m unittest discover -s e2e`. The run at the root does not enter
  it.
- A stage skill is one folder, `skills/kt-<stage>/`, and shares nothing with
  another stage, by the owner's decision in record 0011, so a sentence that
  several stages follow stands in the frame of each. Its `SKILL.md` holds the
  gate, where the owner's argument is, and one command. A stage's step script
  is a state machine. `scripts/repo_state.py` reads the repository state,
  which is what the stage acts on in git, on GitHub and in katai's folders.
  `scripts/step.py` holds the stage's definition, which declares each step
  with its templates, its transitions and, for a step that a run may skip, a
  guard. It also holds the step engine, the code that reads the definition,
  keeps the run state between the calls of a run and prints one step per
  call. Each printed step ends with the command of each transition, which is
  a way the step can end.
  `steps/frame.md` is the frame, printed once per run, and each other file of
  `steps/` is one template of a step's text. `subagents/` holds the
  subagents whose work is the stage's.
- `skills/kt-start/` is the seed stage in that form, which `kt-start` runs.
  `skills/kt-start-next/` holds only the second command of the seed, which
  runs the step script of `kt-start` with `--next yes`. The step `handover` of
  `kt-start`, after the report, hands the session over where the install
  recorded a handover tool, with a text that ends by running the step script
  of `kt-plan` for the unit, or runs that script in the same session, so
  `kt-start` needs that skill beside it (record 0021). The step `project` of
  `kt-start` is the project seed, which runs once in a repository, before the
  seed of its first piece of work, and writes the repository's local note.
  `subagents/` of `kt-start` holds the seed's scouts, `kt-locator.md`,
  `kt-tracer.md` and `kt-sweeper.md`, which answer where something is, how it
  works and whether something holds at every site of a set. The step `scouts`
  says when the seed sends one. The tests of `kt-start` are in its `scripts/`:
  `python3 -m unittest` in that folder.
- `skills/kt-plan/` is the plan stage in that form. `tasks/attack-plan.md` is
  the task of the attack on a plan, which `scripts/attack_task.py` fills and
  writes into a file. Its step `questions` asks the owner what the planner
  is unsure of, after the rules are read and again after the plans are
  checked, and the review shows no open question (record 0027). `kt-plan`
  runs the audits of a plan through
  `reader_task.py` of `kt-standards`, so it needs that skill beside it. Its
  step `handover`, after the approval of the plans, hands the session over
  where the install recorded a handover tool, with a text that ends by running
  the step script of `kt-build` for the unit, or runs that script in the same
  session. So `kt-plan` needs `kt-build` beside it too (record 0022). Its
  tests are in its `scripts/`: `python3 -m unittest` in that folder.
- `skills/kt-build/` is the build stage in that form. Its step script builds
  every work item of a unit (record 0032) in one worktree of the unit, and
  switches that worktree from branch to branch. The work items of a unit are
  those whose plans lie in the unit's folder, `units/<number>-<unit>/` of
  katai's state folder, where the number is the one the seed gave the unit.
  The worktree is `unit-<slug>` in `worktrees/` of katai's state folder,
  unless a checkout already holds a branch of the unit. The build's step
  `review` shows one review per pull request: "How it works", which follows
  one input through the new code, together with a walk through the diff. The
  cold reader reads How it works first, through the kind of task
  `read-explanation` of `reader_task.py`. The build writes How it works into
  the unit's folder, and the reader's task and answer into the unit's
  `checks/` folder (records 0026 and 0028). The
  script marks a plan `Status: reviewed` when the session runs the command of
  the owner's approval of that review, which carries
  `--reviewed <work-item>`. The build-stage message is the build's report to the
  owner on each pull request of the run. Its step `message` writes the unit's
  record, `postmortem.md`, with `Status: waiting` into the unit's folder,
  which marks the unit as waiting for its postmortem, once every plan of the
  unit reads reviewed (record 0029). After the message, where the checks of
  every pull request's head commit have also passed, the step `handover` hands the session over
  where the install recorded a handover tool, with a text that ends by running
  the step script of `kt-postmortem` for the unit, or runs that script in the
  same session. So `kt-build` needs `kt-postmortem` beside it, and
  `kt-standards` for `handover_tools.py` (records 0021, 0022 and 0024). Its
  tests are in its `scripts/`: `python3 -m unittest` in that folder.
- `skills/kt-merge/` is the merge stage in that form. Its reader runs the step
  check of each open pull request, its step `land` has one template per merge
  style, and after the unit's last merge its step `worktree` removes the
  unit's worktree and its step `unit-completed` records the unit in the run
  state, which the closing lines read. The closing lines are the report to the
  owner at the end of a merge run, and they end the run. The merge is the last
  stage and opens no other. Its tests are in its `scripts/`:
  `python3 -m unittest` in that folder.
- `skills/kt-postmortem/` is the postmortem stage in that form. The build
  opens it for a unit once every plan of the unit reads `Status: reviewed` and
  every head is green, and the owner types it to resume. It finds a unit by
  its record, `postmortem.md` in the unit's folder, where the record reads
  `Status: waiting`. The build writes that record when it prints its step
  `message` for a unit whose plans all read `Status: reviewed` and which has
  no record yet, and the postmortem writes it again with
  `Status: recorded`. When the owner names a unit whose record does not
  wait, because its postmortem ran or was never asked for, it goes to its
  step `handover`, which opens the merge, provided that every plan of the
  unit in flight reads `Status: reviewed`. It keeps one run file, the
  file in katai's state folder where a stage keeps its repository state and
  its run state, per checkout and unit. It resumes from `candidates.md`, the
  file of the unit's candidate lessons and the owner's answer to them, at the
  step where the owner picks the lessons, the step where its reader, the
  subagent `kt-remark-reader`, drafts the record, or the step that writes the
  record.
  After the unit's postmortem, its step `handover` hands the session over
  where the install recorded a handover tool, with a text that ends by running
  the step script of `kt-merge` for the unit, or runs that script in the same
  session, so `kt-postmortem` needs `kt-merge` beside it (record 0024).
  `tasks/` holds the task of its reader, which `scripts/postmortem_task.py`
  writes into a file for the subagent `subagents/kt-remark-reader.md`.
  `scripts/postmortem_task.py` imports `reader_task.py` and `role_models.py`
  of `kt-standards`, and `scripts/repo_state.py` imports `handover_tools.py`
  of `kt-standards`, so `kt-postmortem` needs `kt-standards` beside it. Its
  tests are in its `scripts/`: `python3 -m unittest` in that folder.
- `skills/kt-github/` holds the commands of the pull-request and merge
  steps, and its watchers of checks and reviews in `scripts/`. The model also
  loads it when pull-request work comes up outside a stage, and another
  skill may refer to it as "the github skill".
- `skills/kt-standards/subagents/` holds the three readers of the checks, one
  per way of reading, and none of them writes: `kt-cold-reader.md`, which
  knows no rule and reports where it stops, `kt-auditor.md`, which holds each
  line against a rule, and `kt-attacker.md`, which assumes each claim is false
  and builds the case that shows it.
  `skills/kt-standards/scripts/reader_task.py` writes a reader's task into a
  file from the fragments in `skills/kt-standards/tasks/`, and the session
  starts the reader with the `prompt:` line that the script prints, as
  `skills/kt-standards/readers.md` says. A
  subagent's file says how its reader thinks, and its task says what it reads
  and how it answers.
- `skills/kt-standards/` holds the frame every standard shares in `SKILL.md`,
  and one rule file per subject beside it: `comments.md`, `prose.md`,
  `names.md`, `code.md` and `tests.md`, with `narrative.md` on comments inside
  functions and `placement.md` on where knowledge lives. Each stage's step
  names the rule files it reads. Beside them, `narrative-languages.md` holds
  the examples of `narrative.md` in languages, `checks.md` the checks after a
  change and `repair.md` the repair of existing code and documents.
  `tasks/audit-reconcile.md` holds how an audit reconciles a change against
  its plan.
- `skills/kt-standards/scripts/` holds the step check `check_steps.py`, the
  part list `change_parts.py`, `reader_task.py`, `role_models.py`,
  `handover_tools.py` and `unit_versions.py`. Each stage's step script
  imports `unit_versions.py` and calls it at the start of each call for a
  unit, so that each file of the unit that changed since its last kept copy
  is copied into `versions/` of the unit's folder (record 0030).
  `role_models.py` prints the line that names each installed agent's model
  for a role, and keeps the user's own models in
  `~/.local/state/katai/models.json`. `handover_tools.py` returns the
  handover tool that the manifest records for each installed agent.
  Each folder of scripts holds its tests:
  `python3 -m unittest` in that folder.
- `skills/kt-codebase-analysis/` runs when the owner types it or asks for
  it, also outside the stages. Its `scripts/` holds the step script, which
  imports `role_models.py` of `kt-standards`, so it needs that skill beside
  it, and its tests: `python3 -m unittest` in that folder. Its subagent
  `subagents/kt-explorer.md` explores one focus area, the part of the
  codebase that the session running the skill assigns to it.
- `doc/adr/` holds katai's decision records.

## Documentation strategy

- A decision that changes how a stage or the installer works, and that a
  later change could undo without knowing why, is a record in `doc/adr/`.
  `doc/adr/AGENTS.md` says the form of a record. When a decision changes, its
  record is rewritten in place.
- A rule that a stage follows lives in the texts of that stage, in its
  `steps/` and its `SKILL.md`, or in a rule file of `kt-standards`.
- `README.md` holds what a user of katai needs, and this file holds what an
  agent that changes katai needs.
- A reason that concerns one function lives in the comments of that
  function.

## What may go into katai

katai is public and has to work for someone who has never heard of its
author. A sentence belongs in katai only if a stranger with a GitHub
repository could use it unchanged.

- No company, no person, no private repository. katai's author and its
  repositories are named only where a file needs them: the copyright line of
  `LICENSE`, the clone command of `README.md`, and a plugin of a coding agent
  that `install.py` offers, which `install.py`, `README.md` and the decision
  records may name, and no stage text.
- No tracker product other than GitHub, and no id of a real ticket. An
  example may invent a key, such as `AB-123`, to show a form that carries
  one.
- No product for asking the user or showing a review. katai says "ask the
  owner" and "show this for review". How that happens is the user's own
  configuration.
- No coding agent by name outside `install.py`, this file, the decision
  records and the README, because a stage text speaks only of the four things
  that every agent has: a skill the owner types, a shell command whose output
  is read, a skill by its name, and a subagent by its name, on a model that
  the session passes when it starts the subagent, and of one that only some
  agents have, a handover (record 0021). `role_models.py` prints the names of
  agents in the model line of a role, and the seed's step script prints the
  handover tool of each agent through `handover_tools.py`, because both read
  them from the installer's manifest and no stage text holds them.
- No outside skill by name. A stage hands a step to the skill the owner
  invoked or the one whose description covers the step, and gives it the
  values in words, so that the skill needs to know no katai file, header
  line or command.

A standard for comments, code or tests belongs in katai when each of its
sentences names a kind of thing and no product, language or repository. A
repository departs from it by a sentence in its own instruction file.

What holds for one user in every repository belongs in that user's own
configuration of the coding agent. What holds in one repository belongs in
that repository's instruction file.

## Changing katai

- The "Changing a rule" section of `skills/kt-standards/rule-changes.md`
  holds for every change to a skill here.
- A script of a stage runs a check of `kt-standards`, such as
  `check_steps.py`, as a process, because a check returns a report as text.
  It imports a script of `kt-standards` that returns data, such as
  `role_models.py` and `reader_task.py`, from `../kt-standards/scripts`, so
  that the data and its errors keep their types. This departs from rule 10
  of `code.md`, one convention per concern (owner, 2026-12-02).
- A stage that opens the next one builds the path of the next stage's scripts
  from the path its own script was run by, so that the `allowed-tools` lines
  of the skill that the owner typed in the session approve them. The seed
  builds the path of the plan stage's scripts, the plan stage builds the path
  of the build's, the build builds the path of the postmortem's, and the
  postmortem builds the path of the merge's. A session that a handover started
  has no skill open, so it runs the next stage's script by its path without
  `..`, which the permission rules that `install.py` writes into the agent's
  settings approve. The paths of the scripts of `kt-standards` stay real
  paths, because no `allowed-tools` line names them. This departs from rule 10
  of `code.md`, one convention per concern, until a change moves every stage
  to one form, in which either every stage builds the next stage's path from
  its own or every path is real (approved with the plan of the seed's handoff,
  2026-12-02, and with the plans of the stage handoffs, 2026-12-03).
- An edit in a `kt-` folder reaches an agent when
  `uv run install.py install <agent>` runs again from the clone.
- A sentence that several stages follow stands in the frame of each, and a
  change to it changes each frame that holds it.
- What the overhaul to stage skills left for later is listed in the
  Consequences of record 0011, and an entry comes back only with a change
  whose evidence shows the need for it.
- A change to katai, also one that adds a skill, an agent or a file, opens
  its design with the end state and the table of
  `skills/kt-standards/code.md`, "The pieces a change meets", for each skill,
  agent, rule file and record that it meets, before any option is written.
- Commit messages are one line: `type(scope): subject`, imperative and
  lowercase, with no body.
- A change reaches `main` through a pull request, which lands by a
  fast-forward: `main` takes each commit of the branch as it is, with no
  squash and no merge commit. Where `main` moved since the branch was cut,
  the branch is put on top of `main` first. GitHub has no button that does
  this, so the pull request lands by a push of its last commit onto `main`,
  and GitHub then shows it as merged. No rule on GitHub guards `main` until
  the branch `next` replaces it, so nothing there refuses a history that is
  not linear, a forced push or a commit without a signature, and each push
  onto `main` keeps to this form by hand. Each commit of a branch lands as
  it was written, so each one has the one-line form above.
- To try an install without touching a real configuration, pass
  `--home <scratch folder>` to `install.py`.
