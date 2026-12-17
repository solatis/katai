# 0018. Each subagent runs on the model of its role, which the session passes when it starts the subagent

Date: 2026-12-02

## Context

The installer wrote a model into the file of a subagent, keyed by the
subagent's name, and only the Claude Code profile named one: `haiku` for the
locator and `sonnet` for the tracer. `--model <subagent>=<model>` set
another for one install, and the next install forgot it. pi reaches the
models of any provider, so no default fits every user of pi. Codex and pi had
no model at all, and each subagent ran on the session's model.

All three agents can pass a model when a session starts a subagent. Claude
Code's tool takes its aliases `sonnet`, `opus`, `haiku` and `fable`. The pi
extension `@mjakl/pi-subagent` 4.0.0 takes `provider/model-id`, and the model
of a call wins over the file. Codex takes a model on its tool for starting a
subagent only behind the feature `multi_agent_v2` with
`expose_spawn_agent_model_overrides`, and a model in the agent's file wins
over the call there.

## Decision

Each subagent has one of three roles, named by purpose (owner, 2026-12-02,
"I actually would call them by purpose"):

- explore finds and reads cheaply: `kt-locator` and `kt-explorer`.
- trace follows code across files: `kt-tracer` and `kt-sweeper`.
- judge judges critically: `kt-attacker`, `kt-auditor`, `kt-cold-reader` and
  `kt-remark-reader`, the reader of the postmortem.

The owner confirmed these members on 2026-12-02, when the seed asked the owner
to confirm how it understood the roles, and approved the sweeper in trace on
the same day.

The session passes the model of the role when it starts the subagent, in
every agent, and no installed subagent file carries a model (owner,
2026-12-02, "Per call everywhere": "why can't we use this everywhere, instead
of hard-coding it in the agent type? this was actually my intent earlier").
A model changes without a reinstall.

Each place that starts a subagent names its role and prints the model line of
that role: `reader_task.py`, `attack_task.py` of the plan stage,
`postmortem_task.py` of the postmortem stage, the survey of `kt-codebase-analysis`
and the step `scouts` of `kt-start`. The line lists the model of every
installed agent, as in
`model: trace -- claude sonnet; codex gpt-6.2-sol; pi unset, the session's model until the seed asks`,
and an agent whose role runs on the session's model reads
`claude the session's model`. The session takes the entry of the agent it
runs in (owner, 2026-12-02, "Print every agent's": "the
model is smart enough to know what to do -- it adapts to the situation at
hand"). Where its agent's entry names the session's model or says unset, the
session passes no model.

`skills/kt-standards/scripts/role_models.py` is the only file that defines the
roles and the rule of which model a role takes, and every place that starts a
subagent reads its model line through it. The three task scripts print their
lines through one function, `dispatch_lines` of `reader_task.py`.
`read_repo_state` of `kt-start` puts the model lines of explore and trace into
the repository state, so that `scouts_values` stays a function of the
repository state and the run state. The user's own models live in one file
per user, `~/.local/state/katai/models.json`, which maps an agent and a role
to a model id or to `session` (owner, 2026-12-02, "Per user").
`role_models.py set` is the only writer of that file, and it refuses an agent
that no install records and a role outside the three. A user's model wins over
a default.

The defaults stay in the installer's profiles, and each install records its
agent's defaults in the manifest, where `role_models.py` reads them, so that
no script of a skill names an agent. Claude Code has `haiku` for explore and
`sonnet` for trace, Codex has `gpt-6-luna` and `gpt-6.2-sol`, and pi has none
(owner, 2026-12-02, "for claude code and codex we could definitely predefine
these things", "this doesn't work for pi"). judge runs on the session's model
in every agent (owner, 2026-12-02, "Session's model"). The Codex ids follow
Codex's documentation of its models, which describes `gpt-6-luna` for fast,
narrowly scoped agents and `gpt-6.2-sol` for everyday agents that plan and
use tools.

The installed agents are the agents that the manifest's files list. An agent
that an earlier katai installed has no default for any role until a
reinstall records them, so the next seed asks the owner for each of its
three roles.

Where an installed agent has a role without a model, the next seed in any
repository asks the owner for it before every step other than a stop, and
records the answer through `role_models.py set`. The answer `session` is
recorded, so the seed does not ask again.

The installer lists, among Codex's settings, `enabled = true` and
`expose_spawn_agent_model_overrides = true` in `[features.multi_agent_v2]`,
and applies them after the install's question
([0017](0017-katai-is-installed-by-its-own-installer.md)). Codex's
documentation does not name that setting, and its source does
(`codex-rs/features/src/feature_configs.rs` and `lib.rs`). The owner first
chose to print it (owner, 2026-12-02, "Print the setting"), and then to have
the installer apply it after one question (owner, 2026-12-05).

The installer's option `--model` ends (owner, 2026-12-02, "Looks good" on
ending it).

## Rejected alternatives

- The model in each installed subagent file. A change of model needs a
  reinstall.
- The model per call in Claude Code and pi, and in the file for Codex. Two
  mechanisms do one job.
- A model per repository in the local note. Every project seed would ask the
  same question, and a user of several repositories would keep several
  copies.
- A model per user with an override per repository. A session would read
  two places for one model.
- A reader of the user file in each stage. Five copies of one rule.
- A fourth line in each of the three task scripts' own copies of the
  dispatch lines. The rule of those lines would have three homes.
- `scouts_values` reading the files of models. A values function of
  `kt-start` would do input.
- `gpt-6.2-astra` for Codex's trace. Codex's documentation reserves it for
  demanding work at a higher cost.
- One mapping from role to model for every agent. A user of two agents would
  have to use one id style for both.
- Detecting the agent by an environment variable. katai does not control
  those variables.
- A `role:` key in each subagent's source. The installer would carry a key it
  no longer uses, and the scripts that start a subagent cannot read the
  source, which the install moves out of the skill.
- The defaults in `role_models.py`. A skill would name agents.
- Roles named by size. A role says what the subagent does, and its model can
  change.
- judge on a named model such as `opus`. The owner chose the session's
  model.
- The sweeper in judge. The owner placed it in trace.

## Consequences

Claude Code takes only its four aliases when a session starts a subagent, so
a user cannot give a full model id for a role in Claude Code.

A Codex user sets one feature once, and the setting rests on Codex's source.
A wrong key fails when Codex loads its config.

A default goes stale when a vendor renames a model. The user's file replaces
it without a new katai.

The model line grows by one entry with each installed agent.

The three roles are fixed, and a new kind of subagent takes one of them.

A user with several machines answers the seed's question once per machine,
because the user file lies in each machine's home.

In Claude Code the sweeper leaves the session's model for `sonnet`, the
default of trace.

A script that passed `--model` to the installer fails with a usage error.

The role of `kt-attacker` is named in two places: `attack_task.py` of the
plan stage and `reader_task.py`, which starts the attack on a built change.

A script of a stage reaches `role_models.py` and `reader_task.py` of
kt-standards by an import from `../kt-standards/scripts`, and reaches
`check_steps.py` as a process. A check returns a report, and a report
crosses a process as text. An import returns a model line, or the result of a
shared function, as data, and its errors as types.

That the session passes the model to its agent shows only in a session, and
no test reaches it.
