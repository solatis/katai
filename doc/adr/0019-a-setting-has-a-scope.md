# 0019. A setting has a scope, and the narrowest scope that gives a value wins

Date: 2026-12-18

## Context

A setting is a value that the stages read and that someone had to give
once, such as the base branch or the merge style.

In the first katai a value of the repository was kept in the local note,
which only the seed read, or it was asked again and kept nowhere:

- The base was read from the local note by the seed only. It was asked 7
  times for units that land on one branch, and answered the same way 7
  times.
- The merge style was asked per work item, in two stages.
- Whether a CI checks pull requests was asked per work item and kept
  nowhere.
- Whether a met milestone is closed was asked per milestone in two stages
  and kept nowhere.
- A conflict between two rules, and who uses the code, were answered per
  unit, and the same answer was asked again in the next unit.
- The model of a role was asked by the first seed.

## Decision

- **A setting has a scope, and where two scopes give a value the narrower
  one wins**: the work item, then the unit, then the repository, then the
  user (owner, 2026-12-18).
- **A value of the wrong type, or at a scope that the setting may not have,
  is an error that names the setting and the scope.** The value is checked
  before any lookup, and no wider scope is asked in its place.
- **Each scope has its place.** The user's settings are in the user's
  settings file
  ([0007](0007-one-server-per-user-is-started-by-the-user.md)), the
  repository's in the repository's settings and the local note, the unit's
  in `brief.md`, and the work item's in the header of its plan.
- **Each stage declares the typed settings that it reads.** A typed
  setting has a type for its value, such as a branch or one of a list of
  words, which the table of the stages document gives. `start` checks
  those that are asked at `setup`, and runs the stage `setup` first where
  one of them is missing at every scope.
- **A setting that a step finds it needs in the middle of a stage is asked
  at that step**, with the shared template `setting`. `start` does not
  check such a setting.
- **A question is asked once.** Its answer is kept at the scope that it
  holds for, and a later question with the same answer is not asked.
- **The merge style, whether a CI checks pull requests, how tickets are
  made and whether a met milestone is closed are settings of the
  repository.** No step asks for one of them per work item.
- **The base is a setting of the repository** that a unit or a work item
  may give a value of its own, and every stage that needs it reads it.
- **A unit merges into one branch, its base** (owner, 2026-12-24). A
  cherry-pick to another branch is an instruction of the user to the agent,
  which katai neither keeps nor checks.
- **The model of each role of a subagent, with its optional effort, is a
  setting of the user**, asked by the install or by `setup`.
- **Which rule wins where the repository's rules and katai's disagree, and
  who outside the repository uses a public piece of the code, are settings
  of the repository.**
- The table of the settings, with the type, the scopes, where each is
  asked and who reads it, is in the stages document
  ([stages.md](../stages.md), "Settings").

## Rejected alternatives

- **A value asked at the step that needs it and kept nowhere**, as the
  first katai asked for the merge style, the CI and the milestone.
  Rejected by the owner with the design of the stages (owner, 2026-12-18):
  the same question came back in each work item and in each unit.
- **The local note as the one home of a repository's values**, read by the
  seed only, with the plans carrying its facts to the later stages.
  Rejected by the owner with the design (owner, 2026-12-18): the base was
  asked 7 times and answered the same way each time.
- **The model of a role asked by the first seed.** Rejected by the owner
  with the design (owner, 2026-12-18): it is a fact about the user.
- **A setting that lists the release lines, which are further branches such
  as `3.14.x`.** Every work item would land on each of them, or a rule per
  line would say which ones do. Rejected by the owner (owner, 2026-12-24): a
  cherry-pick is outside the scope of katai for now. The owner gives up the
  decision of 2026-12-20 that katai also backports a pull request that was
  merged outside the stages.
- **A wrong value that is passed over for a wider scope.** Rejected by the
  session that wrote this record: a stage would run on a value that the owner
  did not mean.
- **A check of the value in the lookup.** Rejected by the session that wrote
  this record: a wrong value would show only for the settings that a stage
  happens to read, and the place that hands the value in still knows the file
  and the line.

## Consequences

- Where the repository's typed settings lie is not decided (owner,
  2026-12-19). The candidates are a file in the checkout, and the
  repository's folder of the data folder, where the local note lies and
  the server writes. The place is decided with the command for settings,
  which is not designed.
- The local note stays where record
  [0014](0014-the-new-katai-is-built-beside-the-old-one.md) has it, in the
  repository's folder of the data folder.
- A stage reads only the settings that it declared, and those include the
  ones that a step of it asks. A setting that is not asked at `setup` is
  asked at the step that needs it, so the owner meets such a question in
  the middle of a stage.
- Release lines may come back as a feature of their own: "This could be
  considered in the future" (owner, 2026-12-24).
