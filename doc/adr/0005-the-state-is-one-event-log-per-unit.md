# 0005. The state is one log of events per unit, and there is no database

Date: 2026-12-08

## Context

The first katai kept its state in files. A review and its answer were in no
file at all. Records
[0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)
and
[0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)
say what else it kept.

The program now serves several sessions and a web view at once
([0001](0001-katai-is-one-program-with-a-web-view.md)). The owner's
directions for the state were: "I very much think of a combination of
sqlite + vanilla markdown, but we can also do .json / .jsonl + markdown.
actually, i'm not sure at all", and "I think very much in a 'projection' +
'events' + 'subscribe to projection changes' way", as in an earlier program
of the owner's, of which they add that it "may be complete overkill" and that it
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
(owner, 2026-12-08). They like lines of JSON "because of their simplicity
and agents can analyze them easily for e.g. postmortems".

When the server came to be built, the read model had two ways in. The start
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
rename reaches the code too, they picked "Docs and code" (owner,
2026-12-22). They then had the code and the stored names write it out in
full: "it's not just "unit" it's "work unit", if fully named. just like
"item" is shorthand for "work item"", and picked "Code and stored names"
(owner, 2026-12-22). So the code says `WorkUnit` and `work_unit`, as it
says `WorkItem`, and a bare `Unit` cannot be read as the unit type of the
language. Each command and option that a person or a session types has the
word in full too, such as `--work-unit` and `katai work-unit list` (owner,
2026-12-24). The documents may say "unit" in prose.

## Decision

What happened is an event, and the events are the truth. A text is a file,
and most are Markdown. There is no database.

| What                                                                                                                                 | Who reads it                             | Home                                                                                                  |
| ------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| A text that a session or a reader wrote: the brief, a plan, the review of a pull request, a message for the owner, a reader's answer | a model or a person, as text             | a file in the folder `artifacts/` of the unit, or in `messages/` for a message, and most are Markdown |
| What happened: a step, a post, a reply with what the owner picked, a reply that was delivered or read, a state that was reached      | the program, and a model or a person too | one line of the log of its unit, `events.jsonl` in the folder of that unit                            |
| What the owner replied and remarked, as they would read it back                                                                      | a model or a person, as text             | a Markdown file beside the message, which the program writes from the event                           |
| Where everything stands now                                                                                                          | the program alone                        | the server's memory, which is built from the logs                                                     |

One rule says where a thing goes. A fact of the workflow is an event in
the log of what it belongs to. What someone wrote is a file at a path.
What can be made again is made from those two. And only what may be
forgotten at a restart is in the server's memory alone.

