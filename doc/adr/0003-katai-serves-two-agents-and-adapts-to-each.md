# 0003. katai serves Claude Code and Codex, and adapts to what each can do

Date: 2026-12-08

## Context

The first katai served three coding agents and asked the same four things
of each: a skill that the owner types, a shell command whose output is read,
a skill by its name and a subagent by its name. A capability that one agent
had alone was not used, except the handover. The third agent, pi, has no
background command, no subagent of its own and no MCP, and the first design
of katai's own server bent around each of these.

The owner dropped pi for now: "This is just to keep the initial surface
minimal -- pi is a bit of a weird duckling, as it doesn't support many
things out of the box, and almost everything goes through plugins" (owner,
2026-12-08). They also asked for the opposite of the lowest common
denominator: "i think it's important that [katai] is designed to dynamically
be able to adapt to the coding agent, e.g. claude code has the `handover`
mod which is used, but codex does not, which is then, well, not used"
(owner, 2026-12-08), and "handover was just an example, not a requirement".

Two readings of an agent's source misled the first design: that Codex's
sandbox refuses a listener, and that nothing can wake a Codex session. A run
corrected each within minutes. The owner picked "Verify by a run first"
(owner, 2026-12-08).

## Decision

katai serves Claude Code and Codex (owner, 2026-12-08).

The program has one adapter per agent. An adapter is the code that knows
one agent: how a session of it is told apart, how a reply reaches it, what
the installer writes for it, and which capabilities a session of it has. The
rest of the program asks an adapter and names no agent.

A capability is a thing that a session can do and that a step may use. A
step's base text says what every session can follow. A template for a
capability adds to it, and it is printed only where the calling session has
the capability. A session without it gets the base text, so katai goes
without the capability there, and no text is chosen by an agent's name
([0027](0027-a-stage-text-is-a-template-without-conditions.md)).

| Capability         | What a step uses it for                                             | Claude Code                                                                                                              | Codex                                                         |
| ------------------ | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------- |
| wake               | the session ends its turn, and the owner's reply starts the next    | where the plugin's module runs in the session ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)) | yes: run with 0.174.0, and the outside tool asks for 0.149    |
| handover           | the stage replaces the conversation before it starts the next stage | where the handover plugin is installed                                                                                   | no: the stage goes on in the same session                     |
| background command | a watch runs beside the work and its end wakes the session          | yes                                                                                                                      | no: the session reads the running command again until it ends |
| subagent model     | the session passes a model when it starts a subagent                | yes                                                                                                                      | where the owner turned the feature on                         |

The program knows the first capability per session, from the module's
calls. It knows the other three per install: that a plugin is installed
or a feature is turned on does not say that this session has the tool. So
a template for such a capability says in a sentence what the session does
where it finds no such tool
([0027](0027-a-stage-text-is-a-template-without-conditions.md)).

The table says what an agent can do. Wake and handover rest on a plugin in
Claude Code, and nothing reports to katai yet whether a session has it. So for
now katai gives a session of Claude Code only the background command and the
subagent model. It gives a session of Codex none, because katai delivers no
reply to Codex yet and cannot see whether the owner turned on the model of a
subagent.

What both agents have, and every stage rests on: a skill that the owner
types, a shell command whose output the session reads, a skill by its name,
and a subagent by its name with a fresh context.

A claim about an agent that the design rests on is verified by a run with
the installed version (owner, 2026-12-08). A claim that was only read
carries the word "read" where a record states it. These were run on
2026-12-08, with Claude Code 2.1.334 and Codex 0.174.0, which `npx`
started:

- In Claude Code a shell command, a hook and a plugin's code see the same
  session id. After `/clear` all three see a new id, in the same process.
- In Claude Code a plugin's code in plain JavaScript that submits a prompt
  starts a turn in an idle session, and a fresh session acts on that
  prompt. A background hook that exits with code 2 also starts a turn, and
  a fresh session declined to act on its text.
- In Claude Code a plugin's folder in the owner's skills folder is loaded in
  a session that was started with no option, and its code runs.
- In Codex a command in the sandbox reached a server on the loopback
  address, in the one profile of the sandbox that was run, with its network
  access on.
- In Codex `codex queue --thread <id> --message <text>`, run by a program
  outside, starts a turn in an idle interactive session within 30 seconds.

A later run on 2026-12-15, with the installed Codex 0.173.0, found that a
shell command of Codex has its main session's id in `CODEX_SESSION_ID`,
also in a subagent.

Each run is one case. What was not run is named where a record rests on
it: a reply that arrives while a turn runs in Codex, a session that was
interrupted or closed, a reply into a session that was resumed or that
`codex exec` started, the whole loop of the plugin's module, a reply of
many kilobytes, and a handover
([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
The change that comes to rest on one of these runs it first.

The handover in Claude Code is the plugin
[solatis/claude-code-handover](https://github.com/solatis/claude-code-handover).
A stage hands its session over where its work is done and the next stage
reads its input from katai's state. What the next stage needs goes into
the state first, and never only into the handover.

## Rejected alternatives

- Keeping pi. Rejected by the owner for now. pi can come back through an
  adapter of its own.
- Using only what both agents have. Rejected by the owner: a capability of
  one agent is used where it is there.
- A text rendered per agent, and a second mechanism that stands in for each
  capability that an agent lacks. Both were rejected in the first katai and
  stay rejected. A session without a capability gets the step's base text,
  which may say in a sentence what the session does without it, as the
  first katai's text on watching CI already says for both cases.
- Trusting a reading of an agent's source. Rejected by the owner after it
  misled twice.

## Consequences

- A third agent needs an adapter, and no stage text changes for it.
- The table of capabilities is a part of the program that changes when an
  agent gains a capability, such as a handover in Codex. Codex's app server
  can start and revert a conversation from outside. Whether that replaces
  the conversation that the owner looks at was not run, and Codex's own
  help marks its command experimental.
- A stage in Codex goes on in the same session after each stage, with the
  earlier stages in its context.
- In Codex a subagent's text keeps it from writing, and so does a sandbox
  of the session that only reads. A subagent's file can turn single tools
  off there, such as the shell, and the subagent still has what its
  session may reach (read).
- The handover plugin offers its tool only in the main conversation of a
  terminal. It replaces the conversation and then submits the text for the
  new one, as two calls. Where the second is dropped, the owner finds an
  empty conversation with that text in its prompt and sends it themselves
  (read in the plugin's own description).
- Each release of an agent can change what a run showed. The runs above name
  their versions, and an adapter's tests cannot run an agent in CI.
