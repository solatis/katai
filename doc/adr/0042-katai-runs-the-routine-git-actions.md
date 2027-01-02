# 0042. katai runs the routine git actions of a unit

Date: 2026-12-31

## Context

In the first katai the steps told the session which git commands to type, in each
unit again. Asked which git actions katai should run itself, the owner picked "The
routine ones" (owner, 2026-12-23). These are the same each time, and katai knows
what they need. A session that types them spends tokens on them, and it can take a
wrong base or mistype a name.

Most commands of katai return at once. A read of a pull request was the only wait
that was decided, and record [0002](0002-the-program-is-written-in-rust.md) left the
wait of a git command on the network to the first command that has one.

## Decision

### Who runs what

- **katai makes the worktree and the branch of each work item, fetches, pushes the
  branch, opens its draft pull request, and removes the worktrees and the branches
  after the merge** (owner, 2026-12-23).
- **Whoever builds the work item writes the commits, rebases and solves conflicts**,
  because these need judgment (owner, 2026-12-23).
- **The session names the branch**, in the line `Branch:` of the plan, by the
  repository's own rules for names and once it knows the ticket. katai never derives
  the name from the slug: "it's best to let the LLM name the branch, because there
  may be rules that we are unaware of (ticketing systems often want to be able to
  link it using a pattern)" (owner, 2026-12-23). The slug names the work item inside
  katai.
- **The command runs git, and the server does not**, because the command has the
  owner's credentials
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).

| Action                                                | Run by                                                                                                          | What katai needs to know                                                                                                                                                                                                                                         | Where it fails                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| fetch the unit's base                                 | `katai work-item start`, where the plan's line `Base:` names that base, and where the new branch starts from it | the base branch of the unit, else of the repository                                                                                                                                                                                                              | without the network or the credentials it makes no branch that starts from the base and gives git's reason. For a branch that exists, or that starts from another work item, it gives the reason and goes on. Without a remote there is nothing to fetch, and the branch starts from the local base                                                                                                                                                                                                                                 |
| make the branch                                       | `katai work-item start`                                                                                         | the name, from `Branch:`. The branch that it starts from: the one that `--from-branch` names. Without that option, the branch of the last work item in merge order that `Needs:` names, or the unit's base where `Needs:` names none or the needed one is merged | a branch that exists already is used as it is, and the task that the command prints says where it stands. Where git refuses the name, or the work item to start from has no branch yet, the command makes nothing and says which it is. So does a value of `--from-branch` that is neither the unit's base nor the branch of another work item of the unit. Where the start lacks the commits of a needed work item, for example because two needed ones do not lie on each other yet, the command names that work item and goes on |
| make the worktree                                     | `katai work-item start`                                                                                         | the number of the unit and the slug                                                                                                                                                                                                                              | a branch that is checked out in another worktree of the unit stays there, and the task names that one. One that is checked out anywhere else makes nothing, and the worktree is named. A folder of the work item that holds another branch makes nothing, and that branch is named                                                                                                                                                                                                                                                  |
| make the reader worktree                              | `katai check prepare`                                                                                           | the head of the branch                                                                                                                                                                                                                                           | uncommitted files or an open rebase, merge or cherry-pick are named, and nothing is prepared                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| push the branch                                       | `katai work-item push`                                                                                          | that the plan is approved, the branch below, and what is on the remote                                                                                                                                                                                           | an open rebase, merge or cherry-pick, a commit of somebody else on the remote, a branch below that is not pushed, commits of a work item that is not below it, a refusal of the host and missing credentials each push nothing and are named                                                                                                                                                                                                                                                                                        |
| open the draft pull request, or give it its new base  | `katai work-item push`                                                                                          | the title, from `PR title:`, the base, from `Base:`, and the text, from the file that `--body-file` names                                                                                                                                                        | the command says that the branch was pushed and why the pull request was refused, and a second call opens it. Where the host has no drafts, it opens an ordinary one and asks no reviewer                                                                                                                                                                                                                                                                                                                                           |
| remove an old reader worktree                         | `katai check prepare`                                                                                           | that each of its tasks is answered, and that it is not at the head of the branch                                                                                                                                                                                 | git keeps one with uncommitted files or with a submodule. The command names it and goes on, and it stays until somebody removes it                                                                                                                                                                                                                                                                                                                                                                                                  |
| remove the worktrees, those for readers too           | the merge's `remove-worktree`                                                                                   | that every work item of the unit is merged                                                                                                                                                                                                                       | git keeps one with uncommitted files or with a submodule, and `report` names it                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| remove the branches, the local one and the pushed one | the merge's `remove-worktree`                                                                                   | the commit that was merged, whether an open pull request has the branch as its base, and whether a rule of the repository keeps it                                                                                                                               | a branch that may not be deleted, or that the host refuses to delete, stays, and `report` names it. One that is gone needs nothing                                                                                                                                                                                                                                                                                                                                                                                                  |

