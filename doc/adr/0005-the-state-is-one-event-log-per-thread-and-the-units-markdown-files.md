# 0005. The state is one log of events per unit, the documents are Markdown files, and there is no database

Date: 2026-12-08

## Context

The first katai kept its state in files. Each unit had a numbered folder
with its brief, its plans and the files of its checks. The stage of a
unit was read from `Status:` lines at the top of those files, which the
owner chose over reading it from which files exist (owner, 2026-12-07:
"Status lines"). A session wrote most status lines by hand, and a script
wrote the others. Each stage kept a run file per checkout, which a second
session of the same stage overwrote. Every stage had its own copy of the
code that reads a plan's header, and five copies of the reads of git and
GitHub. A review and its answer were in no file at all.

The program now serves several sessions and a web view at once
([0001](0001-katai-is-one-program-with-a-web-view.md)). The owner's
directions for the state were: "I very much think of a combination of
sqlite + vanilla markdown, but we can also do .json / .jsonl + markdown.
actually, i'm not sure at all", and "I think very much in a 'projection' +
'events' + 'subscribe to projection changes' way", as in an earlier program
of his, of which he adds that it "may be complete overkill" and that it
"eventually crumbled under technical debt" (owner, 2026-12-08).

That earlier program was studied before anything was taken from it. It
keeps a list of events in memory, folds one projection from them on the
server, and sends the browser the differences. Its history shows what the
design cost: every read of the page had to become an event, a case of the
fold and a field of the projection; the types were written a second time by
hand for the browser; the fold read untyped payloads, and one mismatch
froze the projection without a sign; the log was never written to disk, so
a restart lost it; and cases for retired events stayed "for replay" that
nothing ran. What held up: one fold on the server, a browser that computes
nothing, and one path for a first load and a reconnect.

The outside tool that katai leaves keeps an append-only file per project
and reads it whole at each start. It moved to SQLite once and moved back,
and its source does not say why.

The first form of this record put the state into one SQLite database, with
a journal of events beside the tables, and rejected events as the truth
because of what they cost the earlier program. The owner came back to it:
"couldn't all thread interactions be modeled as events? [...] And those
threads, are all pretty much one collection of events, right? Shouldn't it
be modeled as such in the data layer as well" (owner, 2026-12-08). Read
again with that question, eleven of the nineteen tables held nothing but
what happened in a thread, cut into tables. And most of what the earlier
program paid does not come from events: it comes from one log in memory,
from a projection that is sent to the browser, and from reads that are
events. The owner picked "Event logs per thread, no database": "moving
away from SQLite is the right choice, because it makes things much more
transparent and SQLite doesn't necessarily solve any real problems for us"
(owner, 2026-12-08). He likes lines of JSON "because of their simplicity
and agents can analyze them easily for e.g. postmortems".

With the settings file, the program got its first file that it reads,
changes and writes back while another process may do the same. The owner
asked for a lock around such a change and for none around a read: "pure
reads (e.g. startup config read or whatever) do not acquire locks, nor
check for locks. Only "read before write" acquire locks, before the read"
(owner, 2026-12-11). He asked for one place that does it: "This logic for
managing writes to files should be written as a general-purpose utility: I
can imagine this to be come our standard way to apply edits to files"
(owner, 2026-12-11).

When the server came to be built, the state had two ways in. The start
read every log, and a write applied its event beside the append. The
owner asked for one: "the most elegant would be if there was just a
single code path, so that the projections just keep reading from the
underlying event log files, rather than having to have one path (at
startup) that applies events by reading and another that applies events
'directly' while writing the event in a separate path" (owner,
2026-12-14).

The record first had two words for one numbered thing: a thread held the
messages and the log, and a unit was a thread that holds work items. The
owner asked: "what about renaming thread to unit instead? that the concept
of thread disappears, and we replace it with work unit?" Asked whether the
rename reaches the code too, he picked "Docs and code" (owner,
2026-12-22). He then had the code and the stored names write it out in
full: "it's not just "unit" it's "work unit", if fully named. just like
"item" is shorthand for "work item"", and picked "Code and stored names"
(owner, 2026-12-22). So the code says `WorkUnit` and `work_unit`, as it
says `WorkItem`, and a bare `Unit` cannot be read as the unit type of the
language. What a person or a session types and reads, `--unit`, `katai
unit list` and the documents, keeps "unit".

## Decision

What happened is an event, and the events are the truth. A text is a file,
and most are Markdown. There is no database.

| What                                                                                                                                 | Who reads it                             | Home                                                                                                  |
| ------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| A text that a session or a reader wrote: the brief, a plan, the review of a pull request, a message for the owner, a reader's answer | a model or a person, as text             | a file in the folder `artifacts/` of the unit, or in `messages/` for a message, and most are Markdown |
| What happened: a step, a post, a reply with what the owner picked, a reply that was delivered or read, a state that was reached      | the program, and a model or a person too | one line of the log of its unit, `events.jsonl` in the folder of that unit                            |
| What the owner replied and remarked, as he would read it back                                                                        | a model or a person, as text             | a Markdown file beside the message, which the program writes from the event                           |
| Where everything stands now                                                                                                          | the program alone                        | the server's memory, which is built from the logs                                                     |

One rule says where a thing goes. A fact of the workflow is an event in
the log of what it belongs to. What someone wrote is a file at a path.
What can be made again is made from those two. And only what may be
forgotten at a restart is in the server's memory alone.

### The logs

- **A unit is the numbered container of katai's conversation and work.**
  It holds the messages, the owner's replies, the event log and the files,
  and it may hold work items. A report that a session posts outside a
  stage, `setup` typed alone, which means that the owner typed the skill
  of `setup` and no other stage led to it, and a seed without a brief are
  units with no work item (owner, 2026-12-22).
- **Each unit has one log**, the file `events.jsonl` in the unit's
  folder, beside the folder `artifacts/`. One line is one
  event, as one object of JSON that ends with a line feed. The order of
  the events of one log is the order of its lines. The time is what the
  server's clock said, and inside a log it changes nothing of that order.
  A line writes the time as RFC 3339 in UTC, with `Z`. In the program it
  is a `Timestamp` of the `jiff` crate, which is always in UTC (owner,
  2026-12-12).
