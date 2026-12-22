# stages/shared/

The texts that every stage shares. The layout in the root `AGENTS.md` lists
what else belongs here, such as the shared part of the frame, and each of
those files comes with the work item that prints it. A refusal is what a
call gets in place of a step where the stage says no to it.

| File                         | What it holds                                                                                                                                                                                           |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `errors/call-not-offered.md` | The text of the refusal of a call that the run's step does not offer, with the stage, the step that the run is at and the call. Its template is `CallNotOfferedTemplate` in `crates/katai/src/steps.rs` |

- `stages/test/AGENTS.md` says what a template may hold and how a list is
  written, and both hold for the templates here.
