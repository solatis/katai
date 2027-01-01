# 0014. The new katai is built beside the old one, and replaces it once it runs a unit from seed to merge

Date: 2026-12-08

## Context

The design of one program
([0001](0001-katai-is-one-program-with-a-web-view.md)) replaces everything
of the first katai and keeps what the owner sees or answers there. The
first katai is in daily use, and
its units are in flight in several repositories.

The owner decided how the two meet. They picked "Beside, then switch" over a
replacement in steps, and "An orphan branch of this repository": "Inclined
to make an entire orphan new branch for this which starts from scratch,
properly", worked on in a "git worktree" (owner, 2026-12-08). They picked "The
seed's questions" as the first thing that works end to end, because it is
"the first that anyone encounters and easiest to test". They decided that the
design ends with "something like a base repository layout, docs-only", and
that "We should then plan in milestones + issues in github to proceed
towards our goal", proposed in a file first and created after their yes
(owner, 2026-12-08). They then asked to "work towards feature-parity of the
'legacy' katai first, before implementing the [outside tool]-style web
interface", with the owner asked as the first katai asks them and the
switch at parity (owner, 2026-12-15).

## Decision

- **The branch.** The new katai is built on the orphan branch `master` of
  katai's repository, in a git worktree beside the clone. `master` is
  GitHub's default branch, so that the stages accept a pull request that
  targets it (owner, 2026-12-22). The branch shares
  no commit with `main`. Its first commit holds the licence alone. The
  documents of the design, which are the decision records, the overview,
  the architecture, the requirements and the instruction files, came next,
  as one change, so that they could be reviewed before any code existed.
- **The work proceeds by milestones and issues in GitHub** (owner,
  2026-12-08). A milestone is one part of the program, and the milestones
  stand in the order in which one part rests on another. The owner asked
  for this cut: "I typically build things more from the bottom-up", as "a
  bit of a hybrid bottom-up and top-down" (owner, 2026-12-09).
  - A part is built whole and once, and it builds what the records name
    for it.
  - A milestone says what goes into it, what does not, and when it is
    reached. Each part is shown working at its own edge, by tests and by
    a command or a request made by hand.
  - Three walks by the owner stand where parts first meet: a unit from
    its seed to its merge, a message answered on a phone, and a reply
    that starts a session's next turn.
  - What only one stage needs is built with that stage.
  - The first step of a stage that works is the seed's step of
    questions, as the first user of the step engine.