- **Every line has the same form**: its id, its time, its kind with the
  version of that kind, then `meta` with what katai knows of where the
  event came from, `files`, where it names any, with the files that it names, and `data` with
  what the kind itself says (owner, 2026-12-11). So no field of a kind
  can take the name of a field that katai adds.

  ```
  {"id":"01a2553e-29b8-7...","at":"2026-12-08T10:41:07Z","kind":"message_posted","v":1,"meta":{"work_unit":{"repository":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"9b9e...","version":"2.1.345","effort":"medium"},"folder":"/Users/a/feed","katai_version":"0.1.0"},"files":[{"path":"messages/m-01a2553e-2010-7...-plan-review.md","size":2140,"sha256":"9f2c..."}],"data":{"run":"01a2553b-1c40-7...","message":"01a2553e-2010-7...","review":"01a2553e-1a90-7...","title":"The cursor of the feed"}}
  {"id":"01a25549-5a80-7...","at":"2026-12-08T10:53:20Z","kind":"reply_sent","v":1,"meta":{"work_unit":{"repository":"feed-518cce","number":41},"katai_version":"0.1.0"},"data":{"reply":"01a25549-5698-7...","message":"01a2553e-2010-7...","decision":"approve","answers":[{"item":"cursor","picked":["Opaque token"]}]}}
  {"id":"01a25549-5e68-7...","at":"2026-12-08T10:53:21Z","kind":"reply_delivered","v":1,"meta":{"work_unit":{"repository":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"9b9e..."},"katai_version":"0.1.0"},"data":{"reply":"01a25549-5698-7..."}}
  {"id":"01a25549-6a20-7...","at":"2026-12-08T10:53:24Z","kind":"reply_read","v":1,"meta":{"work_unit":{"repository":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"9b9e..."},"katai_version":"0.1.0"},"data":{"reply":"01a25549-5698-7..."}}
  ```

- **An event describes itself.** Under `meta`, a line of a unit's log
  names its unit, as the repository's folder name and the unit's
  number. A line names the agent's session that caused the event, where
  one did, with the agent's name and the session's id, and where they are
  known the agent's version, its model and its reasoning effort. It
  names the folder that the session worked in, where one is known, and
  the version of katai that wrote it, under the key `katai_version`
  (owner, 2026-12-11 and 2026-12-16). A line that names an agent always names
  the agent's name and the session's id, and the rest may be absent.
  - An event that names no model or effort says nothing new of them, and the
    state takes them from the last event of that session that named them.
  - The reasoning effort is one of katai's own scale, `none`, `minimal`,
    `low`, `medium`, `high`, `xhigh` or `max` (owner, 2026-12-12), and
    the adapter of each agent turns the agent's value into it (owner,
    2026-12-11).
  - An event may name its cause under `meta`: `causation`, the id of the
    event that it is a direct answer to, and `correlation`, the id of the
    first event of that chain. An event that names another as its
    `causation` takes the
    other's `correlation`, or the other's id where it has none (owner,
    2026-12-12).
- **Every event may carry one list of files**, `files`, and each entry
  has the file's path, its size and its SHA-256 (owner, 2026-12-11). The
  path is relative to the folder of the event's log, which for a unit
  is the unit's folder, and has forward slashes. Only an event of a
  unit's log names files.
- **A line is read strictly** (owner, 2026-12-12). A line with a field
  that its form does not have cannot be read. A line of a unit's log
  that names another unit cannot be read either. A line whose
  kind belongs in the other of the two logs, such as a unit started in
  the root log, cannot be read either.

- **One more log, the root log, holds what belongs to no unit**,
  `<data>/events.jsonl`:
  a repository, once a command starts something in it for the first time,
  and a session that the program first saw, that was cleared into another
  one, or that ended. It holds
  no event of a run, because every run has a unit from its `start`
  (owner, 2026-12-20).
  `<data>` is katai's own data folder, which `architecture.md` lists for
  each system and below `--home`.
- **An event has a kind from a closed list and a type in Rust.** The work
  item that builds each part makes the list exact. What it holds:

  | In the log of          | Events                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
  | ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | a unit                 | the unit was made; it got its title, from a session or from the owner; the owner or the program archived it, or the owner or a session took it back; a message was posted, with each thing that it asks, what it showed, which message it replaces and the request of a review that it serves; a reply was sent, with the idempotency key of its form, each answer, each comment and its anchors with their places                                                                                                            |
  | a unit, for delivery   | a reply or the notice of an assignment was delivered, with the session and the request that it answers; a reply was read, with the session whose command printed it; a reply was refused; the owner queued a reply again; the unit was bound to a session by a post, a `start`, the owner or a clear, or let go by its session for another unit                                                                                                                                                                               |
  | a unit, for a run      | a run was started, with its stage and its checkout; a step was invoked, with the run and its stage, the step's name, the values that the run keeps after the step, the values that held for that call only, the artifacts as they stood, whether its text held the frame and, where the step changed them, every work item of the unit in landing order, each with its ticket and its status, and the status of the brief or of the lessons that the step earned (owner, 2026-12-22); a run ended, with the run and its stage |
  | a unit, for work items | the owner set a status with `katai state set`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
  | the root log           | a command started something in a repository for the first time; a session was seen, or the way to reach it or the folder it works in changed; a session was cleared into another one, compacted, or ended                                                                                                                                                                                                                                                                                                                     |

  The kinds that the program has are `repository_seen`,
  `work_unit_started`, `run_started`, `step_invoked` and `run_ended`
  (owner, 2026-12-12, for the first two). A repository seen carries the
  name of the repository's folder and the path of its main checkout. A
  unit started carries nothing under `data`,
  because its unit and who started it stand under `meta`. A run started
  carries its stage and its checkout. A step invoked carries the run, the
  stage, the step's name, the values that the run keeps after the step
  and, in a field of their own, the values that held for that call only
  (owner, 2026-12-22), and whether its text held the frame, the text that
  a run prints once. Each value is text under the name of the key that
  the stage declares for it
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  A run ended carries the run and the stage. The values that the run
  keeps restore a run from its log alone, and the values of the one call
  show what the session passed for that call alone.

  A step invoked also carries what the step changed about the unit:
  - It carries the whole list of the unit's work items, in landing order,
    where it changed anything about them, and no list where it changed
    nothing (owner, 2026-12-22). An empty list says that the unit has no
    work item.
  - A work item that the latest list leaves out is no longer part of the
    unit (owner, 2026-12-22).
  - A list names each slug once, because the state finds a work item by its
    slug. A line whose list names a slug twice cannot be read.
  - A ticket is text, because a tracker other than GitHub has other keys,
    such as `ABC-12`.
  - The status of the brief and the status of the lessons are fields beside
    the list. The event has each field only where the step earned that
    status.
  - The log holds no time of a status beside the time of its event. The
    state keeps each status that a work item, the brief and the lessons
    went through, with the time of the event that changed it to that
    status, because katai writes the header of the lessons, with lines such
    as `Seeded:` and `Plans approved:`, from the state. A list that leaves a
    work item out, or names it without a status, clears its earlier
    statuses.

  The work item that builds the first pages holds a table from each thing
  that a page shows to the event that holds it, and a test that draws the
  same pages before and after a restart.

- **An event is relatively denormalized.** An event repeats what a reader
  of its line would otherwise look up in another line, such as the stage
  of a run in the event of each of its steps and in the event of its end.
  The owner's words are "in general,
  we want events to be relatively denormalized, it makes replaying and
  reasoning about events easier" (owner, 2026-12-22).

- **What has to hold together is one event, and one event is one line.**
  A reply with its answers, its comments and their anchors is one line,
  and so is a post that also takes the unit. A line is written whole or
  not at all, so no reply exists without its answers, and nothing has to
  be written in two places at once. A command writes a second event only
  where each stands by itself:
  - The first that the program sees of a session, the first time that a
    command starts something in a repository, and a change of how a session
    is reached are events of the root log, written before the event of the
    unit. A crash between the two leaves a session or a repository that is
    known and has done nothing.
  - A reply that a command prints for the session that holds the unit
    is read by an event after the print
    ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). A
    command that is killed between the two leaves the reply as it was.
