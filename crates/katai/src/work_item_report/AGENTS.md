# crates/katai/src/work_item_report/

The test of the rebases that `src/work_item_report.rs` prints. What it says in each state
of a work item is tested through the command, in `src/work_item_command/tests.rs`.

| File       | What                                                                                                                                                                                                                                                                                                                    | When to open                                                                                                      |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `tests.rs` | A property test on units of three work items with a randomly drawn history: new and rewritten commits, other work on the base, changes of the order, pushes, readings, merges and a lost record of a branch. It runs the printed rebases and compares each branch with a model that keeps the commits of each work item | Changing how katai finds where the commits of a work item start, adding something that can happen to the branches |
