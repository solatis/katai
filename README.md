# katai

katai is a staged workflow for three coding agents: Claude Code, Codex and pi.
katai moves a piece of work through five stages: the seed, which shapes the
work, the plan, the build, the postmortem and the merge. It moves as a unit,
the set of issues that you start together, each with its own pull request. You
type `kt-start` or `kt-start-next` yourself, which run the seed. Both go on
into the plan stage by themselves, and the plan stage goes on into the build
once you approve the plans. The build shows you the code of each pull request
for review, its build review. It goes on into the postmortem once you approved
the build review of every pull request of the unit and every head is green,
which means that the checks of the latest commit of each pull request passed.
The postmortem goes on into the merge once the unit's postmortem ends, with a
record of its lessons or without one:

| Command                   | What it does                                                                                                                                                                                                                                  |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `kt-start <task or item>` | reads the repository, shapes the work, puts its choices to you and goes on to plan it                                                                                                                                                         |
| `kt-start-next`           | finds the next piece of work in the tracker and starts it                                                                                                                                                                                     |
| `kt-plan`                 | writes one plan per issue and shows the plans for your review, and resumes an unfinished plan stage                                                                                                                                           |
| `kt-build`                | lands the commits, runs the checks of code, tests and comments, opens the pull requests. It opens once you approve the plans, and resumes an unfinished build                                                                                 |
| `kt-postmortem`           | records lessons from your reviews of a unit before its merge, and resumes an unfinished postmortem. It opens once the build reviews of a unit are approved and every head is green                                                            |
| `kt-merge`                | lands each pull request whose build review you approved once GitHub's protection of the base lets it merge, and waits for the checks and reviews still coming. It opens once the postmortem of the unit ends, and resumes an unfinished merge |

Each command you type is an installed skill, which you type in each agent's
own way, as Install says. The skill
`kt-codebase-analysis` maps a codebase, or one part of it, in a stage or
outside one.

The name is kata plus AI. katai is also a Japanese word for firm, rigid and
stubborn, which describes an opinionated workflow well.

## Install

katai needs `git`, `gh` and `uv` on the `PATH`. Clone it, and run the
installer for each coding agent you use. One command takes one agent or
several:

```sh
git clone https://github.com/solatis/katai.git
cd katai
uv run install.py install claude codex pi
```

`uv run` gives the installer the package `tomlkit`, which it needs to edit
Codex's `config.toml`. For Claude Code and pi, `python3 install.py` works
without it.

After the files, the installer lists the settings that each agent still
needs, each with what it lets katai do, and asks once whether to apply them
all. A setting already in place is not listed, so a second install asks
nothing.

Each agent starts an installed skill in its own way: Claude Code as
`/kt-start`, Codex as `$kt-start`, and pi as `/skill:kt-start`. You start
`kt-start` or `kt-start-next`. Then each stage opens the next one in its last
step:

- `kt-start` runs the plan stage once it has written its report of the
  shaped work.
- The plan stage runs the build once you approve the plans.
- The build runs the postmortem once you approved every build review of the
  unit and every head is green.
- The postmortem runs the merge once the unit's postmortem ends, also where
  it wrote no record. The merge is the last stage, and its closing lines end
  the unit's work.

Each approval of a build review sets the `Status:` line at the top of its plan
to `reviewed`, and the merge lands only the pull requests whose plans read so.
A model never opens a stage on its own, such as on a chat message or by the
skill's name. Only you, by typing its command, and these steps open one: the
last step of a stage prints the next stage's command, and the session runs
that command and no other. Where the handover plugin below is installed and
the session has its tool, each of these steps first hands the session over to
a fresh one, so that the next stage starts from what is on disk and not from
the earlier stage's whole exploration. `kt-plan`, `kt-build`, `kt-postmortem`
and `kt-merge` resume a stage that stopped.

The installer writes these folders:

| Agent       | Skills              | Subagents             | Variable that moves the agent's folder        |
| ----------- | ------------------- | --------------------- | --------------------------------------------- |
| Claude Code | `~/.claude/skills/` | `~/.claude/agents/`   | `CLAUDE_CONFIG_DIR`, for both folders         |
| Codex       | `~/.agents/skills/` | `~/.codex/agents/`    | `CODEX_HOME`, for the subagents only          |
| pi          | `~/.agents/skills/` | `~/.pi/agent/agents/` | `PI_CODING_AGENT_DIR`, for the subagents only |

