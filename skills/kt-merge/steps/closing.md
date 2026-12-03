The issues this run landed: {{landed}}. The worktrees of units that git
kept, because they hold changes: {{kept_worktrees}}. The units this run
handed to the postmortem stage, each with the file in the lessons folder
that marks it:

{{handed}}

The owner's open pull requests as GitHub shows them now:

{{pulls}}

Close with one line per pull request this run landed: `<branch>: #<pr> merged
by <style>, <n> commits, <first sha>..<last sha>`, plus "rebased first" where
its step rebased; then each release line with the SHA of its pick, or the
reason it stopped; then "item <item> closed", "item <item> <state>, left" or
"no item"; then ", milestone <title> closed" or ", milestone <title> open:
<unmet line>" where a milestone was read; then "plan deleted", or the rows
that kept it; then the number of unresolved threads of other people that the
step `pulls` showed for it; then who took each step, such as "merge: <skill>"
or "tracker: gh issue close". Add one line per pull request that stopped, with
the reason, and one line per unit handed to the postmortem stage. Add one line
per worktree that git kept, with its path. The owner removes such a worktree
once its changes are dealt with.

Where the Next below names the step `handover`, run its command: that step
opens the postmortem stage and says where the closing lines go. Otherwise post
the closing lines. The step `wait` prints this text above its own, and no
outcome of `wait` leads to `handover`. Where `wait` prints this text and the
closing lines name a handed unit, say in them that the owner types
`kt-postmortem` to run its postmortem.

Where the owner then overrules the failed check or the unresolved threads
of a pull request that stopped, run the command of "the owner overruled a
stop" under Next, with `<overrule>` replaced by `<slug>:checks:<head>` or
`<slug>:threads:<head>`. `<head>` is the first 12 characters of the pull
request's head commit, as the lines above show it, or the whole commit.
The command keeps the overrules that the run holds: {{overrules}}.

Correct: `cache-expiry` (#20) and `cache-metrics` (#21, stacked on expiry) are
green, GitHub would accept #20, and the step check shows 0 findings for both.
The style is fast-forward. You land #20 by its step, see it merged, retarget
#21 to the base, delete `cache-expiry`, close #41 and delete its plan. The
step of #21 reads its merge state again, now against the base, and you land
it the same way. #21 closed the last open issue of its milestone, and the base
meets every line of its list, so the milestone closes as the instruction
files say.

Incorrect: you delete `cache-expiry` before retargeting #21, and GitHub closes
#21. Or: the build-stage message said green, the step shows a check still
running, and the merge runs on the message. Or: the push is rejected and you
retry with force. Or: the seed report said the unit finishes the milestone,
and you close it on that claim without checking the list against the base.
Or: GitHub's review decision is `APPROVED` by someone other than the plan's
`Reviewer:`, the plan's `Merge when:` line does not name
`approved by reviewer`, and you stop the merge for the plan's reviewer.
Or: no style is known, and you squash because most repositories do. Or:
you check out the release line in this checkout to pick onto it, and the
checkout fails because another worktree holds the line. Or: a colleague
left two unresolved threads, and you resolve them before the merge.
