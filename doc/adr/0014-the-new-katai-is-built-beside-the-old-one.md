# 0014. The new katai is built beside the old one, and replaces it once it runs a unit from seed to merge

Date: 2026-12-08

## Context

The design of one program
([0001](0001-katai-is-one-program-with-a-web-view.md)) replaces everything
of the first katai except its texts. The first katai is in daily use, and
its units are in flight in several repositories.

The owner decided how the two meet. He picked "Beside, then switch" over a
replacement in steps, and "An orphan branch of this repository": "Inclined
to make an entire orphan new branch for this which starts from scratch,
properly", worked on in a "git worktree" (owner, 2026-12-08). He picked "The
seed's questions" as the first thing that works end to end, because it is
"the first that anyone encounters and easiest to test". He decided that the
design ends with "something like a base repository layout, docs-only", and
that "We should then plan in milestones + issues in github to proceed
towards our goal", proposed in a file first and created after his yes
(owner, 2026-12-08).

## Decision

- **The branch.** The new katai is built on the orphan branch `next` of
  katai's repository, in a git worktree beside the clone. The branch shares
  no commit with `main`. Its first commit holds the licence alone. The
  documents of the design, which are the decision records, the overview,
  the architecture, the requirements and the instruction files, are a
  branch off that commit, so that they can be reviewed as one change
  before any code exists.
- **The work proceeds by milestones and issues in GitHub** (owner,
  2026-12-08). A milestone is one part of the program, and the milestones
  stand in the order in which one part rests on another: the workspace
  and the settings, the data layer, the server, the document model,
  threads and messages, the web view, the sessions of the two agents, the
  step engine, the installer, the stages, the release, and the switch.
  The owner asked for this cut: "I typically build things more from the
  bottom-up", as "a bit of a hybrid bottom-up and top-down" (owner,
  2026-12-09).
  - A part is built whole and once, and it builds what the records name
    for it.
  - A milestone says what goes into it, what does not, and when it is
    reached. Each part is shown working at its own edge, by tests and by
    a command or a request made by hand.
  - Three walks by the owner stand where parts first meet: a message
    answered on a phone, a reply that starts a session's next turn, and
    a unit from its seed to its merge.
  - What only one stage needs is built with that stage.
  - The first step of a stage that works is the seed's step of
    questions, as the first user of the step engine.
- **Both katais are installed on one machine until the switch**, and
  neither reads the other's state:

  | What                 | The first katai                            | The new katai                                       |
  | -------------------- | ------------------------------------------ | --------------------------------------------------- |
  | What the owner types | `kt-start`, `kt-plan` and the other stages | `katai-start`, `katai-plan` and the other stages    |
  | Skills and subagents | `kt-<name>`                                | `katai-<name>`                                      |
  | State                | `~/.local/state/katai/`                    | the system's data folder and settings file of katai |
  | What a session runs  | `python3 "<path>/step.py" ...`             | `katai ...`                                         |
  | Installed by         | `install.py` of a clone of `main`          | `katai install` of a binary of `next`               |

  A unit lives in one katai from its seed to its merge. The two share two
  things. The first is the repository that a unit works in, with its
  branches and pull requests. The second is the settings of each agent
  that both need, such as the network access of Codex's sandbox, which the
  first katai's installer wrote and recorded as its own. Each keeps its
  own local note of a repository, the facts of the repository's workflow
  that the seed writes. The first katai keeps it in `.katai/AGENTS.md` of
  the main checkout, and the new one keeps it in its data folder. The new
  katai starts
  with no note and never reads the first one's: "no (forced) backwards
  compatibility" (owner, 2026-12-10).

- **The owner keeps the branches of the two apart.** Two units in flight
  in one repository, one in each katai, must not use one branch name, and
  nothing checks it, because neither reads the other's state.
- **The names of the new katai stay after the switch.** The owner types
  `katai-start`, `katai-start-next`, `katai-plan`, `katai-build`,
  `katai-postmortem` and `katai-merge`, so that the switch renames nothing
  that a user learned in between.
- **The binary before the switch** is built from the worktree at first, and
  comes from a release of the branch `next` once the release is set up
  ([0013](0013-ci-builds-tests-and-releases-the-binary.md)).
- **The test of the switch** is one unit that the new katai runs from seed
  to merge in a real repository:
  - a unit of two issues, one stacked on the other, in Claude Code;
  - through the seed, the plan stage, the build with "How it works" and the
    review of each pull request, the postmortem and the merge;
  - with every question and review answered on the web, at least one from
    another device through a proxy;
  - with one session cleared while a review waits, and one handover;
  - and a second unit of one issue in Codex through the same stages, with
    its session woken by a reply.
- **The switch**, in this order. The units in flight of the first katai
  are finished with it, or seeded again in the new one. The first katai is
  uninstalled with its own installer, which may take back the settings that
  it wrote. `katai install` then runs once more, finds those settings
  missing and applies them as its own. `next` becomes `main`. No code of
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
- Copying the first katai's local note at the new katai's first seed in a
  repository, or sharing one note until the switch. Rejected by the
  owner, who picked separate notes from the start.
- Reading the first katai's units into the new state. Rejected: the first
  katai moved its own files once by hand for the same reason, that only its
  author used it then.
- Milestones and issues created by the design session. Rejected by the
  owner: an issue in GitHub is public, and he cuts and reorders the plan
  first.
- A milestone per thing that the owner can do, such as a round of the
  seed's questions on the web as the first one, each of which builds a
  slice of every part. It was the plan's first cut. Rejected by the
  owner: "they seem to be very much focused on the 'high level
  features'" (owner, 2026-12-09). Its gain was a page to try after few
  issues, and the walks keep a part of that.

## Consequences

- Two katais exist for as long as the milestones take, and a fix of a stage
  text on `main` has to reach the port of that text.
- The owner types longer names, which he accepted: "katai-start for good"
  (owner, 2026-12-08).
- Two units with one branch name, one in each katai, would meet in one
  worktree, because the build of either takes a checkout that already
  holds that branch.
- Between the uninstall of the first katai and the second `katai install`,
  katai does not work in Codex where the owner let the uninstall take its
  settings back.
- The project seed of the new katai runs once more in each repository,
  because the new katai finds no note there.
- The history of `main` ends at the switch as the history of the first
  katai, and stays in the repository.
- The records of the first katai are not on the new branch. One record of
  the new branch lists each of them with what became of it
  ([0016](0016-the-records-of-the-first-katai.md)).
