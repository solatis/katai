# crates/katai/

This crate builds the binary `katai`. Its entry point does nothing yet. The
commands that a session and the owner run, the server and its pages, the
state, the table of steps of each stage and the adapter of each agent come
here with the issues that build them.

| File             | What it holds                                                                                                                                                                       |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Cargo.toml`     | The crate's manifest, which takes its version, edition, licence, publish setting and lints from the workspace                                                                       |
| `src/main.rs`    | The entry point of the program                                                                                                                                                      |
| `src/folders.rs` | Where katai keeps its files: the data folder and the settings file on each system or below `--home`, a repository's and a thread's folder, and the write that replaces a file whole |

Run its tests with `cargo test -p katai --locked`.
