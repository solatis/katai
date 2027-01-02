# 0041. Each work item has a worktree of its own, and one agent works in it

Date: 2026-12-31

## Context

The first katai built every work item of a unit in one worktree, one after
another. The owner had asked for sessions that run side by side, and "not to have
parallelism within a katai session" (owner, 2026-12-02).

The owner reopened that: "certain work could be completed in parallel as it doesn't
depend upon each other" (owner, 2026-12-27). Of several degrees of parallel work
they picked an agent per work item, "Yes, and independent items side by side". On
who plans it they said: "we shouldn't do the planning for the agent, but let it do
the planning itself, and provide the building blocks to do so" (owner, 2026-12-27).

These costs were measured on 2026-12-27, on one Rust repository with one model.
They are no promise for another repository:

- Two full checks at once took 1.3 to 1.65 times as long as one alone, and four
  took up to 2.8 times as long.
- An agent took 1.4 to 1.55 times as long as the session to settle what a reader,
  a subagent that checks a plan or a change, had found.
- A rebase onto a changed work item took 1 to 3 minutes, and 7 to 32 minutes where
  both had changed the same code.
- Two committers ran 200 git commands in one worktree, and 124 of them failed.

## Decision

### Where a work item is built

- **Each work item has a worktree and a branch of its own.** The worktrees of a
  unit lie in a folder of that unit, so two units never share a worktree. Each
  worktree has a build folder of its own.
  [The architecture](../architecture.md), "What lies on disk", draws the folders.
- **The readers of a change read in a reader worktree**, which lies beside the
  worktree of the work item, as `<work-item>@<commit>`. It is at one commit and on no
  branch. The task of a reader names that commit. Nobody works in the reader
  worktree, so files can change in the one of the work item while a reader reads.
- **The folders lie below `worktrees/` in the data folder of the repository.** They do
  not lie below `work_units/`, where the unit keeps its log, its artifacts and its
  messages, so that folder gets no new kind of file.
- **`katai check prepare` removes a reader worktree of the same work item** once each
  of its tasks is answered and it is no longer at the head of the branch. One that a
  call left without a task, because it broke off, goes too.
- **The merge removes the worktrees of the work items and the reader worktrees that
  remain, without `--force`.** git then keeps one that holds uncommitted files, which may be the
  owner's, and `report` names it.

### Who works there

- **One agent works in a worktree at a time**, which is the session or a developer.
  Two that commit there break each other's commits, as the context shows. These
  subagents work on a work item:

  | Agent     | Started by                      | Model                                               | Works in                      | Who takes its result                         |
  | --------- | ------------------------------- | --------------------------------------------------- | ----------------------------- | -------------------------------------------- |
  | developer | the session, where it wants one | `developer_model`                                   | the worktree of the work item | the session, from the developer's report     |
  | reader    | whoever builds the work item    | that of its kind of subagent, such as `judge_model` | the reader worktree           | whoever builds the work item, from `checks/` |

- **katai does not check that one agent works there**, because it sees a session and
  none of its subagents. `katai work-item list` and `katai work-item start` name the
  number of uncommitted files and the time of the last change, and the caller judges.
- **The developer is the subagent `katai-developer`.** It starts fresh (owner,
  2026-12-27) and owns one work item, from its commits to a pull request that can be
  reviewed. It pushes the branch and opens the draft itself, by
  `katai work-item push` (owner, 2026-12-28).
- **A developer calls no `katai step`.** katai takes a subagent for its session
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)), so the call would
  move the run. A developer asks the owner nothing either. Its session does both.
- **The session trusts the report of a developer, the closed findings and what
  `katai work-item list` shows.** It runs no check of the same head again, and it
  decides no closed finding anew: "if the subagent says the checks pass it believes it
  and doesn't rerun the checks" (owner, 2026-12-28).
- **One session holds a unit, and a session holds one unit at a time.** The owner is
  asked in one place.

### The commands and the limits

- **Five commands serve whoever plans or builds**: `katai work-item list`,
  `katai work-item start`, `katai work-item push`, `katai check prepare` and
  `katai check submit-answer`. Record
  [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md) has their form.
  The session or a subagent runs them at any step. They are no steps and move no
  unit.
- **Each of them except `katai work-item list` writes the event
  `work_item_activity_recorded` where it did something.** For a `push` that
  is only the push of the branch. One that hands the work to a skill, or that only opens or
  changes the pull request, writes none. The server refuses each of the four for a session that
  does not hold the unit ([0022](0022-a-unit-is-held-by-one-session.md)).
- **The session plans the work** (owner, 2026-12-27). No document says which work
  items run side by side, how many agents there are or when one starts. katai shows
  what a work item still lacks and enforces no order inside it (owner, 2026-12-28).
