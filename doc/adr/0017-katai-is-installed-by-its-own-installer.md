# 0017. katai is installed by its own installer

Date: 2026-12-01

## Context

Claude Code installed katai from a plugin marketplace, and only Claude Code
and Codex read such a marketplace. A marketplace cannot rewrite a file for
the agent it installs into. katai's three agents read a subagent, the
helper agent that a skill starts by its name
([0016](0016-katai-serves-three-coding-agents.md)), in two forms. The owner
asked for a general-purpose installer that changes each skill as it
installs it, to fit the coding agent it goes into (owner, 2026-11-30).

## Decision

`install.py` at the root installs katai, with the standard library only. It
has one profile per agent. From a profile it computes every file that the
agent gets, which the code calls the rendering, and it records every file
it writes in a manifest with a hash per file.

A profile holds values, such as the folder for skills and the folder for
subagents, and also forms, such as how a subagent file is written and which
tool names it lists. Codex reads a subagent as TOML and the two others as
markdown with different tool names, which no table of values expresses.

The installer installs each folder of `skills/` whose name opens with
`kt-`, and a skill's folder has the name the skill is installed and typed
under. The folder in the clone and the installed folder then have one
name, so a script that reaches another skill by `../kt-<name>/` finds it in
both places. The list of skills has one home, the folder `skills/` of the
clone.

One manifest, `~/.local/state/katai/install.json`, names for each file the
hash the installer wrote and the agents it wrote the file for. Codex and pi
both read `~/.agents/skills/`, so one file belongs to two installs. Only
the record of which agents use a file tells the installer when the last of
them is uninstalled.

`install` writes what is missing or out of date and removes what the clone
no longer holds, and `uninstall` is an install of nothing. There is no
`upgrade` command, because one function, `decide_changes`, decides for each
path whether the install writes it, adopts it, removes it, releases it or
refuses it. An adoption records a file that already holds the right bytes,
and a release leaves a file that another agent still uses.

A file on disk that katai did not record, or that differs from the hash
katai recorded for it, is a conflict. The install of that agent stops
before it writes anything, unless `--force` is given. The agents named
before it on the same command stay installed, and the agents after it are
not handled. The installer writes into the
person's own configuration, where an edit, or a foreign file of the same
name, is the person's.

Only `SKILL.md` is rendered, with the one placeholder `{{skill_dir}}`, the
absolute path of the installed skill. A placeholder the installer does not
know, also a misspelled one, stops the install. A skill needs its own path
to name its script. Only Claude Code fills in a path variable,
`${CLAUDE_SKILL_DIR}`, so the installer writes the path in itself. A
script finds every other file from its own location.

A subagent is one markdown file in the folder `subagents/` of the skill
whose work it does, with the keys `name`, `description` and `access`. The
installer writes it into the agent's folder for subagents, in the agent's
form. Two subagent files of one name, in one skill or in two, stop the
install. The folder is not called `agents/`, because Codex reads its
settings of a skill from `agents/openai.yaml` in the skill's folder.

`access` is `read`, `run` or `all`: a subagent that only reads, one that also
runs commands, or one that has every tool of the session, as the postmortem
needs the tools of the owner's review channel, which katai cannot name. The
profile maps the first two to the agent's tool names, and a file of `all`
has no tools line. Codex cannot limit a subagent, so its TOML file lists no
tools.

The installer walks the folders on disk and needs no git, so a clone, an
archive and a worktree install the same way. It leaves out `__pycache__`,
hidden files and `test_*.py` by name.