It records every file it wrote in `~/.local/state/katai/install.json`.

- Run the same command again after `git pull` to bring an install up to
  date. It writes what changed and removes what the clone no longer holds. A
  manifest that records the permission rules as `allow`, as the katai before
  the applied settings wrote it, stops this installer with a message, and it
  writes nothing. Uninstall with that katai first.
- `--dry-run` prints what each agent's install would change on the disk as
  it is now, and changes nothing. It also prints the missing settings and
  asks nothing. A dry run records nothing. With two agents that share a
  folder, the second one therefore lists the same files as writes.
- `uv run install.py uninstall <agent>` removes what the installer wrote for
  that agent. It asks once whether to take back the settings that katai
  applied, and leaves a value that you had before. An empty list or table
  that you had where katai wrote its keys goes with them.
- A file that you edited after the install, or that katai did not write, is
  a conflict. The installer names it and writes nothing for that agent.
  `--force` overwrites or removes it, and keeps no copy. A folder or a link
  where katai's file goes stays a conflict, also with `--force`.
- `--home <folder>` installs below a scratch folder, the manifest included,
  and reads none of the three variables, so that you can try an install
  without touching your configuration. It asks the settings question too,
  for the settings files below that folder, and runs no command of an agent.

For Claude Code the installer does two more things:

- It writes one permission rule per script that a skill's `allowed-tools`
  names into `permissions.allow` of `~/.claude/settings.json`, so that a
  stage's commands run without asking also in a session where no skill is
  open, as after a handover. It writes them without asking. It records the
  rules it added, and `uv run install.py uninstall` removes exactly those. A
  rule you had before stays yours.
