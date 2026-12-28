# 0022. A unit is held by one session, and a post or the start of a stage takes it

Date: 2026-12-08

## Context

Several sessions work side by side, and each asks the owner something. The
owner's reply answers one message in one unit, so the program has to know which
session gets it.

The owner decided the rule in steps. A unit goes to one session at a time:
"a thread can be handed over from one agent to another, but it is 'bound'
to a single agent (i.e. responses only go to a single agent)" (owner,
2026-12-08). Posting gives a session the unit: "When any coding agent posts
in a thread / replies to a message / whatever, it assumes ownership of that
thread and be the next target for a response" (owner, 2026-12-08). Asked
whether the start of a stage does the same, they picked "Open takes the
thread": "A thread and steps are somewhat the same. If, at any point, we
capture full trace logs and progress logs of steps, those would be
collected under the same thread" (owner, 2026-12-08). A day later they bound
the session as well: "each thread can be assigned to only a single agent,
and a single agent can hold only a single thread" (owner, 2026-12-09, who
picked it as the "Simplest design").

The owner spoke of threads and of `open` then. They later renamed the thread
to unit
([0005](0005-the-state-is-one-event-log-per-unit.md)) and `open` to `start`
([0028](0028-the-names-of-the-first-katai-and-what-replaced-them.md)).
A session is the pair of an agent and the agent's own id
([0006](0006-katai-identifies-each-session-and-reaches-it.md)).

## Decision

### Who holds a unit

- **A unit is held by one session at a time** (owner, 2026-12-08). The
  owner's replies in the unit go to that session and to no other. The holder
  can change, also to a session of the other agent.
- **A session holds one unit at a time** (owner, 2026-12-09). A session that
  takes a unit lets go of the one that it held, so a session that goes on to
  other work does not get the replies of the work that it left.
- **A unit that was let go has no holder.** Its replies wait, nothing is
  pushed, and the web says that no session holds it, until a session takes
  it or the owner assigns it.

### What moves a unit

- **A post takes the unit** (owner, 2026-12-08, who picked "To whoever
  posted" and called it the simplest). So a session that posts a question
  gets the reply, with no word of the owner's in between. Where session A
  posts a question and session B posts into the same unit before the owner
  answers, the owner's reply to A's question goes to B, and the pushed text
  names the message that it answers. The owner read that case and marked it
  "Looks good" (2026-12-08).
- **The `start` of a stage takes the unit** (owner, 2026-12-08), where it
  begins a run or picks one up. A `start` that is refused, or that is an
  error of the call, such as a later stage's `start` without `--work-unit`,
  takes nothing, and the session keeps the unit that it holds. A `start` by the
  session that already holds the unit moves nothing. A `start` that takes a unit
  which another session held last names that session in its text, with what the
  log holds on it (owner, 2026-12-28). It does so also where that session had
  let go of the unit, because agents of that session may still be at work
  there.
- **The owner can assign a unit to another session, on the web**, also to
  one of the other agent: "It is driven by the UI / user, the user can assign
  different agents to a thread" (owner, 2026-12-08).
- **A clear moves the unit to the session that follows**, because that is the
  same conversation going on. In Codex the program does not learn of a
  clear, so there the session that follows takes the unit by its next post
  or `start`
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **Nothing else moves a unit.** A command that views moves none, and
  neither does any other step of a stage. No command exists only to take a
  unit or to hand one on. A command that reports on a work item outside a step
  moves nothing either. The server refuses it for a session that does not hold
  the unit, so an agent that an earlier session left behind stops at its next
  such command.
- **The holder changes at once**, also while a reply of the unit is on its
  way. Record
  [0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)
  says which session then gets that reply.

### The limit of a repository

- **No session holds a unit of another repository.** The owner expects that
  "an agent in the katai repo can never take over a thread of an agent in the
  rest api repo" (owner, 2026-12-09). A session posts into, starts a stage in
  and holds only the units of the repository that its command runs in. The
  number that such a command names is that of a unit of this repository
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)), so
  no post and no step reaches a unit of another one, and the owner's control
  offers no session of another repository.
- A worktree of a repository is that repository. A unit of a folder that is
  no repository belongs to that folder in the same way.
- **Reading stays open.** A session lists and views the units of every
  repository, which an analysis across several of them needs. Record
  [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md) says
  how a command names such a unit.

### What the log and the web say

- **Each change of the holder is an event of the unit**, with its time. One
  kind says that a session took the unit, and another that the session let go
  of it for another unit. So the unit's own log says who held it at every
  moment, and the unit's view on the web names each of these sessions.
