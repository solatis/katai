## Handing a step to a skill

A stage says what has to happen, and a skill may say how it happens. The
stage keeps the order of the steps and the gates, and the skill supplies how
the step is done. The skill that takes a step is the one the plan's `Steps:`
line names for it. A skill the line names that this session does not list is
a stop, and the owner decides.

Load the skill before its step, whole. Say which step it takes, and give in
words the values that the plan fixed for it, such as the pull request's
number and title, the branch, the base and the lines the change lands on. The
skill uses them and makes none of its own, and it needs to know no katai
file, header line or command. The skill that takes the merge supplies the
mechanics of the style the step names, and only those.

Name in the closing lines which skill took each step, such as
"merge: <skill>" or "tracker: gh issue close", so that a missed hand-off
shows.
