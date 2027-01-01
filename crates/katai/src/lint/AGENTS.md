# crates/katai/src/lint/

The parts of the linter, one file per kind of input, and its tests.

| File          | What                                                                          | When to open                                                                 |
| ------------- | ----------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| `document.rs` | The check of the links of a Markdown document                                 | Changing which links the linter checks, debugging a link that it calls dead  |
| `markdown.rs` | The read of a Markdown text into headings, tables, paragraphs, links and HTML | Reading one more part of a Markdown text, debugging a part that is not found |
| `plan.rs`     | The check of a plan's header and tables                                       | Changing what the linter says of a plan, or the tables that a plan has       |
| `tests.rs`    | The tests of the linter                                                       | Testing a rule on real files in a folder                                     |
