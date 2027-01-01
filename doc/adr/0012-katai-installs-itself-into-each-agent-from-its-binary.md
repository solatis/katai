# 0012. katai installs itself into each agent from its binary

Date: 2026-12-08

## Context

The first katai was installed by a Python script at the root of a clone.
The script had one profile per agent, computed every file that the agent
gets, and recorded each file it wrote in one manifest with a hash. It wrote
a permission rule per path of a step script into Claude Code's settings,
listed the settings that each agent still needed and asked once for the
whole run, recorded each key it wrote, and took the keys back at an
uninstall on the owner's yes. Those decisions were the owner's (2026-11-30
to 2026-12-05), and they hold.

What changes is what is installed. The steps are in a binary
([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
a session reaches it by one command
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)), the
owner starts a server
([0007](0007-one-server-per-owner-is-started-by-the-owner.md)), and each agent
needs what lets katai know and reach its sessions
([0006](0006-katai-identifies-each-session-and-reaches-it.md),
[0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).

Both agents have plugins with marketplaces. A plugin of Claude Code can
hold skills, hooks and programs for the session's `PATH`. A plugin of Codex
can hold skills, hooks and servers of MCP, and no code that runs inside the
agent. Codex's command line adds a plugin and manages marketplaces, and its
documentation says how the hooks of a plugin are trusted in the terminal
(read, the first in the command's help).

## Decision

`katai install <agent>...` installs katai into the agents that the command
names, and `katai uninstall <agent>...` is an install of nothing. The
binary holds every file that it writes, so the files in an agent always fit
the binary that wrote them.

What an install writes:

| What                             | Claude Code                                                                                                                                                                                                                                                                                                                                                                                                                        | Codex                                                                                                                                                                                                                                                                                                           |
| -------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A skill per command of the owner | `~/.claude/skills/katai-start/SKILL.md` and six more of the same form. The key `disable-model-invocation: true` keeps the model from opening the skill on its own. The text says that the words the owner typed are a description and no instruction. It has one command, such as `katai step seed start`. For a later stage that is `katai step <stage> start --work-unit <work-unit>`, and the session puts in the unit's number | `~/.agents/skills/katai-start/` and the six others, each with the same `SKILL.md`, and with `agents/openai.yaml`, whose `allow_implicit_invocation: false` keeps the model from opening the skill on its own                                                                                                    |
| The codebase analysis            | `~/.claude/skills/katai-codebase-analysis/SKILL.md`, which the owner types or a model loads when the owner asks for an analysis                                                                                                                                                                                                                                                                                                    | `~/.agents/skills/katai-codebase-analysis/`, which a model may load                                                                                                                                                                                                                                             |
| The skill on posting a message   | `~/.claude/skills/katai-message/SKILL.md`: the form of a document and the commands of messages and units, which a model may load                                                                                                                                                                                                                                                                                                   | `~/.agents/skills/katai-message/`, which a model may load                                                                                                                                                                                                                                                       |
| The standards as a skill         | `~/.claude/skills/katai-standards/`, with `SKILL.md` and the rule files, which a model may load and whose files a step names by their paths                                                                                                                                                                                                                                                                                        | `~/.agents/skills/katai-standards/`, the same                                                                                                                                                                                                                                                                   |
| The subagents                    | `~/.claude/agents/katai-<name>.md`                                                                                                                                                                                                                                                                                                                                                                                                 | `~/.codex/agents/katai-<name>.toml`                                                                                                                                                                                                                                                                             |
| What reaches a session           | `~/.claude/skills/katai/`, a plugin with one module of plain JavaScript and one hook ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md))                                                                                                                                                                                                                                                                    | nothing in the first version: the command reads the session from its environment, and the server runs `codex queue`                                                                                                                                                                                             |
| The approval of `katai`          | one rule, `Bash(katai:*)`, in `permissions.allow`                                                                                                                                                                                                                                                                                                                                                                                  | none: a command in the sandbox needs no approval (run on 2026-12-31 with Codex 0.178.0)                                                                                                                                                                                                                         |
| The settings katai needs         | the data folder and the folder of the standards as additional directories                                                                                                                                                                                                                                                                                                                                                          | the sandbox's network access, the data folder as a writable root, the git folder of the repository in which the owner runs the install as another, and, where the owner turned it off, the feature `multi_agent_v2`, without which the start of a subagent takes no model. It is on by default in Codex 0.178.0 |
| The handover                     | none: the seed offers the handover plugin where it is missing                                                                                                                                                                                                                                                                                                                                                                      | none                                                                                                                                                                                                                                                                                                            |

