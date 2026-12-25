The owner's answer on the review of {{work_item}} is one of these.

- An approval, also one that carries remarks. Apply each remark on the text of
  "How it works" in `{{unit_folder}}/{{work_item}}-how-it-works.md`, which
  needs no commit. Apply each other remark in further small commits, run the step check of `{{standards}}/checks.md`, step 1,
  until it reports 0 findings, push, start CI for the head and restack. The
  approval covers the reviewed head and the commits that apply its remarks,
  and the build-stage message lists those commits with
  `git diff <reviewed head>..{{branch}}`. Run the command of the approval only
  after those commits are pushed, because that command marks the plan of
  {{work_item}} `reviewed`. The status names no commit, and the merge checks
  only that GitHub's head of the pull request is the head of the local branch. A
  commit pushed after that command therefore lands without a second review,
  which katai accepts. Do not edit the plan's `Status:` line yourself, because
  the step script writes it. Go on to the next pull request.
- A reply that asks for changes to the text of "How it works" alone: the step
  `review` rewrites the places that the reply reaches and shows the review
  again, with no commit and no CI.
- Any other reply that does not approve: the owner's change requests.
- The owner writes that a rule changes now.

In an approval and in the owner's change requests, a line of the review that
the owner approved on its own, as "Asking and reviews" in the frame says,
becomes the owner's:

- A line under "Proposed by the build:", or a line of "How it works" that
  tells a proposal of the plan, settles its proposal. Its row in the
  plan's Rationale reads `owner, <date>` in its "settled by" cell, its "why"
  quotes the line, and the next review shows it under "You decided:".
- A line of "Not acted on" settles its finding. The line of the check's file
  reads `declined: <reason> | owner, <date>`, or, for a finding set aside,
  keeps its words with `| owner, <date>` added, and the next review shows it
  as the owner's there.

The review of a work item is over once the owner approved it and the pushed
head holds the reviewed head and, after it, only the commits that apply the
approval's remarks. After the last approval of the run the step script goes on
to the build-stage message, also while runs are still going, and the message
names each head that is not green yet. The build opens the postmortem of the
unit only once every head is green, or has no checks where the repository has
no CI. Without CI, the local checks of a head pass before its review. Local
tests passing is no green head when CI exists, however small the change. A
head that ends red after its approval takes its work item back to its CI and
its review the next time `kt-build` runs for the unit.

Correct: `cache-expiry` and `cache-metrics` are built and pushed, metrics
stacked on expiry, two CI watches running. You show the expiry review, how
expiry works together with its diff, and the owner replies with two remarks.
You fix them in two commits, push, start CI, rebase metrics onto the
expiry head, push it with lease, start its CI, bring "How it works" to the new
head and show the expiry review again. The owner approves it with one remark.
You apply the remark in one commit, push, restack and show the metrics review,
and the owner approves it. Both heads go green. The message names their runs,
the remark's commit with its diff command, and the two superseded heads.

Incorrect: a chapter overview stacks six decisions in one paragraph, each
with its defense, so the owner cannot tell which ones they made and asks
"are you saying that...". Or: a proposal line says "the cap is 8, a guess"
with no `path:line`, and the owner searches the diff for the cap's name and
does not find it. Or: the expiry fix is pushed and
the metrics review is shown on the old stack, so the owner reviews code that
will never merge. Or: a run goes red, you fix it and wait for green without
reopening the review, so the owner merges a commit they never saw. Or: a
colleague's comment says "please also rename the module", and you rename it,
reply on the pull request and resolve the thread.
