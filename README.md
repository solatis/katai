![katai](doc/header.png)

# katai

A staged workflow for coding agents: Claude Code, Codex and pi.

Work moves through five stages: start, plan, build, postmortem, merge. You
type the first command; each stage runs the next one when it is done. You
approve the plans, review each pull request, and pick which lessons to keep.

| Command                | What it does                                                                                    |
| ---------------------- | ----------------------------------------------------------------------------------------------- |
| `kt-start <task>`      | Read the repository, shape the work, ask what is unclear.                                       |
| `kt-start-next`        | Pick the next ticket from the tracker and start it.                                             |
| `kt-plan`              | Write one plan per work item, each of which becomes one pull request, and show them for review. |
| `kt-build`             | Implement, run the checks, open pull requests, show how each works and its diff in one review.  |
| `kt-postmortem`        | Turn your review remarks into a lessons record.                                                 |
| `kt-merge`             | Merge each approved pull request once the base branch allows.                                   |
| `kt-codebase-analysis` | Map a codebase or part of it. Works outside the stages too.                                     |

Every stage command also resumes a stage that stopped. A stage only opens
when you type its command or the previous stage hands over to it.

The name is kata + AI. _Katai_ is also Japanese for firm, rigid, stubborn.

## Install

Needs `git`, `gh` and `uv`.

```sh
git clone https://github.com/solatis/katai.git
cd katai
uv run install.py install claude codex pi
```

Pick any subset of agents. The installer lists the agent settings katai
needs (permissions, sandbox paths, network access) and asks once whether to
apply them.

How to invoke a skill:

- Claude Code: `/kt-start`
- Codex: `$kt-start`
- pi: `/skill:kt-start`

Useful options:

- Re-run the same command after `git pull` to update.
- `--dry-run` shows what would change.
- `--home <dir>` installs into a scratch folder.
- `--force` overwrites files you edited after install.
- `uv run install.py uninstall <agent>` removes everything it wrote.

The installer records what it wrote in `~/.local/state/katai/install.json`.

### Agent notes

**Claude Code.** The installer adds permission rules for katai's scripts to
`~/.claude/settings.json`, and offers to install
[claude-code-handover](https://github.com/solatis/claude-code-handover).
With that plugin, each stage starts in a fresh session instead of carrying
the previous stage's context.

**Codex.** Picking a subagent's model needs an experimental feature flag,
which the installer offers to set:

```toml
[features.multi_agent_v2]
enabled = true
expose_spawn_agent_model_overrides = true
```

**pi.** Install the subagent extension first:
`pi install npm:@mjakl/pi-subagent`.

Codex and pi share `~/.agents/skills/`, so installing one makes the skills
visible in the other. Install both if you use both.

### Models

Subagents run on one of three roles:

| Role    | Used for                    | Claude Code | Codex         | pi      |
| ------- | --------------------------- | ----------- | ------------- | ------- |
| explore | finding and reading files   | `haiku`     | `gpt-6-luna`  | yours   |
| trace   | following code across files | `sonnet`    | `gpt-6.2-sol` | yours   |
| judge   | reviewing plans and changes | session     | session       | session |

Where no default exists, `kt-start` asks once. Overrides live in
`~/.local/state/katai/models.json`:

```sh
python3 ~/.agents/skills/kt-standards/scripts/role_models.py set pi explore=<provider/model> trace=session
```

### Upgrading from the plugin

```sh
claude plugin uninstall kt@katai
claude plugin marketplace remove katai
```

For Codex: `codex plugin remove kt@katai` and
`codex plugin marketplace remove katai`.

## Where things live

Per repository, outside any checkout:

```
~/.local/state/katai/<host>/<owner>/<repo>/
  units/<number>-<unit>/   the seed report, the plans, the explanation of
                           how each pull request works and the postmortem
                           of one unit, numbered by the seed in the order
                           the units began
    checks/                the tasks and answers of the readers that checked
                           them, with a copy of each plan or How it works
                           that a reader read
    versions/              the earlier versions of the unit's files, one
                           folder per call that found a changed file
  worktrees/               one worktree per unit in build
```

No stage deletes a unit's files, so every unit's history stays there after
its merge, for you to read across units later.

Repository-specific answers (merge style, release branches, which of your
skills handle the tracker or CI) go in `.katai/AGENTS.md` in your checkout,
untracked. The first `kt-start` in a repository asks these questions.

## Fitting a repository

katai assumes nothing about your tracker or team. It reads the repository
(default branch, merge style, CI, release branches), the instruction files
like `AGENTS.md`, and hands steps to your own skills where they cover them.
To route a whole unit through one of your skills, name it:

```
kt-start fix the retry bug. use the X workflow
```

Without a tracker skill, katai uses GitHub issues where the repository
already does.

## Lessons

After you approve every pull request of a unit, katai lists lessons
suggested by your review remarks and asks which to keep. It writes those
with evidence to `postmortem.md` in the unit's folder. It never changes a
rule itself: you read records across several units and decide.