- **Parity with the first katai comes before the web view** (owner,
  2026-12-15). The milestones stand in two phases:
  - Parity: the workspace and the settings, the data layer, the server,
    the step engine, the installer, the stages, the release, and the
    switch. A stage asks the owner and shows a review as the first katai
    does: its text says "ask the owner" and "show this for review", and
    the owner's own configuration does it. A session reports an approval, and
    each answer that a later command depends on, with the options of a step's
    command, and the program writes the state from them. The answers in the
    seed's `clarify`, the owner's and the agent's, go into the brief instead
    (owner, 2026-12-27, for the owner's).
  - The web view: the document model, units and messages, the web view,
    the sessions of the two agents, and the stages on the web, which
    turns each stage's asking and reviews into messages
    ([0027](0027-a-stage-text-is-a-template-without-conditions.md)).
- **What the owner sees or answers in the first katai stays, unless a
  decision record drops it** (owner, 2026-12-18). The table says where
  each kept behaviour is:

  | In the first katai                                                                  | Where it is now                                                                                                                                                                                                                                                           |
  | ----------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | the project seed asks the repository's values, then the skills                      | `setup`: `confirm`                                                                                                                                                                                                                                                        |
  | the seed with nothing typed reports the work in flight                              | seed `intake`                                                                                                                                                                                                                                                             |
  | the seed of the backlog (`kt-start-next`)                                           | `katai-start-next`: `backlog`, `triage`, `select`                                                                                                                                                                                                                         |
  | the seed of the backlog closes a milestone that is met                              | seed `backlog`                                                                                                                                                                                                                                                            |
  | the seed's questions, one per design choice                                         | seed `clarify`                                                                                                                                                                                                                                                            |
  | the brief is written and not reviewed                                               | seed `brief`                                                                                                                                                                                                                                                              |
  | the plan's questions before the plans and after the checks                          | plan `clarify`, at both moments                                                                                                                                                                                                                                           |
  | the plan review with new names, settled and proposed                                | plan `names`, which chooses the names, and plan `review`, whose message leads with them                                                                                                                                                                                   |
  | a remark that corrects a value of the repository is kept                            | plan `revise`, as a setting                                                                                                                                                                                                                                               |
  | an approval with remarks needs no second review                                     | `approved with remarks -> revise`, in the plan and the build                                                                                                                                                                                                              |
  | a deviation, a missing reason or an unnamed fake is asked first                     | build `implement`                                                                                                                                                                                                                                                         |
  | the owner decides on each comment of another reviewer                               | build `review`, for a comment that is there before it is shown, and merge `queue`, for a request for changes, each where the agent is not confident of the answer. A plain comment in the merge is only shown                                                             |
  | a remark that asks for a rule change                                                | build `rule-change`                                                                                                                                                                                                                                                       |
  | the stage's last message                                                            | `report`, in the plan, the build, the retrospective and the merge                                                                                                                                                                                                         |
  | the pick of the lessons, with no recommendation                                     | retrospective `select`                                                                                                                                                                                                                                                    |
  | the lessons are written and not reviewed                                            | retrospective `record`                                                                                                                                                                                                                                                    |
  | the merge asks nothing, and the owner may overrule it where it stops a pull request | merge `queue`, `wait`, `report`. The merge now asks what to do where a red base, an outage of the CI or a conflict stops a repair, at `fix-failed-checks`, and what to do with a reviewer's request for changes, at `queue`, each where it is not confident of the answer |
  | a pull request that was merged outside the stages                                   | merge `merge-pull-request` finds it merged                                                                                                                                                                                                                                |
  | a met milestone is closed, with the owner's word where the repository asks          | merge `close-milestone`                                                                                                                                                                                                                                                   |
  | a stage in a fresh session, with a note from the one before                         | `handover`                                                                                                                                                                                                                                                                |
  | every version of each file of a unit is kept                                        | each step call                                                                                                                                                                                                                                                            |

  What changed and what was dropped stands in the record that decides it:
  the checks in record
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md), the
  settings in record [0019](0019-a-setting-has-a-scope.md), the one review
  in record [0020](0020-a-pull-request-gets-one-review.md), the `stop`
  steps in record
  [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md),
  and the question "which unit" with its answer "all of them" in record
  [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)
  (owner, 2026-12-22). By record
  [0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md), an
  agent that is confident answers a question of the table itself and reports the
  answer. A small deviation from a plan is reported too and no longer asked. The
  record names the answers and the questions that stay with the owner.

- **Both katais are installed on one machine until the switch**, and
  neither reads the other's state:

  | What                 | The first katai                            | The new katai                                       |
  | -------------------- | ------------------------------------------ | --------------------------------------------------- |
  | What the owner types | `kt-start`, `kt-plan` and the other stages | `katai-start`, `katai-plan` and the other stages    |
  | Skills and subagents | `kt-<name>`                                | `katai-<name>`                                      |
  | State                | `~/.local/state/katai/`                    | the system's data folder and settings file of katai |
  | What a session runs  | `python3 "<path>/step.py" ...`             | `katai ...`                                         |
  | Installed by         | `install.py` of a clone of `main`          | `katai install` of a binary of `master`             |

  A unit lives in one katai from its seed to its merge. The two share two
  things. The first is the repository that a unit works in, with its
  branches and pull requests. The second is the settings of each agent
  that both need, such as the network access of Codex's sandbox, which the
  first katai's installer wrote and recorded as its own. Each keeps its
  own local note of a repository, the facts of the repository's workflow. The
  first katai keeps it in `.katai/AGENTS.md` of
  the main worktree, and the new one keeps it in its data folder. The new
  katai starts with no note and never reads the first one's: "no (forced)
  backwards compatibility" (owner, 2026-12-10). The folder `.katai/` of the
  main worktree also holds `config.yaml`, the settings that the new katai
  reads for the repository ([0019](0019-a-setting-has-a-scope.md)). The
  first katai does not read that file.

- **The owner keeps the branches of the two apart.** Two units in flight
  in one repository, one in each katai, must not use one branch name. Neither
  katai reads the state of the other. The new one notices only a branch that is
  checked out outside the worktrees of its unit
  ([0042](0042-katai-runs-the-routine-git-actions.md)).
