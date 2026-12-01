## Handing a step to a skill

A stage says what has to happen, and a skill may say how it happens. The
stage keeps the order of the steps and the gates, and the skill supplies how
the step is done. The skill that takes a step is the one the plan's `Steps:`
line names for it, and this stage decides nothing again from the skill
descriptions. A skill the line names that this session does not list is a
stop, and the owner decides.

Load the skill before its step. Say which step it takes, and give in words
the values that the plan fixed for it, such as the branch, the base, the
title, the reviewer and the pull request. The skill uses them and makes none
of its own. It needs to know no katai file, header line or command, so name
none: say "the branch `upload-retries` onto `main`", not "the plan's
`Branch:` and `Base:`".

Name in the build-stage message which skill took each step, such as
"pull request: <skill>" or "CI: gh pr checks", so that a missed hand-off
shows.