- **The event names the session that took the unit or let go of it**, beside
  the session that caused the event. The two can differ: where the owner
  assigns the unit on the web, no session caused the event.
- **Where a session takes another unit**, the unit that it held first gets
  the event that it was let go, and then the other unit gets the event that
  binds it. Where the server ends between the two, the session holds no
  unit, and the command, which got no answer, is run again.
- **Where the run of the unit that is left ends and the unit is archived**
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)),
  the event that it was let go comes after those two. Until then the session
  holds the unit, so a `start` that is run again after a crash finds the unit
  and writes what is missing.
- **A clear is one event of the root log and then one event of the unit**,
  which binds the unit to the session that follows. Where the server ends in
  between, it writes the second event at its next start, if the earlier
  session held the unit at the time of the clear and still holds it.

## Rejected alternatives

- **A report on a work item by any session**, also by one that does not hold
  the unit. Two sessions would then report on one work item.
- **A notice at `start` in the build and the merge alone**, the two stages that
  change branches. It needs a rule per stage, and an agent that a session of the
  plan left behind would go unmentioned. The owner picked the notice for every
  stage (owner, 2026-12-28).
- **No notice at `start`.** Only the refusal of the next report would then
  protect the unit, and a commit that an agent of the earlier session makes
  before it would come as a surprise. What the notice costs: a clear and a
  handover give a new session in Claude Code, so it stands at nearly every
  `start` of a stage, and a session may learn to pass over it (owner,
  2026-12-28).
- **A notice at `start` only where a session holds the unit at that moment.** It
  would be missing where the earlier session went on to another unit, and agents
  of that session can still be at work in the one that it left.
- **A command with which a session takes a unit over**, `katai unit take`.
  Rejected by the owner: "an agent can never take over a thread themselves".
- **A unit that stays with the session that made it until the owner assigns
  it**, also when another session posts into it. This rule held for a day. Rejected by the owner, who picked "To whoever posted": the session
  that asked would not get its answer.
- **A unit that only a post moves**, so that a session which started a stage
  held the unit from its first post there. This rule held for some hours,
  with the reason that such a session has said nothing to the owner
  yet. Rejected by the owner, who found it odd that a session starts a stage
  and does not own the unit: "to me it seems like they should be identical"
  (owner, 2026-12-08).
- **A unit that every step of a stage moves** to the session that calls it.
  Rejected by the owner with their pick of "Open takes the thread": two
  sessions that cross on one run would pass the unit back and forth with
  each step.
- **A `start` that hands the waiting replies to the calling session and
  leaves the unit with another**, which an earlier form had. Rejected after a
  review of the design: the holder would miss a reply and get the next one,
  and the session that got the first would get none after it.
- **A reply that goes to every session that posted into its unit**, or to
  several sessions at once. Rejected by the owner: a unit is bound to a
  single session.
- **An assignment that waits while a reply of the unit is on its way to a
  session.** Rejected after Codex's attack on the design: a waiting
  assignment is a state of its own that has to survive a restart, and a reply
  that an agent already holds can be called back in neither agent.
- **The event that a unit was let go, before the end of its run and its
  archiving.** Rejected by the session that wrote the record: after a crash
  between them no session would hold the unit, and nothing would end its run.
- **A clear as one event**, with the units that follow it worked out from the
  order of the numbers, which record 0005 held for an hour. Rejected after an
  attack: the log of a unit would not say who held it after a clear.

## Consequences

- A session that posts into a unit which another session holds, or starts a
  stage of it, takes the unit from it, also while that session still works on
  the unit. The earlier holder gets no further reply there, also none to a
  question of its own. It posts again, or the owner assigns the unit back.
- A session that asks a side question in a second unit holds that one. It
  gets a reply in the first again after the `start` of a stage of the first.
  The last line of a pushed text asks for that `start` where the unit has a
  run in flight.
- Typing `katai-start` in a session that waits on another unit leaves that
  unit's replies waiting until a session takes it up. Record
  [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)
  says which runs end when their session starts another.
- A session that passes `--stage` and `--work-unit` by its own choice posts
  into that unit, and holds it from then on.
- Two sessions that call steps of one run can cross, and the unit goes back
  and forth between them with each post and each `start`. The view of the
  unit names the session that holds it and the session that called the last
  step.
- The event of a new holder does not say what made the change. Only a `start`
  takes a unit so far, so a field for it would have one value. The work item
  that brings another cause, such as a post, the owner's assignment or a
  clear, adds the field.
