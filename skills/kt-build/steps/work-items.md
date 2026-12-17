The work items of this run, in landing order, each after the work item its
`Base:` names, with where its build starts:

{{work_items}}

The changed tracked files of the unit's worktree, where its work items are
built: {{tracked_changes}}. A worktree that does not exist yet counts 0.
Where that is other than 0, they are the owner's decision before anything
else: ask the owner, and go on only after the answer. Untracked files are
not counted here, although the step script switches the worktree to another
work item only where it holds none.

Report each work item that stops, with its reason, and each that merged
outside the stages, with the command its line names. The owner decides on
those. A work item past the build has nothing left to build or review. Where
every work item of the run is past the build or merged, and one at least is
past it, the run goes on to the build-stage message. A reviewed work item
whose head ended red is not past the build, and starts at the CI of its
head. Where no work item starts at its commits, its CI or its review, and
the run does not go on to the message, this is the last step of the turn:
say so, and end your turn.
