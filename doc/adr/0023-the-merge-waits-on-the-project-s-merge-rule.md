# 0023. The merge waits on the project's merge rule, and the owner may overrule a failed check

Date: 2026-12-03

## Context

The merge stage judged each pull request by a fixed set of conditions: the
head, the checks where the repository has CI, a review decision of
`APPROVED` or none, a merge state under which GitHub merges (`CLEAN` or
`HAS_HOOKS`), the step check of the standards, which counts the findings in
the change's comments, and a base branch that is the base or the branch of
a pull request that lands before it. The first condition that failed
stopped the pull request, also where time alone would meet it, such as
checks that still ran or a review that nobody gave yet. The owner then
typed `kt-merge` again later.

A repository has its own conditions under which a pull request may land,
and GitHub carries only those that its branch protection enforces. The owner
asked that the project seed capture them: "ensure this is properly captured
during initial project seed" (owner, 2026-12-03). The owner also asked the
merge to wait where a condition can still be met, through the watchers that
the skills already hold: "Typically skills we use come with these scripts
prepared" (owner, 2026-12-03).

## Decision

- The merge rule is a fixed set of conditions that the merge script checks.
  The host's merge state and review decision carry what the protection of
  the base requires, and the merge reads them for every pull request. A
  project adds the conditions that its host does not enforce (owner,
  2026-12-03). The words
  of a plan's `Merge when:` line are `host rule`, the host's protection,
  and any of `checks passed`, `approved`, `approved by reviewer` and
  `threads resolved`. `host rule` is part of every rule, and `with_rule`
  adds it where the line leaves it out. `RULE_WORDS` of the merge's
  `state.py` holds the words, and the seed offers the same words to the
  owner in its text of the values asked once, `asked-once.md`. A test fails
  where the two lists differ, because record 0011 forbids code that stages
  share.
- The project seed asks the merge rule once and writes it into the local
  note. It shows the owner its `host rule:` value, a line that lists what
  the host requires on the base today, such as
  `checks passed (ci), approved (1)`. The value and the rule word share
  their name: the value is the seed's reading of the protection, and the
  word asks the merge to read that protection again when it runs. The seed
  reads the value from two sources. GraphQL gives the classic protection
  rules. Of those whose pattern names the base, GitHub applies one that
  names the base exactly before one that holds a special character such as
  `*`, and among rules of the same kind the one created first. The
  rulesets of the base give their own requirements beside it. Where no
  classic rule names the base and the list of rulesets is empty, the base
  requires nothing. A call that fails, or an
  answer without the list of rules, makes its source unknown. The seed
  recommends the rule `host rule`, with `checks passed` where the
  repository has CI, and the merge state and the review decision carry the
  protection again when the merge runs. Each unit's seed carries the rule
  into the Where section of its report, which lists the values that the
  unit rests on, and each plan carries it on its `Merge when:` line, which
  the merge reads, as record 0014 says.
- `with_rule` of the merge's `state.py` parses each plan's line once, where
  the plans are read. A word that katai does not know, and
  `approved by reviewer` on a plan without a `Reviewer:` line, are a
  `rule error` that stops the pull request. A plan without the line gets
  the rule `host rule`, with `checks passed` where the repository has CI.
- A pull request waits on checks that still run, also where the rule does
  not name `checks passed` and the host blocks the merge for them with the
  merge state `BLOCKED`. It also waits on a review that the host requires,
  or that the rule adds, and that nobody gave yet. A head without any check
  waits only where the repository has CI that may still start one.
- A pull request stops on a failed check, a change request by any
  reviewer, a conflict, an `UNKNOWN` merge state after the read asked
  twice, a head that differs from the local branch, findings of the step
  check, unresolved threads under `threads resolved`, a `rule error`, and a
  base branch that is neither the base nor the branch of a pull request
  that lands before it in the run. It also stops on the merge state
  `BLOCKED` where the same read shows no failed or running check and no
  missing required review behind the block, also where the repository has
  no CI that could run a check. A failed check behind a `BLOCKED` merge
  state stops the pull request also where a missing review blocks it,
  because the merge state does not say whether the host requires that
  check. Under `checks passed`, a head without any check in a repository
  without CI stops on a condition of its own, which the owner cannot
  overrule, because it has no failed check. GitHub merges a pull request
  whose merge state is `UNSTABLE`, which shows a check that the host does
  not require, and that check counts only under `checks passed`.
- A pull request stacked on the branch of another one, its child, waits
  where its parent waits and stops where its parent stops.
- Only a condition whose change a watcher reports waits. A wait still
  lasts as long as nobody acts, such as for a review that nobody gives,
  because the wait has no time limit.
- Every condition is judged, and a stop wins over a wait: where one
  condition stops a pull request and another makes it wait, it stops. A
  pull request then never waits for a check while a conflict or findings of
  the step check already stop it, which no watcher would report.
- An approval counts only where it was given on the pull request's head,
  because a restack moves the head and an approval of an older head
  approves no code that would land.
