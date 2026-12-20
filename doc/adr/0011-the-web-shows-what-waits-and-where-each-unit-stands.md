# 0011. The web shows what waits for the owner and where each unit stands, and the trail is the thread's events first

Date: 2026-12-08

## Context

The owner asked for "some kind of integrated whole (e.g. when a workflow
starts, a background server starts and we can somehow follow the process a
bit on the web as well, not verbatim, but you get what I mean)" (owner,
2026-12-08). Asked what the web shows beyond the page of one review, he
picked "Also a live trail" and added: "the live trail is not a strict
requirement for the first version, but this should be taken into
consideration for design". His direction for its source is a parser of the
session files of Claude Code and Codex: "if no existing crate is available
for this, we could create a new crate for this, open for the wider
ecosystem" (owner, 2026-12-08).

The research found three possible sources of a trail:

- **What the program does itself.** It prints every step, takes every
  message, receives every reply and pushes it
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
- **The hooks of the agents.** Both agents run a command of the user's at
  the start and the end of a session, at a prompt, before and after a
  tool call and at the end of a turn, with the session's id. Both document
  this. Codex runs no hook for a tool that runs at the vendor, such as a
  search, gives a subagent's hook the id of its session, and asks for the
  user's trust again when a hook changes (read).
- **The session files.** Both agents append one JSON object per line to a
  file per session while a turn runs. Neither publishes a schema. Claude
  Code's documentation says that the format "changes between versions, so
  scripts that parse these files directly can break on any release", and
  Codex's says that it "isn't a stable interface". Rust crates that read
  them exist, each a few months old, and none names the versions of the
  agents it was tested against.

His first reply to a review took 8 minutes at the median and 166 minutes at
the 90th percentile, so a page has to say what waits without him looking
for it.

## Decision

The web has these in its first version:

- **What waits for you.** One list names every open message, by
  repository and then by thread, the oldest first, each with its title and
  how long it waits. A thread stands with its number and its title, and the
  thread of a unit with its stage as well
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). Below them
  the list names each reply that no agent took yet, as not delivered. Apart from what waits it names the messages that ask
  for nothing, which are reports. Below those stand the units in flight.
- **A thread that the owner gave up is archived.** The view of a thread
  has a button that archives it and one that takes it back, each as one
  event (owner, 2026-12-09: "Yes, archive and restore"). The program
  archives the thread of a run that ended without work: a seed that wrote
  no brief, and `setup` typed alone (owner, 2026-12-20). An archived
  thread leaves the list of what waits and the units in flight, and
  stands in a list of its own. It keeps everything: its messages stay
  open as they were, and a reply of it that is on its way to a session is
  still delivered. A session that posts into an archived thread, or starts
  a stage of its unit, takes it back, because there is something new for
  the owner. Nothing deletes a thread.

  ```
  What waits for you

  katai
    41 Paging for the feed (unit, plan)  Review of the plans          12 min
    44 Review server                     Two questions on commands     3 min
  dotfiles
    Tidy the shell profile               One question                  1 h
  ```

