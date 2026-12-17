# 0009. What a stage learns goes by its kind: workflow facts to the local note, code orientation to the root `AGENTS.md`

Date: 2026-11-29

## Context

A stage learns two kinds of things about a repository. The owner answers
values asked once, such as whether a release line takes merges, and the
seed reads the layout and the commands of the code from the tree.

Where katai wrote them depended on who owns the repository. In a shared
repository the answers went into the local note, and on the first unit the
seed wrote an orientation section there too. In the owner's own repository
the answers waited in the first plan's Knowledge section for a `docs`
commit of the build, and the orientation went nowhere. A second unit seeded
while the first was planned and not built found neither, and asked the
same questions again. In a shared repository the orientation sat in an
untracked note that only katai reads, where the other people of the
repository and their coding assistants could not use it.

The owner keeps the local note narrow: it is for the owner's workflow in a
project, such as the tracker and its milestones, and for katai. The owner's
colleagues use coding assistants of their own, so orientation helps them
too, as long as nothing of katai reaches their files and nobody is asked to
use katai, a coding assistant or a way of keeping tickets.

The workflow also said that Claude Code does not load the note beside a
`CLAUDE.md` or in a linked worktree. By default Claude Code reads
`AGENTS.md` and `.claude/AGENTS.md` only where no `CLAUDE.md` is in the
working directory or above it, and a setting can make it read both. A
linked worktree has no copy of the untracked note.

## Decision

What a stage learns goes to one place by its kind, the same in an own and
in a shared repository. The template "Where a fact goes" of each stage that
writes a fact holds the rule.

- A workflow fact goes into the local note: the tracker and how tickets are
  made, the milestones, where candidates come from, the base, the merge
  style, the release lines, the reviewer, the checks each commit runs, and
  a departure from a default of the workflow. Every answer to a value asked
  once is one. The stage that gets the answer writes it at once, so the
  seed writes the answers of its challenge round, and the plan stage those
  it gets itself.
- Code orientation, which is the layout, the build, lint and test commands
  and the conventions of the code, goes into the tracked root `AGENTS.md`,
  or the root `CLAUDE.md` where the repository has that and no `AGENTS.md`.
  The seed gathers what that file lacks, and the unit's first plan lands it
  in a `docs` commit of its pull request. Where no such file exists, the
  commit proposes a root `AGENTS.md`. Orientation names nothing of katai and
  no workflow fact. The owner may drop the commit at the plan review, and
  the drop is a workflow fact.
- A lesson goes into the record of its unit only, as
  [0001](0001-postmortem-records-lessons.md) decides.
- A rule of a skill the owner invoked stays in the seed report and the
  plans, as [0008](0008-the-seed-records-which-skill-takes-each-step.md)
  decides. Which of the owner's skills takes each step in the repository is
  a workflow fact, as
  [0015](0015-the-project-seed-runs-before-the-first-unit.md) decides.
- The answer to a conflict with a rule of `kt:standards` goes where the
  owner rules, as [0004](0004-one-frame-for-every-standard.md) decides.
- A rule change that the owner asks for goes by the same kinds. In a shared
  repository a sentence about the code reaches the tracked instruction file
  through a commit in a pull request that the other reviewers see, and a
  sentence about the owner's workflow goes into the local note.
  `skills/kt-standards/rule-changes.md`, "Changing a rule", holds it.

Only the seed reads the note, and the plans carry its facts to the later
stages, as [0014](0014-only-the-seed-reads-the-local-note.md) decides.

## Rejected alternatives

- Landing the owner's answers in the tracked `AGENTS.md` of an own
  repository through a commit of the build. The answer waits for that
  commit, and a unit seeded before it lands asks again.
- Keeping the orientation in the local note. Only katai reads the note, so
  the other people of a shared repository gain nothing, and the note grows
  beyond the owner's workflow.
- Writing every accepted rule sentence of a shared repository into the
  local note. A sentence about the code would reach no other person or
  coding assistant there, for the reason the orientation does not go there.
- Writing the orientation into a tracked file outside a commit. Nobody
  reviews it, and in a shared repository it changes a file other people
  keep.
- Letting each stage judge whether a fact is about the workflow. Two stages
  can judge one fact differently. A list of kinds, with every answer to a
  value asked once counted as a workflow fact, leaves nothing to judge.
- Counting on Claude Code to load the note. It does not beside a
  `CLAUDE.md` by default, and a linked worktree has no note.

## Consequences

The local note now exists in the owner's own repositories too, and the
exclude line keeps it out of `git status` there as well. The seed writes
the note, which it did only for the orientation before.

A shared repository may get a `docs` commit to its root `AGENTS.md` in the
owner's pull request, which its other reviewers see. A rule change about
its code reaches its instruction file the same way.

A unit seeded before the orientation commit of an earlier unit lands reads
the code from the tree and finds that commit in the plan in flight, so it
proposes no second one.

A local note that an earlier version gave an orientation section keeps it
until the owner deletes it. The seed reads the root file for orientation
and proposes what that file lacks, whatever the note holds.
