# crates/katai-doc/

This crate models katai's documents, the Markdown with marked parts that a
session posts as a message
([0008](../../doc/adr/0008-a-document-is-markdown-with-marked-parts.md)).
It builds without a web framework, for the reason that
[0002](../../doc/adr/0002-the-program-is-written-in-rust.md) gives. Its
library is empty yet. Reading a document into its parts, keeping a comment
at its place in the text, and the typed answer of a reply come here with
the work items that build them.

| File         | What it holds                                                                                                 |
| ------------ | ------------------------------------------------------------------------------------------------------------- |
| `Cargo.toml` | The crate's manifest, which takes its version, edition, licence, publish setting and lints from the workspace |
| `src/lib.rs` | The root of the library                                                                                       |

Run its tests with `cargo test -p katai-doc --locked`.
