# stages/test/

The texts of the test stage, on which the tests of the step engine run.

| File                       | What                                                              | When to open                                                               |
| -------------------------- | ----------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `README.md`                | What a template may hold and how a stage text is written          | Before you write or change a stage text, of any stage                      |
| `frame.md`                 | The stage's own part of the introduction to a run                 | Testing the text above the first step                                      |
| `steps/list.md`            | The text of `List`, with a loop                                   | Writing a list in a stage text                                             |
| `steps/ask.md`             | The text of `Ask`                                                 | Changing the step that asks                                                |
| `steps/work.md`            | The text of `Work`                                                | Changing the step that works                                               |
| `steps/preview.md`         | The text of `Preview`                                             | Changing the step that shows a preview                                     |
| `steps/show.md`            | The text of `Show`                                                | Changing the step that shows the finished work                             |
| `steps/reply.md`           | The text of `Reply`                                               | Changing the step that acts on the owner's reply                           |
| `steps/report.md`          | The text of `Report`, without a value                             | Changing the step that posts the report                                    |
| `tasks/subagent.md`        | The prompt of the subagent that `RunSubagent` has a session start | Changing the step that starts a subagent, writing the prompt of a subagent |
| `tasks/check.md`           | The task of both checks that the tests of `katai check` make      | Writing the task of a check, testing what such a task is filled with       |
| `refusals/no-work-item.md` | The refusal of a unit without a work item                         | Testing a refusal at `start`                                               |
