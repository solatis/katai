# 0023. The merge waits on the project's merge rule, and the owner may overrule a failed check

Date: 2026-12-03

## Context

The merge stage judged each pull request by a fixed set of conditions: the
head, the checks where the repository has CI, a review decision of
`APPROVED` or none, a merge state that GitHub takes, the step check and the
base. The first condition that failed stopped the pull request, also where
time alone would meet it, such as checks that still ran or a review that
nobody gave yet. The owner then typed `kt-merge` again later.

A repository has its own conditions under which a pull request may land,
and GitHub carries only those that its branch protection enforces. The owner
asked that the project seed capture them: "ensure this is properly captured
during initial project seed" (owner, 2026-12-03). The owner also asked the
merge to wait where a condition can still be met, through the watchers that
the skills already hold: "Typically skills we use come with these scripts
prepared" (owner, 2026-12-03).

## Decision

- The merge rule is a fixed set of conditions that the merge script checks.
  It is read first from the host, whose merge state and review decision
  carry the base's protection, and a project adds conditions that the host
  holds none of (owner, 2026-12-03). The words of a plan's `Merge when:`
  line are `host rule`, which is always part of it, and any of
  `checks passed`, `approved`, `approved by reviewer` and
  `threads resolved`. `RULE_WORDS` of the merge's `state.py` holds them, and
  a test pins them to the bullet of the seed's `asked-once.md`, because
  record 0011 forbids code that stages share.
- The project seed asks the merge rule once and writes it into the local
  note. Its recommendation is the `host rule:` value, which the seed reads
  from the classic protection rule that GitHub applies to the base, the
  most specific one whose pattern names it, through GraphQL, and from
  the rulesets of the base, with `checks passed` where the repository has
  CI. No classic rule that covers the base and an empty list of rulesets
  mean that the base requires nothing, and only a call that fails makes its
  part unknown. The merge state and the review decision still carry the
  protection at merge time. Each unit's seed carries
  the rule into the report's Where, and each plan carries it on its
  `Merge when:` line, which the merge reads, as record 0014 says.
- `with_rule` of the merge's `state.py` parses each plan's line once, where
  the plans are read. A word that katai does not know, and
  `approved by reviewer` on a plan without a `Reviewer:` line, are a
  `rule error` that stops the pull request. A plan without the line is
  judged by `host rule`, with `checks passed` where the repository has CI.
- What waits: checks that are not final, also where only the host requires
  them and its merge state reads `BLOCKED`, and a review that the host
  requires or that the rule adds and that nobody gave yet. A head without
  any check waits only where the repository has CI that may still start
  one. What stops: a failed check, a change request by any reviewer, a
  conflict, a merge state `BLOCKED` with nothing behind it that the read can
  name, also where no CI runs a check, an `UNKNOWN` merge state after the
  read asked twice, a head that differs from the local branch, findings of
  the step check, unresolved threads under `threads resolved`, a
  `rule error`, and a base that lands nowhere before it. A merge state
  `UNSTABLE`, which shows a check that the host does not require, is one
  that the host merges, and that check counts only under `checks passed`.
  A child waits where its parent waits and stops where its parent stops.
  Only a condition that a watcher can report as met waits, so that no wait
  is endless by construction.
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
  the step checks again and records the order anew. Before the wait starts
  its watchers, it posts the lines of what the run landed so far.
- The owner may overrule a failed check and unresolved threads in words,
  and nothing else (owner, 2026-12-03). A missing required review makes the
  merge wait and merge when woken. `OVERRULABLE` of the merge's `step.py`
  is the one home of that list. An overrule is the option
  `--overrule <slug>:<condition>:<head>` of `open`, which judges the run
  anew, so a child of an overruled parent lands in the same run, and which
  binds the overrule to the head that the owner saw.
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
- The overrule as a fact of a later step. Rejected: it leaves a child that
  `open` recorded as stopped.
- A `pulls` that a call names and that judges a fresh read of the pull
  requests. Rejected: it keeps the step checks of the first `open`, so a
  commit pushed during the wait could land on an old line of 0 findings.
- `gh-watch.sh` for every check. Rejected: it polls only GitHub's own runs
  and reports no run where the checks are statuses of another CI.
- Reading only the classic protection of the base. Rejected: it fails
  without admin rights.
- Tests against a live GitHub repository. Rejected: they need the network,
  an account and a repository of their own, and the tests of the scripts
  run without them, so `MainTest` and the seed's `FakeGh` stand in for
  GitHub.

## Consequences

- One more value is asked once, and every plan carries one more header
  line. A condition outside the fixed set needs a change to katai, and a
  word outside it stops the pull request until the plan's line is fixed.
- A wait that outlives its session is lost, and typing `kt-merge` resumes
  it. The closing lines after a wait name only what landed after it.
- A pull request whose base moved under a squash stops until the owner
  updates it, and a force-push asks for the approval again.
- A plan in flight whose CI never starts waits until the watcher reports
  that no check appeared, which stops it. A repository whose CI posts no
  status to GitHub waits on nothing that a watcher can see, and the owner
  is told.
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
