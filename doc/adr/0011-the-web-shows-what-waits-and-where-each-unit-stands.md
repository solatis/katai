# 0011. The web shows what waits for the owner and where each unit stands, and the trail is the unit's events first

Date: 2026-12-08

## Context

The owner asked for "some kind of integrated whole (e.g. when a workflow
starts, a background server starts and we can somehow follow the process a
bit on the web as well, not verbatim, but you get what I mean)" (owner,
2026-12-08). Asked what the web shows beyond the page of one review, they
picked "Also a live trail" and added: "the live trail is not a strict
requirement for the first version, but this should be taken into
consideration for design". Their direction for its source is a parser of the
session files of Claude Code and Codex: "if no existing crate is available
for this, we could create a new crate for this, open for the wider
ecosystem" (owner, 2026-12-08).

The research found three possible sources of a trail:

- **What the program does itself.** It prints every step, takes every
  message, receives every reply and pushes it
  ([0005](0005-the-state-is-one-event-log-per-unit.md)).
- **The hooks of the agents.** Both agents run a command of the owner's at
  the start and the end of a session, at a prompt, before and after a
  tool call and at the end of a turn, with the session's id. Both document
  this. Codex runs no hook for a tool that runs at the vendor, such as a
  search, gives a subagent's hook the id of its session, and asks for the
  owner's trust again when a hook changes (read).
- **The session files.** Both agents append one JSON object per line to a
  file per session while a turn runs. Neither publishes a schema. Claude
  Code's documentation says that the format "changes between versions, so
  scripts that parse these files directly can break on any release", and
  Codex's says that it "isn't a stable interface". Rust crates that read
  them exist, each a few months old, and none names the versions of the
  agents it was tested against.

The owner's first reply to a review took 8 minutes at the median and 166
minutes at the 90th percentile, so a page has to say what waits without the
owner looking for it.

## Decision

The web has these in its first version:

- **What waits for you.** One list names every open message, by
  repository and then by unit, the oldest first, each with its title and
  how long it waits. A unit stands with its number and its title, and a
  unit with a work item with its stage as well
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). Below them
  the list names each reply that no agent took yet, as not delivered. Apart from what waits it names the messages that ask
  for nothing, which are reports. Below those stand the units in flight.

  ```
  What waits for you

  katai
    41 Paging for the feed (plan)        Review of the plans          12 min
    44 Review server                     Two questions on commands     3 min
  dotfiles
     3 Tidy the shell profile            One question                  1 h
  ```

- **A unit that the owner gave up is archived.** The view of a unit
  has a button that archives it and one that takes it back, each as one
  event (owner, 2026-12-09: "Yes, archive and restore"). The program
  archives the unit of a run that ended without work: a seed that wrote
  no brief, and `setup` typed alone (owner, 2026-12-20). An archived
  unit leaves the list of what waits and the units in flight, and
  stands in a list of its own. It keeps everything: its messages stay
  open as they were, and a reply of it that is on its way to a session is
  still delivered. A session that posts into an archived unit, or starts
  a stage that may run in it, takes it back, because there is something new for
  the owner. Nothing deletes a unit.

