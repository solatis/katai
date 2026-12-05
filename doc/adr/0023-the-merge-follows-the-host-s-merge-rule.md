# 0023. The merge follows the host's merge rule, and the owner may overrule a failed check

Date: 2026-12-03, rewritten 2026-12-05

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

The owner asked the merge to wait where a condition can still be met,
through the watchers that the skills already hold: "Typically skills we use
come with these scripts prepared" (owner, 2026-12-03).

A first version of this record let each repository add its own conditions
on top of the host's protection. The seed asked them once, as a fixed set
of words, and each plan carried them on a `Merge when:` line. In use, a
unit's seed copied the merge rule of a skill the owner invoked as prose,
with two alternative reviewers and the owner's go-ahead in it. No stage
before the merge checked the line, so the merge stopped every pull request
of the unit on it at its end. The owner then decided that a reviewer is not
a merge condition and that katai follows the host's merge rule: "even if
someone else accepted it, it's always fine to merge", "asking for a
specific reviewer to be assigned is not the same as the merge rules" and
"katai should really try to follow the VCS platform's merge rules" (owner,
2026-12-05).

## Decision

- The merge rule is the host's: what GitHub's protection of the base
  requires, by its classic protection rules and its rulesets. The merge
  reads it from each pull request's merge state and review decision, and
  adds no condition of the repository's own. A plan has no line for it,
  the seed asks nothing about it, and the merge reads no `Merge when:` line
  that an older plan holds.
- The plan's `Reviewer:` is the person the build asks to review. An
  approval by anyone counts as the host counts it.
- Besides the host's rule, the merge keeps the conditions that guard what
  katai lands: the owner's approval of the build review, a head that is the
  local branch's head, no change request by any reviewer, the step check of
  the standards, and a base that is the base or the branch of a pull
  request that lands before it.
- A pull request waits on checks that still run where the host blocks the
  merge for them with the merge state `BLOCKED`. It also waits on a review
  that the host requires and that nobody gave yet. A head without any check
  waits only where the repository has CI that may still start one.
- GitHub merges a pull request whose merge state is `UNSTABLE`, which shows
  a failed or running check that the host does not require, and so does
  the merge.
- A pull request stops on a change request by any reviewer, a conflict, an
  `UNKNOWN` merge state after the read asked twice, a head that differs
  from the local branch, findings of the step check, and a base branch that
  is neither the base nor the branch of a pull request that lands before it
  in the run. It also stops on the merge state `BLOCKED` where the same
  read shows no failed or running check and no missing required review
  behind the block, such as for resolved threads that the host requires. A
  failed check behind a `BLOCKED` merge state stops the pull request also
  where a missing review blocks it, because the merge state does not say
  whether the host requires that check.
- A pull request stacked on the branch of another one, its child, waits
  where its parent waits and stops where its parent stops.
- Only a condition whose change a watcher reports waits. A wait still
  lasts as long as nobody acts, such as for a review that nobody gives,
  because the wait has no time limit.
- Every condition is judged. Where one condition stops a pull request and
  another makes it wait, it stops. A pull request then never waits for a
  check while a conflict or findings of the step check already stop it,
  which no watcher would report.
- The merge waits with no time limit, through the watcher of the skill that
  takes the step, and the other ready pull requests land meanwhile (owner,
  2026-12-03). A CI skill of the plan's `Steps:` line watches checks, and
  else the github skill watches them with `gh pr checks`, which reads the
  statuses of any CI. The github skill's review watcher watches reviews. A
  watcher's report leads to `open`, which reads the repository again, runs
  the step checks again and records the run's landing order anew, with
  whether each pull request is ready, waiting, stopped or merged outside
  the stages. Before the wait starts its watchers, the session posts to the
  owner, as one message, the closing lines of what the run landed so far.
- The owner may overrule a failed check, and nothing else, by saying so in
  the conversation (owner, 2026-12-03). A missing required review makes the
  merge wait and merge when woken. `OVERRULABLE` of the merge's `step.py`
  is the one home of that list. The session turns the owner's words into
  the option `--overrule <slug>:checks:<head>` of `open`. `open` judges the
  run anew with it, so a child of an overruled parent lands in the same
  run, and the option binds the overrule to the head that the owner saw.
- An overrule passes a `BLOCKED` merge state, so under a squash or a merge
  commit the pull request lands with the host's admin override, by the
  github skill's merge command. Under a fast-forward, which lands by a
  push, the overrule is refused with its reason.

## Rejected alternatives

- Conditions of the repository on top of the host's protection, as a fixed
  set of words on a plan's `Merge when:` line that the seed asks once.
  Rejected by the owner (2026-12-05): a condition that the host does not
  enforce is one that the project did not set on its host, and a reviewer
  named in the plan is the person asked, not the only one who may approve.
  A skill's rule written as prose also reached the merge unchecked and
  stopped a whole unit at its end.
- A free sentence that the session judges. Rejected: the script cannot
  test it, and the host already enforces its own protection.
- A wait for a reviewer that the plan names. Rejected: the host counts any
  approval, and a wait for one person never ends where that person does not
  review.
- The merge stage reading the local note. Rejected: the later stages read no
  local note (record 0014).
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
- Tests against a live GitHub repository. Rejected: they need the network,
  an account and a repository of their own, and the tests of the scripts
  run without them. A stand-in answers for GitHub instead: the test class
  `MainTest` of the merge's step script, and a stand-in for `gh`, `FakeGh`,
  in the tests of the merge's read.

## Consequences

- A repository whose base GitHub does not protect lands each pull request
  whose build review the owner approved, also with a failed or running
  check. The build hands a unit to its postmortem and merge only once every
  head's checks passed, so this shows only for a push after that.
- A project that wants a condition on every merge sets it on its host,
  where it also holds for people who do not use katai.
- A wait that outlives its session is lost, and typing `kt-merge` resumes
  it. The closing lines after a wait name only what landed after it.
- A pull request whose base moved under a squash stops until the owner
  updates it, and a force-push asks for the approval again where the host
  dismisses stale approvals.
- A head on which no check has registered yet, where the host blocks for
  checks, waits. The watch of the github skill runs `gh pr checks`, which
  reports at once that no check reported, so the watch runs it again for up
  to 120 seconds while it says so, and only then reports that no check
  reported (owner, 2026-12-03). That report stops the wait. The session
  then tells the owner, as the step `wait` says, and runs no `open` for it,
  so the pull request does not wait again until the owner acts.
- GitHub's merge state names no cause, so the admin override of a blocked
  check also passes every other protection behind the block, such as
  required signatures. The step that lands it tells the owner so.
- A fast-forward repository cannot overrule a blocked check through katai.
- An overruled merge lands code whose checks failed.
- A change in how GitHub answers shows only in a session, because the
  tests of the scripts stand in for it.
- A `Merge when:` line in a plan written before this change, and a merge
  rule sentence in a repository's local note, stay where they are and are
  no longer read.
