Write one plan per work item, `<slug>-plan.md` in {{unit_folder}}, in the
shape below, with `Status: draft`. The plan's folder names its unit, so the
plan has no line for it. The names are copied from the seed report verbatim,
and never retyped or reworded.

A plan starts with these header lines, in this order. They are how every
later stage finds a work item's ticket, branch, base, title and state.

```
Status: draft | approved | reviewed | merged
Ticket: <ticket> | <ticket> existing | none
Branch: <branch>
Base: <base> | <branch of the work item it stacks on>
PR title: <PR title>
Lands on: <base>, <release line>, ...
Reviewer: <login>
Merge style: squash | fast-forward | merge commit
Commit checks: <commands> | none
PR body: <what the body holds, and its source>
Invoked: <skill> | none
Steps: tracker <skill | none>, pull requests <skill>, CI <skill | none>, merge <skill>
```

- `Status:` the state of the work item across the stages: `draft` when this
  stage writes the plan, `approved` when the owner approved the review of
  the plans, `reviewed` when the owner approved the build review of its
  pull request, and `merged`, which the merge writes once the work item
  lands and each reason of the plan is in a comment or a document, or was
  declined with its reason in the work item's audit. This stage
  writes the first two. The build stage writes the
  third, and sets it back to `approved` when it shows that build review
  again. It does so only where the checks of the head read red, which takes
  the work item back to its CI and its review. The later stages read the
  line.
- `Ticket:` the ticket that the step which creates tickets made; `existing`
  and the ticket, for a ticket the unit did not make; or `none`, where the
  repository uses no tracker and the plan is the ticket.
- `Branch:`, `Base:` and `PR title:` as the seed report fixed them.
- `Lands on:` the base, then each release line that takes this work item: a
  line that the instruction files, the seed report's answers or a covering
  skill say takes every merge, and a line that takes a merge only when
  named, where the owner named it for this work item.
- `Reviewer:` the person who is asked to review: the one the instruction
  files name, else the one the skill that covers pull requests names, else
  the seed report's answer, else the login that `approvals: {{approvals}}`
  counts most often. With none of these, or with the answer "nobody", the
  line is absent.
- `Merge style:`, `Commit checks:` and `PR body:` the seed report's lines for
  the merge style, the checks each commit runs and the pull request body,
  without the source after `--` that the seed report gives each value. What
  the body holds keeps its own source, such as the pull-request template.
  `PR body:` is absent where the body is empty. These lines are how the build and
  merge stages learn the facts of the local note, which they do not read.
- `Invoked:` and `Steps:` the seed report's `invoked:` and `steps:` lines,
  without their sources.

The plan is the only memory of its work item across sessions, with the seed
report before it. It exists on this machine only. The merge stage marks it
merged after the work item lands, once each reason it carried is in a
comment or a document, or was declined with its reason in the work item's
audit. The plan stays in the unit's folder.
