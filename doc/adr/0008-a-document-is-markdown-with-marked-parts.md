# 0008. A document is Markdown with marked parts, a reply is typed, and a comment keeps its place

Date: 2026-12-08

## Context

A session shows the owner things of several sorts: questions, such as the
rounds of the seed, reviews, such as the plans of a unit and the review of
a pull request, and reports. In the first katai each
was a message for an outside tool, and the answer came back as prose.

The owner decided the form: "Must be relatively 'simple', markdown-centric
communication", and he picked "Markdown with marked blocks" over a JSON
document: a session writes Markdown, prose is plain Markdown, and a typed
part is a marked block (owner, 2026-12-08). He also decided that a closed
browser tab ends nothing: "The review stays open" (owner, 2026-12-08), and
that the first thing to work is a round of the seed's questions.

He then asked for one general thing in place of a form per sort, which
"can have different types of rich content -- code snippets, questions, an
'accepted' / 'looks good', etc. they should be general purpose" (owner,
2026-12-08). He picked its words: a session posts a message into a
thread, and the owner replies (owner, 2026-12-08, "Thread, message,
reply")
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
He later renamed the thread to unit (owner, 2026-12-22,
[0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
so this record says unit.

A study of five weeks of his answers gave the requirements:

- He answers item by item, with accept, defer or redirect. In 64
  submissions of feedback he left 138 marks on single passages and 192
  comments. 194 of 435 answers to questions answered two to eight questions
  at once, and 268 of 942 answers carried a note in his words. He says of
  the notes: "which i use a lot" (owner, 2026-12-08).
- A mark on a single line was once not carried into the next version of a
  plan: "I gave a lot of explicit 'looks good' approvals, why did you not
  make them 'settled' but rather still 'proposed'?" (owner, 2026-12-06).
- He repeated one remark on 15 lines of one diff and on 18 of another, and
  pointed back at an earlier comment five times in one review.
- A proposal had no pointer to its code, and a section took no comment.
- A session judged from his words whether a reply approved.

The outside tool that katai leaves gave four more: its block ids are
positions, which move with every edit; its page composes a feedback text
beside the structured fields, so the two can differ; a line that only looks
like the end of a question block ends the block, also inside a sample; and a
choice's label ends at the first hyphen with a space on each side. It also
gave what the owner wants kept: a note on every question, the reason for a
recommendation shown beside it, which he calls "very useful", one draft
that collects a whole reply, and a place to write into a unit unasked
(owner, 2026-12-08).

The Markdown parser of the program reads an id and a kind in braces after a
heading, and the first line of a fenced block. It reads no block that opens
with a line of three colons
([0002](0002-the-program-is-written-in-rust.md)).

## Decision

### The words

- **A unit** holds the messages and the replies of one piece of work.
- **A message** is one Markdown document that a session posts into a
  unit.
- **A reply** is what the owner sends back on one message.

There are no kinds of message. What a document holds decides what the
owner can do on it (owner, 2026-12-08).

### The document

A document's front matter names it. Its headings make sections. A typed part is a
marked block, as the owner decided: a block of the document that carries a
mark which the program reads. Two kinds of block are marked, a section on
its heading and a fenced block on its first line. Everything else is plain
Markdown. The owner decided the marked block against a JSON document, and
he picked the heading with braces as the form of the mark (owner,
2026-12-08).

````markdown
---
katai: 1
title: The cursor of the feed
---

## The form of the cursor {#cursor-form .question}

A client reads the feed in parts, and each answer carries a cursor that the
client sends back. This work item adds the first cursor, so its form is fixed
for every client now. What does the cursor hold?

- [ ] **The last item's id** A client can build it, and it breaks if ids
      are ever reused.
- [ ] **An opaque offset** The server can change it later, and a client
      cannot build one.

Recommended: **The last item's id**, because every client stores it.

## Cut in the handler {#cut-in-handler .proposal}

The handler cuts the result after `limit` items, and the query stays as it
is.

```katai-code path=src/feed.rs commit=4f2a9c1 lines=41-52

```
````

- **The front matter** is lines of `key: value` between two lines of three hyphens.
  `katai` is the version of the form, and `title` is what the owner sees in
  a list. The line `decisions` asks the owner for one of the decisions it
  names, such as `decisions: approve, request_changes`, which the web offers as
  "Looks good" and "Needs changes". A document without that line asks for
  no decision. The line `layout` names how the message is drawn
  ([0009](0009-pages-are-rendered-on-the-server.md)).
- **A section** is a heading with what follows it up to the next heading of
  its level or a higher one. Its id stands in braces after the heading. A
  heading without one takes its id from its words, below the id of the
  section that holds it, such as `cache-expiry/rationale`. So two plans in
  one message may each have a heading "Rationale". The session names an id
  by what the section shows, and keeps it in a revision while the section
  shows the same thing.
- **An item** is a section whose braces name a kind. The owner answers an
  item. A `.question` offers the choices of its task list, and it holds
  one task list: a second one is a fault, because a list of things to do
  that stands before the choices would be taken for them. `pick=several`
  lets him take more than one, and the form then also offers "none of
  these", which answers with no pick. A question with `pick=text` offers
  no choice and holds no task list. A `.proposal` offers accept and
  overrule with no list. The label of a choice is the bold words that open
  its line, and the rest of the line says what the choice does and costs.
  Two choices of one item have two labels. A paragraph that opens
  with `Recommended:` names the label that the session recommends, in
  bold, and the rest of the paragraph is the reason, which the web shows
  beside the choices as "Why". The owner can add a note in his words to
  every item. A note alone answers an item that offers no choice, and it
  does not answer one that offers choices.
- **An embed** is a fenced block whose first word names what the program
  puts there. `katai-code` names a path, a commit and lines, and
  `katai-diff` a path, a base commit and a head commit, each with an empty
  body. `katai-figure` names a file that the session wrote, and its body is
  the caption. What follows the first word is words of `key=value`. A
  value that holds a space stands in double quotes, and a key that the
  embed does not know, or that stands twice, is a fault. A diff of a file
  that was renamed names the earlier path too, as `old-path`. The command
  `katai message post` reads the text of code and of a diff from git, and
  the bytes of a figure's file, in the session's checkout, and sends them
  with the document. So an embed cannot differ from the code. An embed may
  carry an `id`, and one without takes its id from its section and its
  place among that section's embeds.
- A document may hold any mix of these. One with questions only asks. One
  with proposals, embeds and decisions is a review. One with prose alone
  is a report, which waits for nothing: the web lists it apart from what
  waits, and the owner may still reply to it.
- The server checks a document, and `katai message post` posts nothing
  where it finds a fault: an id twice, whether two headings name it in
  their braces or two headings of one section have the same words, a kind
  it does not know, a decision it does not know, a question without a
  choice that is not `pick=text`, a question with two task lists, a choice
  without a label, a label twice in one item, a `Recommended:` that names
  no label, a word of an embed that it cannot read, a path that the commit
  does not hold, and for a diff a path that neither of its commits holds.
  Each fault is one line with the file's line.

### The unit

- **A unit has a number and a title, and nothing else names it.** The
  number is its own for life. It is what a command names and what the
  unit's folder is called
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  The title, as "Paging for the feed", is for the owner on the web and
  for whoever reads a list of units.
- **A unit starts with its number alone, and the session gives it a
  title when it knows enough.** A seed titles its unit at the step where
  the work is understood, as a value that the session reports at that
  step, and not at its first command: "someone could say 'ticket 1234'
  which isn't known to the agent then, and it would have a much better
  name if it's one or two steps further in the process" (owner,
  2026-12-09). A unit outside a
  stage takes the title of the message that makes it.
- **The owner can change a title, on the web**, at any time: "users
  should be able to rename it" (owner, 2026-12-09). It is an event, so
  the log says what a unit was called when. No command and no path
  holds a title, so a rename breaks nothing.
- **A unit inside a stage is reached through the stage and the unit.** A
  step of a stage prints the command that posts, and that command names
  the stage and the unit, or the request of a review as below:
  `katai message post <file> --stage plan --unit 41`. The message goes
  into that unit and belongs to the run of that stage. So a post is
  inside a stage exactly where its command names one, and the program
  guesses nothing from what else the session has open.
- **A post names the unit that it goes into, or starts one.**
  `katai message post notes.md` starts a unit, titled by the message's
  title, and prints its number. Each post without `--unit` starts a new
  unit, and so does a later post of the same session (owner, 2026-12-22).
  `--unit 44` posts into unit 44, from the session that started it, from
  another session, after a clear, and from the other agent.
- **One option names a unit in every command that names one**,
  `--unit <number>`, whether the unit holds work items or not (owner,
  2026-12-22). `katai unit view --unit 41` prints a unit with work items as
  it prints any other.
- For a post, two cases are faults: `--stage` without `--unit`, and
  `--unit` without `--stage` for a unit that holds a run of a stage, such
  as a seed without a brief or `setup` typed alone. A post binds its unit
  to the session that posts, so such a post would take the owner's replies
  away from the stage's session.
- **A unit is bound to one session at a time.** The owner's replies in
  the unit go to that session and to no other. A unit can be handed
  from one session to another, also of the other agent: "a thread can be
  handed over from one agent to another, but it is 'bound' to a single
  agent (i.e. responses only go to a single agent)" (owner, 2026-12-08).
- **A session holds one unit at a time.** "each thread can be assigned
  to only a single agent, and a single agent can hold only a single
  thread" (owner, 2026-12-09, who picked it as the "Simplest design"). A
  session that takes a unit, by a post, by the start of a stage or by
  the owner's assignment, lets go of the unit that it held.
  - A unit that was let go has no holder. Its replies wait, nothing is
    pushed, and the web says that no session holds it, until a session
    posts into it or starts a stage of its unit, or the owner assigns it.
  - So a session that goes on to other work does not get the replies of
    the work that it left.
  - A session that asks a side question in a second unit holds that
    one. It gets a reply in the first again after the `start` of a stage
    of the first, which the last line of each pushed text of a unit asks for.
- **The session that posted into a unit last holds it.** "When any
  coding agent posts in a thread / replies to a message / whatever, it
  assumes ownership of that thread and be the next target for a response"
  (owner, 2026-12-08, who picked "To whoever posted" and called it the
  simplest). So a session that posts a question gets the reply, with no
  word of the owner's in between. Where session A posts a question, and
  session B posts into the same unit before the owner answers, his reply
  to A's question goes to B. Its first line names the message that it
  answers. The owner read that case and marked it "Looks good"
  (2026-12-08).
- **The owner can assign a unit to another session, on the web.** "It
  is driven by the UI / user, the user can assign different agents to a
  thread" (owner, 2026-12-08). The unit's view names the session that
  holds it and offers the sessions of the unit's repository.
- **A unit belongs to one repository, and no session of another one
  touches it.** The owner expects that "an agent in the katai repo can
  never take over a thread of an agent in the rest api repo" (owner,
  2026-12-09). A session posts into, starts a stage in and holds only the
  units of the repository that its command runs in, also where it names
  a unit by its number, and a post or a step for a unit of another
  repository is a fault that says so. The owner's control offers no session of
  another repository. A worktree of a repository is that repository. A
  unit of a folder that is no repository belongs to that folder in the
  same way. Reading stays open: a session lists and views the units of
  every repository, which an analysis across several of them
  needs
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  `katai unit view` names the other repository with `--repo <path>`
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
- **A session that starts a stage of a unit takes the unit.**
  `katai step <stage> start` binds the unit to the session that calls,
  as a post does. The owner picked "Open takes the thread": "A thread and
  steps are somewhat the same. If, at any point, we capture full trace
  logs and progress logs of steps, those would be collected under the
  same thread" (owner, 2026-12-08).
- **Nothing else that a session runs moves a unit.** A command that
  views moves none, and neither does any other step of a stage. A clear
  moves a unit without a post, because the session that follows is the
  same conversation going on
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- A reply on its way belongs to the unit and goes to whichever session
  holds the unit when the server leases the reply to an adapter. A unit that
  moves after that does not call the reply back, so the earlier holder can
  still get it
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). The unit's view names each
  session that held it, with when and by what: a post, the start of a
  stage, the owner's assignment or a clear, and when a session let go of
  it for another unit.

