For each plan or ticket in flight, the repository state holds its plan's
header lines, its branch, its pull request and the record `postmortem.md` of
each unit folder, and the step script decided its stage. A plan that reads
`Status: merged` and a seed report that reads `Status: planned` stay in their
unit's folder, and are not in flight. A seed report that reads
`Status: seeded` is in flight and waits for the plan stage. Read nothing
more. The plan is the next stage's whole input, and this step does not read
it again.

Each work item in flight, with its position and its stage:

{{position}}

The command each work item waits for:

{{next}}

The leftovers:

{{leftovers}}

Where the position shows no branch for a plan, and the stage is not "merged
outside the stages", the pull request may be older than the owner's last 200
that the repository state holds. Read it with
`gh pr list --head <branch> --state all --json number,state,headRefOid`: a
merged one means "merged outside the stages", and the owner types
`kt-merge <ticket>`, which runs what is left.

A plan that reads `Status: reviewed` waits for the postmortem of its unit
where the unit's record, `postmortem.md` in the unit's folder, reads
`Status: waiting`, and its command is `kt-postmortem <unit>`. Otherwise it
waits for the merge, and its command is `kt-merge <ticket>`, also where its
pull request is open with runs still going. A closed pull request waits for
the merge too, which reports it to the owner. The build stage writes that
status when the owner approves the build review, and writes the waiting
record once every plan of the unit reads reviewed. The postmortem writes the
record with `Status: recorded` and opens the merge of the unit when it ends.
A unit whose record still reads `waiting` after its plans read merged, as
after a typed `kt-merge`, has no plan in flight, so the list of work in
flight shows it as a row of its own, `unit <unit>`, and its command is
`kt-postmortem <unit>`.

Where the units folder could not be read, the stage of a reviewed plan is
unknown. The units folder is the folder that holds every unit's folder. The
command is then `kt-postmortem <unit>` once the folder can be read, because
the postmortem goes on to the merge where no postmortem waits.

A reviewed plan goes elsewhere in two cases. A pull request that merged
outside the stages reads as merged. An open pull request whose checks read
red waits for the build, which starts the work item at its CI and sets the
status back to `approved` only when it shows the review again.

An open pull request of a plan that does not read `reviewed` waits for the
build at its checks and reviews, and its command is `kt-build <ticket>`.

When the argument holds only work in flight, reply with exactly three
sections, each a `# Name` heading:

- `# Workflow` -- one line acknowledging the workflow.
- `# Position` -- per work item, at most three lines: the plan's file and its
  `Status:`; the branch and its commit count over the plan's `Base:`; the
  pull request, its state and the stage. Then one line per kind of
  leftover.
- `# Next` -- one line per work item: the command the owner types next,
  with its argument.

Then wait, where the argument holds only work in flight. Where it also names
tickets that have not started, run the command of this step's Next line, which
seeds them.

The inputs are the same from a cleared session and from any checkout or
linked worktree of the repository: the values of the repository state, the
unit folders, GitHub and the skills that cover a step. Nothing comes from an
earlier conversation.

Correct: the argument is `#12`, the plan `retry-uploads-plan.md` says
`Ticket: #12` and `Status: approved`, and no branch `retry-uploads` exists. You
report the build stage waiting and name `kt-build #12`. Or: the plan says
`Status: reviewed`, its pull request is open with a head whose runs still go,
and its unit has no waiting record. You report the merge stage waiting and name
`kt-merge #12`, which waits for the runs before it lands the pull request.

Incorrect: the same state, and you seed the unit again, put the plan's
settled choices back to the owner, and wait for `kt-plan`. Or: the branch
`retry-uploads` exists with no commits yet, and you list it as a leftover
because it is not the base.
