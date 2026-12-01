## Handing a step to a skill

A stage says what has to happen, and a skill may say how it happens. The
stage keeps the order of the steps and the gates; the skill supplies how the
step is done.

A skill covers a step when the unit's steps line names it for that step: the
`steps:` line of the seed report, and after it the `Steps:` line of each
plan. This stage reads that line and decides nothing again from the skill
descriptions. A skill the line names that this session does not list is a
stop; the owner decides.

Load the skill that takes the step before the first item. Say which step it
takes, and give in words the values that the seed report fixed for it, such
as the title, the slug and the item of the issue it stacks on. The skill uses
them and makes none of its own. It needs to know no katai file, header line
or command, so name none: say "the issue `upload-retries`, stacked on
`AB-12`", not "the plan's `Branch:` and `Base:`".

Name in the stage's message which skill took the step, as
`tracker: <skill>`, so that a missed hand-off shows.
