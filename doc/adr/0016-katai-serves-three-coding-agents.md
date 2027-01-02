# 0016. katai serves three coding agents and asks four things of each

Date: 2026-12-01

## Context

katai was a Claude Code plugin, and only Claude Code ran it. Its skills
rested on features that Claude Code alone has: a command that runs when a
skill loads, the variable `${CLAUDE_SKILL_DIR}` for a skill's own path,
header keys such as `argument-hint`, and fork skills, which run in a
subagent of a named kind.

The owner asked for katai to run in Claude Code, Codex and pi, with pi on
OpenAI's models, and for katai to use no feature of one agent as its
foundation (owner, 2026-11-30). An agent that cannot do what katai needs
gets no implementation of katai (owner, 2026-11-30).

## Decision

katai serves Claude Code, Codex and pi. Its texts speak of four things that
an agent has, of one optional thing below, and of nothing else:

- A skill that the owner types. Claude Code reads a skill from
  `~/.claude/skills/<name>/SKILL.md` and types it `/name`. Codex and pi read
  a user skill from `~/.agents/skills/<name>/SKILL.md`. Codex opens it when
  the owner types `$name`. It does so also where the skill's
  `agents/openai.yaml` forbids the model to open the skill on its own. pi
  types it `/skill:name`.
- A shell command whose output the model reads. Each agent has a shell
  tool.
- A skill by its name: the text of one skill tells the model to open
  another.
- A subagent by its name, which starts with a fresh context and returns its
  last message. The session passes the subagent's model when it starts the
  subagent. Each agent takes a model there, and Codex takes one only behind
  a feature that the installer lists among its settings and applies on the
  person's yes
  ([0018](0018-each-subagent-runs-on-the-model-of-its-role.md)). Claude Code
  reads a subagent from `~/.claude/agents/*.md`. Codex
  reads a subagent from `~/.codex/agents/*.toml` and starts it with
  `fork_turns: none`, which gives it none of the conversation. pi has no
  subagent of its own, and the extension `@mjakl/pi-subagent` reads one
  from `~/.pi/agent/agents/*.md` and starts it in `spawn` mode without the
  parent's history. A subagent that needs every tool of the session gets no
  tools line, and in pi it then has the four built-in tools and no tool of
  the owner's review channel. The postmortem's reader is such a subagent,
  and the owner accepted this, because pi matters less than the other two
  agents.

One more thing is optional: a handover, which replaces the session's
conversation with a text that the session writes and starts a fresh session
from it ([0021](0021-a-stage-hands-its-session-over-to-a-fresh-one.md)). A
stage text names no tool for it. The step script prints the tool that the
installer recorded for each agent, as `role_models.py` prints the agents'
models, and the session hands over only where it has that tool. Without it
the stage goes on in the same session, as it would without a handover, so
the handover adds no text per agent.

A text that names only these four needs no wording per agent. A text that
tells the owner to type a skill names the skill, and each agent's form of
typing it is the owner's to know.

The Codex claims were run on 2026-12-01 with `npx -y @openai/codex`
0.172.0 and a scratch skill and subagent: Codex opened the skill by `$name`
and gave the model its absolute path, and a subagent started with
`fork_turns: none` did not see a word that the conversation before it
named. The pi claims, other than the model of a call, rest on the
documentation of pi 0.80.6 and on the README of `@mjakl/pi-subagent` 2.1.0,
and were not run. The model that a call passes rests on version 4.0.0 of
that extension, as record 0018 says.

## Rejected alternatives

- A fallback text for each capability that an agent lacks. The owner wants
  no implementation for an agent that cannot do what katai needs, and a
  fallback per capability multiplies the texts.
- A text rendered per agent from one template. Every text would become a
  template, and every agent a branch in it.

## Consequences

An agent without subagents cannot run the scouts of the seed and the readers
of the checks, and katai has no implementation for it.

A capability that one agent has alone is not used. All three agents take a
model when a session starts a subagent, Codex behind a feature, so katai
passes the model there. A script prints the line that lists each installed
agent's model for a role, so that no stage text names an agent
([0018](0018-each-subagent-runs-on-the-model-of-its-role.md)).

Codex cannot limit a subagent to reading. A subagent of katai that must not
write keeps to that in Codex only by its text.
