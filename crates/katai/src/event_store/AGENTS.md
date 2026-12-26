# crates/katai/src/event_store/

The two tasks of each log of a running server, the index of the units, and
the messages between them.

| File                 | What                                                                                                  | When to open                                                                                    |
| -------------------- | ----------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `README.md`          | Where an event is checked, what the writer may hold, and when the read model is reported after a fold | Before you add a check, refuse an event, or change the writer, the append or the projection     |
| `messages.rs`        | The messages, channels and errors that the tasks share                                                | Adding a query, an error of an append or an error of a read, changing how a panic is reported   |
| `projection.rs`      | The task that folds a log into its read model                                                         | Changing when the log is read into its read model or how a query is answered                    |
| `work_unit_index.rs` | The task that keeps the summary of every unit                                                         | Changing what a list of units is answered from, or how the units that a session holds are found |
| `writer.rs`          | The task that writes one log                                                                          | Changing how a line is written, synced or truncated                                             |
| `tests.rs`           | The tests of the event store                                                                          | Testing appends, starts and lists of units, or a stop at one moment                             |
