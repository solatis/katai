Push the branch {{branch}} and open its pull request onto {{base_branch}}.
This is the pull requests step, and {{pull_request_skill}} takes it, as
"Handing a step to a skill" below says.

The skill gets, in words, the branch {{branch}}, the base branch
{{base_branch}}, the PR title "{{pr_title}}" and the reviewer {{reviewer}}, and
the body that the plan's `PR body:` line says, {{pr_body}}, filled in from
the plan and the change, or an empty body where the line is absent. With
`none` as the reviewer, nobody is asked to review.

For a stacked work item, the base branch is the parent's branch, so the pull
request's diff shows only its own commits.
