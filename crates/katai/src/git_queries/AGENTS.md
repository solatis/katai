# crates/katai/src/git_queries/

The tests of some reads in `src/git_queries.rs`, which are the lists of changed files, the
diff between two commits and the comparison of commits. Its other reads are tested through
the command that uses them, in `src/check_command/tests.rs`.

| File       | What                                                                                                                                                                    | When to open                             |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| `tests.rs` | Repositories in which randomly chosen files are edited, renamed, deleted and added between two commits, and one in which commits are compared before and after a rebase | Testing a new read of a commit or a diff |
