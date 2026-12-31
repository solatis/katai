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

An agent is a case of the enum `CodingAgent`. What the program knows of the
agents stands in the methods of `crates/katai/src/adapter.rs`, and each
method has an arm per agent. The arms of one agent are its adapter, the code
that knows that agent: how a session of it is told apart, how a reply reaches
it, what the installer writes for it, which capabilities a session of it has,
and how a session of it waits for its subagents. The delivery of a reply is
not built yet, so no method answers it. The rest of the program asks these
methods and names no agent outside that file.

A capability is a thing that a session can do and that a step may use. A
step's base text says what every session can follow. A template for a
capability adds to it, and it is printed only where the calling session has
the capability. A session without it gets the base text, so katai goes
without the capability there, and no text is chosen by an agent's name
([0027](0027-a-stage-text-is-a-template-without-conditions.md)).

| Capability         | What a step uses it for                                             | Claude Code                                                                                                              | Codex                                                          |
| ------------------ | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------- |
| wake on reply      | the session ends its turn, and the owner's reply starts the next    | where the plugin's module runs in the session ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)) | yes: run with 0.174.0, and the outside tool asks for 0.149     |
| handover           | the stage replaces the conversation before it starts the next stage | where the handover plugin is installed                                                                                   | no: the stage goes on in the same session                      |
| background command | a watch runs beside the work and its end wakes the session          | yes                                                                                                                      | no: the session reads the running command again until it ends  |
| subagent model     | the session passes a model and an effort when it starts a subagent  | yes                                                                                                                      | yes, unless the owner turned the feature off: run with 0.178.0 |

Once the module is built, the program will know the first capability per
session, from the module's calls. The other three it can know only per agent
and per install: that a plugin is installed or a feature is turned on does not
say that this session has the tool. So
a template for such a capability says in a sentence what the session does
where it finds no such tool
([0027](0027-a-stage-text-is-a-template-without-conditions.md)).

The table says what an agent can do. Wake on reply and handover each rest on a
plugin in Claude Code, and nothing reports to katai yet whether a session has
it. So for now katai gives no session the wake on reply. It gives every session
of Claude Code the handover, whether the plugin is there or not (owner,
2026-12-31: "Always offer it in Claude Code"). The owner added: "This is
temporary". It ends once katai finds out for each session whether it has the
handover, and then only such a session gets it. Until then, a session without
the tool reads in the text that it goes on itself. A session of Claude Code also
has the background command and the subagent model. A session of Codex has the
subagent model alone, because katai delivers no reply to Codex yet. The model rests on the feature
`multi_agent_v2`, which is on by default. katai cannot see whether the owner
turned it off, and the text says what the session does then.

How a session waits for the subagents that it started is no capability,
because every session has a way, and the two ways exclude each other. The
adapter names the way:

- The end of a subagent wakes a session of Claude Code, so such a session may
  end its turn.
- The end of a subagent does not wake a session of Codex with its default
  settings. The session calls the tool `wait_agent` until every subagent has
  ended (owner, 2026-12-29).

Each way has a text of its own, because "end your turn" and "do not end your
turn" cannot stand in one base text. Neither text names an agent. The name of
the tool reaches the text as a value.

One component of the program writes every instruction on how a session starts
a subagent and waits for it. The owner asked for it: "make sure these types of
instructions are not done ad-hoc everywhere, but the architecture is properly
generalized. I.e. we have a component that "handles" subagent coordination"
(owner, 2026-12-29). A step or a command says which subagent, for which role
and with which prompt, and it words neither the start nor the wait. The
component says:

- The subagent gets a fresh context without the conversation, and the session
  adds nothing to the prompt. A reader that knows what the session thinks
  tends to confirm it. In its permission mode `auto`, Claude Code itself still
  gives the subagent what the owner typed to the session. It does not give it
  what the session wrote.