### The message

`katai message post <file>` posts a message, prints its id and its
address, and returns
([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)). The
server keeps the document as it was posted, with the text of each embed and
the bytes of each figure, so a message shows what it showed when the file,
the commit or the checkout is gone
([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).

- A message is open while it holds an item that the owner has neither
  answered nor skipped in any reply, or asks for a decision that no reply
  gave. That is read from the replies and stored nowhere. A decision
  cannot be skipped. A closed tab changes nothing (owner, 2026-12-08).
- **A message can be revised.** A revision is a new message that names
  the one it revises, with `--revises <message>`, which takes that
  message's id. Two files of one name in one unit are two messages
  unless the second says so. Inside a stage
  no session adds that option: a post for a review's request that
  already holds a message revises that message (below). The
  message that is revised has to be in the same unit and not replaced
  already, or the post is a fault. So a message has one revision at most,
  and the revisions of a review are one chain. A message that is revised
  is `replaced`, whether it was still open or the owner had answered all
  of it. The form of the new message shows the draft of the replaced one, which
  is not moved
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  with each pick kept where the new message offers a choice whose whole
  line is the same, and each comment of the draft offered beside the
  form, on the words that it was made on. A choice that kept its label and changed
  its words is no longer picked, and the form says that it changed. The
  replaced message says that a revision waits, takes no reply and refuses
  a further save of its draft.
- **A step asks for a review, and that request has an id.** The step
  of a stage that posts a message for an approval prints the path that
  the session writes and the command that posts it, which carries the
  id of the request:
  `katai message post <file> --for-review <id>`. The id is the
  one of the step's own event
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  From it the server knows the unit, the run, the work item and the review
  that the post serves, so the command names no stage and no unit. The
  server keeps the posted message under its request, and a post for a
  request that already holds a message revises that message. The step
  that follows the approval checks the latest message of its request. So
  no session picks by mistake which message counts, and no file's name
  decides it (owner, 2026-12-09). A session may post any other message
  beside it, and such a message approves nothing.
- **A message of a stage keeps what the owner saw.** Its event names the
  commits of its embeds, and the kept copy of each of the unit's artifacts
  at the moment of the post
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  The step that follows an approval prints each thing that changed since:
  a plan that was edited after the review was posted, and a pull request
  whose head is no longer the commit of the review's diffs. The step's
  text says what the first katai's said, that an approval covers the
  commits that apply the owner's remarks, and the session decides whether
  it posts the review again. The step tells and does not refuse: asked
  whether it should do nothing, tell the session or refuse, the owner
  picked "Tell the session" (2026-12-08). A refusal would ask him a
  second time after every review that he approved with remarks.

### The reply

- **A reply is one draft that the owner sends once.** It collects his pick
  and his note on each item, his comments on passages, a decision where the
  message asks for one, and words of its own that belong to no item. The
  draft is saved with each change, and a save names the draft it was based
  on. The server refuses a save that is based on an older draft and answers
  with the newer one, which the web offers to load. So a second tab cannot
  write over a newer one. A form carries an idempotency key, which the
  event of the reply and the draft keep, and the server takes a reply
  once for one idempotency key, also after a restart. So a send that the browser
  repeats after a lost answer is one reply.
- **A reply may leave an item open.** The message then stays open with that
  item, and a later reply to it can answer it. The owner can also skip an
  item, which says that he will not answer it. Each item offers "leave open",
  which is where the form starts, and "skip" beside its choices, and a
  decision offers "not yet" in the same way, so the form has one button
  that sends and needs no script
  ([0009](0009-pages-are-rendered-on-the-server.md)). What a stage does
  with a skipped question is the stage's own rule. A reply that holds
  nothing is not sent.
- **A reply holds only what the owner touched.** An item that he left at
  "leave open" and a decision that he left at "not yet" are not in the
  reply, and stay as they were. The form of a message that he answered
  before starts there too: it shows beside each item what he picked last,
  as text, and selects nothing for him. So a form that stood open in an
  old tab cannot send an earlier pick or an earlier "Looks good" again.
- **A later reply can answer again.** The owner can pick again on an item
  that an earlier reply answered or skipped, and give a decision again
  (owner, 2026-12-08, "Changeable"). The program keeps each reply as it was sent and
  pushes each, and it does not say whether a reply repeats, changes or
  contradicts an earlier one: "This is all dynamic in the agent's context,
  and for the agent to resolve. Katai itself should not be aware of
  whether or not a question is being re-asked, or a follow up message
  contradicts / changes an answer, that's for the agent to decide" (owner,
  2026-12-08). A session that has lost its memory reads the replies in
  order with `katai message view`. Two replies from two tabs are two
  replies.
