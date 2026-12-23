# stages/shared/

The texts that every stage shares. The layout in the root `AGENTS.md` lists
what else belongs here, such as the step `handover`, and each of those files
comes with the work item that prints it. The frame is the introduction to a
run, which stands above its first step. A refusal is the answer that a call
gets in place of a step, because the stage cannot run for the unit, because
the run does not offer the call at its step, or because the step is not
built. An error of a call is the answer to a call whose step or options do
not parse.

The template types are in `crates/katai/src/steps.rs` and
`crates/katai/src/steps/format.rs`.

| File                         | What it holds                                                                                                                                                                                      | Type                        | In          |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- | ----------- |
| `frame.md`                   | The part of the frame that every stage shares: how to read a step and run its commands, which checkout and repository the run is for, who the owner is, and what a session writes between commands | `SharedFrameTemplate`       | `format.rs` |
| `frame-unit.md`              | The part of the frame on the unit, with its number. A run without a unit leaves it out                                                                                                             | `WorkUnitFrameTemplate`     | `format.rs` |
| `rules/asking.md`            | The rules for asking the owner, for each step that asks                                                                                                                                            | `AskingRulesTemplate`       | `steps.rs`  |
| `rules/owner-message.md`     | The rules for writing to the owner, for each step that asks or reports                                                                                                                             | `OwnerMessageRulesTemplate` | `steps.rs`  |
| `errors/call-not-offered.md` | The refusal of a call that the run's step does not offer, with the stage, the step that the run is at and the call                                                                                 | `CallNotOfferedTemplate`    | `steps.rs`  |
| `errors/step-not-built.md`   | The refusal of a call that leads to a step that is not built. It is one line, so its line is not broken                                                                                            | `StepNotBuiltTemplate`      | `steps.rs`  |
| `errors/unknown-step.md`     | The error of a call that names a step which the stage does not have                                                                                                                                | `UnknownStepTemplate`       | `format.rs` |
| `errors/unknown-option.md`   | The error of a call with an option that its step does not take                                                                                                                                     | `UnknownOptionTemplate`     | `format.rs` |
| `errors/duplicate-option.md` | The error of a call that gives an option twice                                                                                                                                                     | `DuplicateOptionTemplate`   | `format.rs` |
| `errors/missing-option.md`   | The error of a call that leaves out an option which it requires                                                                                                                                    | `MissingOptionTemplate`     | `format.rs` |
| `errors/invalid-value.md`    | The error of a call with a value that does not fit its option, for an option without listed words                                                                                                  | `InvalidValueTemplate`      | `format.rs` |
| `errors/invalid-word.md`     | The same error for an option with listed words, which the text lists                                                                                                                               | `InvalidWordTemplate`       | `format.rs` |

- A text in `errors/` says what was wrong with the call and how the session
  goes on. Where a run exists, its commands are printed below the text and
  are no part of it. `errors/step-not-built.md` never has commands below it.
- `doc/stages.md`, "The shared rules", shows which step prints which file of
  `rules/`.
- `stages/test/AGENTS.md` says what a template may hold and how a list is
  written, and both hold for the templates here.
