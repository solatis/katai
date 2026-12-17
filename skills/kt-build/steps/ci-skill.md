Start CI for the pushed head of {{work_item}} and watch it. This is the CI step,
and {{ci_skill}}, which the plan's `Steps:` line names, takes it, as
"Handing a step to a skill" says. The skill gets the branch {{branch}} and the
pushed head's SHA. Where the skill watches in the background, go on to the
next work item without waiting.