- Where the program itself has to read a reply, it reads the latest. The
  list of what waits names a message while an item or a decision of it has
  no answer and no skip in any reply. An approval is the latest decision
  that any reply gave on the message.
- **The owner can write first.** He writes into a unit without a message
  that asks, and his words are a reply to no message (owner, 2026-12-08,
  who picked "You write first"). They go to the session that holds the
  unit.
- **A reply is at most 128 kilobytes**, and the web refuses to send a
  longer one: "let's be strict until we have a reason not to" (owner,
  2026-12-08). The bound is 128,000 bytes of the reply as a command
  prints it
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- The reply is typed. The server builds it from the fields of the form and
  checks it against the document:

  ```
  reply      01a25549-5698-7c3a-9d41-5e0b6f2a8c17, to message 01a2553e-2010-7b22-8f03-2d9c41a7e650 in unit 41, sent at 2026-12-08T14:31Z
  decision   approve | request_changes        (where the document names decisions)
  answers    cursor-form: picked ["The last item's id"], note "..."
             another-item: skipped       (an item that the reply does not name stays as it was)
             lessons: picked []          ("none of these" on an item with pick=several)
  comments   { words, anchors: [ { section, exact?, prefix, suffix } |
                                 { embed, side, path, commit, lines, exact? } ] }
  words      "..."
  ```

  In a diff the path and the commit of an anchor are those of its side,
  the base or the head. An anchor without an `exact` is a comment on the
  whole part.

