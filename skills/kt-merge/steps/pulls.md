The pull requests of this run, in landing order, each after the pull request
its base branch belongs to, with the entry check of each:

{{pulls}}

Each pull request is judged against its plan's merge rule, the
`Merge when:` line, whose words are `host rule`, `checks passed`,
`approved`, `approved by reviewer` and `threads resolved`. `host rule` is
part of every rule: what GitHub's protection of the base requires. A plan
without the line gets `host rule`, with `checks passed` where the
repository has CI. A pull request is ready when all of these hold, and the
line of one that is not says which failed:

- Its plan is in the plans folder, its pull request is open, and the plan's
  `Merge when:` line holds only the words above. A pull request with no
  plan is not this stage's to merge.
- Its plan reads `Status: reviewed`. The build stage writes that status when
  the owner approves the build review of the pull request. It shows that
  review again only where the checks of the head read red, which takes the
  issue back to its CI, and it then sets the status back to `approved`. A plan
  that reads `approved` stops its pull request, and the owner's way past it is
  the build review. Under `checks passed`, a reviewed plan whose head reads
  red stops here on its checks. The owner may overrule them, or type
  `kt-build`, which takes the issue back to its CI and its review.
- Its head SHA on GitHub is the local branch's head, so the code that lands
  is the code that was pushed. A commit pushed after the owner approved the
  build review lands without a second review, because the status names no
  commit. katai accepts that case, because a status that named the commit
  would ask for a new review after every push.
- Under `checks passed`, every check on that head passed. A check that
  still runs waits. A head without any check waits where the repository has
  CI, which may not have started, and stops where it has none.
- No reviewer requests changes. Where the host requires a review that
  nobody gave yet, the pull request waits for it. Under `approved`, someone
  approved the head. Under `approved by reviewer`, the plan's `Reviewer:`
  approved the head, and another person's approval does not count. A plan
  may name both words. An approval of an older head does not count.
- GitHub would accept the merge, as the pull request's merge state shows.
  The merge state carries what the host requires on the base, which is
  `host rule`. The merge state is `CLEAN`, `HAS_HOOKS` or `UNSTABLE`, or
  `BEHIND` under a fast-forward, whose step rebases. Where the plan names
  no merge style yet, `BEHIND` passes too, because the step that asks the
  style judges the pull request again with the answer. `UNSTABLE` is GitHub's
  state where a check that the host does not require failed or still runs,
  and that check counts only under `checks passed`. Under `BLOCKED`, a
  failed check stops the pull request. A check that still runs, a head
  without any check in a repository with CI, and a review that the host
  requires and nobody gave make it wait. Any other `BLOCKED` stops it, such
  as for resolved threads or signed commits that the host requires. Every
  other merge state stops it, such as `DIRTY` for a conflict, `DRAFT`, and
  `BEHIND` under a squash or a merge commit. The read asks GitHub a second
  time where a merge state reads `UNKNOWN`, and a state that stays
  `UNKNOWN` stops the pull request.
- Under `threads resolved`, no review thread of another person is open.
- The step check of the standards, which checks the comments of the
  change, reports 0 findings over its range. A finding, or a pull request
  whose check did not run, stops it.
- Its base is the base branch, or the branch of a pull request that lands
  before it in this run.

Every condition is judged. A pull request that one condition stops and
another makes wait is stopped, so that it never waits while another
condition already stops it.

A pull request that waits, for checks or a review that may still come,
lands after the others, through the step `wait`, and so does every pull
request stacked on it. A pull request that stopped stops every one stacked
on it. Tell the owner which condition failed and why, and the owner
decides. The others proceed.

The owner may overrule a failed check or unresolved threads by saying so in
the conversation. No other condition can be overruled. The line of such a
stop names the value of the overrule, `<slug>:<condition>:<head>`, where
`<head>` is the first 12 characters of the head's commit, or the whole
commit. Run the command of "the owner overruled a stop" under Next, with
`<overrule>` replaced by that value. The command keeps the overrules that
the run holds: {{overrules}}. The merge opens again and judges the run anew,
so the pull requests stacked on the overruled one land in the same run. An
overrule holds only for the head it names, so after a push the owner has to
overrule the new head again. A plan that is not reviewed, a change request,
a conflict, a head that differs, findings of the step check and every other
block are never overruled, and a review that the host requires waits.

The plans' statuses say which pull requests the owner approved in the build's
review, so this stage does not ask the owner which pull requests to merge.
Unresolved review threads that people other than the owner started are listed
to the owner with their pull request. Under `threads resolved` they stop it.
Otherwise the merge goes on, unless the host itself requires resolved threads.
GitHub then reports the merge state `BLOCKED`, which stops the pull request.
