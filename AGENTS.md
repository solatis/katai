# katai

katai is a staged workflow for coding agents, which `install.py` installs
into Claude Code, Codex and pi. `README.md` says what it does for a user.
This file is for agents that change katai itself.

## Layout

- `install.py` installs each folder `skills/kt-*` into a coding agent, and
  records what it wrote in one manifest. Its profile of each agent says
  where the agent reads skills and subagents, and in which form. A skill's
  folder has the name the skill is installed and typed under, so that a
  script that reaches another skill by `../kt-<name>/` finds it in the clone
  and in an install. The installer fills the skill's installed path in for
  `{{skill_dir}}` in each `SKILL.md`. The tests of `install.py` are in
  `test_install.py` beside it: `python3 -m unittest` at the root.
- `e2e/` holds the one test that starts `install.py` as a program:
  `python3 -m unittest discover -s e2e`. The run at the root does not enter
  it.
- Temporary: a folder of `skills/` without `kt-` is installed by nothing. The
  merge stage runs in Claude Code from katai's Claude Code plugin at commit
  `d4a658a`, installed as the README of that commit says, so an edit to it, or
  to the `workflow` and `postmortem` skills it loads, on a branch reaches no
  agent. The three wait for the change that moves the merge stage into a
  `kt-` folder. This note goes when no such folder is left.
- A stage skill is one folder, `skills/kt-<stage>/`, and shares nothing with
  another stage. Its `SKILL.md` holds the gate, where the owner's argument
  is, and one command. `scripts/state.py` reads what the stage acts on, and
  `scripts/step.py` holds the table of steps and prints one step per call,
  each with the command of each way it can end. `steps/frame.md` is the
  frame, printed once per run, and each other file of `steps/` is one part
  of a step's text. `subagents/` holds the subagents whose work is the
  stage's.
- `skills/kt-start/` is the seed stage in that form, which `kt-start` runs.
  `skills/kt-start-next/` holds only the second command of the seed, which
  runs the step script of `kt-start` with `--next yes`. The step `project` of
  `kt-start` is the project seed, which runs once in a repository, before the
  seed of its first piece of work, and writes the repository's local note.
  `subagents/` of `kt-start` holds the seed's scouts, `kt-locator.md`,
  `kt-tracer.md` and `kt-sweeper.md`, which answer where something is, how it
  works and whether something holds at every site of a set. The step `scouts`
  says when the seed sends one. The tests of `kt-start` are in its `scripts/`:
  `python3 -m unittest` in that folder.
- `skills/kt-plan/` is the plan stage in that form. `tasks/attack-plan.md` is
  the task of the attack on a plan, which `scripts/attack_task.py` fills and
  writes into a file. `kt-plan` runs the audits of a plan through
  `reader_task.py` of `kt-standards`, so it needs that skill beside it. Its
  tests are in its `scripts/`: `python3 -m unittest` in that folder.
- `skills/kt-build/` is the build stage in that form. Its step `review` and
  its message read the owner's pull requests again before they print. Its
  tests are in its `scripts/`: `python3 -m unittest` in that folder.
- `skills/merge/` is the plugin's merge stage, the command the owner types as
  `/kt:merge` in Claude Code. `workflow` and `postmortem` are loaded by it
  and never typed.
- `skills/kt-github/` holds the commands of the pull-request and merge
  steps, and its watchers of checks and reviews in `scripts/`. The model also
  loads it when pull-request work comes up outside a stage, and another
  skill may refer to it as "the github skill".
- `skills/workflow/SKILL.md` holds what the plugin's stages read. Its side
  files `branches-and-steps.md` and `names-and-facts.md` hold what only some
  of them act on, and the list at the top of `SKILL.md` says
  which stage reads each. The "Changing a rule" section of
  `skills/kt-standards/rule-changes.md` holds for every change to a skill
  here.
- `skills/kt-standards/subagents/` holds the three readers of the checks, one
  per way of reading, and none of them writes: `kt-cold-reader.md`, which
  knows no rule and reports where it stops, `kt-auditor.md`, which holds each
  line against a rule, and `kt-attacker.md`, which assumes each claim is false
  and builds the case that shows it.
  `skills/kt-standards/scripts/reader_task.py` writes a reader's task into a
  file from the fragments in `skills/kt-standards/tasks/`, and the session
  starts the reader with the `prompt:` line that the script prints. A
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
- `scripts/repo_state.py` runs at the start of each stage of the plugin and
  prints what the stage needs to know about the repository. Temporary: the
  reader of each stage skill, such as `skills/kt-start/scripts/state.py`,
  replaces it, and it goes when the merge stage has its own reader.
  `scripts/step_check_prs.py` runs at the start of the merge stage. Their
  tests are beside them: `python3 -m unittest` in that folder.
- `skills/kt-standards/scripts/` holds the step check `check_steps.py`, the
  part list `change_parts.py` and `reader_task.py`, with their tests:
  `python3 -m unittest` in that folder.
- `skills/kt-codebase-analysis/` runs when the owner types it or asks for
  it, also outside the stages. Its `scripts/` holds the step script and its
  tests: `python3 -m unittest` in that folder. Its subagent
  `subagents/kt-explorer.md` explores one focus area, the part of the
  codebase that the session running the skill assigns to it.
- `doc/adr/` holds katai's decision records.

## What may go into katai

katai is public and has to work for someone who has never heard of its
author. A sentence belongs in katai only if a stranger with a GitHub
repository could use it unchanged.

- No company, no person, no private repository. katai's author and its
  repository are named only where a file needs them: the copyright line of
  `LICENSE` and the clone command of `README.md`.
- No tracker product other than GitHub, and no id of a real item. An
  example may invent a key, such as `AB-123`, to show a form that carries
  one.
- No product for asking the user or showing a review. katai says "ask the
  owner" and "show this for review". How that happens is the user's own
  configuration.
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

- An edit in a `kt-` folder reaches an agent when
  `python3 install.py install <agent>` runs again from the clone. Work on a
  branch in a separate worktree, so that the main checkout stays on the
  commit that the Temporary note of Layout names.
- A change to katai, also one that adds a skill, an agent or a file, opens
  its design with the end state and the table of
  `skills/kt-standards/code.md`, "The pieces a change meets", for each skill,
  agent, rule file and record that it meets, before any option is written.
- Commit messages are one line: `type(scope): subject`, imperative and
  lowercase, with no body.
- A change reaches `main` through a pull request, which is squash-merged
  with the subject `<PR title> (#<n>)`.
- To try an install without touching a real configuration, pass
  `--home <scratch folder>` to `install.py`.
