# crates/katai/tests/

The end-to-end tests, which run the built binary.

| File          | What                                                                                                                                                                                                                                                                                                                                                            | When to open                                                                                                                                                 |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `commands.rs` | What a command prints when it fails, what `katai status`, `katai settings set`, `katai step`, `katai work-unit list` and the two `set-status` commands do with a running server, and where katai finds its folders: by `--home`, which wins over the variables, by `KATAI_HOME` and `KATAI_CONFIG`, or in the account's base folders where nothing names a home | Adding a command, changing what one prints or its exit code, changing where katai finds the account's base folders or which of an option and a variable wins |

- `cargo test -p katai --locked --test commands` runs them alone.
