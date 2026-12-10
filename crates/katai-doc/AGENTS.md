# crates/katai-doc/

The document model: the parsing of a document, the placing of a comment and
the typed reply. It builds without a web framework, so that its tests run
without a server
([0002](../../doc/adr/0002-the-program-is-written-in-rust.md)).

| File         | What it holds           |
| ------------ | ----------------------- |
| `src/lib.rs` | The root of the library |

Run its tests with `cargo test -p katai-doc --locked`.