A folder that the installer writes below the agent's own folder, such as
`~/.claude/skills/` or `~/.codex/agents/`, follows the variable that moves
that folder: `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `PI_CODING_AGENT_DIR`.
No variable moves `~/.agents/skills/`. With `--home`, no variable is read,
and the manifest also lies below that folder, so a trial install stays
below its scratch folder.

A skill keeps the key `allowed-tools` for its own script and for each script
that its steps run, with the path the installer writes in. Without it Claude
Code asks the person before every command that the skill's script prints for
its next step. pi's documentation lists the key among the fields of a skill,
and Codex does not read it.

After an install, the installer prints the settings that the agent needs
so that katai can keep its files outside the project and reach GitHub:
`permissions.additionalDirectories` in Claude Code, and the sandbox's
`writable_roots` and `network_access` in Codex. It writes none of them,
because each opens a folder or the network, which the person decides.

The installer writes one key of one settings file: for Claude Code, one
rule per entry of the skills' `allowed-tools` lines, with each path through
another skill's folder resolved, into `permissions.allow` of
`settings.json`. A skill's `allowed-tools` approve its commands only while
the skill is open, and after a handover
([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)) no skill is
open, so without the rules each command of the next stage asks. The
manifest records, per agent, the rules that the install added, and leaves
out a rule that the file held before, so that an uninstall removes exactly
katai's rules and keeps the person's. A settings file that is no JSON object
stops the install before it writes anything into it. The file is written
back as JSON with two-space indent, in its own order of keys.

For Claude Code the installer also checks the handover plugin with
`claude plugin list --json`. Where it is missing or disabled, it asks on a
terminal whether to install it, and runs `claude plugin marketplace add`
and `claude plugin install`, or `claude plugin enable`, on yes. Without a
terminal and in a dry run it asks nothing and prints those commands, and
under `--home` it runs no command of the agent, because the agent's plugins
live in the real configuration. The manifest records the plugin's tool, or
none, per agent, where `handover_tools.py` of kt-standards reads it. An
uninstall leaves the plugin installed, because it is the person's after the
install. A run of Codex 0.172.0 on 2026-12-01 showed both sides: without
the settings, a command in the sandbox could neither write the state
folder nor reach GitHub, and with them it could.

The installer writes a file's bytes and keeps no mode, so an installed
script is not executable, and a skill runs a shell script as
`bash "<path>"`.

A stage skill carries `disable-model-invocation: true` in its front matter,
which Claude Code and pi read, so that no model opens it on its own. The
gate covers the skill's name and not its scripts, so the last step of
`kt-start` runs the plan stage's step script by its path, after it has
written its report
([0020](0020-the-seed-hands-its-unit-to-the-plan-stage.md)). For Codex,
which reads that gate only from `agents/openai.yaml` in the skill's folder,
the installer writes that file with `allow_implicit_invocation: false` into
each gated skill. A run of Codex on 2026-12-01 opened such a skill when the
owner typed its name.

In pi a stage is typed `/skill:kt-start`, which works while pi's setting
`enableSkillCommands` is on, its default. The installer prints that line
with pi's settings.

A profile holds its agent's default model for each role, and each install
records them in the manifest beside the files, where `role_models.py` of
kt-standards reads them, so that no script of a skill names a vendor's
model. An uninstall drops the agent's entry. The installer writes no
model into a subagent's file, because the session passes the model when it
starts the subagent ([0018](0018-each-subagent-runs-on-the-model-of-its-role.md)).

## Rejected alternatives

- A gate key per agent in the source, three spellings of one fact.
- A prompt template per stage in pi's own folder, five more files that only
  pi reads.
- A `model:` line in a subagent's source, which names one vendor's model
  for all three agents.
- A model per subagent in the profile, written into the subagent's file and
  set per install by `--model`. A change of model needed a reinstall, and the
  next install forgot the option
  ([0018](0018-each-subagent-runs-on-the-model-of-its-role.md)).

- An edit of `~/.claude/settings.json` and `~/.codex/config.toml` for the
  folders and the network, which opens what the person decides. The
  permission rules of Claude Code are written, because the manifest records
  each rule that the install added and the uninstall takes back exactly
  those, which answers the reason that an edit could not be taken back.
- Printing the permission rules for the person to paste. Without them every
  command of a stage after a handover asks, and a printed line is easy to
  miss (owner, 2026-12-03).
- Looser `allowed-tools` lines. They approve and restrict nothing, and they
  hold only while their skill is open.
- A mode bit per file in the manifest, for two shell scripts.

- Claude Code's plugin and marketplace. Only Claude Code and Codex read it,
  and it cannot rewrite a file per agent.
- A profile of values with a placeholder in every file. It cannot write
  TOML from a markdown source.
- A list of folder names in `install.py`, which would be a second home for
  the list of skills.
- A prefix that the installer adds to each folder. A path such as
  `../standards/` in the clone would then be `../kt-standards/` in an
  install, and a test in the clone would run another path than a user.
- One manifest per target folder, which would delete a skill that the other
  agent still uses.
- pi's own folder `~/.pi/agent/skills/` for the pi profile, so that no file
  is shared. pi reads both folders, and once Codex is installed too, pi
  warns at every start about each name that it finds twice.
- `install`, `upgrade` and `uninstall` as three commands, whose first two
  differ only in what they do with a file that exists.
- A backup copy beside a file in conflict, which leaves a file that no
  manifest names in a folder the agent loads.
- A relative path in `SKILL.md`, which rests on the model resolving it. An
  unknown placeholder that passes through, which installs a misspelled
  placeholder as a broken command.
- One subagent file per agent in the tree, three copies of each subagent's
  text. A root `agents/` folder, which separates a subagent from the skill whose
  work it does.
- A free list of tool names in a subagent's source, which is one agent's
  vocabulary.
- `git ls-files` for the walk, which fails outside a clone.
- Roots fixed below the home folder. A person who moved an agent's folder
  would get an install that reports success into a folder the agent does
  not read.
- `allowed-tools` dropped as one agent's key. It costs the two others
  nothing to keep.

## Consequences

A new agent needs code where its subagent file has a third form.

The installer runs `claude` for the handover plugin, and an install of
Claude Code on a machine without that command records no tool and leaves the
handover off. A rule in `settings.json` approves a stage's script in every
session, also where no stage is open.

The manifest lies outside the folders it describes, so a person who
deletes it loses the record of what katai wrote. Codex and pi share their
folder whatever katai records: an install for Codex alone shows the skills
in pi without their subagents, and a skill leaves only with the last of the
two.

`--force` destroys an edit, also of a file that the clone no longer holds,
and nothing keeps a copy. A conflict of the second agent of one command
leaves the first agent installed.

An installed skill does not survive a move of its folder. In Codex, only a
subagent's text keeps it from writing. The key `allowed-tools` is in
Claude Code's form, and only Claude Code acts on it.

katai maintains an installer and its tests, and every path in the tree
that names a skill's folder changes once, as each skill moves into a `kt-`
folder.