- Where the session can pass a model, the text names the model and the effort
  that the owner chose for the role. It names the session's own where the owner
  chose none, because an agent can start a subagent on another model where the
  session names none, and at another effort (read). The session leaves out what its tool has no setting for
  or does not take.
- The wait stands once, below the starts, because a step can start several
  subagents.
- A session that waits with a tool reads that the answer of a subagent is its
  end, whatever the answer says. Without that sentence, a session called
  `wait_agent` again after an answer that lacked what it had asked for. When no
  subagent runs, that call blocks until its time limit, and the sessions that
  were run set the limit to the longest one, an hour.

katai says nothing of how many subagents run at once: "Keep only the waking"
(owner, 2026-12-29). Codex tells its model the number, and both agents refuse a
start above it with an error.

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

These were run on 2026-12-27, with Claude Code 2.1.358 and Codex 0.178.0:

- In Claude Code the end of a subagent started a turn in an idle session within
  a second, in an interactive session and in one of `claude -p`.
- In Codex the end of a subagent started no turn in an idle interactive session
  with default settings, in 3 of 3 runs. With the feature
  `wake_on_agent_messages` it did, in 3 of 3 runs. That feature is off by
  default, and Codex calls it "under development".
- In Codex `wait_agent` returned within a second of the end of a subagent. It
  waits 30 seconds by default and 3600 at most, and it also returns when the
  user types (read).
- In Claude Code a model and an effort that the session passed both reached the
  subagent. Where the session passed no model and the variable
  `CLAUDE_CODE_SUBAGENT_MODEL` was set to `opus`, a subagent of a session on
  haiku ran on opus.
- `claude -p` stops what still runs 10 minutes after its last turn (read).
- Both agents refused a start above their number of subagents with an error.
  The instructions that Codex gives its model named the number.

On 2026-12-29 a session of `codex exec` on `gpt-6-luna`, with the same version
and no settings of the owner, started a subagent on `gpt-6-sol` at the effort
`medium`, as its prompt asked. It called `wait_agent` and gave the answer back
before its turn ended.

The texts that the component prints were run on 2026-12-29 in interactive
sessions of the same two versions. The subagent slept for 40 seconds and
answered with a number and with a word that only its session had been told, or
with UNKNOWN:

- A session of Claude Code on sonnet, in the permission mode `default`, started
  one subagent on haiku, which the text named, and one on its own model. It
  ended its turn, each end woke it, and both answers held the number and
  UNKNOWN.
- In the permission mode `auto`, a subagent knew the word that the owner had
  typed. Its first message held what the owner had typed to the session, under
  the heading "What the user said to the coordinator session that started this
  agent". It did not know a word that the session had made up. A search of the
  transcripts of earlier sessions on the same machine found this heading in
  sessions whose transcript names the mode `auto`, or names no mode, and in none
  that names `default` or `bypassPermissions`. So it is likely that only the
  mode `auto` adds it, and that is not proven.
- Claude Code passed the effort in one of the two starts whose text named one.
  In the other, the session said that its tool has no setting for it.
- A session of Codex on `gpt-6-luna` started a subagent on `gpt-6-sol` at the
  effort `medium`, which the text named, waited with `wait_agent` and gave back
  the number and UNKNOWN. Another subagent ran on the session's own model and
  effort.
- With a text that does not say when a subagent has ended, 2 of 4 sessions of
  Codex called `wait_agent` again after an answer without the number, and did not
  go on. With the text of the component, 0 of 3 did. In 3 of 3 sessions with
  two subagents, of which one answered at once, the session waited for the other
  one too.

The step `clarify` of the seed was run on 2026-12-29 with the same two versions, on
sonnet in Claude Code and on `gpt-6-luna` in Codex. Each session worked in a
repository of a small tool, on a unit whose seed was at `breakdown`. The first
prompt held the shared introduction to a run, because no built step prints it yet.
The unit adds two commands. The code showed where the first one has to read its
data, the code and the `README.md` together supported one format for the file that it
writes, and nothing said which data the second one deletes:

- In both agents the session chose the file format itself, although a format is
  expensive to undo, and reported it with its reason. It asked about the deletion.
  This was 1 of 1 session in Claude Code and 3 of 3 in Codex. One session of each
  agent was given an answer, and went on with it.
- A second call of the step printed the same text. After a restart of the server
  the unit was still at `clarify`. A new session of each agent found the unit with
  `katai work-unit list` and called the step again.
- The call of `brief` was refused with the line that the step is not built, and
  each session told the owner so.
- Without the choice on the deletion, no session asked anything, and each went on
  without a reply, in 6 of 6 sessions of Claude Code and 3 of 3 of Codex.
- In Claude Code a report that a command followed did not reach the owner whole. In
  an interactive session the owner saw a summary of it without the reasons. In one
  of `claude -p` it was in no message at all. In both, the last message of the turn
  only pointed to it. With the rule that the last message gives the report again,
  the whole report was in the last message in 4 of 4 sessions
  ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)).
- In 1 of 3 sessions of Codex the question had no choices and no recommendation,
  against the rules on asking that the step printed.

These runs show nothing about the answers that only the owner gives, about a small
deviation from a plan, or about an answer that a later session reports, because
`clarify` has no approved plan and writes no file.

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
  first katai's text on watching CI already says for both cases. The wait for
  a subagent is the one exception: the adapter's way to wait picks one of two
  texts.
- A check at each step whether the handover plugin is installed, and a value on it
  that the install records. Both were rejected by the owner for now (2026-12-31),
  who gives up that a session without the plugin reads no text on the handover.
- The number of subagents that can run at once, per agent, in a text.
  Rejected by the owner (owner, 2026-12-29). The number is a default that the
  owner of a session can change, and katai cannot read it.
- The start and the wait worded by each step. Rejected by the owner (owner,
  2026-12-29): the same instruction would stand in several steps, each time in
  other words.
- A text that says "wait with your tool for that" and names no tool. Rejected
  by the owner, who asked to name `wait_agent` (owner, 2026-12-29): the session
  would have to find the tool.
- A trait with an implementation per agent, each in a file of its own, and a
  list of the implementations. Rejected by the owner (owner, 2026-12-30). The
  agents are a closed set, which an enum states. With the trait, an agent was
  a name in a text, and the program found its implementation again by a search
  for that name. The enum gives up that the code of one agent stands in one
  file.
- Trusting a reading of an agent's source. Rejected by the owner after it
  misled twice.

## Consequences

- A third agent needs a third case of `CodingAgent` and its arm in each
  method, and no stage text changes for it.
- The table of capabilities is a part of the program that changes when an
  agent gains a capability, such as a handover in Codex. Codex's app server
  can start and revert a conversation from outside. Whether that replaces
  the conversation that the owner looks at was not run, and Codex's own
  help marks its command experimental.
- A release of Codex that wakes a session at the end of a subagent, or that
  renames `wait_agent`, changes the adapter of Codex alone.
- A step that needs another kind of start, such as a prompt that the session
  adds to, needs a new case of the component.
- A stage in Codex goes on in the same session after each stage, with the
  earlier stages in its context.
- In Codex the text of a subagent that reads keeps it from writing, and so does
  a sandbox of the session that only reads. The developer is the subagent that
  writes ([0041](0041-each-work-item-has-a-worktree-of-its-own.md)). A
  subagent's file can turn single tools
  off there, such as the shell, and the subagent still has what its
  session may reach (read).
- The handover plugin offers its tool only in the main conversation of a
  terminal. It replaces the conversation and then submits the text for the
  new one, as two calls. Where the second is dropped, the owner finds an
  empty conversation with that text in its prompt and sends it themselves
  (read in the plugin's own description).
- Each release of an agent can change what a run showed. The runs above name
  their versions, and an adapter's tests cannot run an agent in CI.
