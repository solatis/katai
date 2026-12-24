# 0001. katai is one program that runs the steps, keeps the state and serves a web view

Date: 2026-12-08

## Context

katai is a staged workflow for coding agents: setup, seed, plan, build,
retrospective and merge. Its first form was stage texts, an installer and
one Python step script per stage. Setup was a step of the seed and had no
script of its own. A stage said "ask the owner" and "show this for review",
and an outside tool that the owner's own configuration named did both. So
katai decided neither how a question looks nor what the owner can answer nor
what comes back. A session read the owner's reply as prose and judged
whether the words approved. No step script received an answer, except the
retrospective's, which read the owner's pick of lessons from a file that the
session had written. A review had no identity on disk.

The owner asked for katai to own this: "the core problem we're solving is to
be able to 'own' all this" (owner, 2026-12-07), and "The idea is to,
eventually, move off [the outside tool] entirely" (owner, 2026-12-08). A
first design kept the step scripts and added a server beside them. While the
owner answered its questions, he widened the goal (owner, 2026-12-08):

> Must be relatively "simple", markdown-centric communication. It appears
> that we must be able to have multiple sessions live next to each other.
> Remote support is actually important. [...] This would effectively be a
> major refactor, where the whole system would have to be re-designed /
> re-written from the ground up -- don't get me wrong, the steps are
> excellent, but we'd need to have some kind of integrated whole (e.g. when
> a workflow starts, a background server starts and we can somehow follow
> the process a bit on the web as well, not verbatim, but you get what I
> mean)

A study of five weeks of the owner's reviews showed where the outside tool's
fixed forms cost him. 117 of 178 guided reviews of a pull request ended with
a bare approval, and none of the 26 with line comments was approved in the
same round. He says of it: "the guided reviews are still too difficult to
comprehend.. the 'how it works' is more in the direction i'm thinking, but
[the outside tool] lacks the freedom and expressibility that i would want
here" (owner, 2026-12-08).

## Decision

katai is one program. It runs the steps of every stage, keeps the state of
every unit, and serves a web view (owner, 2026-12-08, who picked "Server and
scripts": one new program replaces the step scripts, the state and the
server).

- The owner answers katai's questions and reviews on the web view, from any
  device, while several sessions work side by side (owner, 2026-12-08: "we
  must be able to have multiple sessions live next to each other").
- katai owns how it asks and how it shows a review. No stage text sends a
  question or a review to an outside tool, and the frames do not speak of
  "the owner's review channel".
- A stage is free in how it presents a review. The fixed forms of the
  outside tool are what katai leaves behind
  ([0008](0008-a-document-is-markdown-with-marked-parts.md),
  [0009](0009-pages-are-rendered-on-the-server.md)).
- The texts of the stages are written from the design of the stages, and
  what the owner sees or answers in the first katai stays, unless a
  decision record drops it (owner, 2026-12-18). Everything that runs them
  is designed again
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md),
  [0014](0014-the-new-katai-is-built-beside-the-old-one.md),
  [0027](0027-a-stage-text-is-a-template-without-conditions.md)).
- The outside tool is a source of examples for how to solve communication,
  and it is no model: "Look at [it] to see examples of how it solved
  communication things, but _don't be_ [it]" (owner, 2026-12-08). katai
  has no board and no integrations.
- The web view serves katai's units and every message that a session
  posts, inside a stage or outside one: "it can be called ad-hoc, no
  restrictions" (owner, 2026-12-08)
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  Messages and the owner's replies stand in units, and a unit may have no
  work item (owner, 2026-12-08)
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The brief of
  this design had said that katai is no inbox for every agent and project,
  and has no units outside a stage. His answers replace both.
- katai may hold any dependency it needs (owner, 2026-12-08: "It can hold
  any dependency it needs/wants").

## Rejected alternatives

- Porting the prompts and the steps of the first katai to the new program,
  which this record held: "all the actual prompts [...] and steps we
  currently have are good, there's nothing wrong with that. so those
  should be ported to the new system" (owner, 2026-12-08). Rejected by the
  owner with the design of the stages (owner, 2026-12-18). The design
  renames, merges and drops steps, so each text is written for a step of
  the design.
- A server beside the Python step scripts, which the first design proposed.
  Rejected by the owner: a web view of a running workflow needs the program
  that prints the steps to know where each unit stands.
- One program that also keeps the old installer. Rejected: the program
  installs itself
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
- Depending on the outside tool for questions and reviews. Rejected by the
  owner: katai could then shape none of it.
- The whole scope of the outside tool, with a board and integrations.
  Rejected by the owner.
- A web view for katai's units alone, which refuses a message from a
  session outside a stage. Rejected by the owner, who first asked for it and then
  picked "Any session". What he gives up: the narrow scope.

## Consequences

- katai becomes a compiled program with a long-lived server, a state of its own and
  a network port, where it was texts and scripts that a clone held.
- A user needs a browser to answer katai.
- Every stage text that names the owner's review channel is written again
  when the stages ask on the web
  ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)). The first
  katai has 24 texts that name it.
- The owner's remarks on a unit's reviews lie in katai's state and in the
  unit's folder, where the retrospective reads them.
- The web view also lists units that have no work item
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
