# crates/katai/src/event/

The kinds of events, one file per subject, and the tests of the events.

| File            | What                                                                                                                                                | When to open                                                                                       |
| --------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `repository.rs` | The events about a repository                                                                                                                       | Changing what is recorded of a repository                                                          |
| `run.rs`        | The events about a run of a stage, and the id of a run                                                                                              | Changing what a start, a step or an end of a run records                                           |
| `work_item.rs`  | The work items and statuses that a step records, the event that says what happened to a work item between two steps, and the correction of a status | Adding a status, changing what is recorded of a work item or what a correction of a status records |
| `work_unit.rs`  | The events about a unit                                                                                                                             | Changing what is recorded of a unit's start, its holder or its end                                 |
| `tests.rs`      | The tests of the events, and the generators of drawn events                                                                                         | Adding a kind, needing a drawn event or a curated log in a test                                    |
