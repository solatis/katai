For each plan or item in flight, the step script read its plan's header lines,
its branch, its pull request and the handed files of the lessons folder, and
decided its stage. Read nothing more: the plan is the next stage's whole input
and is not re-read here.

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

A plan that reads `Status: reviewed` waits for the postmortem of its unit
where the unit has a handed file, `<unit>-handed.md` in the lessons folder,
and its command is `kt-postmortem <unit>`. Otherwise it waits for the merge,
and its command is `kt-merge <item>`, also where its pull request is closed.
The build stage writes that status when the owner approves the build review,
and writes the handed file once every plan of the unit reads reviewed. The
postmortem opens the merge of the unit when it ends. A unit whose handed file
stays after its plans are gone, as after a typed `kt-merge`, shows as
`unit <unit>`, and its command is `kt-postmortem <unit>`. Where the lessons
folder could not be read, the stage of a reviewed plan is unknown, and its
command is `kt-postmortem <unit>` once the folder can be read, because the
postmortem goes on to the merge where no postmortem waits. Two cases of a
reviewed plan go elsewhere. A pull request that merged outside the stages
reads as merged. An open pull request whose checks read red waits for the
build, which starts the issue at its CI and sets the status back to `approved`
only when it shows the review again. Any other open pull request waits for the
build at its checks and reviews, and its command is `kt-build <item>`.

When the argument holds only work in flight, reply with exactly three
sections, each a `# Name` heading:

- `# Workflow` -- one line acknowledging the workflow.
- `# Position` -- per issue, at most three lines: the plan's file and its
  `Status:`; the branch and its commit count over the plan's `Base:`; the
  pull request, its state and the stage. Then one line per kind of
  leftover.
- `# Next` -- one line per issue: the command the owner types next, with
  its argument.

Then wait, where the argument holds only work in flight. Where it also names
items that have not started, run the command of this step's Next line, which
seeds them.

The inputs are the same from a cleared session and from any checkout or
linked worktree of the repository: the values the step script read, the
plans folder, GitHub and the skills that cover a step. Nothing comes from an
earlier conversation.

Correct: the argument is `#12`, the plan `retry-uploads-plan.md` says
`Item: #12` and `Status: approved`, and no branch `retry-uploads` exists. You
report the build stage waiting and name `kt-build #12`. Or: the plan says
`Status: reviewed`, its pull request is open with a head whose runs still go,
and its unit has no handed file. You report the merge stage waiting and name
`kt-merge #12`, which waits for the runs before it lands the pull request.

Incorrect: the same state, and you seed the unit again, put the plan's
settled choices back to the owner, and wait for `kt-plan`. Or: the branch
`retry-uploads` exists with no commits yet, and you list it as a leftover
because it is not the base.