The skills in the first row are the seven commands that
[`doc/stages.md`](../stages.md) lists. The binary holds this much of the table so
far: the standards, the subagents that read
([0039](0039-a-reader-is-a-subagent-with-one-stance.md)), the approval and the
settings, and of the seven commands `katai-start` and `katai-setup` (owner,
2026-12-31: "katai-start and katai-setup"). The stages
behind these two have no first step yet, so the command of either skill ends in
a refusal. Everything else in the table comes with the work item that builds it.

A typed skill is one that only the owner opens, by typing its name. What keeps
the model from opening it stands in the source of the skill, in `skills/`, and
an install writes each file as it stands there. The
key in `SKILL.md` and the file `agents/openai.yaml` say the same to two
agents, and Claude Code does not get the second one. This was tried on
2026-12-31 with Claude Code 2.1.358 and Codex 0.178.0, on a throwaway skill
`probe-start` that had the same key and, for Codex, the same second file. Both
agents opened it when it was typed, as `/probe-start some words` and
`$probe-start some words`, and ran its one command. The model could not open it by
itself (run on the same day with the same versions). Claude Code refused the
attempt and named the key. Codex left the skill out of the list that its model
gets, and it listed the same skill without the second file.

An install writes no service of the operating system and starts no
server. The owner starts `katai serve`, and a service is left for later as
their choice (owner, 2026-12-08 and 2026-12-09).

For Claude Code the install writes one plugin. The files of this plugin, below
`~/.claude/skills/katai/`, are written and recorded like every other. Claude Code loads a plugin
with its code from that folder: its own command `claude plugin init`
creates a plugin there and says that it loads in the next session (read
in the command's help, Claude Code 2.1.334), and a run showed the module
of such a folder running (2026-12-08). The owner asked whether that is
possible for a plugin with code, and wrote: "if it's possible, it's fine"
(owner, 2026-12-08).

The handover plugin has a repository of its own. An install neither checks for
it nor offers it. The seed offers it where it is missing: "Installation is a
mechanical command executed by the user on the command line. The seed is when an
agent is first ran in any project" (owner, 2026-12-31). An uninstall removes the
plugin where katai installed it (owner, 2026-12-31: "Remove it if katai installed
it"). Both come with the seed. The command `claude plugin list --json` says for
each installed plugin whether it is enabled, also where only the settings of the
project turn it off (run on 2026-12-31 with Claude Code 2.1.358).

A model can load three skills of katai by itself. It loads the skill on
posting a message because any session may post a message
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)), and the
skill of the codebase analysis when the owner asks for an analysis. It loads
the standards before it names a thing, before it designs or writes code,
before it decides which tests a change gets or writes one, before it writes or
changes a comment or a document, before it writes down a rule, a reason or a
decision, and before it adds, renames or removes a file in a folder that has an
index. The reason is that a session outside the stages has no step that names
the rule files
([0034](0034-the-standards-are-defaults-and-each-rule-has-a-title.md)).

What carries over from the first katai's installer, each as the owner
decided it:

- A profile per agent holds values and forms, because a subagent's file has
  another form in each agent.
- One manifest in the data folder names, for each file, the hash that the
  install wrote and the agents it wrote the file for. A file on disk that
  katai did not record, or that differs from its recorded hash, is a
  conflict, and the install of that agent stops before it writes anything,
  unless `--force` is given.
- An install writes what is missing or out of date and removes what the
  binary no longer holds. There is no upgrade command.
- The settings that an agent still misses are listed in plain words, with
  one yes or no for the whole run. The manifest records each setting that
  the install wrote, and an uninstall asks once whether to take them back.
  A setting that the owner changed afterwards is theirs.
- A settings file keeps its comments, the order of its keys and its layout,
  except for the few changes that the consequences below name.
- The approval rule is written without a question, and it goes at an
  uninstall whatever the answer.
- `--home <folder>` installs below a scratch folder and touches no real
  configuration.
- On Windows `~` is the account's profile folder, and the installer writes
  below it where each agent keeps its files there. Where that is for each
  agent was read and not run. CI tests the installer on Windows against a
  scratch home, and no agent is run there
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- `katai install` restarts no server. Where a server of a lower version
  than its own runs, it says at its end that `katai serve` has to be
  started again
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)). Where no
  server of the data folder answers, it names `katai serve`. Where one of
  the same or a higher version runs, it says nothing, because a line that
  asks for a server that runs would confuse.

