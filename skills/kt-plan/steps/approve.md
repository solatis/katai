Change each plan's `Status:` line from `draft` to `approved`, so that a
cleared session reads them as approved, and delete the seed report,
{{seed_report}}. Delete the task files of the attack and the audits,
`<slug>-plan-attack-task.md`, `<slug>-plan-audit-code-task.md` and
`<slug>-plan-audit-tests-task.md` in {{plans_folder}}. The answers of the
attack and the audits, `<slug>-plan-attack.md`, `<slug>-plan-audit-code.md`
and `<slug>-plan-audit-tests.md`, stay for the merge.

Then write the plan-stage message. The step `handover` says where it goes, and
the stage does not wait for the owner: it goes on to that step. It is exactly:

- one line per issue in landing order with its item (or "no item"), its
  branch and its plan's path
- one line naming who took the tracker step, such as
  "tracker: <skill> <step>", "tracker: gh issue create" or "tracker: none"
- the owner's remarks quoted, if any, with how the plans now honor them and
  the hits of each remark's search that the plans do not fix
- the sentences written into the local note, with where
- the open questions the plans recorded, each with the recommendation the
  approval has now settled
- one line saying that the build of the unit opens next

Correct: the seed report names two issues, `cache-expiry` and
`cache-metrics`, which stacks on it. The repository's history shows GitHub
issues in use and no skill covers its tracker, so you create issue #41 with
the seed report's title, then issue #42 with `Depends on #41`. You read the
rule files, write both plans, check them, show both in one review and end
your turn. The owner approves with one remark about a sketch; you rewrite
that sketch, run the step check on that plan, set both statuses to
approved, delete the seed report, write the message and run the next step.

Incorrect: the owner approves the plans and you create the first branch
because the plans are approved. Or: you show each plan in its own review, so
the owner approves the metrics plan before seeing the cache plan it stacks
on. Or: the approval carries a remark, and you show the plans again and wait
for a second approval. Or: the owner's reply asks why a column is needed,
and you set the plans to approved because the reply sounds friendly. Or: you
shorten the item's title from the one the seed report fixed. Or: the history
shows another tracker's keys and no skill takes the step, and you create a
GitHub issue anyway. Or: the body says what each plan delivers and nothing
else, so the owner meets the planner's choices for the first time beside
the code.
