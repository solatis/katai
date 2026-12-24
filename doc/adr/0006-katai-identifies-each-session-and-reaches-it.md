# 0006. katai identifies each session by its agent's own id and follows its life

Date: 2026-12-08

## Context

Several sessions work side by side, in one repository or in several
([0001](0001-katai-is-one-program-with-a-web-view.md)). The owner asked for
this part by name: "We'll need a system to properly identify and reach the
different active agents, needs to be properly designed" (owner,
2026-12-08). How a reply reaches a session is in
[0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md).

What each agent offers was read and then run. A cell marked "(read)" was
only read. A cell that names its own run was run with the version and on the date
that it names, and every
other cell marked "(run)" was run with Claude Code 2.1.334 and Codex
0.174.0 on 2026-12-08
([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)):

| Question                    | Claude Code                                                                   | Codex                                                                                             |
| --------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| What a session is           | one conversation, with an id that is also the name of its session file (read) | one thread, with an id                                                                            |
| How a command learns the id | `CLAUDE_CODE_SESSION_ID` (run)                                                | `CODEX_SESSION_ID`, which a subagent keeps from its main session (run, Codex 0.173.0, 2026-12-15) |
| What a clear does           | a new id in the same process, which a plugin's code sees at once (run)        | a new `CODEX_SESSION_ID` after `/new` (run, Codex 0.173.0, 2026-12-15)                            |
| What keeps the id           | a compaction and a resume (read)                                              | `codex exec resume <id>` (run, Codex 0.173.0, 2026-12-15); a compaction (read)                    |

Codex itself then attacked the design, with its source and its
documentation at hand (2026-12-08). One of its cases shaped this record: a
shell that one agent started inside the other has the ids of both in its
environment.

## Decision

### What a session is to the program

A session is one conversation of one agent. Its identity is the pair of
the agent and the agent's own id of the conversation. The program gives it
no id of its own: the pair names it in every event and stands in the routes
of the adapter.

The program learns of a session from every command of katai that runs in
it: the command sends the pair, the folder it runs in, and the adapter's
data on how the session is reached. In Claude Code the plugin
([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md))
also reports a session from its start to its end. The command never asks the
model for an id
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).

- **A subagent's command carries the id of its main session.** A Claude
  Code subagent's shell has the main session's `CLAUDE_CODE_SESSION_ID`. A
  Codex subagent has a thread of its own in `CODEX_THREAD_ID` and keeps the
  main session's `CODEX_SESSION_ID`, which is the main session's thread.
  The environments of a subagent and its main session differ in nothing
  else (run, Claude Code 2.1.347 and Codex 0.173.0, 2026-12-15). So a
  subagent counts as its main session, and what it posts is posted by that
  session (owner, 2026-12-15).
- **Where the environment names a session of both agents**, one agent runs
  inside the other, and each wrote its own variable (run, Claude Code
  2.1.347 and Codex 0.173.0, 2026-12-15). The command cannot tell which
  session calls, so it exits 2 and says so (owner, 2026-12-15).
- **Where the environment names a session of one agent**, the command
  takes that session (owner, 2026-12-15).

A session has one of four states, which the view of a unit shows:

- `busy`: a turn runs, which the adapter's module in Claude Code
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md))
  said at its last call, or a
  command of the session arrived within the last minute.
- `idle`: no turn runs and a reply can reach the session. In Claude Code
  the module's last call is younger than a minute and named no turn. In
  Codex nothing says it, so a session of Codex is never `idle`.
- `unknown`: the program cannot tell. Every session is `unknown` a minute after
  the last thing that the program saw of it, and after a restart of the
  server.
- `ended`: the module said so. A session that calls again lives again.

The session id says where a reply goes. It does not group anything: the
unit does that
([0008](0008-a-document-is-markdown-with-marked-parts.md)).

### How the program learns of a session's changes

The module of the plugin in Claude Code
([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md))
runs `katai session changed` at a clear, with the id before and after, at a
compaction and at the session's end. A clear is a conversation that a new
and empty one replaces in the same process, and only that makes the
session's unit follow. A load of another conversation that already exists,
as a resume does, ends the one and starts the other, and no unit follows.
The interface of a module has an event for each of these (read in the
outside tool's plugin and in the interface's public declarations, and not
run). What the command does where no server takes it, and the id that each
report has, are in
[0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md).

- **The module numbers what it tells of a session's changes**, one after
  the other within its process, and the server applies the changes of one
  process in that order, whatever the names or the times of the files
  say. Between two processes the time of the report decides.
- A change is a fact: the id before, the id after and its time. It is
  one event of the root log
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  Applying it writes one event into the log of the unit that the
  earlier id held at that time and still holds, which binds the unit to
  the session that the change names. A session holds one unit at a
  time ([0022](0022-a-unit-is-held-by-one-session.md)), so
  that is one unit or none. Where that session was itself left later,
  the unit goes on by the next change of that session, and so on.
  Where the server ends before that event is written, it writes it at
  its next start.
- One session can be left more than once: a conversation that was cleared
  can be loaded again and cleared again. The sessions that follow one
  another are therefore a tree, and the rule names no end of a chain. It
  reads who held a unit at the time of the change, so the order in which
  changes are applied does not matter, and a change that is applied twice
  changes nothing the second time.

### A session that was cleared, closed or replaced

What happens to a reply in each of these cases, where a session is closed,
and where the module could not tell a change, is in
[0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md).

- **Cleared.** In Claude Code the module tells the program that the new id
  follows the old one, and the unit of the old one goes to the new one. In
  Codex the program does not learn of the clear (read). The session that
  follows holds the unit from its next post into it with `--unit`, or
  from its next `start` of a stage of the unit.
- **The handover between two stages.** In Claude Code the handover
  replaces the conversation in its process, which is a clear, so the
  unit that the earlier conversation held follows, also one of other work.

## Rejected alternatives

- An id of katai's own per session. Rejected: the session would have to
  keep it, and the agent's id is already in every command's environment.
- Two ways could pick one session where a command has both agents'
  variables. The command could walk up its parent processes and take the
  agent whose process it meets first, or each session could set a marker
  for its own commands. Rejected by the owner: "No process walk, no
  marker, no `sysinfo`" (owner, 2026-12-15). `sysinfo` is the Rust crate
  that the walk would have used to read the parent processes.

## Consequences

- A command trusts the variable of one agent. A terminal opened in a tmux
  server that an agent's shell command started inherits that session's
  variable, and a command typed there reads as that session. The owner
  leaves this case unhandled: "we trust the session variables. in general,
  unless it's about security, we assume well behaving users / agents that
  don't do anything weird" (owner, 2026-12-15).
- A session of one agent that runs inside the other cannot run the
  commands of katai that need to know which session calls them, because
  such a command is refused where both agents' variables are set.
- Codex calls a conversation a thread. In this record "the thread of
  Codex" is that.
- Nothing proves an id. Whatever reaches the server can call as any
  session ([0015](0015-whoever-reaches-the-server-is-trusted.md)).
