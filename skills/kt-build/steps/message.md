The issues of this run, each with where a build of it would start now, as
GitHub shows its pull request at this call. An issue whose review the owner
approved, or that was past the build when the run opened, reads "past the
build". One whose head ended red since its approval reads "starts at the CI
of its head", and the next `kt-build` for the unit takes it back to its CI
and its review. Others merged outside the stages or stopped:

{{issues}}

The owner's open pull requests as GitHub shows them now, for the runs and the
states that the message reports:

{{pulls}}

Write the build-stage message. Where the step `handover` follows, that step
says where the message goes, and you post it there once. Else post it now. It
is exactly, per issue in landing order: the item and the branch; the pull
request's URL and base; a summary of the change in plain words; each deviation
from the plan with the reason the code forced it; the comment checks in three
lines, which are the last line of the step check at the reviewed head with the
number of files it skipped, the number of parts read and the number of stops
of each reader round with how many each way closed, and the audit's findings
applied and declined, each line "not run" when its saved file is missing,
followed by the audit's "Needs a human" findings; each comment of another
reviewer with how it was settled; the review's outcome, with the commits that
applied the remarks of its approval and `git diff <reviewed head>..<branch>`;
the runs and their state for the pushed head, and any superseded heads, or the
local checks that ran when there is no CI; who took the pull request and CI
steps, such as "pull request: <skill>" or "CI: gh pr checks"; the command
`git diff <base>...<branch>`. After the issues, one line naming the local
services the build started and removed, or "none". Then one last line on the
merge of the unit.

The plans of the unit that hold its merge back, each with its reason:

{{held_back}}

Where that is "none", the last line says that the postmortem of the unit
opens next, and the merge after it, and the step `handover` follows. Where
every plan of the unit merged, the last line says so. Else the last line names
each of those issues with its reason. An issue whose runs are still going
opens the postmortem later: once they are green, `kt-build`, which the owner
types for the unit, comes straight to this message and goes on to the
postmortem. Where a run ends red instead,
`kt-build` takes that issue back to its CI and its review. Any other reason is
the owner's decision, and the owner may type `kt-merge` for a reviewed issue
meanwhile. Where no step follows, end your turn, and do not ask whether to
merge.
