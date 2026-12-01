# katai

A staged workflow for coding agents: Claude Code, Codex and pi. A piece of
work moves through four stages, and only your own command opens the next
one:

| Command                    | What it does                                                                            |
| -------------------------- | --------------------------------------------------------------------------------------- |
| `/kt:start <task or item>` | reads the repository, shapes the work and puts its choices to you                       |
| `/kt:start-next`           | finds the next piece of work in the tracker and starts it                               |
| `/kt:plan`                 | writes one plan per issue and shows the plans for your review                           |
| `/kt:build`                | lands the commits, runs the checks of code, tests and comments, opens the pull requests |
| `/kt:merge`                | lands each approved pull request and records lessons from your reviews                  |

The skill `kt-codebase-analysis` maps a codebase, or one part of it, in a
stage or outside one.

The name is kata plus AI. katai is also a Japanese word for firm, rigid and
stubborn, which describes an opinionated workflow well.

## Install

katai needs `git`, `gh` and `python3` on the `PATH`. Clone it, and run the
installer once for each coding agent you use:

```sh
git clone https://github.com/solatis/katai.git
cd katai
python3 install.py install claude
python3 install.py install codex
python3 install.py install pi
```

Temporary: the stages are not converted to the installer yet, so the
installer installs only `kt-codebase-analysis`. Until the stages are
converted, they run in Claude Code from the plugin at commit `d4a658a`,
installed as the README of that commit says.

The installer writes each skill into the agent's folder for skills:
`~/.claude/skills/` for Claude Code, and `~/.agents/skills/` for Codex and
pi. It writes each subagent of a skill into the agent's own folder for
subagents, and records every file it wrote in
`~/.local/state/katai/install.json`. Where you moved an agent's folder with
`CLAUDE_CONFIG_DIR`, `CODEX_HOME` or `PI_CODING_AGENT_DIR`, the installer
writes there.

- Run the same command again after `git pull` to bring an install up to
  date. It writes what changed and removes what the clone no longer holds.
- `--dry-run` prints what each agent's install would change on the disk as
  it is now, and changes nothing. With two agents that share a folder, the
  second one shows the writes that the first one would make.
- `python3 install.py uninstall <agent>` removes what the installer wrote
  for that agent.
- A file that you edited after the install, or that katai did not write, is
  a conflict. The installer names it and writes nothing for that agent.
  `--force` overwrites or removes it, and keeps no copy. A folder or a link
  where katai's file goes stays a conflict, also with `--force`.
- `--home <folder>` installs below a scratch folder and reads none of the
  three variables, so that you can try an install without touching your
  configuration.

pi has no subagents of its own. katai's subagents need the extension
`@mjakl/pi-subagent`, and the installer writes them into
`~/.pi/agent/agents/`, the folder that extension reads.

Codex and pi both read `~/.agents/skills/`. An install for one of them shows
katai's skills in the other too, without their subagents, so install both
where you use both. A skill leaves that folder with the uninstall of the
last of the two.

To move from the plugin to the installer, wait until the stages are
converted, because the installer does not install them yet. Then remove the
plugin and install as above. In Claude Code:

```sh
claude plugin uninstall kt@katai
claude plugin marketplace remove katai
```

In Codex, `codex plugin remove kt@katai` and
`codex plugin marketplace remove katai`. Your plans, lessons and local notes
stay where they are.

katai keeps everything of a repository in one folder,
`~/.local/state/katai/<host>/<owner>/<repo>`, such as
`~/.local/state/katai/github.com/<owner>/<repo>`, outside every checkout, so
that a cleared session and a linked worktree find it: the plans in `plans/`,
the lessons records in `lessons/`, and in `worktrees/` the temporary
worktree where a merged change is picked onto a release branch. After a
unit of work merges, katai lists the lessons your reviews' remarks suggest
and asks you which to capture. It
then drafts those with their evidence, a before and after from the work
and, where a clear one exists, a direction for the fix. Once you approve the
draft, it writes it to the repository's `lessons/` and
changes no rule. You read the records of several units together and decide
which rules change, so that no rule swings
on the remarks of a single unit. In the default
permission mode Claude Code asks before each read outside the working
directory. To stop that, list `~/.local/state/katai` under
`permissions.additionalDirectories` in your user settings.

To remove katai, run `python3 install.py uninstall` with each agent you
installed it for. Your plans and the clone stay.

## How katai fits a repository

katai names no tracker product, no reviewer and no company. A stage learns
where it is in three steps:

1. A script reads the repository on every run: its default branch, how pull
   requests are merged, its CI, its release branches, its open work.
2. It reads the instruction files Claude Code loads there, such as
   `AGENTS.md`.
3. It hands a step to a skill where one covers it. katai's own github skill,
   `kt:github`, gives the commands for the pull requests and the merge. A
   stage says "create the tracker item the way this project does it", and a
   skill of yours whose description covers that tracker takes the step.
   Without such a skill katai uses GitHub issues and milestones where the
   repository's history shows them, and makes no tracker item where it shows
   no tracker. A skill you invoke for the task takes each step it covers,
   also a step that `kt:github` covers. You invoke it by name with the
   command that starts the work, such as
   `/kt:start fix the retry bug. use the X workflow`. The seed writes down
   which skill takes each step, and the later stages read it there, so you
   name it once.

What none of the three says, such as how pull requests are merged or which
release branches take a change, katai asks you once and writes down as a
plain sentence in `.katai/AGENTS.md` of your checkout, a note of yours that
git does not track and that only the start of a piece of work reads, so that
the next piece of work does not ask again. The first `/kt:start` or
`/kt:start-next` in a repository asks these questions before anything else.
It confirms what the history of the repository suggests, asks which of your
skills takes the tracker, the pull requests, CI and the merge there, and
asks whether `.katai/` also goes into the repository's `.gitignore`. Then
you type the command again, and the work starts. What katai learns about the
code, such as the layout and the build and test commands, it proposes for
the repository's root `AGENTS.md`, in a commit of the work's first pull
request, which you and the repository's reviewers see. It writes nothing
about katai there.
