# crates/katai/src/repository_location/

The tests of `src/repository_location.rs`.

| File       | What                                                                                                                                                    | When to open                                                                                                                        |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `tests.rs` | Repositories whose worktrees and git folder lie in different places, such as a bare clone or a submodule, and helpers that make one with the real `git` | Testing a new layout, which URLs give a remote repository or how the default branch is read, needing a scratch repository in a test |
