# 0017. The server's concurrency is tasks with mailboxes

Date: 2026-12-16

## Context

The server runs on axum and tokio
([0002](0002-the-program-is-written-in-rust.md)). While it runs, requests
write events and pages are rendered from the read model
([0005](0005-the-state-is-one-event-log-per-unit.md),
[0009](0009-pages-are-rendered-on-the-server.md)), and one server holds the
data folder's lock
([0007](0007-one-server-per-owner-is-started-by-the-owner.md)). Before this
record, the server's start read the logs, and `server::serve` held them
until the stop and read none of them.

The owner asked for a record of the concurrency model as a whole, to which
the other records refer: "i think we should have an adr for concurrency
model, and written as such, and other adrs should refer to it (and/or vice
versa)" (owner, 2026-12-15). The owner's words on the model, of 2026-12-15:

- "easy concurrency / parallelism -- ideally each projection is folded in
  a separate thread"
- "i _think_ 1 log = 1 projection = 1 state, right?"
- "blocking io should be async, ideally"
- "one writer, one reader, and they do not (necessarily) know about each
  other"
- "that's acceptable, as long as we don't push too much logic into such a
  thread then, and ideally 1 file = 1 thread"
- "this seems a more natural fit for this async model. where appropriate /
  applicable, i think we should use a task-based model with a mailbox, but
  stay away from full-blown frameworks. this comes closest to
  message-passing which i'm personally most familiar with. capture this
  $somewhere."

And of 2026-12-16:

- "the RwLock would be a silly approach if we are using a Task / Actor
  with a message box... Isn't the idea of such a system that there will be
  no external, direct access to the internal state for such an actor?"
- "I'm err'ing towards the clean, mailbox pattern."

## Decision

### The general rule

- **A part of the server that owns state, or that must do one thing at a
  time, is a tokio task.** The task owns that state and takes messages
  from a mailbox, which is a tokio channel. Parts talk by messages, and no
  actor framework is used (owner, 2026-12-15).
- **Nothing outside a task reaches its state.** No lock guards a state,
  and no snapshot of it is published (owner, 2026-12-16).
- **A read is a typed query to the task's mailbox.** The task answers it
  through a oneshot with a copy of only what the query asks (owner,
  2026-12-16). A task may publish a value that others wait for on a
  `watch`, such as an offset. That value is no part of the task's state.
- **Tasks run in parallel.** axum makes each request a task, and tokio
  runs the tasks on its worker threads, one per core, so the tasks of
  different parts run in parallel. Code reaches the runtime through the
  context of the task that runs it.
