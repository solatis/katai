# 0016. katai serves three coding agents and asks four things of one

Date: 2026-12-01

## Context

katai was a Claude Code plugin, and only Claude Code ran it. Its skills
rested on features that Claude Code alone has: a command that runs when a
skill loads, the variable `${CLAUDE_SKILL_DIR}` for a skill's own path,
header keys such as `argument-hint`, and fork skills that start a subagent
of a named kind on a model picked per call.

The owner asked for katai to run in Claude Code, Codex and pi, with pi on
OpenAI's models, and for katai to use no feature of one agent as its
foundation (owner, 2026-11-30). An agent that cannot do what katai needs
gets no implementation of katai (owner, 2026-11-30).

## Decision

katai serves Claude Code, Codex and pi. Its texts speak of four things that
an agent has, and of nothing else:

- A skill that the owner types. Claude Code reads a skill from
  `~/.claude/skills/<name>/SKILL.md` and types it `/name`. Codex and pi read
  a user skill from `~/.agents/skills/<name>/SKILL.md`. Codex opens it by
  `$name`, also where its `agents/openai.yaml` forbids the model to open it
  by itself, and pi types it `/skill:name`.
- A shell command whose output the model reads. Each agent has a shell
  tool.
- A skill by its name, which one skill tells the model to open.
- A subagent by its name, which starts with a fresh context and returns its
  last message. Claude Code reads one from `~/.claude/agents/*.md`. Codex
  reads one from `~/.codex/agents/*.toml` and starts it with
  `fork_turns: none`, which gives it none of the conversation. pi has no
  subagent of its own, and the extension `@mjakl/pi-subagent` reads one
  from `~/.pi/agent/agents/*.md` and starts it in `spawn` mode without the
  parent's history.

A text that names only these four needs no wording per agent. The Codex
claims were run on 2026-12-01 with `npx -y @openai/codex` 0.172.0 and a
scratch skill and subagent: Codex opened the skill by `$name` and gave the
model its absolute path, and a subagent started with `fork_turns: none`
did not see a word that the conversation before it named.

## Rejected alternatives

- A fallback text for each capability that an agent lacks. The owner wants
  no implementation for an agent that cannot do what katai needs, and a
  fallback per capability multiplies the texts.
- A text rendered per agent from one template. Every text would become a
  template, and every agent a branch in it.

## Consequences

An agent without subagents cannot run the codebase analysis, and katai has
no implementation for it.

A capability that one agent has alone, such as a model picked per call, is
not used. The survey of `kt-codebase-analysis` sends its subagent
`kt-explorer` on the session's model, which ends the model per kind of
question for that survey in
[0012](0012-scouts-find-places-for-the-seed.md).

Codex cannot limit a subagent to reading. A subagent of katai that must not
write keeps to that in Codex only by its text.
