# stages/shared/

The texts that every stage shares. The layout in the root `AGENTS.md` lists
what else belongs here, such as the shared part of the frame, and each of
those files comes with the work item that prints it.

| File                         | What it holds                                                                                                                                                                                           |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `errors/call-not-offered.md` | The text of the refusal of a call that the run's step does not offer, with the stage, the step that the run is at and the call. Its template is `CallNotOfferedTemplate` in `crates/katai/src/steps.rs` |

- A template holds only values, loops and comments, and
  `crates/katai/src/steps/tests/stage_templates.rs` refuses every other tag.
- A list is a loop in the form of `stages/test/steps/list.md`, which leaves
  no empty line between the entries. `stages/test/AGENTS.md` says how.
