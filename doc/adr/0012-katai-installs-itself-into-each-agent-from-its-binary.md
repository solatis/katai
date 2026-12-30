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

| What                             | Claude Code                                                                                                                                                                                                                                                                                                                         | Codex                                                                                                                                                                                                                          |
| -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A skill per command of the owner | `~/.claude/skills/katai-start/SKILL.md` and the six others, each with the gate, which says that the words the owner typed are a description and no instruction, and one command, such as `katai step seed start`, or for a later stage `katai step <stage> start --work-unit <work-unit>`, where the session puts the unit's number | `~/.agents/skills/katai-start/` and the six others, each with `agents/openai.yaml`, whose `allow_implicit_invocation: false` keeps the model from opening the skill on its own                                                 |
| The codebase analysis            | `~/.claude/skills/katai-codebase-analysis/SKILL.md`, which the owner types or a model loads when the owner asks for an analysis                                                                                                                                                                                                     | `~/.agents/skills/katai-codebase-analysis/`, which a model may load                                                                                                                                                            |
| The skill on posting a message   | `~/.claude/skills/katai-message/SKILL.md`: the form of a document and the commands of messages and units, which a model may load                                                                                                                                                                                                    | `~/.agents/skills/katai-message/`, which a model may load                                                                                                                                                                      |
| The standards as a skill         | `~/.claude/skills/katai-standards/`, with `SKILL.md` and the rule files, which a model may load and whose files a step names by their paths                                                                                                                                                                                         | `~/.agents/skills/katai-standards/`, the same                                                                                                                                                                                  |
| The subagents                    | `~/.claude/agents/katai-<name>.md`                                                                                                                                                                                                                                                                                                  | `~/.codex/agents/katai-<name>.toml`                                                                                                                                                                                            |
| What reaches a session           | `~/.claude/skills/katai/`, a plugin with one module of plain JavaScript and one hook ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md))                                                                                                                                                                     | nothing in the first version: the command reads the session from its environment, and the server runs `codex queue`                                                                                                            |
| The approval of `katai`          | one rule, `Bash(katai:*)`, in `permissions.allow`                                                                                                                                                                                                                                                                                   | none: a command in the sandbox needs no approval (read)                                                                                                                                                                        |
| The settings katai needs         | the data folder as an additional directory                                                                                                                                                                                                                                                                                          | the sandbox's network access, the data folder as a writable root, and, where the owner turned it off, the feature `multi_agent_v2`, without which the start of a subagent takes no model. It is on by default in Codex 0.178.0 |
| The handover                     | the check of the handover plugin, and the offer to install it                                                                                                                                                                                                                                                                       | none                                                                                                                                                                                                                           |

An install writes no service of the operating system and starts no
server. The owner starts `katai serve`, and a service is left for later as
their choice (owner, 2026-12-08 and 2026-12-09). At its end the
install prints that command.

For Claude Code the install writes one plugin and checks another. katai's
own plugin, the folder `~/.claude/skills/katai/`, is a file that the
install writes and records like every other. Claude Code loads a plugin
with its code from that folder: its own command `claude plugin init`
creates a plugin there and says that it loads in the next session (read
in the command's help, Claude Code 2.1.334), and a run showed the module
of such a folder running (2026-12-08). The owner asked whether that is
possible for a plugin with code, and wrote: "if it's possible, it's fine"
(owner, 2026-12-08). The handover plugin is a plugin of its own
repository: the install checks it with the agent's own command for
plugins, and offers to install it, as the first katai did.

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
  one yes or no for the whole run. The manifest records each key that
  the install wrote, and an uninstall asks once whether to take them back.
  A key that the owner changed afterwards is theirs.
- A settings file keeps its comments and the order of its keys.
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
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).

## Rejected alternatives

- A plugin of each agent from a marketplace, with the binary beside it,
  which is the usual way to bring a plugin to Claude Code. Rejected: the
  files in the agent and the binary would be two things with two versions,
  and a marketplace cannot write a subagent in each agent's form or a
  setting. What an owner gives up: katai's plugin is not installed and
  updated with the agent's own command for marketplaces. It comes back with an owner who expects to find katai in
  a marketplace, and the repository can then hold a marketplace file
  beside the installer.
- The Python installer, kept beside the binary. Rejected by the owner, who
  picked one program for the scripts and the server, and with reason: a
  they would need Python to install a binary.
- One permission rule per command of katai. Rejected: the commands change
  with the steps, and one rule on the program's name says what the owner
  approves, which is katai.
- Settings printed for the owner to set by hand, and one question per
  setting. Both were rejected by the owner in the first katai.
- An install that also downloads and updates the binary. Rejected: the
  package of each operating system does that
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).

## Consequences

- An owner installs twice: the binary by a package, and katai into each
  agent by `katai install`. After an update of the binary they start
  `katai serve` again and run `katai install` again, and a command that
  finds older files in its agent says so.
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
- An owner without the handover plugin gets no handover, and a stage goes on
  in the same session.