- **File work runs on tokio's blocking threads.** Rust has no portable
  async file I/O. A task makes one `spawn_blocking` call per piece of file
  work, such as one write with its truncation after a failure, or one fold,
  which reads the new lines of a log and applies their events to the read
  model. It keeps little logic in the call, so that no worker waits on the
  disk (owner,
  2026-12-15: "as long as we don't push too much logic into such a
  thread").
- **A task stops in order.** Its owner closes its mailbox or its channel.
  The task handles what came before the close, ends and drops what it
  owns, and its owner waits for that end through a `JoinSet`. The closed
  channel is the sentinel.
- **A task of the event store that panics stops the server.** These tasks are
  the writer and the projection of each log, which "The logs" describes, the
  index of the units, which keeps a summary of each unit for the lists, the
  unit starter and the turn queue. All but the last two own
  state. The server reports every such panic from the tasks' join errors. A
  panic in a request, or in a call of a stage, ends that one alone.

### The logs

Each log of
[0005](0005-the-state-is-one-event-log-per-unit.md)
has a writer task and a projection task, and the projection task owns the
log's read model (owner, 2026-12-16: "Yes, this design").

- **The writer takes append messages one at a time, and does only what
  writing needs.** Before each write it waits until the projection has
  folded to the synced offset, so that no write runs while the projection
  reads the file. It writes and syncs in one blocking call, and then
  publishes the synced offset. It checks no event against the read model,
  holds no other logic, and asks the projection nothing. Every such check is
  done before the message is sent to the writer (owner, 2026-12-24: "All checks and whatnot need to be
  done _before_ the message is sent to the writer"). The write that a
  message carries is the log's own append. That append does make one check
  of its own: it never writes a file over one that is already there. Two
  requests can pass one check at the same moment. A command that this would
  harm waits for its turn before it checks, as the calls of the stages do.
- **The projection reads after each publish.** It folds the new lines in
  one blocking call, and publishes its status: the offset that it folded
  to, and the error of its last read (owner, 2026-12-16).
- **A request answers once the projection has folded past its event.**
  Where the projection's read fails, the request fails, and the writer
  makes the projection read once more before its next write.
- **One task, the unit starter, starts every unit, one at a time.** A
  request that starts a unit sends it a message. In one blocking call, the
  unit starter takes the unit's number by making the unit's folder, and
  makes the unit's log and opens it. It then starts the unit's two tasks
  on the open log, and appends the unit's first event through the unit's
  writer. That the start of a unit makes the log and starts the tasks is
  the owner's pick (owner, 2026-12-22).
- **Starts run one at a time**, because a claim makes and syncs the
  folders above a repository's first unit, and a second claim at the same
  moment would find them made and not yet synced.
- **One task, the turn queue, gives each call of a stage its turn, one call at
  a time.** A call checks the read model and then writes what it checked, in
  several events. Without turns, two starts of one stage in one unit would both
  find no run and both start one. The task hands a turn to the next call and
  waits until that call drops it. It is a part of the event store and knows
  nothing of a stage, so the calls of the stages use the event store, and the
  event store does not use them (owner, 2026-12-27). A report on a work item
  takes a turn too, so that no `start` of another session comes between its
  check of the holder and its write. So does a correction of a status, so that
  no other command writes between its check, its writes and the comparison by
  which it finds what it changed.
- **Each call of a stage runs in a task of its own**, and not in the task of the
  turn queue or in the request. A panic of a call then ends that call alone, and
  the next one gets its turn. The server catches the panic of that task and
  answers the request with its sentence
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  A call whose request is gone still writes all of its events, unless the
  server stops. The turn has to last until the last write has returned. For that
  reason each report on a work item and each correction of a status also runs in
  a task of its own.
- **No task loads a log while the server runs.** An append reaches a unit
  that the server's start loaded or that the unit starter made, and is
  refused for any other.
- **After a failed write or sync, the writer truncates the log to the
  synced offset**, in the same blocking call. Where the truncation fails,
  the writer tries it again at its next message, and once more at the
  stop, where a warning names it if it still fails.
- **At the stop, the server closes every mailbox** and waits for every
  task, and only then gives back the lock of
  [0007](0007-one-server-per-owner-is-started-by-the-owner.md).

### The reads

A unit's projection answers the queries of one unit: its summary, its
view, one message, and what waits for delivery. The root log's projection
answers the queries of the sessions and the repositories. An index task
keeps every unit's summary for the lists across units (owner,
2026-12-16: "an index task keeps every thread's summary for the lists").
After a fold, a projection sends its unit's new summary to the index
before the request of the write learns that the fold is done. So a list
that a request reads after its write shows the write.

The index begins with the units that the start loaded: the summary of each,
or the error of a damaged one. A log that cannot be read later keeps its last
summary there until a read works again. A summary shows the step of the run
that started last among those that have not ended.

## Rejected alternatives

- A lock on shared state, axum's usual pattern, and an `RwLock` inside a
  task. Rejected by the owner, 2026-12-16: "the RwLock would be a silly
  approach if we are using a Task / Actor with a message box".
- A published snapshot of the read model that readers take. Rejected by the
  owner, 2026-12-16: "No locks on the state, and no snapshots". A deep copy
  of a unit's read model took 149 us at 1,000 messages and 1.6 ms at 10,000
  (this Mac, release build, 2026-12-16).
- One writer task that owns every log, projection and read model. Rejected by
  the owner, 2026-12-15: "that seems suboptimal".
- ractor, kameo and actix. Rejected by the owner, 2026-12-15: "stay away
  from full-blown frameworks". Their handlers are async, so each sync would
  need a blocking call inside them, and their types would run through the
  domain code.
- `tokio::fs` in async code. Rejected by the session that wrote the
  record: each file call would take its own trip to a blocking thread, and
  the code of the log would become async, for the same blocking threads
  underneath.
- Waking a projection by the kernel's notice of a changed file. Rejected
  by the session that wrote the record: only the server writes a log, so
  the writer knows when a line is there.
- Publishing the offset before the sync. Rejected by the session that
  wrote the record: a page would show an event that a crash can still
  lose, against 0005.
- Keeping a whole line after a failed sync and syncing it again. Rejected
  by the session that wrote the record: a handle opened after a failed
  sync may not see the error, so the second sync may not reach the disk.
- Starting a unit's tasks at the first append to its claimed folder, with
  the unit's writer loading the log at its first message. The owner
  rejected it (2026-12-22). The start of a unit already starts the unit's
  tasks, so this would be a second way to start them, with states,
  warnings and errors of its own.
- A request that claims a unit's number and makes its log itself, on a
  blocking thread. Rejected by the session that wrote the record. The
  stop would not wait for that thread, so it could write after the lock
  is given back, and two claims at one moment could leave a folder
  unsynced.
- The offset alone as what a projection publishes, with the error of its
  read on a second channel. Rejected by the owner (2026-12-16): each waiter
  would listen on two channels, and an offset and an error that change
  together could arrive one after the other.
- A check that the writer makes between two writes, which this record held.
  It ruled out that two requests pass one check. Rejected by the owner
  (2026-12-23), because it puts the rules of the program into the task that
  writes the file.
- A task in front of each writer that checks one request at a time. The owner
  left it for the first command that needs it (2026-12-24), which is the
  start of a stage. Rejected by the session that wrote the record: a start
  writes into more than one log, and a task in front of one of them cannot
  keep another call out of the others.
- A turn queue for each unit. Rejected by the session that
  wrote the record: a start writes into two units, the one that the session
  leaves and the one that it takes, so two starts could wait for each other.

## Consequences

- A read costs a round trip to the task: 8.5 us for an empty answer and
  11 us with 20 messages copied out, where an `RwLock` read took 0.035 us.
  An append with its sync takes 4.4 ms (this Mac, release build,
  2026-12-16).
- A query waits behind a fold that runs.
- Each log has two tasks, and the server has one index task, one unit starter
  and one turn queue, for the life of the server.
- Each fold of a unit's log copies one summary into the index.
- A list shows only the unfinished run that started last. A unit has
  two while `setup` runs for another stage, and the list then shows `setup`.
  The next `start` of the older stage ends the run of `setup`, and the list
  shows the older one again from then on.
- Every write to one log waits behind the one before it, and a request
  waits for the fold of its own event.
- A mailbox has no bound, by the owner's rule that clients behave.
- A whole line whose sync failed is truncated, so its event is lost where
  it did reach the disk. Its caller was told.
- Where the truncation after a failed write fails too, the line stays
  until the log's next message or the stop, which tries the truncation
  again and warns where it fails. A kill, a closed console or a crash in
  that time leaves the line without a warning, and the next start reads it.
- A start of a unit waits behind the start before it, with the sync of
  that start's first event.
- A call of a stage waits behind every call before it, also behind one in
  another unit, with the sync of each event that those calls write.
- A start of a unit that fails after its claim leaves the claimed folder.
  Where it failed before the unit's tasks started, the folder takes no
  append. The next start of the server reports the folder where it holds
  no unit, and its number stays unused.
- The start of the server still reads the logs one after another. Where that
  takes too long, the server can fold the logs in parallel.
