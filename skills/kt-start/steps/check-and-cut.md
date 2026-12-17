## Check and cut

This is for candidates cut from goals. They share the milestone's context,
and how they are cut is what the owner chooses between, so the context step
runs for all of them before the question.

Check each candidate against the tree, not against its description. Has it
already landed? Are the things it builds on present, or in another
candidate? Does it need the owner's hands or an outside party rather than
commits? A candidate the tree shows as landed is stale: report it, and do
not offer it.

A candidate is offered as a work item only when it is right-sized: one
subject; mergeable on its own, so that the base builds and passes lint and
tests after it lands; exercised by a test or a command that exists when it
lands. The size of a work item is the length of its commit list, so first
write each candidate's whole commit list, from the context step: small
commits that each do one thing, in the commit form of the repository.
A candidate too large to review as one change is split into work items at
the points where the base stays green. A small candidate is offered as it is,
or folded into a candidate on the same subject where the owner would review
the two as one change anyway.

The label of such a choice is the work item in a few words and its commit
count.
The description says, in two or three sentences, what the owner will have
to review: the directories and files touched, whether the code is new or
edited, how much of it is library code, tests, fixtures or documents, and
what it depends on, "stacks on <other choice>" where it needs that choice's
code and "independent" otherwise. Recommend a set that shares context, so
that one context load and one challenge round serve all of it, and whose
commits total about 15 or fewer, so that the review is one sitting; a set
that runs over says so.