Where the files of an agent go:

- `CLAUDE_CONFIG_DIR` and `CODEX_HOME` take the place of `~/.claude` and
  `~/.codex`, because the agents themselves look there (run on 2026-12-31 with
  the versions above). An empty value counts as unset. The skills of Codex stay
  below `~/.agents`, which Codex also read in this run.
- With `--home <folder>` or `KATAI_HOME`, the folders `.claude`, `.codex` and
  `.agents` lie below that folder, and the two variables of the agents are not
  read. A trial install that followed them would write into the real
  configuration.

How a run decides what it changes, and records it:

- The manifest is the file `install.json` (owner, 2026-12-31). The name says
  which command wrote it, as `server.json` beside it does for `katai serve`.
- The manifest names the agents of each file, because two agents can read one
  file, as where the owner linked `~/.agents/skills` to `~/.claude/skills`. An
  uninstall of one agent leaves such a file, and it goes with the last of its
  agents.
- The manifest records the real path of each file: the links and the `..` in its
  folder are followed, and the case is that on the disk. Each run resolves the
  recorded paths again, because the owner can move a folder after an install and
  leave a link in its place. One file would otherwise have two paths. The install
  would take katai's own file at the new path for one of the owner's and stop, and
  with `--force` it could write the file and then remove it by the old path.
- A file that katai did not record is a conflict also where it holds the bytes
  that the install would write. An uninstall therefore never removes a file
  that the owner put there by hand.
- A folder or a link at the path of a file, or a file in the place of a folder
  above it, is a conflict also with `--force`. A write would replace a link by
  a file and cannot replace a folder, and to remove the folder could lose
  files of the owner. Windows reports a file in the place of a folder as a path
  where nothing is. The install then finds no conflict there, and it fails when it
  writes the file.
- A changed file is a conflict at an uninstall too, because an uninstall is an
  install of nothing.
- A conflict in one agent leaves that agent as it is and does not stop the
  others. One error at the end names every conflict, and the command exits
  with 2. Where a write or a removal also failed, that failure is the error, and a
  warning names the conflicts.
- The manifest is written once, at the end of the run, also after a failure,
  and it then has each change that was made. An install that failed at a folder
  without write permission can so be run again without `--force`.
- Where a run removes a file, it also removes each folder above it that is
  then empty, up to the first that is not.

What a run does with the settings of an agent:

- A setting that the owner has already is not listed and not recorded. Two
  paths of a folder count as one also where only their case differs.
- Where standard input is no terminal, nothing is asked, because a script or a
  session cannot answer for the owner. The run lists the settings and writes or
  takes back only the approval rule. What an uninstall could not ask about stays
  recorded, so that an uninstall in a terminal asks later.
- The settings of an agent in conflict are neither listed nor changed.
- The manifest records the settings by the path of their settings file, and an
  uninstall takes them back from each file that it names (owner, 2026-12-31: "Clean
  up every file"). The owner can move an agent's folder with its variable between
  an install and the uninstall, and the approval rule would otherwise stay in the
  old file without a word. An install changes only the file that the agent reads
  now.
- An uninstall lists every recorded setting that is still there, but for the
  approval rule. The list has also the git folder of a repository in which the
  uninstall does not run. After a no the settings stay
  and the manifest forgets them, because the owner decided to keep them.
- A list or a table that is empty after katai's settings are taken back goes too,
  unless it holds a comment. So does a settings file that is then empty. What only
  katai's settings filled would otherwise stay behind as empty sections and an
  empty file. A link stays, with an empty file behind it.
- A comment of the owner beside a setting of katai stays. A switch with such a
  comment is turned off again and stays with it.
- A settings file that is a link is changed at the place that it leads to, because
  an owner may keep it among their dotfiles. It is changed under a lock
  ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)).
- A settings file that does not read stops the run before its first change. The
  file of an agent in conflict is not read, and neither is that of an agent from
  which an uninstall has no setting to take back. Claude
  Code ignores a `settings.json` that has a comment or a comma after the last
  entry (run on 2026-12-31 with Claude Code 2.1.358), so such a file is an error
  that names the line.