- The program acts on the typed reply. A step that follows an approval is
  refused unless a reply to the latest message of the review that it
  asked for gave the decision `approve`
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  so no session judges from words whether a reply approves, and a reply to
  a message that was revised since approves nothing. The session still
  reads the comments to choose among the transitions that the decision
  leaves, because a remark beside an approval can reopen a plan.
- **A session reads a reply as Markdown, by a command.** What is pushed
  into the session is a short text that names the reply and that
  command, `katai message view` with the id of the message
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). The
  command prints the reply under its first line:

  ```markdown
  katai: reply 01a25549-5698-7c3a-9d41-5e0b6f2a8c17 to message 01a2553e-2010-7b22-8f03-2d9c41a7e650, "The cursor of the feed", in unit 41, "Paging for the feed"

  ## The form of the cursor (cursor-form)

  Picked: The last item's id (your recommendation)
  The owner's note: "ids are never reused here"

  ## Cut in the handler (cut-in-handler)

  Still open. The owner's note: "show me the query first"

  ## Comments

  1. On `src/feed.rs` lines 44-45 at 4f2a9c1, "if items.len() > limit":
     "why not cut in the query?"

  ## The owner's words

  "Go on with the rest, I answer the second one tonight."
  ```

  An item that the owner skipped reads "Skipped." The first line names a
  unit by its number and its title, as
  `in unit 44, "Review server"`, and with the number alone where the
  unit has no title yet. The
  owner's own words have a first line of their own,
  `katai: reply 01a2a1c4-0e88-7d15-b6a2-93f04c1e7b28, the owner's own words in unit 44, "Review server"`,
  and `katai unit view` prints them. The pushed text holds that first
  line and the command that prints the reply. In a unit with a stage it
  ends with one more line, the command that resumes the unit where it
  stands then: `katai step <stage> start --unit <number>`
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). It
  prints the step that the run is at, so that a session that was compacted
  or cleared can go on. A session that nothing was pushed to reads a
  reply by the same commands.

