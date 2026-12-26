# crates/katai/tests/

The end-to-end tests, which run the built binary.

| File          | What                                                                                                                                                                                                         | When to open                                                                                                                                                |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `commands.rs` | A failing command, `katai status` and `katai settings set` against a running server, and `katai serve` with `--home` beside `KATAI_HOME` and `KATAI_CONFIG`, and without a home in the folders of the system | Adding a command, changing what one prints or its exit code, changing where katai finds the folders of the system or which of an option and a variable wins |

- `cargo test -p katai --locked --test commands` runs them alone.
