# crates/katai/src/running/

The two tasks of each log of a running server, the index of the units, the
calls of the stages, and the messages between them.

| File                  | What                                                                                  | When to open                                                                                    |
| --------------------- | ------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `README.md`           | Where an event is checked, what the writer may hold, and when a new state is reported | Before you add a check, refuse an event, or change the writer, the append or the projection     |
| `messages.rs`         | The messages, channels and errors that the tasks share                                | Adding a query or an error of an append, changing how a panic is reported                       |
| `projection.rs`       | The task that folds a log into its state                                              | Changing when the state is read from the disk or how a query is answered                        |
| `stage_call_queue.rs` | The queue in which the calls of the stages wait for each other                        | Changing which calls wait for each other                                                        |
| `stage_calls.rs`      | The calls of a stage, from the turn to the text                                       | Changing what a call of a stage writes, repeats or refuses                                      |
| `stage_calls/`        | The tests of the calls of a stage                                                     | Testing what a call of a stage prints and writes                                                |
| `work_unit_index.rs`  | The task that keeps the summary of every unit                                         | Changing what a list of units is answered from, or how the units that a session holds are found |
| `writer.rs`           | The task that writes one log                                                          | Changing how a line is written, synced or truncated                                             |
| `tests.rs`            | The tests of the running logs                                                         | Testing appends, starts and lists of units, or a stop at one moment                             |
