The pull request of {{work_item}} merged outside the stages, while its plan,
{{plan}}, does not read `{{merged_status}}` yet. Report it as "merged outside
the stages". Where the owner's argument named it, run the steps of the merge
that its pull request did not run. They close its ticket where it is still
open, mark its plan merged, close the milestone it completed, and, where its
plan was the last of its unit, remove the unit's worktree. Where a finding of
the "Unlanded from the plan" section of the work item's audit has no
`applied` or `declined` line, the plan keeps its status, those findings are
listed, and the owner decides.