- **A thread.** Its messages and the owner's replies in order, as a
  conversation: each message that still asks something in full with the
  form of its reply, and the others as one line each, with each question
  and what he picked. Each message names the agent and the session that
  posted it, and each reply shows whether it is queued, leased, delivered or
  read, by which session, and when that session next called a step or
  posted. Every reply that was delivered or read has a button that queues
  it again. A reply that waits until its session's work is done says
  so, and has a button "Send now" where the session's agent can take a
  text into a turn that runs
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). A
  revision of a message shows the comments of the message before it in
  the margin where their part is unchanged, and the others in a list of
  earlier comments
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The thread names
  the session that holds it, which got it by a post, by the start of a
  stage of its unit, by the owner's assignment or by a clear of the
  session that held it. Where its session took another thread, it says
  that no session holds it. In both cases it shows a
  control by which the owner assigns it to another session of the
  thread's repository (owner, 2026-12-08)
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). The
  control offers no session that works in another repository
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The owner
  can write into
  the thread without a message that asks (owner, 2026-12-08, "You write
  first").
- **The view of a unit.** The unit's thread, and above it the unit's
  work items with the state of each, its stage and the last step that
  was printed, the session that called that step and the session that holds
  the thread, each named as that and with when it last called a step or posted, its
  documents, and its trail.
- **The settings.** The address that the server binds, the address that
  links are printed with, and the names that the server answers under,
  each with a control that changes it
  ([0007](0007-one-server-per-user-is-started-by-the-user.md)).
- **A message alone.** The document that a session posted, with the form
  of its reply ([0008](0008-a-document-is-markdown-with-marked-parts.md)),
  for a review that is long.

Each of them follows the events
([0009](0009-pages-are-rendered-on-the-server.md)), so a step that a
session takes shows on the view of its unit without a reload.

The trail of a unit is the log of its thread
([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
in order, one line per event: a step with its title, a message with its
title, a reply with its decision and whether it arrived in its session, a
thread that passed to another session, also by a clear. That the session
which holds the thread ended is no event of the thread, and the view
shows it from the state. The view of a thread shows it as one timeline: the messages and
the replies in full, and each other event as its line between them. The
owner asked for that: "A thread and steps are somewhat the same. If, at
any point, we capture full trace logs and progress logs of steps, those
would be collected under the same thread" (owner, 2026-12-08). This is
what "not verbatim" shows: what the workflow did, in the workflow's own
words, and nothing of the session's conversation. It exists from the
first version, because the program writes those events anyway.

A live trail of what a session does between two steps is no requirement of
the first version (owner, 2026-12-08). The design carries it in two steps,
each with the evidence that brings it up:

1. The hooks of the agents report each tool call to the program, as an
   event of a kind of its own in the log of the unit's thread. In Claude Code the interface of a
   plugin's module has an event for a tool call as well, which was read in
   another plugin and not run. This step comes with a unit where the owner
   says that he could not tell whether a session still worked.
2. A reader of the session files adds the session's own words. It is a
   crate of its own, open to others, as the owner said. It comes with a
   review where the owner asks what a session was thinking.

The design leaves room for both: a session's event keeps the agent's id of
the session, by which both agents name the session's file where they keep
one, which Codex does not for every way it is started (read); an event
has a kind and what it carries, so a new kind changes no other; and a
page can add finished HTML for each new event.

## Rejected alternatives

- A reader of the session files as the first source, the owner's direction.
  Rejected as the first: both vendors say that the format can break with
  any release, and the events and the hooks give the trail from interfaces
  that are documented. What the owner gives up until step 2: the trail
  shows that a session ran a command, and not what the session wrote about
  it.
- One of the existing crates for the session files now. Rejected: none
  names the versions it reads, and the trail of the first version needs
  none.
- Every step reporting what it does through a command that the session
  runs. Rejected: the program already knows each step that it prints, and
  a session would spend a call on telling it.
- The conversation shown verbatim. Rejected by the owner.
- A view per session as the main one. Rejected: the owner follows units,
  and a unit outlives its sessions.

## Consequences

- A unit's thread that the owner assigns to a session of another
  repository gets its replies there, and that session's commands for the
  unit fault, because they look for the unit in their own repository. The
  control says so before he assigns.
- A message has the time of its post and a reply the time of its send,
  and a thread is drawn in the order of those times.
- The thread is what groups, as the owner asked: "we still want to be
  able to 'group' things together visually" (owner, 2026-12-08). A session
  groups nothing, because its id changes at a clear.
- A mark for what is new in a thread since the owner last looked is left
  out of the first version, by his pick. It comes back with a thread that
  grew long enough for him to lose his place.
- The trail of the first version has one event per step, so a step that takes
  an hour shows nothing for an hour. Step 1 above answers that.
- The list of what waits is where the owner starts on every device, and no
  message leaves katai to tell him that something waits. A notice on a
  phone comes back with a message that waited because he did not look.
- A log grows by a line per step, message and reply. With tool calls it
  grows by a line per call, and the server reads every line at its start,
  so a rule for where those lines are kept and for how long comes with
  that step.
- What the view of a unit shows of a pull request is what the last step read, with
  the time of that read.
