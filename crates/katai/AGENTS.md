# crates/katai/

This crate builds the binary `katai`. Its entry point does nothing yet. The
commands that a session and the owner run, the server and its pages, the
state, the table of steps of each stage and the adapter of each agent come
here with the issues that build them.

| File             | What it holds                                                                                                                                                                                                                                                                                                                |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Cargo.toml`     | The crate's manifest, which takes its version, edition, licence, publish setting and lints from the workspace                                                                                                                                                                                                                |
| `src/main.rs`    | The entry point of the program                                                                                                                                                                                                                                                                                               |
| `src/folders.rs` | Where katai keeps its files. It finds the data folder and the settings file of each system, or below the folder that `--home` or `KATAI_HOME` names. It names the folder of one repository in the data folder by a hash of its path, and below it the folder of one thread of messages by its number. It writes a file whole |

Run its tests with `cargo test -p katai --locked`.
