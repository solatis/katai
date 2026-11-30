# katai

A staged workflow for Claude Code. A piece of work moves through four stages,
and only your own command opens the next one:

| Command                    | What it does                                                                            |
| -------------------------- | --------------------------------------------------------------------------------------- |
| `/kt:start <task or item>` | reads the repository, shapes the work and puts its choices to you                       |
| `/kt:start-next`           | finds the next piece of work in the tracker and starts it                               |
| `/kt:plan`                 | writes one plan per issue and shows the plans for your review                           |
| `/kt:build`                | lands the commits, runs the checks of code, tests and comments, opens the pull requests |
| `/kt:merge`                | lands each approved pull request and records lessons from your reviews                  |

`/kt:codebase-analysis` maps a codebase, or one part of it, in a stage or outside one.

The name is kata plus AI. katai is also a Japanese word for firm, rigid and
stubborn, which describes an opinionated workflow well.

## Install

katai needs `git`, `gh` and `python3` on the `PATH`.

```sh
git clone https://github.com/solatis/katai.git
claude plugin install kt --marketplace "$PWD/katai"
```

Claude Code then loads katai from that clone. An edit in the clone is what
the next session runs, and a running session takes it after `/reload-plugins`.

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

To remove katai:

```sh
claude plugin uninstall kt@katai
claude plugin marketplace remove katai
```

Your plans and the clone stay.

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
