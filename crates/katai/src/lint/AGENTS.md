# crates/katai/src/lint/

The parts of the linter, one file per kind of input, and its tests.

| File       | What                       | When to open                             |
| ---------- | -------------------------- | ---------------------------------------- |
| `plan.rs`  | The check of a plan's form | Changing what the linter says of a plan  |
| `tests.rs` | The tests of the linter    | Testing a rule on real files in a folder |