### How a command runs them

- **Where an action fails, katai gives the case to whoever called the command**, as
  one line with the reason. It changes nothing further, except where the table says
  that the command goes on.
- **A command that is run again does only what is missing.** It does not push a
  branch twice, and it does not open a second pull request.
- **A command that fetches, pushes, or opens or changes a pull request says so
  first.** It prints that git is running and may need the owner's key, such as the
  touch of a security key. Then it waits until git ends, and it gives the result or
  the reason in the same call (owner, 2026-12-31, who picked "Wait, and say so
  first"). The line stands before the wait, so a session that shows the output of a
  running command shows it to the owner in time. Record
  [0041](0041-each-work-item-has-a-worktree-of-its-own.md) says what happens where a
  developer runs the command.
- **katai sets no time limit on git** ([0002](0002-the-program-is-written-in-rust.md)).
  An agent's shell can have one of its own, and the caller then runs the command
  again.
- **A rewritten branch is pushed with `--force-with-lease` and
  `--force-if-includes`, both.** With the first alone, a trial overwrote a commit of
  somebody else once any worktree had fetched. With both, git refused that push (run
  with git 2.98.0 on 2026-12-27).
- **Where the setting `pull_request_skill` names a skill, `katai work-item push` pushes
  nothing**, because that skill takes the steps on pull requests. The command prints
  what the skill needs: the branch, the branch below it and the title.
- **Where katai cannot open the pull request, it pushes the branch and asks the
  session to open the draft**, with the title, the base and the text. This is so where
  `gh` is missing or has no login for the host, and where `origin` is a fork of the
  repository that takes the pull request. katai asks for the state of a pull request in
  the same way
  ([0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)). On a
  fork it names the unit's base as the target
  ([0040](0040-the-work-items-of-a-unit-form-one-stack.md)).
- **The removal after the merge runs once the server has accepted the call of the
  step.** A refused call therefore removes nothing. No file or event records what
  stays, and `report` looks again.

## Rejected alternatives

- **Every git action by the session.** Rejected by the owner (2026-12-23), for the
  tokens and the mistakes that the context names.
- **Every git action by katai, also commits, rebases and conflicts.** Rejected by the
  owner with the same pick.
- **A branch named by the slug of the work item.** Rejected by the owner (2026-12-23):
  it breaks the pattern by which a tracker links a branch.
- **A push in the background, with every command but the read of a pull request
  returning at once.** Rejected by the owner (2026-12-31). It needs a process and a
  place for its result, and the session learns of a failed push only when it looks.
  What the owner gives up: a push that never holds the session.
- **A push by the session for each developer.** Rejected by the owner (2026-12-28), who
  picked that the developer pushes: a finished work item would wait for the session.
- **No fetch before a branch is made.** Rejected by the session that wrote this record:
  the local base can be days old, and a branch cut from it meets its conflicts later.
- **Going on with the local base where the fetch fails.** Rejected by the same session:
  the caller would not notice that the base is old.
- **A `push` that refuses where katai cannot open the pull request.** Rejected by the
  same session: a repository on another host would get no pull request from katai.
- **The removal of the worktrees before the call of the step.** Rejected by the same
  session: a call that the server refuses would already have removed them.

## Consequences

- katai handles each way in which these actions fail, and the table has to be kept with
  the commands.
- A work item that starts from the unit's base cannot be started without the network,
  where the repository has a remote.
- Making a worktree can download files too, as with git-lfs or a partial clone.
  `katai work-item start` and `katai check prepare` then wait without the line about the
  key. Requirement 8 of [the requirements](../requirements.md) names this case.
- Where `origin` is a fork, `katai work-item start` fetches the base of the fork, which is
  as old as its last sync. katai does not notice, and the owner syncs the fork.
- The agent reads some of the conditions on the removal of a pushed branch, such as a
  rule of the repository that keeps it. How the session tells katai is decided with the
  step `remove-worktree` of the merge.
- A host can mark a pull request as merged when the branch that it targets holds all of
  its commits. Where that is the branch of another work item, the commits are not in the
  unit's base yet. katai does not take such a work item for merged, and the list says that
  its code is not on the unit's base. The work item that builds the push tries this on a
  host.
