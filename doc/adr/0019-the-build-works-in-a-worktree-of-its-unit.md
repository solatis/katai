# 0019. The build works in a worktree of its unit

Date: 2026-12-02

## Context

The build stage cut each work item's branch in the checkout that the session
ran in, and kept its run file by that checkout's folder. Two sessions could
not build two units of one repository at the same time: they would switch the
same checkout between their branches and share one run file. The owner asked
for concurrency between katai sessions, not within one session: "The idea is
to work concurrently with multiple katai sessions, not to have parallelism
within a katai session" (owner, 2026-12-02). The owner added that the build
is always invoked on all the work items of a unit. The owner also asked that
"the code set that up when e.g. `build` is started automatically so that we
can avoid a few agent calls / instructions (we do need to let the agent know
what's going on though)" (owner, 2026-12-02).

## Decision

The build builds every work item of a unit in one git worktree of that unit,
which switches from work item to work item (owner, 2026-12-02). The unit's
worktree is the checkout that already holds a branch of the unit, such as the
main checkout of a unit begun before this decision, because git refuses a
second worktree on a branch that a checkout holds. Otherwise it is
`<worktrees>/unit-<slug>` in katai's state folder. The owner picked that
folder on 2026-12-02, from the choices of the plan's review. The prefix
`unit-` keeps the name apart from the temporary worktrees in which the github
skill picks a merged change onto a release line, which are named
`<n>-<release>`. Where two checkouts hold branches of one unit, the build
stops, and the owner decides.

The step script brings the unit's worktree to the work item's branch before
it prints any step of the work item. It adds the worktree where none exists,
cuts the branch where it is missing, and switches the worktree otherwise. It
switches only a worktree whose `git status --porcelain` lists nothing,
untracked files included. A plain `git switch` would carry a change into the
other branch where the two do not conflict, and it does not refuse at all
where the new branch starts at the current head. A refusal stops the call
with git's listing and leaves the run as it was. Every step of a work item
names the worktree and the branch, so the agent knows where it works.

The task of each reader of the checks, which `reader_task.py` writes, names
the top folder of the checkout that the script ran in, and every path in it is
below that folder, because a subagent starts in the session's project folder,
which may be another checkout.

The build's run file is keyed by the main checkout and the unit, and every
command of the build after `open` carries `--unit`, which `open` takes where
the plans name several units. The unit of a run is the call's
`--unit`, else the one unit that the plans of the run belong to. A plan's
unit is the unit of the folder it lies in, `units/<number>-<unit>/`
([0028](0028-each-unit-has-a-folder-of-its-own.md)), in the build and in the
merge. Where the plans belong to several units, `open` asks which one and
keeps no run file.

After the unit's last pull request has landed, the merge removes
`<worktrees>/unit-<slug>` with `git worktree remove`, without `--force`
(owner, 2026-12-02, "The merge stage"). A worktree that holds changes stays,
because the changes may be the owner's, and the closing lines, the report at
the end of the merge, name it. The merge keeps its run file keyed by the
folder the session runs in, because one merge run can complete several units.
A merge also switches the main checkout to the base, so two merges in one main
checkout would meet there whatever their run files.

## Rejected alternatives

- One worktree per work item. It gives more folders on disk, and the owner wants
  no concurrency within a session.
- A worktree beside the checkout, or inside it in `.katai/worktrees/`. grep,
  test discovery and editors in the main checkout would walk into a
  worktree inside it, and the owner chose the state folder over a folder
  beside the checkout.
- The owner removing the worktree by hand, as a leftover of the unit.
- The steps printing git commands for the agent to run. These are the agent
  calls that the owner wanted to save.
- The worktree named by the bare slug. It could collide with a release pick
  or with a worktree the owner named after a slug.
- The session's own folder choosing the worktree. An agent whose `cd`
  persists would build one unit in another unit's worktree.
- Trusting `git switch` to refuse. A stacked work item would start with
  the previous work item's edits.
- Keying the build's run file by the session's folder, as before. Two
  sessions in the main checkout would share it.
- Keying the merge's run file by unit. One merge run spans units.
- An option `--root` for the readers' tasks. Each caller would have to pass
  what the folder it runs in already says.
- A real repository for every test of the build's `main`. Each test would
  need a remote and branches to switch. The test of `main` passes a
  stand-in for the function that enters the worktree, as it passes stand-ins
  for the read of the repository and of the pull requests.

## Consequences

A fix on an earlier work item switches the worktree back, which needs a
worktree without changes, so the agent commits or discards before it turns to
another work item.

In Claude Code a `cd` outside the project does not carry from one command to
the next, so the step text `where.md` tells the agent to run every command
of a step as `cd <worktree> && ...`.

A unit begun in the main checkout stays there until it merges.

Every printed command of the build grows by one option. Two `open` calls at
once may stop on git's lock of the fetch, and running `open` again reads the
repository once the lock is gone.

The build's step script changes the repository, and no other step script of
katai does. The real `enter_work_item` is pinned only by its own integration
test.

The run files of the plan and seed stages stay keyed by the folder the
session runs in, and several worktrees within one session wait for later.