- **The state of a unit follows from its own log.** What happens to a
  unit is an event of that unit, also where another thing caused it.
  A session holds one unit at a time
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
  - Where a session takes another unit, the unit that it held gets
    the event that it was let go, and after that the other unit gets
    the event that binds it. Where the server ends between the two, the
    session holds no unit, and the command, which got no answer, is
    run again.
  - A session that is cleared is one event of the root log,
    and then one event in the log of the unit that it held, which
    binds that unit to the session that follows. Where the server ends
    in between, it writes that event at its next start, where the
    earlier session held the unit at the time of the clear and still
    holds it.

  So the folder of a unit says who held it at every moment.

- **An event has an id**, a UUID version 7, which the server makes from
  the event's time. The order of the events of one log is the order of
  its lines. Across logs only the time in the id orders, to the
  millisecond. A run is named by the id of the event that started it
  (owner, 2026-12-11). In the code each kind of id has a type of its own,
  so a run's id is a `RunId` and no other event's id can stand for a run.
  The owner's words are "nowhere in the code should an event id be reused
  for, say, a run id or any type of other id" (owner, 2026-12-22).
- **A unit's number comes from what is on the disk, and an event, a
  message and a reply have an id.** The server is the only writer of a
  data folder:
  - A unit's number is the next free folder below `work_units/`, from the
    number after the highest unit that the state knows, and making that
    folder gives the number. Making a folder that exists fails, so no two
    units share one.
  - A message and a reply each have an id, a UUID version 7 in its usual
    text form, as an event has. The server makes it when it takes the
    post or the reply, so it keeps no count and finds none at a start
    (owner, 2026-12-11).

  The owner proposed the unit's number from its folder: "you can just
  create a directory and derive the next number from that" (owner,
  2026-12-09). What the number from the folder costs: a number
  can be given again after the folder that held the highest one was
  deleted by hand.

### The server

- **Only the server writes a log**, and one change at a time per log,
  through the log's writer task
  ([0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)). For
  each command and each request of a page it checks what is asked against
  the state in its memory, writes the event, has the projection of that
  log read the new line into the state, and tells the open pages
  ([0009](0009-pages-are-rendered-on-the-server.md)). Nothing changes the
  state in another way.
- **An event is written when it is on the disk, and only then does the
  server answer.** The server does this in order. The request checks the command
  through a query to the log's projection, before it sends the write to the
  log's writer
  ([0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)). Each
  file that the event names is then put on the disk, with the folder that holds it, also a log's own
  folder when the log is new. Then the writer appends the whole line with
  its line feed, goes on where the system wrote only a part, has the
  system write the log to the disk, and publishes how far the log is
  synced. Then the projection of the log reads the line and applies the
  event, and the server answers. So "sent" on the owner's page means that
  the reply is on the disk. A reply is leased to an adapter only after
  that.
- **Where a write or its sync fails**, the log's writer truncates the log
  to the offset that was last synced, in the same blocking call, before it
  answers, because after a failed sync only that offset is known to be on the
  disk. Where that truncation fails, the writer takes no further event for
  the log until a truncation at its next event succeeds, and at the stop it
  tries the truncation once more and names the log in a warning where it
  fails. So a line of the failed write stays on the disk only for the time
  of that call, or, where the truncation failed, until the log's next event
  or the stop.
  A kill, a closed console or a crash in that time leaves it without a
  warning, and the next start reads that whole line as an event. A send
  that is repeated then finds it by the idempotency key of its form, or finds none,
  and the server takes it as a new send.
- **Applying an event does nothing but change the state.** It writes no
  file, answers nobody and leases nothing to an adapter. The check of a
  command, the files, the answer and the delivery stand outside it.
- **The state is a projection of the logs.** Each log has a cursor,
  which knows how far its state has read the log. A read takes the whole
  lines after the cursor's offset from the log's file, applies each event
  through the one function that applies an event, and moves the cursor
  past them. At its start the server catches each log's cursor up from the
  first line of the log. It opens a log for writes only once its cursor
  has caught up, and it binds no address and takes no command until every
  cursor has caught up.
  After an append the same read takes the new line, so every event
  reaches the state from its log on the disk, and the code that replays
  runs at every start and at every write (owner, 2026-12-14). A fix of
  the function that applies an event reaches every unit at the next
  start. It finds a log only where a unit's folder lies, and never
  inside a folder of versions. It reads the root log first and then each
  unit's log, one after another, and no log refers to an event of
  another (owner, 2026-12-11). A unit's log that cannot be read at all
  damages its unit as a line that cannot be read does. A unit's folder that holds no log, or a log without the
  event that starts the unit, is no unit, and the server prints a
  warning that names it (owner, 2026-12-11 and 2026-12-12). The start has
  an order:
  it reads and checks each log, builds the state, writes the events that
  a cleared session still owes and applies the files of the adapters
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)), and
  only then leases a reply to an adapter. A second start on the same files
  writes no new event.
- **What the state holds** is where each unit and work item stands, the runs,
  the messages and replies of each unit and what is open, which
  session holds each unit, and what is on its way to a session.
- **What is in memory alone:** whether a session lives right now, a reply
  that was leased to an adapter and not yet reported, that a session whose
  agent refused a reply has run a command again, which lets the reply be
  leased to it again
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)), the open
  streams of pages and the waiting requests. After a restart every session
  is `unknown`, every leased reply is queued, and a refused reply waits again
  for its session.
- **The end of a log that has no line feed**, because the server ended
  while it wrote, is truncated off the file at the next start, and the server
  says where and how much. Any line that ends with its line feed and
  cannot be read, also the last one, makes its unit unreadable:
  the server names the file and the line, shows the unit as damaged,
  takes no command for it, and serves the others. A line of the root
  log that cannot be read keeps the server from starting. A log with a line that cannot be read is left as it was found, its
  unfinished end included, so that whoever repairs it sees what the crash
  left.
- **A read is never an event.** A page that is opened, a command that
  views, and the save of a draft write no line. Where the print of a
  command delivers a reply, the delivery is an event, as every delivery is, and the
  view is none.
