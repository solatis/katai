# crates/katai-doc/

The model of katai's documents, the Markdown that a session posts, with marked
parts such as a question.

| File         | What                                           | When to open                                |
| ------------ | ---------------------------------------------- | ------------------------------------------- |
| `README.md`  | The rule on this crate's dependencies          | Before you add a dependency                 |
| `Cargo.toml` | The manifest                                   | Adding a dependency                         |
| `src/lib.rs` | The root of the library, which is empty so far | Adding the first part of the document model |

- `cargo test -p katai-doc --locked` runs its tests.
