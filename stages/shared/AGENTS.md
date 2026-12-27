# stages/shared/

The texts that every stage shares.

| File                             | What                                                                                                          | When to open                                                                  |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| `README.md`                      | What a refusal and an error say and when each is printed, and where the rules on what a template may hold are | Before you write or change a text here, what the texts of `handover` may name |
| `frame.md`                       | The introduction to a run that every stage shares                                                             | Changing how a session is told to read a step or run its commands             |
| `work-unit-frame.md`             | The part of the introduction on the unit                                                                      | Changing what a session is told of its unit                                   |
| `missing-setting.md`             | How a step asks for a setting that is missing                                                                 | Changing how a missing setting is asked for or kept                           |
| `handover.md`                    | The text of the step `handover`, by which a stage hands its unit to the next one                              | Changing what a session writes down before the next stage starts              |
| `handover-fresh-session.md`      | What `handover` adds for a session that can be handed over to a fresh one                                     | Changing how a fresh session is started for the next stage                    |
| `rules/asking.md`                | The rules for asking the owner                                                                                | Changing how a step asks a question                                           |
| `rules/owner-message.md`         | The rules for writing to the owner                                                                            | Changing how a review or a report is written                                  |
| `refusals/current-stage.md`      | The sentence of a refusal at `start` that names the stage which the unit waits for                            | Changing how a session is sent to another stage                               |
| `refusals/work-unit-finished.md` | The refusal of a call in a finished unit                                                                      | Changing what a session reads of a finished unit                              |
| `refusals/no-unfinished-run.md`  | The refusal of a call of a step in a unit where no unfinished run of the stage has reached a step             | Changing how a session is sent to `start`                                     |
| `refusals/setup-alone.md`        | The refusal of a `start` in the unit of `setup` typed alone                                                   | Changing what a session reads of such a unit                                  |
| `errors/missing-work-unit.md`    | The error of a call that has to name its unit and does not                                                    | Changing how a session is told to name a unit                                 |
| `errors/unreadable-run.md`       | The error of a call whose run is at a step that cannot be read back                                           | Changing how a session repairs such a run                                     |
| `errors/call-not-offered.md`     | The refusal of a call that the run's step does not offer                                                      | Changing what a session reads after a call out of turn                        |
| `errors/step-not-built.md`       | The refusal of a call that leads to a step that is not built                                                  | Changing what a session reads at such a step                                  |
| `errors/unknown-step.md`         | The error of a step that the stage does not have                                                              | Changing the error of a wrong step name                                       |
| `errors/unknown-option.md`       | The error of an option that the step does not take                                                            | Changing the error of a wrong option                                          |
| `errors/duplicate-option.md`     | The error of an option that is given twice                                                                    | Changing the error of a repeated option                                       |
| `errors/missing-option.md`       | The error of a required option that is left out                                                               | Changing the error of a missing option                                        |
| `errors/invalid-value.md`        | The error of a value that does not fit its option                                                             | Changing the error of a wrong value                                           |
| `errors/invalid-word.md`         | The same error for an option that takes one of a few fixed words                                              | Changing the error of a wrong word                                            |