- The merge waits with no time limit, through the watcher of the skill that
  takes the step, and the other ready pull requests land meanwhile (owner,
  2026-12-03). A CI skill of the plan's `Steps:` line watches checks, and
  else the github skill watches them with `gh pr checks`, which reads the
  statuses of any CI. The github skill's review watcher watches reviews. A
  watcher's report leads to `open`, which reads the repository again, runs
  the step checks again and records the run's landing order anew, with
  whether each pull request is ready, waiting, stopped or merged outside
  the stages. Before the wait starts its watchers, the
  session posts to the owner, as one message, the closing lines of what the
  run landed so far.
- The owner may overrule a failed check and unresolved threads, and nothing
  else, by saying so in the conversation (owner, 2026-12-03). A missing
  required review makes the merge wait and merge when woken. `OVERRULABLE`
  of the merge's `step.py` is the one home of that list. The session turns
  the owner's words into the option `--overrule <slug>:<condition>:<head>`
  of `open`. `open` judges the run anew with it, so a child of an overruled
  parent lands in the same run, and the option binds the
  overrule to the head that the owner saw.
- Under a squash or a merge commit, an overrule that passes a `BLOCKED`
  merge state lands with the host's admin override, by the github skill's
  merge command. Under a fast-forward, which lands by a push, the overrule
  of a blocked check is refused with its reason. An overrule of threads
  alone, or of a check that the host does not block on (`UNSTABLE`), merges
  by the plain command.

## Rejected alternatives

- A free sentence that the session judges. Rejected: the script can test a
  fixed set, and the host already enforces its own protection.
- The merge stage reading the local note. Rejected: the later stages read no
  local note (record 0014).
- Rule words in the terms of GitHub's API, such as
  `requiredApprovingReviewCount`. Rejected: a reader of the plan cannot
  follow them.
- Checking each word against the list inside the judgement. Rejected: a
  value is checked once, where it enters.
- A wait for a reviewer that the plan does not name. Rejected: it never ends.
- A module that both the seed and the merge import for the words. Rejected
  by record 0011.
- Stopping each plan without a `Merge when:` line. Rejected: its default is
  the set of conditions that the merge applied to every plan before.
- A wait on a base that is behind under a squash or a merge commit.
  Rejected: nothing in those styles rebases the pull request, so the wait
  would never end.
- Every latest approval, also of an older head. Rejected: it lands a head
  that nobody approved.
- Never overruling, so that a check known to be broken blocks forever.
  Rejected by the owner.
- Overruling every condition. Rejected: it would land a head that nobody
  reviewed.
- An admin push of the base for a fast-forward. Rejected: katai never
  forces a base's history.
- A time limit on the wait, or no wait. Rejected by the owner.
- An overrule that a later step records, after `open`. Rejected: `open`
  already recorded the child of the overruled pull request as stopped, so
  the child would not land in the run.
- After a watcher's report, a call of the step `pulls` that judges the
  pull requests of a fresh read. Rejected: that call keeps the step checks
  of the first `open`. A commit pushed during the wait could then land
  without a step check of its own, on the line of 0 findings of the earlier
  head.
- `gh-watch.sh` for every check. Rejected: it polls only GitHub's own runs
  and reports no run where the checks are statuses of another CI.
- Reading only the classic protection rules of the base. Rejected: a
  reader without admin rights may not see them, so the rulesets, which
  every reader may read, are read beside them.
- Tests against a live GitHub repository. Rejected: they need the network,
  an account and a repository of their own, and the tests of the scripts
  run without them. Stand-ins answer for GitHub instead: the test class
  `MainTest` of the merge's step script, and a stand-in for `gh`, `FakeGh`,
  in the tests of the merge's read and of the seed's read.

## Consequences

- One more value is asked once, and every plan carries one more header
  line. A condition outside the fixed set needs a change to katai, and a
  word outside it stops the pull request until the plan's line is fixed.
- A wait that outlives its session is lost, and typing `kt-merge` resumes
  it. The closing lines after a wait name only what landed after it.
- A pull request whose base moved under a squash stops until the owner
  updates it, and a force-push asks for the approval again.
- A head on which no check has registered yet waits, and the watch of the
  github skill, `gh pr checks`, then reports at once that no check
  reported, which stops the wait. The session then tells the owner, as the
  step `wait` says, and runs no `open` for it, so the pull request does
  not wait again until the owner acts. In a repository whose CI posts no
  status to GitHub, every head shows no check, so each such wait ends the
  same way.
- GitHub's merge state names no cause, so the admin override of a blocked
  check also passes every other protection behind the block, such as
  required signatures. The step that lands it tells the owner so.
- A fast-forward repository cannot overrule a blocked check through katai.
- An overruled merge lands code whose checks failed.
- The seed's recommendation may miss a protection that only an admin sees.
  The claim that every reader may read the rulesets rests on GitHub's
  documentation, because no token without admin rights was at hand to
  check it.
- A change in how GitHub answers shows only in a session, because the
  tests of the scripts stand in for it.