- **A unit whose work is done is finished, and not archived** (owner,
  2026-12-26: "Archive is not the same as finishing."). Every work item of
  it is merged and the lessons of its retrospective are recorded, while an
  archived unit was given up. The last step of the stage merge finishes it,
  by an event of its own (owner, 2026-12-26, who picked "The merge writes an
  event of its own"). A correction of a status that completes the work finishes
  it too (owner, 2026-12-29, who picked "Finish the unit"). A finished unit
  leaves the units in flight. The session that holds the unit stays its holder,
  as with an archived unit, so a reply that is on its way still reaches it. A
  finished unit is reopened by the correction of a status with the option
  `--reopen`, and by nothing else (owner, 2026-12-29, who picked "An option on
  the correction")
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
- **The conversation of a unit.** The unit's messages and the owner's replies
  in order: each message that still asks something in full with the
  form of its reply, and the others as one line each, with each question
  and what the owner picked. Each message names the agent and the session that
  posted it, and each reply shows whether it is queued, leased, delivered or
  read, by which session, and when that session next called a step or
  posted. Every reply that was delivered or read has a button that queues
  it again. A reply that waits until its session's work is done says
  so, and has a button "Send now" where the session's agent can take a
  text into a turn that runs
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
  A
  revision of a message shows the comments of the message before it in
  the margin where their part is unchanged, and the others in a list of
  earlier comments
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The unit names
  the session that holds it, and each session that held it before, with
  when and by what. Where its session took another unit, it says
  that no session holds it. In both cases it shows a
  control by which the owner assigns it to another session of the
  unit's repository (owner, 2026-12-08)
  ([0022](0022-a-unit-is-held-by-one-session.md)). The owner
  can write into
  the unit without a message that asks (owner, 2026-12-08, "You write
  first").
- **The view of a unit.** The unit's conversation, and above it the unit's
  work items, its stage and the last step that was printed, the session that
  called that step and the session that holds the unit, each named as that and
  with when it last called a step or posted, its documents, and its trail. Each
  work item stands there with its status and the last thing that its events hold:
  that it was started, that its checks were prepared, that an answer was submitted,
  or that it was pushed. The last step of the run does not say this, because the
  build has all work items at one step.
- **The settings.** The address that the server binds, the address that
  links are printed with, and the names that the server answers under,
  each with a control that changes it
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).
- **A message alone.** The document that a session posted, with the form
  of its reply ([0008](0008-a-document-is-markdown-with-marked-parts.md)),
  for a review that is long.

Each of them follows the events
([0009](0009-pages-are-rendered-on-the-server.md)), so a step that a
session takes shows on the view of its unit without a reload.

The trail of a unit is the unit's log
([0005](0005-the-state-is-one-event-log-per-unit.md)),
in order, one line per event: a step with its title, a message with its
title, a reply with its decision and whether it arrived in its session, a
unit that passed to another session, also by a clear. That the session
which holds the unit ended is no event of the unit, and the view
shows it from the read model. The view of a unit shows it as one timeline: the messages and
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
   event of a kind of its own in the log of the unit. In Claude Code the interface of a
   plugin's module has an event for a tool call as well, which was read in
   another plugin and not run. This step comes with a unit where the owner
   says that they could not tell whether a session still worked.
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
- Archiving a unit whose work is done. Rejected by the owner (2026-12-26):
  the archive would mix what was given up with what was completed.
- A unit that counts as finished once its statuses say so, without an event.
  Rejected by the owner, who picked the event (2026-12-26): the last status
  would finish the unit before the merge reports to the owner. This holds for
  the statuses that the steps write. A correction on the owner's word is the
  exception, and it finishes the unit by its own event (owner, 2026-12-29).

## Consequences

- A message has the time of its post and a reply the time of its send,
  and a unit is drawn in the order of those times.
- The unit is what groups, as the owner asked: "we still want to be
  able to 'group' things together visually" (owner, 2026-12-08). A session
  groups nothing, because its id changes at a clear.
- A mark for what is new in a unit since the owner last looked is left
  out of the first version, by their pick. It comes back with a unit that
  grew long enough for the owner to lose their place.
- The trail of the first version has one event per step, so a step that takes
  an hour shows nothing for an hour. Step 1 above answers that.
- The list of what waits is where the owner starts on every device, and no
  message leaves katai to tell them that something waits. A notice on a
  phone comes back with a message that waited because the owner did not
  look.
- A log grows by a line per step, message and reply. With tool calls it
  grows by a line per call, and the server reads every line at its start,
  so a rule for where those lines are kept and for how long comes with
  that step.
- What the view of a unit shows of a pull request is what the last step read, with
  the time of that read.
- In which list a page shows a finished unit is decided by the work item that
  builds the lists.
- Whether a finished unit may be archived is decided with the button that
  archives a unit. Taking such a unit back would put it in flight, and its
  state would no longer say that it was finished.