- **The names of the new katai stay after the switch.** The owner types
  `katai-setup`, `katai-start`, `katai-start-next`, `katai-plan`,
  `katai-build`, `katai-retrospective` and `katai-merge`, so that the
  switch renames nothing that they learned in between.
- **The binary before the switch** is built from the worktree at first, and
  comes from a release of the branch `master` once the release is set up
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- **The test of the switch** is one unit that the new katai runs from seed
  to merge in a real repository:
  - a unit of two work items, one stacked on the other, in Claude Code;
  - through `setup`, the seed, the plan stage, the build with the one
    review of each pull request, the retrospective and the merge;
  - with every question and review answered as the owner answers the
    first katai's;
  - with one session cleared while a review waits, and one handover;
  - and a second unit of one work item in Codex through the same stages.
- **The switch**, in this order. The units in flight of the first katai
  are finished with it, or seeded again in the new one. The first katai is
  uninstalled with its own installer, which may take back the settings that
  it wrote. `katai install` then runs once more, finds those settings
  missing and applies them as its own. No branch is renamed. No code of
  the new katai reads the state of the first.

## Rejected alternatives

- A replacement in steps, in which the new program grows inside the first
  katai's tree and takes over one part at a time. Rejected by the owner.
- A folder on `main` beside the skills. Rejected by the owner: no rule of
  the first katai's tree binds the new one on a branch of its own.
- A repository of its own. Rejected by the owner, who picked a branch of
  this one.
- The same names for skills and subagents in both, so that only one can be
  installed. Rejected: the new katai has to run real units before the
  switch, while the first one finishes its own.
- A prefix that an option of the installer sets, such as `kt` after the
  switch and another before it. Rejected: the texts name the subagents,
  and a name that an option changes would be a placeholder in every text.
- Copying the first katai's local note at the new katai's first `setup` in
  a repository, or sharing one note until the switch. Rejected by the
  owner, who picked separate notes from the start.
- Reading the first katai's units into the new state. Rejected: the first
  katai moved its own files once by hand for the same reason, that only its
  author used it then.
- Milestones and issues created by the design session. Rejected by the
  owner: an issue in GitHub is public, and they cut and reorder the plan
  first.
- A milestone per thing that the owner can do, such as a round of the
  seed's questions on the web as the first one, each of which builds a
  slice of every part. It was the plan's first cut. Rejected by the
  owner: "they seem to be very much focused on the 'high level
  features'" (owner, 2026-12-09). Its gain was a page to try after few
  work items, and the walks keep a part of that.
- The web view before the stages, with the switch after it. It was the
  order of the parts until 2026-12-15. Rejected by the owner, who wants
  parity with the first katai first. Its gain was that each stage text is
  written once, with messages, where parity writes the asking twice.
- Units and messages in the parity phase, answered by a command in a
  terminal. Rejected by the owner: the first katai asks through the
  owner's own configuration, and parity keeps that.
- The switch after the web view. Rejected by the owner: at parity, the
  new katai is in use sooner, and the web view is built with it.

## Consequences

- Two katais exist until parity, and a fix of a stage text on `main` has
  to reach the text on this branch that says the same, where the design
  kept it.
- The part of each stage text on asking and on reviews is written twice:
  once as the first katai's, at parity, and once as messages, in the
  stages on the web.
- After the switch, the new katai asks through the owner's own
  configuration until the stages on the web are built.
- The owner types longer names, which they accepted: "katai-start for good"
  (owner, 2026-12-08).
- Two units with one branch name, one in each katai, meet on one branch. The new
  katai starts no work item whose branch is checked out outside the worktrees of
  its unit. The first katai builds in the worktree that holds the branch, also where
  that is a worktree of the new one, and its commits then stand among those of the
  other unit.
- Between the uninstall of the first katai and the second `katai install`,
  katai does not work in Codex where the owner let the uninstall take its
  settings back.
- The owner answers `setup` of the new katai in each repository where the
  first katai already asked the same, because the new katai finds no
  settings of the repository there.
- The history of `main` ends at the switch as the history of the first
  katai, and stays in the repository.
- The records of the first katai are not on the new branch. One record of
  the new branch lists each of them with what became of it
  ([0016](0016-the-records-of-the-first-katai.md)).
