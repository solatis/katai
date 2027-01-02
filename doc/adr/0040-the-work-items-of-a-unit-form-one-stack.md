# 0040. The work items of a unit form one stack

Date: 2026-12-31

## Context

Two work items of one unit did not need each other's code. Both were cut from
the base branch, and both edited the same places. The second one had conflicts
after its review, and it needed a rebase, new checks and one more review. The
owner decided then: "when multiple work items are part of the same work unit,
they are always stacked to rule out any issues" (owner, 2026-12-23).

Later the owner asked for work in parallel. Asked whether a higher pull request
that does not need a lower one may be merged first, they answered "Yes" (owner,
2026-12-27).

Work items that do not need each other still conflict often. In the units of the
first katai, 17 of 25 pairs of such work items did.

## Decision

### The stack

- **The pull requests of a unit form one stack in merge order**, also where no
  work item needs another's code (owner, 2026-12-23). The first one has the base
  branch of the unit as its base, or that of the repository where the unit has
  none. Each later one has the branch of the work item below it as its base.
- **The stack is the order in which the pull requests lie and are merged, and no order
  of building.** A work item that needs none of those below it may be cut from the
  unit's base and built at the same time as they are. It is rebased onto the one
  below it before its review.
- **A work item that is merged is no longer part of the stack.** The one that lay
  on it then has the unit's base as its base, and is the first. Where the merge
  gave the commits new hashes, as a squash does, the branch of that next one still
  holds the old commits. It is then rebased onto the fetched base and pushed
  before it is merged. CI tests it, and no follow-up read has to run, because only
  the base moved
  ([0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)).

### Where the order and the needs are kept

- **The lines `Base:` of the plans hold the present order, and the program decides
  from them.** The brief has the first order. The list of the work items in the
  events
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md))
  is in the order that held at the step that wrote it, and nothing is decided from
  its order.
- **A plan has a line `Needs:`**, with the work items of the unit whose code it
  uses, or `none`. The step `draft` of the plan stage writes it. The seed cannot
  tell the need: of 38 pairs that a seed called independent, 9 were not. Of 29
  pairs that the plans called independent, all were.

### What is merged, and when

- **A pull request is ready to be merged when all of these hold:**
  - It is reviewed and green.
  - No follow-up read after a rebase has to run for it, and each finding of an
    earlier one is closed. Record
    [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) says how a
    finding is closed and when it counts as open.
  - Every work item that it needs is merged.
  - It is the first of the stack, so that it is merged into the unit's base and not into
    the branch of another work item.
- **A pull request that is not ready holds back only those that need it**, directly
  or through another one (owner, 2026-12-27).
- **A work item may go ahead of one that it does not need**, until one of the two
  is merged. The session decides whether a short wait, such as one for CI, is
  worth the rebase. The merge's step `withdraw-approval` hands the unit back to the
  build for a complicated repair, and nothing of the unit is merged until the next merge stage.
  So before that step, each work item that lacks only its place in the order goes
  ahead.
- **A work item goes ahead in these steps:**
  1. The session writes the lines `Base:` of the plans in the new order, and says
     so in its next message to the owner.
  2. The work item that goes first is rebased with `git rebase --onto` onto what is
     now below it, and so is each one that needs it.
  3. Each of them is pushed only after its rebase, and its pull request gets the
     new base with that push. With the new base alone, the pull request would show
     the commits of the work item that was passed as its own, and merge them.
  4. Each of them gets a new run of CI and the follow-up read after a rebase
     ([0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)). Its
     approval stands, as it does whenever a work item is rebased because one below it
     changed ([0020](0020-a-pull-request-gets-one-review.md)).
  5. The work item that was passed is rebased before it is shown or merged. Each work
     item above it is rebased too, because the commits below it are new. This holds
     even for a reviewed one that needs neither of the two that changed places.

### The order of the reviews

- **A review is shown only after the one below it is reviewed**, one at a time, and
  on the present head of the one below (owner, 2026-12-31, who picked "Only after
  the one below is reviewed").

## Rejected alternatives

- **Two pull requests of a unit beside each other on the base branch.** Rejected by
  the owner (2026-12-23), for the case that the context tells.
- **A stack that is merged only from the bottom.** Rejected by the owner (2026-12-27):
  one pull request that is not ready would hold back finished work that does not
  need it.
- **A review as soon as a pull request is finished.** Rejected by the owner
  (2026-12-31): the pull request can still change after its approval, when it is
  rebased onto the one below. What they give up: they would see it earlier, and
  without the wait for the rebase.
- **The order in the events as the one that decides.** Rejected by the session that
  wrote this record. It can disagree with the plans, from which each pull request
  takes its base, and a command of its own would have to change it.
- **The line `Needs:` written by the seed.** Rejected by the same session, because
  the count above shows that a seed is wrong too often.
- **The needs derived from the code by katai.** Rejected by the same session: no rule
  is known that finds them there.
- **A single work item for a unit whose pull requests come from a fork.** Rejected by
  the same session: the owner could not cut the work small.
- **The command of a guessed rebase, with a warning above it.** Rejected by the owner
  (2027-01-02). A session may run a finished command without a check, and a wrong one can
  drop a commit. In a simulation of 1,940 moves, with changes of the order and lost
  records, 48 of the 416 guesses were wrong.
- **No command at all, also where katai is sure.** The owner was offered it and did not
  take it (2027-01-02). In the same simulation each of the other 1,524 moves got the
  right command. In an earlier one a plain `git rebase` was right in 936 of 1,045 moves.

## Consequences

- A change to a lower work item rebases those above it, and each of them then gets
  a run of CI and a follow-up read.
- A conflict between two work items is met before the review of the upper one,
  except where the order changes after that review.
- A session that ends between two edits of the lines `Base:` leaves plans that form
  no single stack. `katai work-item list` says so, and the next session finishes
  the edit.
- `katai status` prints the work items in the older order until the next step that
  writes their list.
- Where the pull requests go from a fork to another repository, the branch of a
  lower work item is not in the repository that takes them, so it cannot be a
  target there. Each pull request then targets the unit's base. An upper one shows
  the commits of those below it until they are merged. The lines `Base:` still
  hold the order, and the conditions for the merge stay the same.
- After a change of the order, the line `Base:` names the branch on which a work item
  has to lie, and no longer the one on which it lies. Asked where a branch left its new
  base, git gives a wrong commit in two cases:
  - For the work item that goes ahead, git names a commit from before the first one of
    the passed work item. A rebase from there carries the commits of that one along.
  - For the one that was passed, the commit can be its own head. A rebase from there
    drops all of its commits.

  `katai work-item list` therefore starts from the branch on which the work item lay
  when it was last pushed, or given to a subagent that reads it. The list calls the commit
  a guess where neither says it and the order below changed. It does the same where git has
  lost its record of a branch, and where another work item has one of the commits too. It
  does not where the work item was started from the unit's base and the record shows that
  all of its commits were made on its own branch.

- **For a guess the list prints no command** (owner, 2027-01-02). It names the commits that
  a rebase from there would move, carry along or leave out, and the session works out the
  rebase. It also prints none where one of the commits is a merge, because a rebase leaves
  out what was changed in the merge itself. Where another work item has rewritten a commit
  with other lines, the list cannot say that the old one belongs to that work item.
- Most guesses are right, so the session often works out what katai had already found. In
  the simulation above this was so for 368 of the 416.