Record
[0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)
says what the folder of a unit holds and when the program writes a file into
it, and record [0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md)
how a file is written.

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
  {"id":"01a2553e-29b8-7...","at":"2026-12-08T10:41:07Z","kind":"message_posted","v":1,"meta":{"work_unit":{"repository_folder_name":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"9b9e...","version":"2.1.345","effort":"medium"},"working_folder":"/Users/a/feed","katai_version":"0.1.0"},"files":[{"path":"messages/m-01a2553e-2010-7...-plan-review.md","size":2140,"sha256":"9f2c..."}],"data":{"run":"01a2553b-1c40-7...","message":"01a2553e-2010-7...","review":"01a2553e-1a90-7...","title":"The cursor of the feed"}}
  {"id":"01a25549-5a80-7...","at":"2026-12-08T10:53:20Z","kind":"reply_sent","v":1,"meta":{"work_unit":{"repository_folder_name":"feed-518cce","number":41},"katai_version":"0.1.0"},"data":{"reply":"01a25549-5698-7...","message":"01a2553e-2010-7...","decision":"approve","answers":[{"item":"cursor","picked":["Opaque token"]}]}}
  {"id":"01a25549-5e68-7...","at":"2026-12-08T10:53:21Z","kind":"reply_delivered","v":1,"meta":{"work_unit":{"repository_folder_name":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"9b9e..."},"katai_version":"0.1.0"},"data":{"reply":"01a25549-5698-7..."}}
  {"id":"01a25549-6a20-7...","at":"2026-12-08T10:53:24Z","kind":"reply_read","v":1,"meta":{"work_unit":{"repository_folder_name":"feed-518cce","number":41},"agent":{"name":"claude-code","session":"9b9e..."},"katai_version":"0.1.0"},"data":{"reply":"01a25549-5698-7..."}}
  ```

- **An event describes itself.** Under `meta`, a line of a unit's log
  names its unit, as the repository's folder name and the unit's
  number. A line names the agent's session that caused the event, where
  one did, with the agent's name and the session's id, and where they are
  known the agent's version, its model and its reasoning effort. It
  names the session's working folder, where one is known, and
  the version of katai that wrote it, under the key `katai_version`
  (owner, 2026-12-11 and 2026-12-16). A line that names an agent always names
  the agent's name and the session's id, and the rest may be absent.
  - An event that names no model or effort says nothing new of them, and the
    read model takes them from the last event of that session that named them.
  - The reasoning effort is one of katai's own scale, `none`, `minimal`,
    `low`, `medium`, `high`, `xhigh` or `max` (owner, 2026-12-12), and
    the adapter of each agent turns the agent's value into it (owner,
    2026-12-11).
  - An event may name its cause under `meta`, in the field `cause`:
    `causation`, the id of the event that it is a direct answer to, and
    `correlation`, the id of the first event of that chain. An event that
    names another as its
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
  each system and below `--home`. Record
  [0023](0023-a-repository-is-known-by-the-folder-of-its-main-worktree.md)
  says how a repository is known and how its folder is named.
- **An event has a kind from a closed list and a type in Rust.** The work
  item that builds each part makes the list exact. What it holds:

  | In the log of          | Events                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
  | ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
  | a unit                 | the unit was made; it got its title, from a session or from the owner; the owner or the program archived it, or the owner or a session took it back; its work was done, so it is finished; a message was posted, with each thing that it asks, what it showed, which message it replaces and the request of a review that it serves; a reply was sent, with the idempotency key of its form, each answer, each comment and its anchors with their places                                                                                                                                                                                                                                                                                                           |
  | a unit, for delivery   | a reply or the notice of an assignment was delivered, with the session and the request that it answers; a reply was read, with the session whose command printed it; a reply was refused; the owner queued a reply again; the unit was bound to a session by a post, a `start`, the owner or a clear, or let go by its session for another unit                                                                                                                                                                                                                                                                                                                                                                                                                    |
  | a unit, for a run      | a run was started, with its stage, its worktree and, for a run of `setup` that the `start` of another stage led to, that stage and the options of its `start`; a step was invoked, with the run and its stage, the step's name, the call that led to the step, the commands to itself that the step printed, the values that the run keeps after the step, the values that held for that call only, the repository state where the call has one, the artifacts as they stood, whether its text held the frame and, where the step changed them, every work item of the unit in landing order, each with its ticket and its status, and the status of the brief or of the lessons that the step earned (owner, 2026-12-22); a run ended, with the run and its stage |
  | a unit, for work items | the owner, or a session on the owner's word, corrected a status with `katai work-unit set-status` or `katai work-item set-status`, with the session where one ran it and with what the correction did to the unit, which is that it finished or reopened it, or neither; a session reported what happened to a work item between two steps, such as a push, with the work item, the commit that it concerns, the check where there is one, and, where readers reported findings on the work item, how many there are and how many are open                                                                                                                                                                                                                         |
  | the root log           | a command started something in a repository for the first time; a session was seen, or the way to reach it or its working folder changed; a session was cleared into another one, compacted, or ended                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

  The kinds that the program has are `repository_seen`,
  `work_unit_started`, `work_unit_acquired`, `work_unit_released`,
  `work_unit_archived`, `work_unit_restored`, `work_unit_finished`,
  `run_started`, `step_invoked`, `run_ended`,
  `work_item_activity_recorded` and `status_corrected`
  (owner, 2026-12-12, for the first two). A repository seen carries the
  name of the repository's folder and the path of its main worktree. A
  unit started carries nothing under `data`,
  because its unit and who started it stand under `meta`. A unit acquired
  carries the session that became its holder, and a unit released carries the
  session that let it go, each as the agent's name and the session's id.
  Record [0022](0022-a-unit-is-held-by-one-session.md) says why the event
  names the holder itself. A unit archived, restored or finished carries
  nothing under `data`. A run started
  carries its stage and its worktree. For a run of `setup` that the `start` of
  another stage led to, it also carries that stage and the options of its
  `start`. A step invoked carries the run, the
  stage, the step's name, the call that led to the step, the values that the
  run keeps after the step
  and, in a field of their own, the values that held for that call only
  (owner, 2026-12-22), and whether its text held the frame, the introduction to
  a run. Each value is text under the name of the key that
  the stage declares for it
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  A run ended carries the run and the stage. The values that the run
  keeps restore a run from its log alone, and the values of the one call
  show what the session passed for that call alone.

  The call is its target, which is `start` or the name of a step, and the text
  of each of its options. The recorded values cannot stand for it, because they
  also hold what earlier calls passed and what the stage derived. A step invoked
  also names each command that the step printed and that leads back to the step
  itself, where it leaves no option to the agent. Record
  [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)
  says how a call is held against both.

  A step invoked also carries what the step changed about the unit: its work
  items and the statuses that it earned. Record
  [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)
  says how. Where the call read git or a code host, or the session handed in the
  state of a pull request, the event also carries the repository state (owner,
  2026-12-24), as record
  [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)
  says. That state holds the time of the read, the pull request of each work
  item with who gave it, and the default branch. A property that nobody asked
  for is left out.

  A work item activity recorded carries the slug of the work item and what
  happened to it outside a step: work on it started, its checks were prepared, an
  answer to a check was submitted, or its branch was pushed. Each of the four
  has the commit that it concerns. No part of the program decides anything from
  this event, so a lost line does no harm.

  A status corrected carries the new status, with whether it is that of the
  brief, of the lessons or of a work item, whose slug it then names. Where the
  correction finished or reopened the unit, the same event says so. Record
  [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)
  says when it does.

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
    ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)). A
    command that is killed between the two leaves the reply as it was.
  - A call of a stage writes an event for each thing that it changes, such as
    the holder of the unit, the start of a run, the step and the end of
    another run. A crash between two of them leaves the written ones true. The
    same call with its `--work-unit`, run again, writes what is missing, except
    a `start` whose unit is finished by then, which is refused
    ([0022](0022-a-unit-is-held-by-one-session.md),
    [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
  - A correction of a status writes the end of each unfinished run of a finished
    unit as an event of its own. A crash before such an event leaves a run
    unfinished in a finished unit, and the same command, run again, ends it
    ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).
- **The read model of a unit follows from its own log.** What happens to a
  unit is an event of that unit, also where another thing caused it, such as
  a session that takes another unit or that is cleared. Record
  [0022](0022-a-unit-is-held-by-one-session.md) says which events a change
  of the holder writes, and in which order.

- **An event has an id**, a UUID version 7, which the server makes from
  the event's time. The order of the events of one log is the order of
  its lines. Across logs only the time in the id orders, to the
  millisecond. A run is named by the id of the event that started it
  (owner, 2026-12-11). In the code each kind of id has a type of its own,
  so a run's id is a `RunId` and no other event's id can stand for a run.
  The owner's words are "nowhere in the code should an event id be reused
  for, say, a run id or any type of other id" (owner, 2026-12-22). Record
  [0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)
  says where a unit's number and the ids of messages and replies come from.

### The server

- **Only the server writes a log**, and one change at a time per log,
  through the log's writer task
  ([0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)). For
  each command and each request of a page it checks what is asked against
  the read model in its memory, writes the event, has the projection of that
  log read the new line into the read model, and tells the open pages
  ([0009](0009-pages-are-rendered-on-the-server.md)). Nothing changes the
  read model in another way.
- **An event is written when it is on the disk, and only then does the
  server answer.** The server does this in order. The request checks the command
  through a query to the log's projection, before it sends the write to the
  log's writer
  ([0017](0017-the-servers-concurrency-is-tasks-with-mailboxes.md)). Each
  file that the event brings is then put on the disk, with the folder that
  holds it, also a log's own folder when the log is new. A file that an
  earlier event brought is only named. Then the writer appends the whole
  line with its line feed, goes on where the system wrote only a part, has
  the system write the log to the disk, and publishes how far the log is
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
- **Applying an event does nothing but change the read model.** It writes no
  file, answers nobody and leases nothing to an adapter. The check of a
  command, the files, the answer and the delivery stand outside it.
- **The projections build the read model from the logs.** Each log has a cursor,
  which knows how far the log was read into its read model. A read takes the
  whole lines after the cursor's offset from the log's file, applies each event
  through the one function that applies an event, and moves the cursor
  past them. At its start the server catches each log's cursor up from the
  first line of the log. It opens a log for writes only once its cursor
  has caught up, and it binds no address and takes no command until every
  cursor has caught up.
  After an append the same read takes the new line, so every event
  reaches the read model from its log on the disk, and the code that replays
  runs at every start and at every write (owner, 2026-12-14). A fix of
  the function that applies an event reaches every unit at the next
  start. The server finds a unit's log only in the folder of that unit, and
  never inside a folder of versions. It reads the root log first and then each
  unit's log, one after another, and no log refers to an event of
  another (owner, 2026-12-11). A unit's log that cannot be read at all
  damages its unit as a line that cannot be read does. A unit's folder that holds no log, or a log without the
  event that starts the unit, is no unit, and the server prints a
  warning that names it (owner, 2026-12-11 and 2026-12-12). The start has
  an order:
  it reads and checks each log, builds the read model, writes the events that
  a cleared session still owes and applies the files of the adapters
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md),
  [0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)), and
  only then leases a reply to an adapter. A second start on the same files
  writes no new event.
- **What the read model holds** is where each unit and work item stands, the
  runs, the messages and replies of each unit and what is open, which
  session holds each unit, and what is on its way to a session.
- **What is in memory alone:** whether a session lives right now, a reply
  that was leased to an adapter and not yet reported, that a session whose
  agent refused a reply has run a command again, which lets the reply be
  leased to it again
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)), the open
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
    the read model and the pages.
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
  read model written out, for a unit or for a list of units. A person or a
  session reads where a unit stands with `katai work-unit view`, and which
  unit a folder holds with `katai work-unit list`, both from the read model in
  the server's memory (owner, 2026-12-14).

### The settings

- **What an owner sets is a key of the settings file**
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)),
  also a setting of the owner that a stage reads, such as the model of
  each subagent's role. A setting has one of four scopes, and the settings
  file holds the settings of the owner's scope. Record
  [0019](0019-a-setting-has-a-scope.md) holds the other three scopes: the
  repository, the unit and the work item. The server writes the file, so a
  command in a sandbox can set a key.

### What the events say

- **The events are the trail.** What the web shows as the trail of a unit
  is its log, one line of text per event, in the order of its lines
  ([0009](0009-pages-are-rendered-on-the-server.md),
  [0011](0011-the-web-shows-what-waits-and-where-each-unit-stands.md)).

## Rejected alternatives

- A status of the work item for each thing that happens to it between two
  steps, such as a push. A step gives a work item its status, so a crash between
  the step and the report would leave the two apart. What rejecting it
  costs: the log can say that a work item was pushed while its status says
  otherwise.
- Two words for one numbered thing: "thread" for the container of the
  messages and the log, and "unit" for a thread that holds work items.
  Rejected by the owner (2026-12-22), who made the unit the one word. What
  they give up: "unit" no longer means only the work items that the owner
  does in one go.
- One SQLite database as the truth, with a journal of events beside its
  tables, which was this record's first form. Rejected by the owner, with
  the words above. What it gave: a change of several facts as one
  transaction, a list across every repository as one query, and readers
  beside the writer without a lock of katai's own. The logs give the
  first by one line per event, the second from the read model in memory, and
  the third by one server that alone reads and writes. What it cost: a
  state that no editor and no `grep` reads.
- The logs as the truth with a database beside them, which is rebuilt from
  the logs and answers the lists across units. Rejected by the owner's
  pick: the read model in memory answers those lists, and a second store would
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
  summary is wrong exactly when the read model that it writes out has a fault,
  which is when someone reads beside the server. Because they would be
  written again at each start, they can come later without a migration.
- A server that starts from a copy of the read model written beside the logs,
  and reads a log only when its unit is opened or the copy is behind
  its log. It starts faster with many units. Rejected by the owner: a
  copy that a build with a fault wrote would stay wrong until it is built
  again, and the read of every log is fast enough. It comes back with a
  start that the owner finds slow.
- One log for everything. Rejected: a unit's history would not lie in the
  unit's folder, and a damaged line would stop every unit.
- Files alone, with status lines and one JSON file per message, as the first
  katai and its first design of a server had it. Rejected: several sessions
  and the server would write the same files, and a status that a session
  edits by hand is a status that the program cannot trust. What the owner
  gives up: the state of a work item no longer shows when they open its plan.
- Differences of a projection sent to the browser, as the earlier program
  had it. Rejected: the browser would hold the read model a second time. A page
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
- The `chrono` crate for the time, which the owner picked first
  (2026-12-11). Rejected by the owner (2026-12-12): the advisory database
  of Rust lists it as unmaintained (RUSTSEC-2026-0543), and the check of
  the dependencies in CI refuses it. What the owner gives up: the most
  used time crate of Rust.
- A start that reads every log once, and a write that applies its event
  to the read model beside the append, which this record held. Rejected by the
  owner (2026-12-14): two paths lead into the read model.
- The key `katai` for katai's version under `meta`, with the field
  `katai_version` in the program mapped onto it. Rejected by the owner
  (2026-12-16): one name with no mapping.
- The event of an invoked step holds only the options that the session
  reported in its call. Rejected by the owner (2026-12-22). The values
  that a stage derives are then in no event, and a restart cannot restore
  a run from the log alone.
- The event of an invoked step holds only the values that the run keeps
  after the step. Rejected by the owner (2026-12-22). The log then never
  shows what a session passed for a single call.

## Consequences

- The program lists units only below `work_units/` and knows no kind
  `thread_started`, so a data folder that holds `threads/` or such a line
  is not read. No release of katai wrote one, and nothing migrates it.
- A log that names the key `katai` under `meta` does not read, which no
  owner meets yet.
- The form of an event is read by more than the program. A session that
  reads a log by itself depends on that form, and a release can change
  it. The skills name the commands that view a unit as the way to read
  it, and the log as what is there beside them.
- The server reads every log at each start, and holds the read model of every
  unit in memory. A scratch run read 1,000 logs of 150 events each,
  58 MB, in 0.29 seconds in Python. That says little about a start as a
  whole. No measurement of the start in Rust is recorded yet. One has to
  cover the walk of the folders, the typed events, the read model, the memory at its peak,
  and a post and a reply on a disk that is slow to sync.
- Every event waits for the disk before its answer. A reply and a step
  are as slow as one sync of the disk.
- No list on the web is a query. Each is code over the read model in memory.
- A log that someone changes by hand can make its unit unreadable, and
  the server says which line. A wrong status is still repaired with
  `katai work-unit set-status` or `katai work-item set-status`
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)),
  which append an event, and not with an editor.
- A lost log loses what happened in its unit, while the artifacts and
  the text of every answer stay in the folder. A backup of `<data>` holds
  everything.
- One server at a time may write a data folder, which its lock keeps
  ([0007](0007-one-server-per-owner-is-started-by-the-owner.md)).
  A second server on the same folder would append to the same logs, and
  neither read model would hold the other's events.
- A command that views is no event, so the logs do not say that a session
  only looked.
- The server keeps the log of every unit open, one open file each. The
  owner decided it for the units that are not archived (owner, 2026-12-12).
  No decision covers an archived unit, and the code keeps its log open too.
  A process on macOS may hold 256 files by default, so a data folder near
  250 units brings back a server that raises that limit at its start or
  closes the logs of idle units. Each seed that ends without work adds an
  archived unit and its log, and so brings that limit nearer.
- Two events of one millisecond in two logs have no order, and a clock
  that steps back orders a later event first. Where a rule asks which of
  two events in two logs came first, as
  [0006](0006-katai-identifies-each-session-and-reaches-it.md) does for a
  session that is cleared, it reads the times of the two ids.
- The tests of the log run on real files in a temporary folder, and
  curated logs in the repository show the named cases, such as a log that
  was truncated in the middle of a line (owner, 2026-12-11). A write or a sync
  that fails while the program runs has no test (owner, 2026-12-11). Two
  tests show how the writer truncates the log after a failed append. They
  cannot make the disk fail, so they put the bytes that a failed write
  leaves into the log themselves.
- **A copy of the data folder is right only where nothing wrote while it
  was made**: the server stopped and no session at work, or a snapshot of
  the filesystem. A copy of a running folder can hold an event without
  its file. The settings lie in another folder and are copied apart, and
  so is a worktree with work that is not committed. `server.json`,
  `install.json`, the files of the adapters and how a session is reached
  belong to the machine, so a copy on a second machine is for reading,
  and a server there reaches no session of the first.
- **On Windows** a log is the same file as on every other system: a line
  ends with a line feed alone, and a path that an event names has forward
  slashes. Record
  [0025](0025-a-file-is-written-whole-and-changed-under-a-lock.md) says what
  a rename on Windows means for the files that are renamed.
- The frozen type of each old version of a kind, and its conversion into
  the next version, stay in the program for as long as a log may hold
  such an event, which is for good.
- A value can stand in several events, such as the stage of a run, and no
  check holds the copies equal. The read model takes the stage of the event
  that started the run.