- **These limits hold for everyone who works on a unit:**

  | Limit                                                                                                                        | Reason                                                                                                                                                                | Checked by                                                                                                                                                            |
  | ---------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | one agent works in a worktree at a time                                                                                      | two that commit there break each other's commits                                                                                                                      | nobody, because katai cannot see it. `katai work-item list` and `katai work-item start` name the number of uncommitted files and the last change                      |
  | no review with a check that has to run, an open finding or a CI that is not green                                            | a reader that died leaves no finding, and a branch that was rebased without a conflict can still be broken                                                            | the build's `review`, and its `report` once more                                                                                                                      |
  | a review is shown only when its turn has come, as [0040](0040-the-work-items-of-a-unit-form-one-stack.md) says               | a pull request that is shown before its rebase changes after the approval ([0040](0040-the-work-items-of-a-unit-form-one-stack.md))                                   | the build's `review` and `report`                                                                                                                                     |
  | a pull request is merged only when it is ready to be merged, as [0040](0040-the-work-items-of-a-unit-form-one-stack.md) says | the code that it uses has to be on the base, and it must not be merged into the branch of another work item ([0040](0040-the-work-items-of-a-unit-form-one-stack.md)) | the merge's `queue` and `merge-pull-request`                                                                                                                          |
  | no push of a branch that holds commits of a work item that is not below it                                                   | its pull request would show them as its own and merge them, also where nobody has approved them                                                                       | `katai work-item push`. Where it is not sure whose the commits are, it pushes only after the agent confirms them ([0042](0042-katai-runs-the-routine-git-actions.md)) |
  | no push and no review of a work item whose plan is not approved                                                              | the owner has not agreed to it yet                                                                                                                                    | `katai work-item push`, by the status of the work item, and the build's `start`, which refuses until every plan is approved                                           |

- **`review` names what is missing and refuses nothing.** The session then holds the
  review back, unless the owner left the check out, which they may do with any check
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).

## Rejected alternatives

- **One worktree per unit.** It was the owner's direction (2026-12-02), and the owner
  ended it (2026-12-27). It lets one work item be built at a time. What the owner
  gives up: one build folder for the whole unit, and test runs that nothing slows.
- **A fork of the session as the developer.** Rejected by the owner, who picked a fresh
  agent (2026-12-27). A fork pays for the context of the session on every call.
- **A current step per work item, with which katai would refuse a skipped part.**
  Rejected by the owner (2026-12-28, "Yes, showing is enough"). It needs an extension
  of the step engine
  ([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
  Units that show skipped checks would bring it back.
- **A second run of the checks by the session.** Rejected by the owner (2026-12-28). It
  costs the time that the parallel work saved.
- **A schedule in a stage text or in the program.** Rejected by the owner (2026-12-27).
  It knows less of the situation than the session.
- **A worktree inside the main worktree, such as in `.katai/`.** Rejected by the session
  that wrote this record: a search and the tests of the main worktree would walk into
  it.
- **A lock that keeps a second agent out of a worktree.** Rejected by the same session:
  an agent that died would keep the lock.

## Consequences

- A session can overlap too little or too much, and katai does not say so. No unit was
  built this way yet. The first units show this, and also what a rebase with its
  follow-up read costs.
- A session can skip a check, and only `katai work-item list` and `review` show it. A
  wrong report of a developer is found only by CI, by a reader or by the owner.
- A first build in a new worktree starts from nothing. Where that takes long, a session
  that builds alone can switch the worktree of a finished work item to the branch of
  the next one. A `start` of the next one then finds its branch checked out there and
  makes no second worktree. Where the finished work item needs work again, its folder
  still holds the branch of the next one. A `start` of the finished one names that
  branch and makes nothing, and the session switches the folder back.
- An ignored file goes with its worktree when the merge removes it, also one that
  somebody wrote by hand, such as a `.env` (run with git 2.98.0 on 2026-12-31). git does
  not count such a file, and katai cannot tell it from the output of a build.
- A worktree with a submodule stays after the merge, because git removes none of those
  without `--force` (read in git's manual). `report` names it.
- The owner does not see the output of a developer, so a `start` or a `push` that waits
  for the owner's key can wait unseen. When the session starts a developer, it
  therefore tells the owner that the developer's commands may ask for the key. Neither
  the session nor the developer ends a command that waits: "we wait as long as
  necessary" (owner, 2026-12-26). Where the limit of an agent's shell ends it, the
  command is run again ([0042](0042-katai-runs-the-routine-git-actions.md)).
- An agent that an earlier session left behind can commit in a worktree until its next
  command of katai is refused.
- All worktrees of a repository share one stash. To set work aside, a developer
  therefore makes a commit and takes it back later, and its task says so.
- In Codex a commit in such a worktree needs two writable folders
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
- A developer starts in another way than a reader, because the session may add what it
  knows to the prompt. One component of the program writes how a session starts a
  subagent ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)). The work item
  that brings the developer adds this kind of start to it.
