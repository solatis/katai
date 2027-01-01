# crates/katai/src/branch_points/

The test of the comparison in `src/branch_points.rs` that says whether something else lies
below a work item. Where a branch left another one is tested through the command that asks
it, in `src/check_command/tests.rs`.

| File       | What                                                                                                                 | When to open                                                 |
| ---------- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| `tests.rs` | Repositories with two work items, in which the lower one is rebased and its commits are added, dropped and rewritten | Testing when a rebase counts as one onto a changed work item |