- **Each reply is a file of its own**, beside the message
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  also a second reply to one message and the owner's own words.

### A comment's place

A comment holds one or more anchors, because the owner repeats one remark
on many lines. An anchor names a section or an embed by its id, the quoted
words, and some words before and after them. In code and in a diff it also
names the side, and the path, the commit and the lines of that side. An
anchor without quoted words is a comment on the whole part, which is what
a phone offers ([0009](0009-pages-are-rendered-on-the-server.md)). A
selection that runs over several parts becomes one anchor per part.

The server places an anchor, because it drew the text that the owner
selected. An anchor keeps what the owner selected, as he selected it, for
good, and it belongs to the message that he read.

**A comment stays on the revision that the owner read.** A revision of a
message places nothing again and keeps no place of its own. It shows a
comment of an earlier message of its chain in the margin where the part
of the same id is unchanged since the message that he read. Where the
part changed or is gone, the comment stands in a list of earlier
comments, with the words that it was made on and a link to the passage
in the message that he read. No anchor is drawn on words that differ
from the ones it quotes.

The owner picked it: "A comment stays on the revision that you read"
(2026-12-09).

## Rejected alternatives

- Later posts of a session without `--unit` joining the unit of its
  earlier post. Rejected by the owner (2026-12-22): it guesses the unit
  that the session did not name. What he gives up: a session that posts
  again without `--unit` starts a second unit.