- It checks for the handover plugin,
  [solatis/claude-code-handover](https://github.com/solatis/claude-code-handover),
  which hands a session over to a fresh one between two stages and so saves
  the tokens of the earlier stage's exploration. Where the plugin is missing
  or disabled, the installer asks whether to install it and runs
  `claude plugin` on yes. Without a terminal, in a dry run and under
  `--home`, it asks nothing and prints the commands. It records the
  plugin's tool, and a stage hands its session over only where a tool is
  recorded and the session has it. `uninstall` leaves the plugin installed.

pi has no subagents of its own. katai's subagents need the extension
`@mjakl/pi-subagent`, which you install first, with
`pi install npm:@mjakl/pi-subagent`. The installer does not check for it.

Codex and pi both read `~/.agents/skills/`. An install for one of them shows
katai's skills in the other too, without their subagents, so install both
where you use both. The skills stay in that folder until you uninstall the
second of the two.

To move from katai's earlier Claude Code plugin to the installer, remove the
plugin and install as above. In Claude Code:

```sh
claude plugin uninstall kt@katai
claude plugin marketplace remove katai
```

If you added katai to Codex as a plugin too, remove it there with
`codex plugin remove kt@katai` and `codex plugin marketplace remove katai`.
Your plans, lessons, local notes and the clone stay where they are.

### Models

Each subagent of katai runs on the model of its role, which the session
passes when it starts the subagent. The roles are three:

| Role    | What it does                         | Claude Code | Codex         | pi      |
| ------- | ------------------------------------ | ----------- | ------------- | ------- |
| explore | finds and reads files cheaply        | `haiku`     | `gpt-6-luna`  | yours   |
| trace   | follows code across files            | `sonnet`    | `gpt-6.2-sol` | yours   |
| judge   | judges a plan or a change critically | session     | session       | session |

"session" is the session's own model, and "yours" is a model that
`kt-start` asks you for. Your own models live in
`~/.local/state/katai/models.json`, per agent and role, and win over the
defaults. Where an installed agent has a role without a model, as pi has, the
next `kt-start` asks you for it and records the answer there. A changed model
needs no reinstall. The script that records it lies in the skills folder of
each agent you installed, `~/.claude/skills/` for Claude Code and
`~/.agents/skills/` for Codex and pi:

```sh
python3 ~/.agents/skills/kt-standards/scripts/role_models.py set pi explore=<provider/model> trace=session
```

A Codex session passes a model to a subagent only behind a feature of Codex,
which the installer lists among Codex's settings and applies on your yes:

```toml
[features.multi_agent_v2]
enabled = true
expose_spawn_agent_model_overrides = true
```

Codex's documentation does not name that setting yet, and the installer takes
it from Codex's source.

katai keeps everything of a repository in one folder,
`~/.local/state/katai/<host>/<owner>/<repo>`, such as
`~/.local/state/katai/github.com/<owner>/<repo>`, outside every checkout, so
that a cleared session and a linked worktree find it: the plans in `plans/`,
the lessons records in `lessons/`, and in `worktrees/` the temporary worktree
where a merged change is picked onto a release branch. `worktrees/` also holds
one worktree per unit in build, `unit-<slug>`, where `kt-build` builds the
unit's issues, so that several sessions can build several units of one
repository at the same time. `kt-merge` removes it after the unit's last
merge, and keeps it where it holds changes.

A unit of work is the set of issues that one `kt-start` started together. Once
you approved the build reviews of a unit and every head is green, before its
merge, katai lists the lessons that the remarks on your reviews suggest and
asks you which to capture. It then drafts those with their evidence, the lines
you remarked on before and after their fix and, where a clear one exists, a
direction for the fix. It writes the draft to the repository's `lessons/` as
the unit's record, without showing it to you first. It changes no rule. You
read the records of several units together and decide which rules change, so
that no rule swings on the remarks of a single unit.

That folder lies outside the project, and the review watch of `kt-github`
keeps its state in `~/.cache/gh-pr-watch`, or below `XDG_CACHE_HOME` where
that variable is set. An agent may need settings to write those folders
and to let `gh` reach GitHub. In Claude Code,
`permissions.additionalDirectories` opens the state folder to its file
tools, and the review watch needs nothing, because it runs as a shell
command, which that setting does not limit. In Codex, the sandbox's
`writable_roots` opens both folders, and `network_access` lets `gh` reach
GitHub. An install lists these settings where they are still missing, with
the feature of Codex that lets katai pick a helper agent's model, and applies
them on your yes. Without a terminal it prints them, and you can set them
yourself. The installer records each value that it changed, and an uninstall
offers to put back what was there. A value that you change after katai wrote
it is yours, and an uninstall leaves it.

## How katai fits a repository

katai names no tracker product, no reviewer and no company. A stage learns
where it is in three steps:

1. A script reads the repository on every run: its default branch, how pull
   requests are merged, its CI, its release branches, its open work.
2. It reads the instruction files the agent loads there, such as
   `AGENTS.md`.
3. It hands a step to a skill where one covers it. katai's own github skill,
   `kt-github`, gives the commands for the pull requests and the merge. A
   stage says "create the tracker item the way this project does it", and a
   skill of yours whose description covers that tracker takes the step.
   Without such a skill katai uses GitHub issues and milestones where the
   repository's history shows them, and makes no tracker item where it shows
   no tracker. A skill you invoke for the task takes each step it covers,
   also a step that `kt-github` covers. You invoke it by name with the
   command that starts the work, such as
   `kt-start fix the retry bug. use the X workflow`. The seed writes down
   which skill takes each step, and the later stages read it there, so you
   name it once.

What none of the three settles, such as the merge style where the merged
pull requests show no clear one, or which release branches take a change,
katai asks you once and writes down as a plain sentence in
`.katai/AGENTS.md` of your checkout, a note of yours that git does not
track and that only the start of a piece of work reads, so that
the next piece of work does not ask again. katai asks nothing about when a
pull request may land: it lands once GitHub's protection of the base lets
it merge, and the reviewer the plan names is only the person asked to
review. The first
`kt-start` or `kt-start-next` in a repository asks these questions before
anything else.
It confirms what the history of the repository suggests, asks which of your
skills takes the tracker, the pull requests, CI and the merge there, and
asks whether `.katai/` also goes into the repository's `.gitignore`. Then
you type the command again, and the work starts. What katai learns about the
code, such as the layout and the build and test commands, it proposes for
the repository's root `AGENTS.md`, in a commit of the work's first pull
request, which you and the repository's reviewers see. It writes nothing
about katai there.
