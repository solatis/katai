# crates/katai/src/lint/

The parts of the linter: a check for each kind of input, the readers of Markdown
and of source code that the checks use, and the tests.

| File                | What                                                                               | When to open                                                                                          |
| ------------------- | ---------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `comments.rs`       | The check of the numbers of the steps in comments                                  | Changing what counts as a list of steps, which lines it explains, or what the linter says of a number |
| `document.rs`       | The check of the links of a Markdown document                                      | Changing which links the linter checks, debugging a link that it calls dead                           |
| `folder_index.rs`   | The check of the index of a folder against its files                               | Changing what makes a table an index, which files need a row, or which folder of tests needs none     |
| `markdown.rs`       | The read of a Markdown text into headings, tables, paragraphs, links and HTML      | Reading one more part of a Markdown text, debugging a part that is not found                          |
| `plan.rs`           | The check of a plan's header and tables                                            | Changing what the linter says of a plan, or the tables that a plan has                                |
| `source_scanner.rs` | The languages that the linter knows, and which lines of a source file are comments | Adding a language, debugging a string that is taken for a comment or a comment that is not found      |
| `tests.rs`          | The tests of the linter                                                            | Testing a rule on real files in a folder                                                              |