- **A log is never written again.** An event stays as it was written,
  with the version of its kind. The owner picked "Never rewritten": "We'll need to add proper versioning, and old events
  are 'upgraded' to new events by some kind of versioning adapter. Ie all
  projections etc assume the latest version, and in the data layer, where
  events are read, old version events are transparently reinterpreted to
  new version events" (owner, 2026-12-09). Until the new katai replaces
  the first one, version 1 of a kind may change without a new version,
  and a log of an earlier build need not read in a later one (owner,
  2026-12-11).
  - **Where the server reads an event, an upcaster turns an older version
    into the newest one.** The upcaster is what the owner called a
    versioning adapter. Each older version of a kind is a type of its
    own, frozen as it was written, and one conversion turns each version
    into the next (owner, 2026-12-14). The upcaster runs them one after
    another, so an event that is three versions old is read as well. A
    chain that skips a version does not build. Everything above that
    reads only the newest version: the function that applies an event,
    the state and the pages.
  - The upcaster runs at every start, because the server reads every log.
    So the code for an old version is run for as long as a log holds such
    an event. The change that gives a kind a new version brings a test
    that reads a log of each of its versions. The test of the
    upcaster itself uses a kind with three versions that exists only in
    the tests and is no case of the closed list of kinds. It reads a log
    of that kind line by line and calls the upcaster directly, which the
    read of every kind of the list calls too (owner, 2026-12-14).
  - A release that renames a step leaves the old name in the logs. The
    trail of a run of last year shows the step as it was called then,
    and the upcaster gives a run that still stands at that step the step
    that follows it now.
  - A server that reads a version newer than it knows does not start, and
    names the file and the line. A step back to an older katai works for
    as long as the logs hold no event that the older one does not know.

### No state is written beside the logs

- **The logs are the only state on disk.** No file beside a log holds the
  state written out, for a unit or for a list of units. A person or a
  session reads where a unit stands with `katai unit view`, and which
  unit a folder holds with `katai unit list`, both from the state in
  the server's memory (owner, 2026-12-14).

### The files

- **What a stage or a reader writes for a unit is an artifact.** An
  artifact is a file of any kind, and most are Markdown. The brief, the
  plans, the review of each pull request, the candidate lessons, the
  lessons and the tasks and answers of the readers are artifacts. They lie
  in the folder `artifacts/` of the unit, with the readers' files in
  `artifacts/checks/` (owner, 2026-12-22). A message that a session posted
  is no artifact, and it lies in `messages/`. A unit keeps every artifact,
  and no stage deletes one.
- **An artifact has one path for the life of the unit.** Every stage reads
  and changes it there, and an agent gives no version a name. Only katai
  writes to `versions/`.
- **The folder `artifacts/` is open to every stage** (owner, 2026-12-18). A
  stage has to write its required output, which the stages document gives
  as its "Output" ([stages.md](../stages.md)), and may write any other
  file there. Every later stage may read and change every artifact, also
  one that an earlier stage wrote. A posted message, a kept version and the
  log are not changed. The program tracks every file of the folder and has
  no list of names.
- **The event of a step says how every artifact stood, and not who changed
  one.** The owner or a second session can edit an artifact between two
  calls, and the program cannot tell who did (owner, 2026-12-22).
- **A unit's folder is its number, for life.** It lies below the folder
  of its repository, as `<data>/repos/feed-518cce/work_units/0041/`, and it
  is made with the unit and never moved or renamed. There is no
  other folder for a unit or for a run. The owner picked the folders by
  repository and the number: "let's go for the number" (owner,
  2026-12-09).
- **No path holds a name.** A unit has a title
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)), which the
  owner can change, and the title stands in the unit's log and in no
  folder's name. So a rename moves nothing, and a path that katai printed
  works for good. The tools that the owner compared keep it the same way:
  each names what it stores by an id, and keeps the name as data inside.
- **Every unit's folder has the same layout**: `events.jsonl`,
  `messages/` with the documents and the replies, `drafts/`, `artifacts/`
  and `versions/`. Only a stage writes artifacts, so a unit in which no stage
  ran has no folder `artifacts/` and no folder `versions/`. The file with the
  repository state of a run, which is described below, is no artifact,
  because katai writes it, and it lies outside `artifacts/`.
- **A file that an event names is on the disk before the event.** The
  document of a message, the text of each of its embeds and the bytes of
  a figure are files beside each other, and the event of the post names
  them, each with its size and a digest of its bytes. The server has the
  system write each file and its folder to the disk before it appends the
  event. An event names the files that it brings, which the server writes
  for it. The event of a step also names the kept copy of each artifact
  that did not change, which an earlier event brought (owner, 2026-12-22).
  A file that an event brings is written only where nothing lies, so no
  event replaces the file of another, or the log.
  When the server reads a log, it looks whether each named file is there
  and compares neither its size nor its digest. A file that is gone is
  named with its event, and the event stands (owner, 2026-12-11). Before
  it draws a message or checks an approval against it, the
  server holds the file against its digest. A file that differs, as after
  a part of a folder was put back from an older copy, is named as damaged
  with its event, and only what needs that file stops. A file whose event
  was never written is named by nothing. Such a file keeps its name. Each
  post has a new id, so no later post gets a file of the same name.
- **The owner's reply to a message is also written as a Markdown file**
  into `messages/` of the unit's folder, beside the document as he saw
  it. The event holds the typed reply that the program acts on. The file
  holds the same reply as text, for the retrospective's reader and for a
  search across units. The file is derived, so the event does not name it
  under `files`: the server writes it after the
  event, from the event and the message, with the same code that makes
  the text that is pushed to a session. At its start it writes the file
  of each reply again where the file is missing or differs.
  Each reply is a file of its own, named by its id, as `r-<id>.md` beside
  the message's `m-<id>-<name>.md`, where the name is the one of the
  posted document, as `plan-review`. So a second reply to one message
  and the owner's own words in a unit have files too. The reply's event
  names the message that it answers.
- **A draft of the owner's reply is a file of its own**, in `drafts/` of
  the unit's folder, named by what it answers: a message, or the unit
  itself for words that he writes unasked. It is written whole at each
  save with its revision and the idempotency key of its form. It is no event. The
  server removes it after the event of the reply, and at its start it
  removes each draft whose idempotency key a sent reply holds. A draft is never
  moved: the form of a message that has no draft shows the draft of the
  nearest message before it in its chain of revisions that has one, with
  each pick and each comment carried through every revision in between
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). The form
  carries the idempotency key of that draft, so the send removes that
  draft as well as its own.
- **A file that the program writes is written whole or not at all.** It
  writes a file beside its target path and renames it, so no reader meets half
  a reply. A log is the one file that it appends to. A file that is read,
  changed and written back is changed under a lock. The change takes
  the operating system's lock on a lock file beside the file, which is
  named after the file with `.lock` added and is never removed. The change
  holds the lock from before its read until after its rename, and the
  system gives it back when the process ends. So two processes
  that change one file do not lose each other's change. One utility of
  the folders code does this, and it is the way to change such a file
  (owner, 2026-12-11). A read that no write follows takes no lock and
  looks at none, because the file is replaced by a rename and is never
  half written (owner, 2026-12-11).