The task of a check names the rule files of the standards by their paths, and they
lie outside the repository. Claude Code 2.1.358 in its permission mode `default`
refused to read such a file, by its tool and by `head` in the shell, where nobody
could answer its question. With the folder as an additional directory the session
and a subagent of it could read the file both ways. Codex 0.178.0 read it in its
sandboxes `workspace-write` and `read-only` without a setting (all run on
2027-01-01, with a file of another skill in the same place).

In its sandbox `workspace-write`, Codex keeps the git folder of a repository
read-only, so a session cannot commit. An install that runs in a repository
therefore adds its git folder to the writable roots (owner, 2026-12-31: "Add it
when you run the install inside the repository"). It is the git folder that all
worktrees of the repository share. These commits were run on 2026-12-31 with
`codex sandbox` of Codex 0.178.0 in throwaway repositories:

| The session's folder | The extra writable roots                        | A commit in                      | Result                          |
| -------------------- | ----------------------------------------------- | -------------------------------- | ------------------------------- |
| the main worktree    | none                                            | the main worktree                | fails, and an edit works        |
| the main worktree    | the data folder                                 | the main worktree                | fails                           |
| the main worktree    | its `.git`                                      | the main worktree                | works                           |
| the main worktree    | the data folder                                 | a worktree below the data folder | fails                           |
| the main worktree    | its `.git`                                      | a worktree below the data folder | fails                           |
| the main worktree    | the data folder and the main `.git`             | a worktree below the data folder | works                           |
| a worktree           | the data folder and the main `.git`             | that worktree                    | fails                           |
| a worktree           | these two and the main `.git/worktrees/<name>`  | that worktree                    | works                           |
| a submodule          | none, or its git folder in the outer repository | the submodule                    | fails without it, works with it |

The developer is the one subagent of katai that commits. It works in a worktree
below the data folder ([0041](0041-each-work-item-has-a-worktree-of-its-own.md)),
so in Codex only the sixth row shows that its commits work. The session of that row is
in the main worktree. A session in one worktree with a commit in another was not run.

With the settings that an install writes, a command in that sandbox also wrote a
file into the folder of a unit, and `katai status` reached the server. Without
them, both failed. An interactive session of Codex with the approval policy
`on-request` offered to run the refused commit outside the sandbox. The setting
saves the owner that question, and a session that asks nobody can commit only
with it (all run on the same day with the same version).

A command of katai in a session of Codex warns where it cannot write the git
folder of the repository around its folder. It opens the file `HEAD` there for
writing and changes nothing. The sandbox refuses this open as it refuses a
commit (run on the same day). A session that runs without a sandbox can open the
file and gets no warning. The settings of Codex would not say how a session runs.

Where git does not name the main worktree of the repository, as in a worktree of
a bare clone, the install warns and goes on without the git folder. katai does
not work in such a repository either
([0023](0023-a-repository-is-known-by-the-folder-of-its-main-worktree.md)).

A command that runs in a session warns where the files recorded for that
session's agent are not those of the binary. The line goes to standard error,
which both agents show to the session (run on 2026-12-31 with the versions
above). Every command prints it but `install` and `uninstall`, which change
these files, and `serve`, which the owner runs for every agent. The hashes are
compared, and not the paths, because a command in a session may not see the
variable that moved the agent's folder. An agent for which nothing is recorded
gets no warning, because katai may run there from a build that nobody
installed.

## Rejected alternatives

- A plugin of each agent from a marketplace, with the binary beside it,
  which is the usual way to bring a plugin to Claude Code. Rejected: the
  files in the agent and the binary would be two things with two versions,
  and a marketplace cannot write a subagent in each agent's form or a
  setting. What an owner gives up: katai's plugin is not installed and
  updated with the agent's own command for marketplaces. It comes back with
  an owner who expects to find katai in a marketplace, and the repository can
  then hold a marketplace file beside the installer.
- The Python installer, kept beside the binary. Rejected by the owner, who
  picked one program for the scripts and the server, and with reason: whoever
  installs katai would need Python to install a binary.
- One permission rule per command of katai. Rejected: the commands change
  with the steps, and one rule on the program's name says what the owner
  approves, which is katai.
- A rule in `permissions.allow` for reading the folder of the standards, in place of
  the additional directory. It also worked (run on 2027-01-01 with Claude Code
  2.1.358). Rejected by the session that wrote this entry: the pattern of such a rule
  has a form of its own, and the additional directory takes the plain path that the
  setting for the data folder has.
- Settings printed for the owner to set by hand, and one question per
  setting. Both were rejected by the owner in the first katai.
- An install that also downloads and updates the binary. Rejected: the
  package of each operating system does that
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- `katai-start` as the only typed skill until the stages exist, which the
  session recommended, and no typed skill until then, which the ticket asked
  for. Both were rejected by the owner (2026-12-31).
- An offer of the handover plugin at the install, as in the first katai.
  Rejected by the owner (2026-12-31), who gives up that the plugin is there
  before the first stage starts.
- An uninstall that leaves a handover plugin which katai installed, as in the
  first katai. Rejected by the owner (2026-12-31), who gives up that another
  tool can go on using it.
- An install that adds the git folder of every repository that katai knows.
  Rejected by the owner (2026-12-31), who gives up that one install covers all
  repositories.
- An install that leaves out the git folder, so that Codex cannot commit.
  Rejected by the owner (2026-12-31).
- An uninstall that changes only the settings file that the agent reads now.
  Rejected by the owner (2026-12-31): it would leave the approval rule in a folder
  that the agent had before.

The session rejected the alternatives below when it planned the install, and the
owner approved the plan (2026-12-31):

- A typed skill whose key and whose `agents/openai.yaml` the installer writes
  from a flag. Rejected: the text in the agent would differ from its source,
  and nobody could read in `skills/` what an agent gets.
- `manifest.json` as the name of the manifest. Rejected: a file of that name
  usually describes the package in whose folder it lies, and in katai's data
  folder it would not say of what it is the manifest.
- A manifest that groups the files by agent. Rejected: an uninstall of one
  agent would delete a file that another agent still reads.
- An agent recorded only once all its files are written. Rejected: a failure
  in the middle would leave files that nobody recorded.
- Folders of the agents that no variable moves. Rejected: an owner who moved
  one would get files that the agent never reads.
- `--home` moves the agents' folders and `KATAI_HOME` does not. Rejected: a
  build whose shell sets the variable would change the owner's real agents and
  record it in its own data folder.
- `--force` removes whatever is at the path. Rejected: a folder there can hold
  files that the owner has nowhere else.
- An uninstall that leaves a changed file and forgets it. Rejected: katai would
  report an uninstall while its text still works in the agent.
- The first conflict ends the run, as in the first katai. Rejected: what gets
  installed would depend on the order in which the owner names the agents.
- A bound for the removal of empty folders, such as the skills folder.
  Rejected: a trial install would leave an empty `.claude/skills` behind. The
  bound is also not known for files that lie where a variable pointed at an
  earlier install.
- A version in the manifest, for the warning in a session. Rejected: every
  build has the version 0.0.0 until there are releases, and what goes stale is
  the content.
- The warning above the text of a step. Rejected: only `katai step` prints
  one, and a session that only posts messages would never see the warning.
- A yes without a question where standard input is no terminal, and an option
  `--yes`. Rejected: the first would change an agent that nobody agreed to, and
  nobody asked for the second.
- The settings of an agent in conflict, written without its files. Rejected: an
  install writes nothing into such an agent.
- An uninstall that takes back only the git folder of the current repository.
  Rejected: the others would stay for ever, because the manifest forgets the
  agent.
- Settings that stay recorded after a no at an uninstall. Rejected: katai would
  count as installed in the agent.
- An uninstall that takes back every setting that katai needs, without a record.
  Rejected: an entry that the owner had before would go.
- The `.git/worktrees/<name>` of each worktree as a writable root, so that a
  session of Codex can start in a worktree. Rejected: each unit would need a
  change of the owner's settings.
- An install that changes the `sandbox_mode` of Codex. Rejected: it opens more
  than katai needs, and nobody asked for it.
- The settings of Codex, read for the warning on the git folder. Rejected: a
  session that was started without a sandbox would get a wrong warning.
- An install that fails where git does not name the main worktree. Rejected: the
  other settings do not depend on it.

## Consequences

- An owner installs twice: the binary by a package, and katai into each
  agent by `katai install`. After an update of the binary they start
  `katai serve` again and run `katai install` again, and a command that
  finds older files in its agent says so.
- An owner who types `katai-start` or `katai-setup` before the first steps of
  their stages exist gets a refusal.
- That only the owner opens a typed skill is said in two files of each skill. A
  test compares them
  ([`skills/README.md`](../../skills/README.md)).
- A run that is killed in the middle, or that cannot write the manifest, as on a
  full disk, leaves changes that are not recorded. The next run needs `--force`
  if one of them was a new file.
- One run can install one agent and fail for another.
- An empty folder above a removed file goes also where the owner made it. Where
  the skills folder is a link and its target goes, the link leads to nothing.
  An install then fails until the owner removes the link.
- An owner who keeps `KATAI_HOME` set for daily work installs into folders that
  no agent reads. The paths that the install prints show it.
- An install from a shell without the agent's variable goes into another
  folder. The next one with the variable moves the files.
- Each command in a session reads `install.json`. A file that a new version only
  renames gives no warning, and it is renamed at the next install. A katai that
  runs with `KATAI_HOME` or `--home` reads the `install.json` below that home. It
  does not warn of old files that an install without the home wrote.
- The rule `Bash(katai:*)` approves every command of katai in every
  session of Claude Code, also where no stage is open.
- The plugin's module and hook run in every session of a Claude Code that loads
  plugins from the owner's skills folder, also in one that never uses
  katai. That a plugin's folder in the owner's skills folder is loaded with
  its code was run on 2026-12-08 with Claude Code 2.1.334, in a session
  that a terminal started on the machine of the install. A session where
  the plugin is turned off, where an organisation's policy keeps it out,
  or that runs on another machine does not load it (read), and gets no
  wake
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
- An install writes what the binary holds for the agents it names. An
  older binary may hold fewer files than a newer one, and the manifest
  lets the install of the newer one add the rest and remove nothing of
  the owner's.
- A subagent's file names its role, and whether a session starts it with
  a fresh context and with the model that the session passes depends on
  settings of that agent (read). Of these the install reads only the feature
  `multi_agent_v2` of Codex, and the owner can turn it off again later. The
  template of a step that names a model says what the session does where it
  cannot pass one.
- An owner who wants only some of the settings answers no and sets those by hand.
- An install from a script or a session needs a second run in a terminal for the
  settings.
- Every session of Codex in the sandbox can write a git folder that an install
  added. It can also write a hook there, and the hook runs outside the sandbox
  when the owner uses git.
- An owner of Codex runs the install once in each repository.
- A session of Codex that starts in a worktree cannot commit, also after an
  install, because Codex protects the git folder of the session's own folder.
  The owner starts Codex in the main worktree. The warning does not name this
  case.
- katai does not work in the sandbox `read-only` of Codex. The setting for the
  network has no effect there, so no command reaches the server (run on
  2026-12-31 with Codex 0.178.0). Neither an install nor a command says so,
  because the sandbox can be chosen for one session.
- A release of Codex that turns `multi_agent_v2` off by default needs a change in
  the adapter.
- A change of `config.toml` gives the whole file the line ends of Unix and a line
  feed at its end, takes a byte order mark away, and moves dotted keys of one
  table together where they stood apart. An entry that is added to a list over
  several lines can stand between the last entry and its comment.
- An object that stands on one line in `settings.json` gets a line for each key
  once katai adds one to it, and it keeps them after an uninstall.
- An empty list that the owner had, or a file that held only `{}`, goes with the
  settings of katai.
- An empty `settings.json.lock` and `config.toml.lock` stay beside the settings
  files, also after an uninstall
  ([0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)).
- Where the agent's variable names another folder than at the last install, the
  files of katai move, and the settings stay in the settings file of the old
  folder until an uninstall. No install says so.
- A settings file that is missing leaves the manifest at the next run. Where it
  was only out of reach, as on a disk that was not mounted, no uninstall takes its
  settings back.
- A run that is killed after it changed a settings file, and before it wrote the
  manifest, leaves settings that no uninstall takes back.
- An install of the new katai finds a setting of Codex in place that the
  first katai's installer wrote, and records nothing for it. The switch
  therefore runs `katai install` once more after the first katai is
  uninstalled ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)).
- An install records no model of a subagent's role. The model is a setting
  of the owner, and `katai settings set` records it
  ([0019](0019-a-setting-has-a-scope.md)).
- Codex and any other agent that reads `~/.agents/skills/` see the same
  skills, as before.
- The installer is Rust code with tests against scratch folders, and the
  one test that ran the old installer as a program is ported as a test that
  runs the binary.
- An owner without the handover plugin gets no handover. For now every session of
  Claude Code still reads the text on it, which says that a session without the
  tool goes on itself
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)). Until the seed is
  built, katai offers the plugin nowhere.
