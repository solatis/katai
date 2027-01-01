# crates/katai/src/git_queries/

The tests of the reads of commits, diffs and the list of worktrees in
`src/git_queries.rs`. The read of an operation in progress is tested through the
command that uses it, in `src/check_command/tests.rs`.

| File       | What                                                                                                                                             | When to open                                                    |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------- |
| `tests.rs` | Repositories in which randomly chosen files are edited, renamed, deleted and added between two commits, and a bare clone with a deleted worktree | Testing a new read of a commit, a diff or the list of worktrees |
