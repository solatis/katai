Every issue of this run is over or stopped:

{{issues}}

The owner's open pull requests as GitHub shows them now, for the runs and the
states that the message reports:

{{pulls}}

Post the build-stage message. It is exactly, per issue in landing order: the
item and the branch; the pull request's URL and base; a summary of the change
in plain words; each deviation from the plan with the reason the code forced
it; the comment checks in three lines, which are the last line of the step
check at the reviewed head with the number of files it skipped, the number
of parts read and the number of stops of each reader round with how many each
way closed, and the audit's findings applied and declined, each line "not
run" when its saved file is missing, followed by the audit's "Needs a human"
findings; each comment of another reviewer with how it was settled; the
review's outcome, with the commits that applied the remarks of its approval
and `git diff <reviewed head>..<branch>`; the runs and their state for the
pushed head, and any superseded heads, or the local checks that ran when
there is no CI; who took the pull request and CI steps, such as
"pull request: <skill>" or "CI: gh pr checks"; the command
`git diff <base>...<branch>`. After the issues, one line naming the local
services the build started and removed, or "none". Then one line saying the
merge waits for the owner to type `kt-merge`.

Then wait. Do not ask whether to merge; the owner types `kt-merge` when they
are ready.
