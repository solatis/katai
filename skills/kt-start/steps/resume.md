For each plan or item in flight, the step script read its plan's header
lines, its branch and its pull request, and decided its stage. Read nothing
more: the plan is the next stage's whole input and is not re-read here.

Each issue in flight, with its position and its stage:

{{position}}

The command each issue waits for:

{{next}}

The leftovers:

{{leftovers}}

Where the position shows no branch for a plan, and the stage is not "merged
outside the stages", the pull request may be older than the owner's last 200
that the step script read. Read it with
`gh pr list --head <branch> --state all --json number,state,headRefOid`: a
merged one means "merged outside the stages", and the owner types
`kt-merge <item>`, which runs what is left.

An open pull request waits for the build at its checks and reviews, or,
where its checks passed and the review of its head is approved, for the
merge. Read the review of its head in the owner's review channel, and name
`kt-merge <item>` where it is approved, after the owner reads the diff, and
`kt-build <item>` where it is not.

When the argument holds only work in flight, reply with exactly three
sections, each a `# Name` heading:

- `# Workflow` -- one line acknowledging the workflow.
- `# Position` -- per issue, at most three lines: the plan's file and its
  `Status:`; the branch and its commit count over the plan's `Base:`; the
  pull request, its state and the stage. Then one line per kind of
  leftover.
- `# Next` -- one line per issue: the command the owner types next, with
  its argument.

Then wait, where the argument holds only work in flight. A run whose
argument also names items that have not started goes on with the command of
Next, which seeds them.

The inputs are the same from a cleared session and from any checkout or
linked worktree of the repository: the values the step script read, the
plans folder, GitHub and the skills that cover a step. Nothing comes from an
earlier conversation.

Correct: the argument is `#12`, the plan `retry-uploads-plan.md` says
`Item: #12` and `Status: approved`, and no branch `retry-uploads` exists.
You report the build stage waiting and name `kt-build #12`.

Incorrect: the same state, and you seed the unit again, put the plan's
settled choices back to the owner, and wait for `kt-plan`. Or: the branch
`retry-uploads` exists with no commits yet, and you list it as a leftover
because it is not the base.
