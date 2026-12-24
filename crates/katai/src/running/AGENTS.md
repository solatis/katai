# crates/katai/src/running/

The two tasks of each log of a running server, and the messages between
them.

| File            | What                                                    | When to open                                                                |
| --------------- | ------------------------------------------------------- | --------------------------------------------------------------------------- |
| `README.md`     | Where an event is checked, and what the writer may hold | Before you add a check, refuse an event, or change the writer or the append |
| `messages.rs`   | The messages, channels and errors that the tasks share  | Adding a query or an error of an append, changing how a panic is reported   |
| `projection.rs` | The task that folds a log into its state                | Changing when the state is read from the disk or how a query is answered    |
| `writer.rs`     | The task that writes one log                            | Changing how a line is written, synced or truncated                         |
| `tests.rs`      | The tests of the running logs                           | Testing appends, starts of units or a stop at one moment                    |
