Write one plan per issue, `<slug>-plan.md` in {{plans_folder}}, in the
shape below, with `Status: draft`. Create the folder when it is missing. The
names are copied from the seed report verbatim; they are never retyped or
reworded.

A plan starts with these header lines, in this order. They are how every
later stage finds an issue's item, unit, branch, base, title and state.

```
Status: draft | approved | reviewed
Item: <item> | <item> existing | none
Unit: <unit slug>
Branch: <branch>
Base: <base> | <branch of the issue it stacks on>
PR title: <PR title>
Lands on: <base>, <release line>, ...
Reviewer: <login>
Merge style: squash | fast-forward | merge commit
Merge when: host rule[, checks passed][, approved][, approved by reviewer][, threads resolved]
Commit checks: <commands> | none
PR body: <what the body holds, and its source>
Invoked: <skill> | none
Steps: tracker <skill | none>, pull requests <skill>, CI <skill | none>, merge <skill>
```

- `Status:` the state of the issue across the stages: `draft` when this
  stage writes the plan, `approved` when the owner approved the review of
  the plans, and `reviewed` when the owner approved the build review of its
  pull request. This stage writes the first two. The build stage writes the
  third, and sets it back to `approved` when it shows that build review
  again. It does so only where the checks of the head read red, which takes
  the issue back to its CI and its review. The later stages read the line.
- `Item:` the item that the step which creates items made; `existing` and
  the item, for an item the unit did not make; or `none`, where the
  repository uses no tracker and the plan is the item.
- `Unit:`, `Branch:`, `Base:` and `PR title:` as the seed report fixed them.
- `Lands on:` the base, then each release line that takes this issue: a line
  that the instruction files, the seed report's answers or a covering skill
  say takes every merge, and a line that takes a merge only when named,
  where the owner named it for this issue.
- `Reviewer:` the person who is asked to review: the one the instruction
  files name, else the one the skill that covers pull requests names, else
  the seed report's answer, else the login that `approvals: {{approvals}}`
  counts most often. With none of these, or with the answer "nobody", the
  line is absent.
- `Merge when:` the seed report's `merge when:` line as it is, without
  the source after `--` that the seed report gives it. Its words are joined
  by commas. The merge stage judges the issue's pull request against these
  conditions, and it counts `host rule`, the host's protection of the
  base, as part of every rule, also where the line leaves it out.
- `Merge style:`, `Commit checks:` and `PR body:` the seed report's lines for
  the merge style, the checks each commit runs and the pull request body,
  without the source after `--` that the seed report gives each value. What
  the body holds keeps its own source, such as the pull-request template.
  `PR body:` is absent where the body is empty. These lines are how the build and
  merge stages learn the facts of the local note, which they do not read.
- `Invoked:` and `Steps:` the seed report's `invoked:` and `steps:` lines,
  without their sources.

The plan is the only memory of its issue across sessions, with the seed
report before it. It exists on this machine only. The merge stage deletes it
after the issue lands, once every reason it carried is in a comment or a
document.
