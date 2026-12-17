The work items of this run, each with where a build of it would start now,
as GitHub shows its pull request at this call. A work item whose review the
owner approved, or that was past the build when the run opened, reads "past
the build". One whose head ended red since its approval reads "starts at the CI
of its head", and the next `kt-build` for the unit takes it back to its CI
and its review. Others merged outside the stages or stopped:

{{work_items}}

The owner's open pull requests as GitHub shows them now, for the runs and the
states that the message reports:

{{pulls}}

Write the build-stage message. Where the step `handover` follows, that step
says where the message goes, and you post it there once. Else post it now. The
owner has seen each pull request in its review, so the message repeats none
of it. It is exactly, per work item in landing order, one line: the pull
request's URL, the change in plain words, and the state of the runs on its
pushed head, or of the local checks where there is no CI. Under that line,
only what the owner has not seen in a review of it: a commit pushed after the
approval, with `git diff <reviewed head>..<branch>`; a check whose saved file
is missing, named as not run; an audit's "Needs a human" finding that is
still open; a comment of another reviewer that is still unsettled. After the
work items, one line per local service the build left running, and none
where it left none. Then one last line on the merge of the unit.

The plans of the unit that hold its merge back, each with its reason:

{{held_back}}

Where that is "none", the last line says that the postmortem of the unit
opens next, and the merge after it, and the step `handover` follows. Where
every plan of the unit merged, the last line says so. Else the last line names
each of those work items with its reason. A work item whose runs are still
going opens the postmortem later: once they are green, `kt-build`, which the
owner types for the unit, comes straight to this message and goes on to the
postmortem. Where a run ends red instead, `kt-build` takes that work item
back to its CI and its review. Any other reason is the owner's decision.
Where no step follows, end your turn, and do not ask whether to merge.
