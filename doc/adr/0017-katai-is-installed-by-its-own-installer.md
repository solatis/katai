# 0017. katai is installed by its own installer

Date: 2026-12-01

## Context

Claude Code installed katai from a plugin marketplace, and only Claude Code
and Codex read such a marketplace. Neither can rewrite a file for the agent
it is installed into, and katai's three agents read a subagent in two forms
([0016](0016-katai-serves-three-coding-agents.md)). The owner asked for a
general-purpose installer that rewrites or customizes the skills at
installation, by the coding agent they are installed into (owner,
2026-11-30).

## Decision

`install.py` at the root installs katai, with the standard library only. It
has one profile per agent and a rendering per profile, and it records every
file it writes in a manifest with a hash per file.

A profile holds forms and not only values: the folder for skills, the
folder for subagents, the form of a subagent file and the names of the
agent's tools. Codex reads a subagent as TOML and the two others as
markdown with different tool names, which no table of values expresses.

The installer installs each folder of `skills/` whose name opens with
`kt-`, and a skill's folder has the name the skill is installed and typed
under. A script of one skill finds a script of another skill by the same
relative path in the clone and in an install, and the list of skills has
one home, the tree.

One manifest, `~/.local/state/katai/install.json`, names for each file the
hash the installer wrote and the agents it wrote the file for. Codex and pi
both read `~/.agents/skills/`, so one file belongs to two installs, and
only a record of its agents tells when the last of them goes.

`install` writes what is missing or out of date and removes what the clone
no longer holds, and `uninstall` is an install of nothing. There is no
`upgrade` command, because one function decides every case.

A file on disk that differs from what the manifest says the installer
wrote is a conflict. The install of that agent stops before it writes
anything, unless `--force` is given. The installer writes into the
person's own configuration, where an edit, or a foreign file of the same
name, is the person's.

Only `SKILL.md` is rendered, with the one placeholder `{{skill_dir}}`, the
absolute path of the installed skill. A placeholder the installer does not
know, also a misspelled one, stops the install. A skill needs its own path
to name its script, Claude Code alone fills in a path variable, and a
script finds every other file from its own location.

A subagent is one markdown file in the folder `subagents/` of the skill
whose work it does, with the keys `name`, `description` and `access`. The
installer writes it into the agent's folder for subagents, in the agent's
form, and two files of one name stop the install. Codex reads
`agents/openai.yaml` inside a skill's folder, so that name is taken.

`access` is `read` or `run`: a subagent that only reads, or one that also
runs commands. The profile maps it to the agent's tool names. Codex, which
cannot limit a subagent, gets none.

The installer walks the folders on disk and needs no git, so a clone, an
archive and a worktree install the same way. It leaves out `__pycache__`,
hidden files and `test_*.py` by name.

A root in the agent's own folder follows the variable that moves that
folder: `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `PI_CODING_AGENT_DIR`. With
`--home`, no variable is read, so a trial install stays below its scratch
folder.

A skill keeps the key `allowed-tools` for its own script, with the path the
installer writes in. Without it Claude Code asks the person before every
step that a script prints. pi lists the key, and Codex does not read it.

## Rejected alternatives

- Claude Code's plugin and marketplace. Only Claude Code and Codex read it,
  and it cannot rewrite a file per agent.
- A profile of values with a placeholder in every file. It cannot write
  TOML from a markdown source.
- A list of folder names in `install.py`, which would be a second home for
  the list of skills. A prefix that the installer adds, after which a path
  such as `../standards/` in the clone is `../kt-standards/` in an install,
  and a test in the clone runs another path than a user.
- One manifest per target folder, which would delete a skill that the other
  agent still uses. pi's own folder `~/.pi/agent/skills/` for the pi
  profile, after which no file is shared: pi reads both folders and warns
  at every start about each name it finds twice, once Codex is installed
  too.
- `install`, `upgrade` and `uninstall` as three commands, whose first two
  differ only in what they do with a file that exists.
- A backup copy beside a file in conflict, which leaves a file that no
  manifest names in a folder the agent loads.
- A relative path in `SKILL.md`, which rests on the model resolving it. An
  unknown placeholder that passes through, which installs a misspelled
  placeholder as a broken command.
- One subagent file per agent in the tree, three copies of each stance. A
  root `agents/` folder, which separates a subagent from the skill whose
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
that names a skill's folder changes once, as each skill converts.
