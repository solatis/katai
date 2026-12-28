# crates/katai/src/steps/

The text of the step engine's answers, the test stage and the tests.

| File            | What                                                                                                                                   | When to open                                                                                               |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| `format.rs`     | The text that a session reads of a step, a refusal or an error                                                                         | Changing how a command, the introduction to a run, the notice on an earlier session or an error is printed |
| `test_stage.rs` | A small stage with an example of each behavior that the stages need, and two plain stages, of which one stands in the place of `setup` | Giving the step engine a new behavior, looking for an example of a stage's definition                      |
| `tests.rs`      | The tests of the step engine, and a stage with defects                                                                                 | Testing a call, a transition or a defect of a definition                                                   |
| `tests/`        | The test of the template files                                                                                                         | Changing what a stage text may hold                                                                        |
