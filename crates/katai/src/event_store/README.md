# The rules of the event store

## Check an event before you send it to the writer

- Do every check of an event in the code that sends the append message, as
  `EventStore::work_unit_log` in `src/event_store.rs` does when it refuses a
  damaged unit. Keep checks and other rules of the program out of the
  writer (`writer.rs`), and out of the write that a message carries, which
  is the append of `src/log.rs`. For example,
  `serve_stage_start` in `src/stage_calls.rs` refuses a start in a finished
  unit before it sends the first append.
- Otherwise the rules of the program end up in the task that writes the
  file, and every other write to the log waits behind them, because the
  writer takes one message at a time.
- The projection is the task that folds the log into its read model. The
  writer keeps what writing needs: the wait until the projection has read the
  last line, the write, the sync, and the truncation after a failure.
- Exception: the append refuses to write an event's file over one that
  exists, and that check stays in it. It protects the file of an earlier
  event.
- Two requests can pass the same check at the same moment, and both events
  are then written, also where the first one should have made the check
  refuse the second. For example, two starts of a stage both find no run, and
  both start one. So a command that writes what it checked runs its checks and
  its writes in `EventStore::spawn_in_turn`, as `call_stage` in
  `src/stage_calls.rs`, `record_work_item_activity` in
  `src/work_item_activity.rs` and `correct_status` in
  `src/status_correction.rs` do. That function gives one command at a time a turn. It
  starts the work of the command in its turn, and the next turn comes only when
  that work has ended. This holds also where the command no longer waits for the
  answer. A command needs no turn where a second copy of its one event does no harm.

The comments of `src/event_store.rs`, `writer.rs`, `messages.rs`,
`turn_queue.rs`, `src/stage_calls.rs`, `src/work_item_activity.rs` and
`src/status_correction.rs` describe what each does under this rule, so a change of the rule changes them too.

## After a fold, report the read model first and then publish the offset

- In `run_projection` (`projection.rs`), keep the call of `on_fold` before
  the publish of the folded offset. The call sends the unit's summary to the
  index (`work_unit_index.rs`), which answers the lists of units, and a
  request answers once that offset is published.
- Otherwise a list that a request asks for after its write can miss the
  write.

Alternatives and costs:
[0017](../../../../doc/adr/0017-the-servers-concurrency-is-tasks-with-mailboxes.md).