- **A repository is known by the folder of its main checkout alone.** The
  owner's words are "We use directories as identifiers, just like Claude
  Code and Plannotator do" (owner, 2026-12-23). Two clones of one project
  are two repositories, and the remote plays no part (owner, 2026-12-23).
  Its folder in the data folder is named once, at the first call that
  starts something in it, by the name of the main checkout's folder and the
  first six characters of the SHA-256 of that checkout's path, as
  `repos/feed-518cce/`. The owner picked that form from another tool
  (owner, 2026-12-09). So the name is readable, and a search for `518cce`
  finds one repository. Only two repositories whose checkouts have folders
  of one name could share a folder, with a chance of one in sixteen
  million. The event of the repository keeps the folder's name. Two paths
  that differ only in case are one repository. The folder keeps the
  name that the first spelling gave it, also where a later call spells the
  path in another case. A request looks for the
  repository before it records it. Two requests at one moment may write two
  events, and the first one counts (owner, 2026-12-24). A request that is
  tried again after a failed read can also write a second event. A command
  that only reads records no repository. A folder that is no
  repository gets a name of the same form, from its own path. A linked worktree
  names the repository of its main checkout. A repository without a main
  checkout, such as a bare clone with linked worktrees, is refused with one
  line (owner, 2026-12-23). `git init --separate-git-dir` can put the git
  folder outside the main checkout. A linked worktree of such a repository
  is refused too, because git does not know the main checkout there. Where
  the split-off folder is named `.git`, git takes the folder around it for
  the main checkout, and katai follows git.
- **Each version of an artifact that stood at a step or at a post is kept
  as a file.** Before each step that writes an event, and before each post
  of a message of a stage, the server looks at every artifact of the unit.
  A post outside a stage keeps none, because only a stage writes artifacts.
  The server keeps a copy of each
  one that changed since the last event that named the artifacts, so
  neither a session nor a list in the program has to name the file (owner,
  2026-12-22).
  - The copies of one artifact lie in one folder, as
    `versions/<path of the artifact>/<id>.<extension>` (owner,
    2026-12-22). The id is a UUID version 7 of a type of its own, so a
    listing of the folder shows how the artifact changed over time. Each
    copy gets a new id, so a copy that a crash left never blocks a retry.
  - The server collects the versions first and then appends the event with
    them. The append writes the new copies as it writes every file that an
    event brings (owner, 2026-12-22).
  - The event names a copy of every artifact in its list of files, each
    with its digest, and the path of a copy says which artifact it is of.
    So what a message showed is read from its event, an artifact that was
    not there is not in the list, and nothing is found by searching back
    through the log
    ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
  - The server reads an artifact once, and takes its digest and its copy
    from the same bytes. An artifact that is deleted while the server looks
    is not in the list, because editors make files that live for a moment
    (owner, 2026-12-22).
  - A symbolic link in `artifacts/` is no artifact. It has no version and
    gives no error, because an error for it is more code than the case is
    worth (owner, 2026-12-22). An artifact that cannot be
    read, or whose name a log cannot hold, such as one with a colon, fails
    the call with its path. If it were passed over, it would have no
    history, and nothing would say so.
  - A text that was written over between two calls is not kept. The text
    that a check reads is the exception, because the command that prepares
    the check saves it (owner, 2026-12-22).
  - A copy that no event names, because the server ended in between, is
    left and counts for nothing. The next call compares with what the last
    event named.
- **What a command reads from git and GitHub is the repository state of a
  run**, kept as a file of the run from its first call, which the step's
  event names, and read
  again at the steps that judge a pull request. It is derived, and the
  page that shows it says when it was read. A read that failed is kept as
  failed with its
  reason, such as a fetch that the sandbox or the network refused, and no
  step takes it for an empty answer. The step that lands a pull request
  reads it again first, so a run that ended after the merge and before its
  next call goes on from a pull request that reads as merged.
- **What a user sets is a key of the settings file**
  ([0007](0007-one-server-per-user-is-started-by-the-user.md)),
  also a setting of the user that a stage reads, such as the model of
  each subagent's role. A setting has one of four scopes, and the settings
  file holds the settings of the user's scope. Record
  [0019](0019-a-setting-has-a-scope.md) holds the other three scopes: the
  repository, the unit and the work item. The server writes the file, so a
  command in a sandbox can set a key.

### What the events say

- **The status of a work item is in the event of the step that earns it,
  and no line of its plan holds it.** A work
  item is the piece of a unit that gets one plan, one branch and one pull
  request, and its ticket is its entry in the tracker (owner, 2026-12-17).
  A work item is `draft`, `approved`, `reviewed` or `merged`, a brief
  `seeded` or `planned`, and the lessons `waiting` or `recorded`, each
  at the step that the stages document names ([stages.md](../stages.md)).
  A work item has no status before the plan stage reaches the step that
  writes its plan. The program writes the status in the event of the step
  that earns it. Once the stages ask on the web
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
  it writes `approved` and `reviewed` only
  where, for the unit's run of that stage, the latest message of the review
  that the step asked for holds the owner's approval
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). No session
  edits a status. Where a status is wrong, the owner sets it in a terminal
  with `katai state set`, which is an event too. That command refuses to
  run where its environment names a session of an agent, which keeps a
  session from using it by mistake.
- **A run is found by its unit and its stage.** A call that names a unit
  with `--unit` reaches the run of that unit's stage. A unit is named by
  its number, which it has from its first command. The session names it,
  and katai picks none
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  Every command that a step prints names it by that number, `--unit 41`,
  so a session that worked on two seeds reaches each, and so does a session
  that follows another after a clear. The seed's `start` without `--unit`
  is what `katai-start` runs. It starts a run and makes
  the unit at once, with a number and no title, and the session
  titles it at the step where the work is understood
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)). A seed whose
  run ends without a brief keeps its unit and its number, and the
  program archives the unit when the run ends (owner, 2026-12-20). The
  unit then stands only among the archived units, until the owner
  takes it back. `setup` typed alone, which means that the owner typed the
  skill of `setup` and no other stage led to it, makes a unit in the
  same way, and the program archives it when its run ends (owner,
  2026-12-20). That unit holds no work item. A post and a view name it by its
  number with `--unit`, and a `start` that names it is refused, as below. A seed run without a brief, and a run of
  `setup` typed alone, also end before their last step when their session
  starts or picks up another run, as a session does after it was cleared,
  and the program archives their unit (owner, 2026-12-20). Neither run
  ends when the session posts into another unit or when the owner gives
  the session another unit. A seed whose run ended without a brief is no
  work in flight and no unfinished seed. An unfinished seed is a seed run
  without a brief that has not ended. A session takes it up only by `katai
step seed start --unit 41`, and no `start` names it to a session (owner,
  2026-12-22). That command binds the unit to the session that calls and
  prints the replies that wait in it
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)). A `start` of a stage that names the unit of
  `setup` typed alone is refused. A seed's `start` that names an archived
  seed unit without a brief begins a new seed run there and takes the
  unit back from the archived units. A `setup` that
  the `start` of another stage led to runs in that stage's unit. The
  codebase analysis makes no unit and keeps no state (owner,
  2026-12-20). A later stage's `start` without `--unit` is an error of the
  call
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)),
  and katai looks for no unit that waits for that stage (owner,
  2026-12-22). A `start` that names a unit whose run of the stage is not finished
  picks that run up and writes no event that starts a run
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  A number reaches its unit for good. Where the stage cannot run for the
  unit, `start` answers with a refusal, a template that gives the reason
  and names the stage that the unit waits for, as record 0010 says. A call
  that names the step that the run is
  already at, with the same options, prints what the first call printed,
  with the frame where that held it, and writes no event. So a command
  whose answer was lost can be run again. The event of a step says that
  its text was given, and not that a session read it.
