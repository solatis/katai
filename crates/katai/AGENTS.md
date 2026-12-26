# crates/katai/

The binary `katai`: its command line, the server, the client and the step
engine.

| File          | What                                                            | When to open                                                                     |
| ------------- | --------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| `README.md`   | The rule on code that waits for its caller                      | Before you add code that no command uses yet                                     |
| `Cargo.toml`  | The manifest, with the reason for each feature that is left out | Adding or updating a dependency                                                  |
| `askama.toml` | Where the template engine finds the stage texts                 | Moving the stage texts, debugging a template that is not found                   |
| `src/`        | The source, with the tests of each module                       | Changing what the program does                                                   |
| `tests/`      | The end-to-end tests                                            | Changing what a command prints or how it exits, or where katai finds its folders |
| `fixtures/`   | The curated logs that tests read                                | Testing how a damaged or an old log is read                                      |

- `cargo test -p katai --locked` runs all tests of the crate, the end-to-end
  tests too.
- `cargo test -p katai --locked --bins` runs only the tests inside the crate.
