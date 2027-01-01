# crates/katai/src/git_queries/

The tests of the reads of commits and diffs in `src/git_queries.rs`. Its reads of
worktrees are tested through the command that uses them, in
`src/check_command/tests.rs`.

| File       | What                                                                                                                                                                    | When to open                             |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| `tests.rs` | Repositories in which randomly chosen files are edited, renamed, deleted and added between two commits, and one in which commits are compared before and after a rebase | Testing a new read of a commit or a diff |
