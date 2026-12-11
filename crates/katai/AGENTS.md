# crates/katai/

This crate builds the binary `katai`. Its entry point does nothing yet. The
commands that a session and the owner run, the server and its pages, the
state, the table of steps of each stage and the adapter of each agent come
here with the issues that build them.

| File                    | What it holds                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Cargo.toml`            | The crate's manifest, which takes its version, edition, licence, publish setting and lints from the workspace                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `src/main.rs`           | The entry point of the program                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `src/folders.rs`        | Where katai keeps its files. It finds the data folder and the settings file of each system, or below the folder that `--home` or `KATAI_HOME` names. It names the folder of one repository in the data folder by a hash of its path, and below it the folder of one thread of messages by its number. It reads a file whole and writes a file whole. `lock_for_edit` is the way to change a file that another process may change too. It holds a lock beside the file from the read to the write, and a read alone takes no lock |
| `src/folders/tests.rs`  | The tests of `src/folders.rs`, in a file of their own as the tests of each module are. Tables of the folders that each setting of home and config gives, properties of the folder names, and examples on real files for the write and the lock                                                                                                                                                                                                                                                                                   |
| `src/settings.rs`       | The settings file. It reads `config.yaml` into the three typed settings of the server with their defaults and refuses a file with a mistake or with a key that it does not know. It changes single keys under the file's lock and writes the file whole with its comments in place, through a link where the file is one, and refuses a change whose key was edited in the file meanwhile. Each key says whether a change of it holds at once or from the next start of the server                                               |
| `src/settings/tests.rs` | The tests of `src/settings.rs`, in a file of their own because they are as long as the module. Properties over drawn settings files, and examples on real files for what only the disk shows                                                                                                                                                                                                                                                                                                                                     |

- `src/settings.rs` holds the decisions on a file's text and also the two
  functions that read and write the disk through `src/folders.rs`. This
  departs from rule 12 of `code.md` of the standards, a module of logic does
  not depend on a module of input and output, because the crate keeps each
  part in one file and the dependency points one way (owner, 2026-12-11).
- Before a change of the settings is written, the new text is read back as
  settings, although no known input makes that fail. This departs from rule
  5 of `code.md` of the standards, a branch that no input reaches is
  deleted, because the YAML crate is young and a settings file that does
  not read would stop the server (owner, 2026-12-11).

Run its tests with `cargo test -p katai --locked`.