- Two ways to address a unit, `--unit` for a unit with work items and a
  bare number for any other, each a fault where the other was meant.
  Rejected by the owner, who picked one option (2026-12-22). What he gives
  up: a post outside a stage that gives another number by mistake reaches
  that unit, unless the unit holds a run of a stage.
- A JSON document of typed blocks. Rejected by the owner: the session would
  write prose inside JSON strings.
- Every anchor placed again on every revision, as exact, moved, outdated
  or unplaced, with each place kept for good in the event of the post.
  This record held it until an audit of the design. Rejected by the
  owner (2026-12-09). What he gives up: an edit elsewhere in a part moves
  a comment on that part out of the margin into the list. It comes back
  with a review where that hurts.
- A message of a stage that is found by the name of its file, as
  `<work-item>-review.md`, among the posts of the unit's run. This record
  held it until the same audit. Rejected by the owner (2026-12-09): the
  step already knows which review it asks for, and a number says it
  without a naming rule.
- A kind per document, `questions` or `review`, named in its front matter, with
  what each kind may hold. Rejected by the owner, who asked for one general
  thing that holds any mix of content.
- An item that is answered once and then closed, with a later reply that
  offers only what is open. Rejected by the owner: the program is not to
  judge whether a reply changes an earlier one.
- A slug beside the number, as `feed-paging`, that a command names and
  that a post can find or make a unit by, which this record held.
  Rejected by the owner once the folder no longer carried it: "is there
  still a reason to have the slug, if the title can be changed and it's
  not in the directory? why not let it refer to the id instead?" (owner,
  2026-12-09). With it went its format and its faults, the rule that an
  earlier slug still reaches its unit, and the faults for a slug that
  fits two units or equals a unit's. What it gave up: a post can no
  longer join a unit by a name that the session picked. "It will be
  mainly LLMs invoking these commands anyway", and a search across
  units can come with a need for it.
- A command with which a session takes a unit over. Rejected by the
  owner: "an agent can never take over a thread themselves". A post is
  what moves a unit to its poster, and the start of a stage moves the
  unit to the session that starts it.
- A unit that stays with the session that made it until the owner
  assigns it, also when another session posts into it, which this record
  held for a day. Rejected by the owner, who picked "To whoever posted":
  the session that asked would not get its answer.
- A unit that only a post moves, so that a session which started a stage
  held the unit from its first post there, which this record
  held for some hours. Rejected by the owner: "to me it seems like they
  should be identical" (owner, 2026-12-08).
- A form that starts with what the owner picked last. Rejected after
  Codex's attack: an old tab would send an earlier decision again.
- The first task list of a question as its choices, with further lists
  allowed. Rejected after the same attack: a list of things to do in front
  of the choices would be offered as the answers, with no fault.
- The word "round" for what a session posts, and then the word "page".
  Both rejected by the owner, the second with "maybe 'page' is also not the
  best idea". The words are unit, message and reply.
- A marked block that opens and closes with a line of three colons, the
  form of the outside tool, in which the owner first saw the marked blocks.
  Rejected: the Markdown parser does not read it, so katai would hold a
  parser of its own for it, and a line of three colons inside a sample ends
  such a block.
- Every item as a fenced block. Rejected: its body is code to every reader
  of Markdown, a sketch of code inside it needs a longer fence around it,
  and the program would parse the body a second time. An item as a section
  reads as prose in any viewer, and a sketch under a proposal is an
  ordinary code block.
