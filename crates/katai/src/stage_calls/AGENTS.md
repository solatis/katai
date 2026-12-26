# crates/katai/src/stage_calls/

The queue of the calls of the stages, and the tests of `src/stage_calls.rs`.

| File       | What                                                           | When to open                                     |
| ---------- | -------------------------------------------------------------- | ------------------------------------------------ |
| `queue.rs` | The queue in which the calls of the stages wait for each other | Changing which calls wait for each other         |
| `tests.rs` | The tests of the calls of a stage                              | Testing what a call of a stage prints and writes |