- **A unit is bound to one session, and each change of that is an
  event**, with its time and with what made it: a post, the start of a
  stage, the owner's assignment or a clear of the session that held it.
  So the web and the unit's own log can say
  who held a unit when
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **The events are the trail.** What the web shows as the trail of a unit
  is its log, one line of text per event, in the order of its lines
  ([0009](0009-pages-are-rendered-on-the-server.md),
  [0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
- **The lessons keep their header for an analysis across units.** The
  program writes the lines `Unit:`, `Repository:`, `Work items:`,
  `Seeded:`, `Plans approved:`, `Reviewed:` and `Recorded:` from its state
  when `lessons.md` is written, and the line `Messages:` with the file of
  each message of the unit, where the first katai's lessons named the
  conversations of a review channel. The program writes the file with its
  header when the lessons start to wait, and writes the header again when
  they are recorded. The session writes the body below the header, at the
  retrospective's step `record`.
- **A plan's header stays in the plan.** Its lines, such as `Branch:` and
  `Base:`, are what the plan stage decided, and the session writes
  them. The header holds the settings of the work item
  ([0019](0019-a-setting-has-a-scope.md)). One reader in the program checks them, where five scripts each read
  their own set of keys.

## Rejected alternatives

- Two words for one numbered thing: "thread" for the container of the
  messages and the log, and "unit" for a thread that holds work items.
  Rejected by the owner (2026-12-22), who made the unit the one word. What
  he gives up: "unit" no longer means only the work items that the owner
  does in one go.
- A seed's `start` that searches the checkout for an unfinished seed and
  names it to the session. Rejected by the owner (2026-12-22). What he
  gives up: a cleared session no longer learns of the seed that it left,
  unless the owner tells it in words.
- One SQLite database as the truth, with a journal of events beside its
  tables, which was this record's first form. Rejected by the owner, with
  the words above. What it gave: a change of several facts as one
  transaction, a list across every repository as one query, and readers
  beside the writer without a lock of katai's own. The logs give the
  first by one line per event, the second from the state in memory, and
  the third by one server that alone reads and writes. What it cost: a
  state that no editor and no `grep` reads.
- The logs as the truth with a database beside them, which is rebuilt from
  the logs and answers the lists across units. Rejected by the owner's
  pick: the state in memory answers those lists, and a second store would
  have to be kept in step.
- The same events as the rows of one table in a database. Rejected by the
  owner's pick: a person and an agent read lines of JSON with any tool.
- Summaries beside the logs: `work_unit.json` in each unit's folder, with
  the unit as it stands, and `work_units.jsonl` beside each folder
  `work_units/`, with one line per unit, which the server would write
  after each event and at each start and never read. The owner had asked
  for "metadata next to the events, I think, for quick inspection" and
  "some overall index of historical threads" (owner, 2026-12-08), and
  this record held them for some days. Rejected by the owner
  (2026-12-14), who expects every reader to go through the `katai`
  command: `work_units.jsonl` follows from the files `work_unit.json`, and a
  summary is wrong exactly when the state that it writes out has a fault,
  which is when someone reads beside the server. Because they would be
  written again at each start, they can come later without a migration.
- A server that starts from a copy of the state written beside the logs,
  and reads a log only when its unit is opened or the copy is behind
  its log. It starts faster with many units. Rejected by the owner: a
  copy that a build with a fault wrote would stay wrong until it is built
  again, and the read of every log is fast enough. It comes back with a
  start that he finds slow.
- A folder that carries the unit's name and is renamed when the name
  comes or changes, as `work_units/0041-feed-paging/`. An earlier form of
  this record renamed the folder of a seed's run to the folder of its
  unit. Rejected by the owner after he weighed it: a name comes in the
  middle of a seed, when a session and its subagents hold the folder's
  path, and a rename by the owner can meet a session at work. The server
  knows that a session works only in Claude Code, so it could not refuse
  such a rename for both agents.
- Links by name beside the folders, as `by-name/0041-feed-paging`, which
  the owner picked first and this record held for some hours. Rejected by
  him: they rest on what a filesystem offers, which differs on Windows,
  and `katai unit list` already says the same.
- A file per name that points to the folder. Rejected: it repeats what
  `katai unit list` says.
- A random short id for a unit, as `7c3f9a`. It is found by a search
  and needs no counting. Rejected by the owner, who picked
  the number: the folders then sort by age.
- A unit that is named by its first command, so that the folder has its
  name from the start. Rejected by the owner: "someone could say 'ticket
  1234' which isn't known to the agent then, and it would have a much
  better name if it's one or two steps further in the process" (owner,
  2026-12-09).
- A repository's folder by its host, owner and name, as
  `repos/github.com/acme/feed/`, which this record held. Rejected by the
  owner for the form above. A remote name that is used again would have
  put two repositories into one folder.
- One folder for all units of all repositories. Rejected by the owner:
  "We would organize things per project / repo anyway".
- One log for everything. Rejected: a unit's history would not lie in the
  unit's folder, and a damaged line would stop every unit.
- Files alone, with status lines and one JSON file per message, as the first
  katai and its first design of a server had it. Rejected: several sessions
  and the server would write the same files, and a status that a session
  edits by hand is a status that the program cannot trust. What the owner
  gives up: the state of a work item no longer shows when he opens its plan.
- Differences of a projection sent to the browser, as the earlier program
  had it. Rejected: the browser would hold the state a second time. A page
  asks the server for its changed part again.
- A read as an event, as the earlier program had it. Rejected: it is what
  made every page a case of the fold there.
- A release that writes every log again in the newest form, which this
  record held. Rejected by the owner after Codex's attack: a renamed step
  would change what the logs of finished runs say happened, and a step
  back to the older katai would lose every reply since.
- A function that applies events which itself knows the events of an
  earlier version. Rejected: in the earlier program such cases stayed in
  the fold and nothing ran them. The upcaster stands below the fold and
  runs at every start.
- Conversions that rewrite the JSON object of a line's data, with a type
  only for the newest version. Rejected by the owner (2026-12-14), who
  picked typed versions because they "fully leverages rust's typechecks".
- The test kind as a case of the closed list of kinds, compiled in test
  builds only, so that the test reads it through the read of a line.
  Rejected by the owner (2026-12-14): the test kind stays "scoped to the
  tests only, no pollution of global namespaces".
- A clear of a session as one event, with the units that follow it
  worked out from the order of the numbers, which this record held for an
  hour. Rejected after an attack: the log of a unit would not say who
  held it after a clear.
- Numbers that an event of the root log reserves ahead, in
  blocks, so that none is ever given twice, which this record held after
  Codex's attack on a number that was one more than the highest in the
  logs: a line that cannot be read hid the numbers behind it. Rejected by
  the owner for the folders and the file names, which stay readable
  where a log is damaged (2026-12-09). What reserved blocks closed and
  this does not: a number that comes back after a folder was moved away.
- The versions of a unit's files inside the events. Rejected: a reader is
  a subagent that opens files by their paths.
- A file that is read, changed and written back without a lock. Rejected
  by the owner (2026-12-11): two processes that both read and then both
  rename lose one change.
- A lock that is the existence of a file. Rejected by the session, because
  a crash leaves the file and the next change then waits for ever.
- A function that takes the change as a closure, in place of a value that
  holds the lock. Rejected by the session, because it needs an error type
  that wraps the caller's.
- A lock file beside a link, where the file that changes is reached
  through one. Rejected by the session, because two links to one file
  would not exclude each other.
- A crate for file locks. Rejected by the session, because the standard
  library has the lock.
- A number `seq` that counts across all logs, which this record held.
  Rejected by the owner (2026-12-11): a start would have to find the
  highest number in every log before the first event, and "I don't like
  to have to manage state when I don't really need to". What it gave: a
  strict order of two events in two units.
- A position that each line stores beside its id. Rejected by the owner's
  pick (2026-12-11): the line's place in the file already is its
  position.
- The files of an event as fields of each kind. Rejected by the owner's
  pick of one list for every event (2026-12-11).
- A flat line with every field at the top, which this record held.
  Rejected by the owner's pick of `meta` and `data` (2026-12-11): a
  kind's field could take the name of one that katai adds.
- A line that names no unit, because its folder does. Rejected by the
  owner (2026-12-11), who wants an event to "describe itself, fully".
- A number for each message and each reply, counted from the names of
  their files, which this record held. Rejected by the owner
  (2026-12-11): "it means we need to keep track of some counter
  separately, and I don't like to have to manage state when I don't
  really need to". What the owner gives up: a short number to read.
- A reply's file named by its id and the id of its message. Rejected by
  the session: the name would repeat what the reply's event says, in 83
  characters.
- The `chrono` crate for the time, which the owner picked first
  (2026-12-11). Rejected by the owner (2026-12-12): the advisory database
  of Rust lists it as unmaintained (RUSTSEC-2026-0543), and the check of
  the dependencies in CI refuses it. What the owner gives up: the most
  used time crate of Rust.
- A start that reads every log once, and a write that applies its event
  to the state beside the append, which this record held. Rejected by the
  owner (2026-12-14): two paths lead into the state.
- The key `katai` for katai's version under `meta`, with the field
  `katai_version` in the program mapped onto it. Rejected by the owner
  (2026-12-16): one name with no mapping.
- "Issue" for the piece of a unit that gets one plan and one pull request,
  and "item" for its entry in the tracker. Rejected by the owner on
  2026-12-17: "i don't think that's particularly the right term, because
  other systems may call it ticket".
- "Pull request", "change" and "changeset" for the piece. Rejected by the
  owner on 2026-12-17: a change would be smaller than a changeset, and a
  changeset "conflicts with commit". The owner gave no reason against "pull
  request".
- "Topic", "increment" and "slice". Rejected by the owner on 2026-12-17 as
  not the right words, with no further reason.
- "Work package", "task" and "plan". Rejected by the owner on 2026-12-17:
  the first "feels weird", a task "is too ambiguous", and a plan "is only a
  certain phase".
- The event of an invoked step holds only the options that the session
  reported in its call. Rejected by the owner (2026-12-22). The values
  that a stage derives are then in no event, and a restart cannot restore
  a run from the log alone.
- The event of an invoked step holds only the values that the run keeps
  after the step. Rejected by the owner (2026-12-22). The log then never
  shows what a session passed for a single call.
- An event of its own for a work item that joins the unit, which this
  record held. Rejected by the owner (2026-12-22), who picked "The whole
  list, inside the step's event". A crash between the event of the step and
  the event of the work item leaves the first without the second.
- A list of only what changed about the work items. Rejected by the owner
  with the same pick. Dropping a work item and changing the order would each
  need a field.
- A time beside each status in the list. Rejected by the session, because
  the log already has the time of each event, and the two could differ.
- A folder of versions per step, `versions/<number>-<stage>-<step>/`, which
  this record held. Rejected by the owner (2026-12-22), because it spreads
  the history of one artifact over many folders.
- The artifacts directly in the unit's folder, which this record held.
  Rejected by the owner (2026-12-22), because katai would keep a list of
  its own files to pass over, which the owner called fragile.
- A fixed list of artifacts in the program. Rejected by the owner
  (2026-12-22), who picked "katai finds what changed". A file outside the
  list has no history.
- A command by which a session posts each file. Rejected by the owner with
  the same pick, although "only officially posted files" was the owner's
  first direction. A file that a session forgets to post has no history.
  What the owner gives up is a clear mark of what is official.
- Git below the unit's folder. Rejected by the owner with the same pick.
  Plain files give the same diffs, and katai would have to guard against
  the user's git settings and stale locks.
- An overlay filesystem. Rejected by the owner with the same pick, because
  it is tied to one operating system.
- A collection of the versions inside the write of the log, which would
  keep two calls at one moment from copying one artifact twice. Rejected by
  the owner (2026-12-22): "writing an event should only write an event, not
  do anything else".
- An error for a link in `artifacts/`, a rule for names that start with a
  dot, and a report that names a missing copy once. Rejected by the owner
  (2026-12-22), because each is more code than its case is worth.
- A list of the artifacts as a field of the step's event. Rejected by the
  owner (2026-12-22), because an event has one list of files.
- A watch of the folder `artifacts/`, which would also keep a text that is
  written over between two calls. Rejected because it would keep
  half-written texts, and because it needs a process that never misses an
  event.
- The word "assets" or "documents" for the files that the stages write.
  Rejected for "artifacts" (2026-12-22), because assets usually means files
  that a program ships with, and documents suggests text only.
- The folder of a bare clone in place of the main checkout. Rejected by the
  owner (2026-12-23), who wants support for such a repository later. The
  repository's settings would lie among git's own files.
- A repository that is found by its remote where its folder is not known,
  which this record held. It kept the units of a checkout that was moved.
  Rejected by the owner (2026-12-23): "Directories are the identifier,
  don't complicate things". What the owner gives up: a moved folder starts
  with no units.

## Consequences

- A repository whose folder is moved, or renamed by more than the case of
  its letters, starts with no units and counts from 1. Its old units stay
  under the old name and come back when the folder is moved back. A command
  that takes over the units of a moved folder can be added when someone
  needs it.
- Another project that is cloned to a known path takes over the units of
  that path.
- A user who works only in linked worktrees of a bare clone cannot use
  katai. Issue #191 holds what has to be decided to support it. A user who
  sets `safe.bareRepository=explicit` sees git's own refusal in place of
  katai's line.
- A repository whose git folder was split off to a folder named `.git` gets
  two names, one from its main checkout and one from a linked worktree. The
  two count as two repositories, so neither shows the units of the other.
- The read of a checkout needs git 2.31 or newer.
- The program lists units only below `work_units/` and knows no kind
  `thread_started`, so a data folder that holds `threads/` or such a line
  is not read. No release of katai wrote one, and nothing migrates it.
- A log that names the key `katai` under `meta` does not read, which no
  user meets yet.
- The folder of a unit holds its whole history: its artifacts, each
  version of them, the owner's replies as text, and the log of what
  happened. A person, a session and the retrospective read it with any tool.
- The form of an event is read by more than the program. A session that
  reads a log by itself depends on that form, and a release can change
  it. The skills name the commands that view a unit as the way to read
  it, and the log as what is there beside them.
- The server reads every log at each start, and holds the state of every
  unit in memory. A scratch run read 1,000 logs of 150 events each,
  58 MB, in 0.29 seconds in Python. That says little about a start as a
  whole. The work item that builds the server measures it in Rust: the walk
  of the folders, the typed events, the state, the memory at its peak,
  and a post and a reply on a disk that is slow to sync.
- Every event waits for the disk before its answer. A reply and a step
  are as slow as one sync of the disk.
- No list on the web is a query. Each is code over the state in memory.
- A log that someone changes by hand can make its unit unreadable, and
  the server says which line. A wrong state is still repaired with
  `katai state set`, which appends an event, and not with an editor.
- A lost log loses what happened in its unit, while the artifacts and
  the text of every answer stay in the folder. A backup of `<data>` holds
  everything.
- One server at a time may write a data folder, which its lock keeps
  ([0007](0007-one-server-per-user-is-started-by-the-user.md)).
  A second server on the same folder would append to the same logs, and
  neither state would hold the other's events.
- A lock file stays beside each file that is changed under a lock, as
  `config.yaml.lock` beside the settings file. A program that is not
  katai, such as an editor, takes no lock, so what it saves while katai
  changes the file can be lost.
- A command that views is no event, so the logs do not say that a session
  only looked.
- A unit's folder that is deleted by hand can give its number to a new
  unit, and a number alone then no longer says which unit is meant.
  The id of an event or of a message is never given twice.
- The id of a message has 36 characters. The server writes the files of
  the messages, and a session reaches a message through a command that
  katai printed with the id, so nobody types one.
- The server keeps the log of every unit that is not archived, one open
  file each (owner, 2026-12-12). A process on macOS may hold 256 files by
  default, so a data folder near 250 units brings back a server that
  raises that limit at its start or closes the logs of idle units. Each
  seed that ends without work adds a unit and its log. The program
  archives that unit, and no decision says whether the server keeps the
  log of an archived unit open. Where it does, such seeds bring that
  limit nearer.
- Two events of one millisecond in two logs have no order, and a clock
  that steps back orders a later event first. Where a rule asks which of
  two events in two logs came first, as
  [0006](0006-katai-identifies-each-session-and-reaches-it.md) does for a
  session that is cleared, it reads the times of the two ids.
- A unit's folder that is moved by hand to another number cannot be
  read, because its lines name the unit.
- The list of every artifact grows with the unit and stands in the event of
  every step, and a start reads all of these events. If the owner finds a
  start slow, an event can leave the list out where nothing changed.
- A copy that someone deletes by hand is reported at each start once per
  event that names it, and no step makes it again.
- Two calls of one unit at one moment may copy one artifact twice. Where
  someone edits the artifact between the two and the later call is recorded
  first, the last event names the older text. The next step names the newer
  text again, and no text is lost.
- A clock that steps back puts two copies of an artifact in the wrong order
  in a listing.
- The id in the name of a copy takes 36 bytes, so an artifact whose
  extension has more than about 200 bytes cannot be copied, and the append
  fails with the path of the copy.
- The tests of the log run on real files in a temporary folder, and
  curated logs in the repository show the named cases, such as a log that
  was truncated in the middle of a line (owner, 2026-12-11). A write or a sync
  that fails while the program runs has no test (owner, 2026-12-11).
- **A copy of the data folder is right only where nothing wrote while it
  was made**: the server stopped and no session at work, or a snapshot of
  the filesystem. A copy of a running folder can hold an event without
  its file. The settings lie in another folder and are copied apart, and
  so is a worktree with work that is not committed. `server.json`,
  `install.json`, the files of the adapters and how a session is reached
  belong to the machine, so a copy on a second machine is for reading,
  and a server there reaches no session of the first.
- The data folder lies on a disk of the machine. A lock that is not seen
  by a second machine, as on some shared filesystems, and a rename that
  is no single step are not supported, and the server does not fall back
  to a copy.
- **On Windows** a log is the same file as on every other system: a line
  ends with a line feed alone, and a path that an event names has forward
  slashes. A rename onto a file that another program holds open fails on
  Windows. A file that is written beside its target path and renamed, such as
  the settings file, is therefore not written where the rename failed,
  and the change that wrote it fails. A log is never renamed. A test that
  holds a file open and renames onto it runs on Windows in CI.
- The frozen type of each old version of a kind, and its conversion into
  the next version, stay in the program for as long as a log may hold
  such an event, which is for good.
- A unit that the owner or the program archived keeps its log, its
  artifacts and what
  is on its way to a session
  ([0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).
  Nothing removes a unit's folder.
- The record of the first katai on status lines ends, and so does the sentence
  of each frame that tells a session to edit a status. The owner decided
  status lines one day before this record, against reading the stage from
  which files exist, and approved the exact header lines of the
  lessons. This record moves the states out of the files and
  renames one of those lines, `Review channel:`, to `Messages:`. Asked, he
  picked the program as the home of the state (owner, 2026-12-08).
- The folders of units are numbers. Someone who lists a repository's
  folder sees numbers, and `katai unit list` says which number is which
  unit. Nothing in the storage rests on a link or on another feature of
  one filesystem.
- Two seeds in one checkout each have a unit and a run of their own,
  where the first katai's second seed overwrote the first one's run file.
- A Codex session that was cleared in the middle of a seed has a new id
  that the program cannot tie to the old one. Its `start` without `--unit`
  makes a new seed unit, and katai names no unfinished seed to it (owner,
  2026-12-22). The session takes the old seed up only by `katai step seed
start --unit 41`, with a number that it was given or that it found in
  `katai unit list` from the owner's words. Taking it up ends the new seed
  run, and the program archives that run's unit. Without the number the old
  seed stays, with its replies waiting, until a session takes it up or the
  owner archives it. A `setup` typed alone that such a session left stays
  until the owner archives its unit.
- A session can still write a state on purpose, with `katai state set` in
  an environment that it emptied.
- A run no longer belongs to a checkout's path alone. Two sessions that call
  steps of one unit write one run, and each event names the session that
  called. The program cannot tell a late command of an earlier visit of
  a step from a command of the visit that runs, so two such sessions can
  cross, as two sessions of one stage did in the first katai.
- A message that was posted outside a stage and whose answer was lost on
  the way to the command is posted a second time when the session runs the
  command again, and the owner sees two. A post of a stage that is run
  again stays one message
  ([0008](0008-a-document-is-markdown-with-marked-parts.md)).
- The program checks the options of a step's call by their types. It still
  trusts the session on how a step ended, because the step that the next
  call names is the session's report.
- A value can stand in several events, such as the stage of a run, and no
  check holds the copies equal. The state takes the stage of the event
  that started the run.
- A step that changes one work item repeats all the others in its event. A
  work item that a later list leaves out is gone from the state, and only
  the log still shows it.