- A label that ends at a hyphen with a space on each side. Rejected: a
  label could then hold no such hyphen, and a rule that a writer has to
  remember fails without a sign.
- An id for every paragraph. Rejected: the session would mark each
  paragraph, and a comment on prose is found by its words in its section.
- A position as an id, and a comment placed by a position in the document.
  Rejected: both move with every edit.
- A feedback text that the web composes. Rejected: it is a second home of
  what the fields say.
- A message that ends when the tab closes. Rejected by the owner.
- A reply that names the next step. Rejected: the owner would pick among
  the stage's steps, and what a redirect reaches is in its comments.
- The text of a snippet written by the session. Rejected: it can differ
  from the code.
- `katai message post` refusing, inside a stage, every message that the
  run's step does not name, which an earlier draft of this record had.
  Rejected: the owner wants no restriction, and the check of an approval
  needs only that the stage's definition names the message it reads.
- A reply to several sessions at once. Rejected by the owner: a unit is
  bound to one session.
- Files that the owner attaches to a reply, and a mark for what is new in
  a unit since he last looked. The owner left both out of the first
  version (2026-12-08). Each comes back with a reply where he misses it.
- A reply above 128 kilobytes. Every reply is now read by a command, so
  no command line holds the bound any more
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). It
  stays as the owner set it, and he lifts it with the first reply that
  it refuses.

## Consequences

- A session that posts again without `--unit` starts a new unit, and the
  owner sees its words in two units.
- A stage's text says how its message is written. A step that asks prints
  the shared rules for asking
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  These rules are written for a question in the session, and are rewritten
  for a message on the web when the stages ask there
  ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)).
- The form of a section's braces is one that not every viewer of Markdown
  draws. Such a viewer shows the braces as text at the end of the heading.
- A comment shows in the margin of a revision only while its part is
  unchanged, and that rests on the session keeping its ids. A section
  that gets a new id, or any edit in the part, moves its earlier comments
  into the list.
- An anchor is found by its words. Where a revision takes the quoted
  words away and a later one writes the same words with the same
  neighbours into the same part about another thing, the comment is drawn
  there. The comment shows the words it was made on and the message it
  came from, and nothing else tells the two apart.
- The form of a document has a version. The server reads each version that
  a stored message was posted in, because the owner can reply to a message
  of any age.
- A comment on a region of a figure has no anchor. It comes back with a
  review where the owner points at a part of a diagram in words.
- The mark's form departs from the one that the owner saw when he picked
  marked blocks, which was a line of three colons. The alternative that
  stays closest to what he saw is every item as a fenced block, which the
  same parser reads. Asked, he picked the heading with braces (owner,
  2026-12-08).
- The program parses what a session wrote, and a session can get the form
  wrong. No such document reaches the owner: the command that posts it
  answers the session with each fault and its line, and the session
  repairs the file and posts it again. The owner read this and marked it
  "Looks good" (2026-12-08).
- A message cannot be approved once a revision of it is posted, also where
  the revision differs by a word.
- What the owner types into the reply of a message after it was replaced
  is not carried to the revision. The web keeps his words on the screen
  and says so.
- A session receives a reply for each time the owner sends one, so a
  message with five questions can bring several replies. A stage's step
  says whether it goes on with a part of the answers or waits for the
  rest.
- A session that posts into a unit which another session holds takes
  the unit from it, and the earlier holder gets no further reply there,
  also none to a question of its own. It posts again, or the owner assigns
  the unit back.
- An approval can stand beside a question that is still open in the same
  message, and a later reply can take an approval back. The step that
  follows an approval checks the latest decision at the moment it is
  called, and a state that it wrote stays written.
- A reply to a message of a stage that the unit has left, and one to a
  message of a unit that is merged, reach the session that holds the
  unit as every reply does. What it changes is for that session to
  judge, and no state that a step wrote is taken back.
- A session that passes `--stage` and `--unit` by its own choice posts
  into that unit, and holds it from then on.
- A post of a stage that is run again, because its answer was lost, is
  one message: where the latest message of the same request holds the
  same bytes, the command gets the id of that message again.
- The same file posted twice outside a stage without `--revises` leaves
  two open messages. The first stays open until the owner answers or
  skips what it asks.
