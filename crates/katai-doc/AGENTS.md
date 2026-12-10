# crates/katai-doc/

The document model, which builds without a web framework
([0002](../../doc/adr/0002-the-program-is-written-in-rust.md)). Its library
is empty yet. The parsing of a document, the placing of a comment and the
typed result come here with the issues that build them.

| File         | What it holds                          |
| ------------ | -------------------------------------- |
| `Cargo.toml` | The crate's manifest, on the workspace |
| `src/lib.rs` | The root of the library                |

Run its tests with `cargo test -p katai-doc --locked`.
