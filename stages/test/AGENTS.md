# stages/test/

The texts of the test stage, which stands for no real stage
(`crates/katai/src/steps/test_stage.rs`). The step engine
(`crates/katai/src/steps.rs`) reads a stage's definition and answers each
call of a step. Its tests run on these texts, which have one of each form:
one without a value, one with a value and one with a loop. Each file is the
template that a type in `test_stage.rs` names by its path. The step `Inspect`
has no text here. It stands for a step that a stage names before its text is
written, and the tests check that a call of it is refused.

| File                       | What it holds                                                                                                                  |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `frame.md`                 | The stage's own part of the frame, the introduction to a run. It has no value                                                  |
| `steps/list.md`            | The text of `List`, with a loop over the work items of the run                                                                 |
| `steps/ask.md`             | The text of `Ask`, with the work item                                                                                          |
| `steps/work.md`            | The text of `Work`, with the work item                                                                                         |
| `steps/preview.md`         | The text of `Preview`, with the work item                                                                                      |
| `steps/show.md`            | The text of `Show`, with the work item                                                                                         |
| `steps/handover.md`        | The text on the handover, which `Preview` and `Show` add for a session that can be handed over to a fresh one. It has no value |
| `steps/reply.md`           | The text of `Reply`, with the work item                                                                                        |
| `steps/report.md`          | The text of `Report`, which has no value                                                                                       |
| `refusals/no-work-item.md` | The text of the stage's refusal of a unit without a work item, which has no value                                              |

- A template holds only values, loops and comments, and no filter or call.
  `crates/katai/src/steps/tests/stage_templates.rs` fails for a block other
  than a loop, such as an `if`. A filter, a call or a loop with a condition in
  its tag passes that test and is found in review. The stage's definition
  picks a template per case. Where a text needs a joined list or another
  prepared value, the definition prepares that value.
- A list is a loop in the form of `steps/list.md`: `{% for i in items %}` on
  the line below its lead-in, and `{%- endfor %}` on the line after the entry.
  It prints one empty line, the entries with no empty line between them, and
  then what follows. The `-` removes the line end before `endfor`, which
  would leave an empty line after each entry.
