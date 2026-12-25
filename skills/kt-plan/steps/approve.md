Change each plan's `Status:` line from `draft` to `approved`, so that a
cleared session reads them as approved. Then, as the last write, change the
`Status:` line of the seed report, {{seed_report}}, from `seeded` to
`{{planned_status}}`, and add the line `Plans approved: <today's date>` below
it. The seed and the plan stage then read the report as planned and leave it
out of the work in flight. An approval that a session cut off between the two writes leaves
the report at `seeded`, and the stage's stop names it. The tasks and the
answers of the attack and the audits stay in {{checks_folder}} for the history
of the unit.

Then write the plan-stage message. The step `handover` says where it goes, and
the stage does not wait for the owner: it goes on to that step. It is exactly:

- one line per work item in landing order with its ticket (or "no ticket"),
  its branch and its plan's path
- the owner's remarks quoted, if any, with how the plans now honor them and
  the hits of each remark's search that the plans do not fix
- each rule of the project, general preference and reason written from a
  remark of the approval, with its file, an earlier remark of the owner that
  says the opposite, quoted, each instruction that says the opposite or
  pulls against it, and the code outside the work item that breaks it
- the sentences written into the local note, with where
- one line saying that the build of the unit opens next

Correct: the seed report names two work items, `cache-expiry` and
`cache-metrics`, which stacks on it. The repository's history shows GitHub
issues in use and no skill covers its tracker, so you create issue #41 with
the seed report's title, then issue #42 with `Depends on #41`. You read the
rule files, write both plans, check them, show both in one review and end
your turn. The owner approves with one remark about a sketch; you rewrite
that sketch, run the step check on that plan, set both statuses to
approved, mark the seed report planned, write the message and run the next
step.

Incorrect: the owner approves the plans and you create the first branch
because the plans are approved. Or: you show each plan in its own review, so
the owner approves the metrics plan before seeing the cache plan it stacks
on. Or: the approval carries a remark, and you show the plans again and wait
for a second approval. Or: the owner's reply asks why a column is needed,
and you set the plans to approved because the reply sounds friendly. Or: you
shorten the ticket's title from the one the seed report fixed. Or: the history
shows another tracker's keys and no skill takes the step, and you create a
GitHub issue anyway. Or: the body says what each plan delivers and nothing
else, so the owner meets the planner's choices for the first time beside
the code.
