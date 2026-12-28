# crates/katai/tests/

The end-to-end tests, which run the built binary.

| File          | What                                                                                                                                                                                                                                                                                              | When to open                                                                                                                                                 |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `commands.rs` | The one line of a failing command, `katai status`, `katai settings set` and `katai step` against a running server, and where katai finds its folders: by `--home`, which wins over the variables, by `KATAI_HOME` and `KATAI_CONFIG`, or in the account's base folders where nothing names a home | Adding a command, changing what one prints or its exit code, changing where katai finds the account's base folders or which of an option and a variable wins |

- `cargo test -p katai --locked --test commands` runs them alone.
