The pull requests of this run, in landing order, each after the pull request
its base branch belongs to, with the entry check of each:

{{pulls}}

Each pull request is judged against its plan's merge rule, the
`Merge when:` line. A plan without the line is judged by `host rule`, with
`checks passed` where the repository has CI. A pull request is ready when
all of these hold, and the line of one that is not says which failed:

- Its plan is in the plans folder, its pull request is open, and the plan's
  merge rule holds only words that katai knows. A pull request with no plan
  is not this stage's to merge.
- Its head SHA on GitHub is the local branch's head, so the code that lands
  is the code that was pushed and reviewed.
- Under `checks passed`, every check on that head passed. A check that
  still runs, or no check at all, waits, because CI may not have started.
- No reviewer requests changes. A review that the host requires waits for
  it. Under `approved`, someone approved the head, and under
  `approved by reviewer`, the plan's `Reviewer:` did. An approval of an
  older head does not count.
- GitHub would accept the merge, as the pull request's merge state shows.
  The merge state carries what the host requires on the base, which is
  `host rule`. The merge state is `CLEAN`, `HAS_HOOKS` or `UNSTABLE`, or
  `BEHIND` under a fast-forward, whose step rebases. `UNSTABLE` shows a
  check that the host does not require, which counts only under
  `checks passed`. `BLOCKED` stops on a failed check, and waits where a
  check still runs or CI may still start one, or where a review that the
  host requires is missing. Otherwise `BLOCKED` stops, also where the
  repository has no CI to run a check. A state that stayed `UNKNOWN` after
  the read asked GitHub twice stops it.
- Under `threads resolved`, no review thread of another person is open.
- The step check of the standards reports 0 findings over its range. A
  finding, or a pull request whose check did not run, stops it.
- Its base is the base branch, or the branch of a pull request that lands
  before it in this run.

Every condition is judged, and a stop wins over a wait: a pull request that
one condition stops and another makes wait is stopped, so that it never
waits for a condition while another one already stops it.

A pull request that waits on a condition time can meet lands after the
others, through the step `wait`, and so does every pull request stacked on
it. A pull request that stopped stops every one stacked on it: tell the
owner which condition failed and why, and the owner decides. The others
proceed.

The owner may overrule a failed check or unresolved threads in words, and
nothing else. The line of such a stop names the value of the overrule,
`<slug>:<condition>:<head>`. Run the command of "the owner overruled a
stop" with that value, joined by commas with the overrules that the run
holds: {{overrules}}. The merge opens again and judges the run anew, so the
pull requests stacked on the overruled one land in the same run. An
overrule holds for the head it names, so a push asks the owner again. A
change request, a conflict, a head that differs, findings of the step check
and every other block are never overruled, and a review that the host
requires waits.

These are the pull requests whose pushed head the owner approved in the
build's review, read back from the owner's review channel. Where the channel
cannot show an approval, such as this conversation in a cleared session, ask
the owner which of them to merge before the first one lands. Other people's
unresolved review threads are listed to the owner with their pull request.
Under `threads resolved` they stop it, and otherwise the merge goes on.
