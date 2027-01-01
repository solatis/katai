# crates/katai/src/branch_points/

The test of the comparison in `src/branch_points.rs` that says whether something else lies
below a work item. The search for the commit at which a branch left another one has its
tests in `src/check_command/tests.rs`, which run the command that needs the commit.

| File       | What                                                                                                                 | When to open                                                 |
| ---------- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| `tests.rs` | Repositories with two work items, in which the lower one is rebased and its commits are added, dropped and rewritten | Testing when a rebase counts as one onto a changed work item |
