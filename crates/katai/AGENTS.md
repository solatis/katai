# crates/katai/

This crate builds the binary `katai`. Its entry point does nothing yet. The commands that a
session and the owner run, the server and its pages, the state, the table
of steps of each stage and the adapter of each agent come here with the
issues that build them.

| File          | What it holds                                                                                                 |
| ------------- | ------------------------------------------------------------------------------------------------------------- |
| `Cargo.toml`  | The crate's manifest, which takes its version, edition, licence, publish setting and lints from the workspace |
| `src/main.rs` | The entry point of the program                                                                                |

Run its tests with `cargo test -p katai --locked`.
