# 0023. A repository is known by the folder of its main checkout

Date: 2026-12-08

## Context

The program keeps the units of each repository in a folder of their own
below its data folder
([0005](0005-the-state-is-one-event-log-per-unit.md)),
so it has to know which calls come from one repository. The owner's words
are "We use directories as identifiers, just like Claude Code and [the
outside tool] do" (owner, 2026-12-23).

## Decision

- **A repository is known by the folder of its main checkout alone** (owner,
  2026-12-23). Two clones of one project are two repositories, and the remote
  plays no part (owner, 2026-12-23).
- **Its folder in the data folder is named once**, at the first call that
  starts something in it, by the name of the main checkout's folder and the
  first six characters of the SHA-256 of that checkout's path, as
  `repos/feed-518cce/`. The owner picked that form from another tool
  (owner, 2026-12-09). So the name is readable, and a search for `518cce`
  finds one repository. Only two repositories whose checkouts have folders
  of one name could share a folder, with a chance of one in sixteen
  million. The event of the repository keeps the folder's name.
- **Two paths that differ only in case are one repository.** The folder
  keeps the name that the first spelling gave it, also where a later call
  spells the path in another case.
- **A request looks for the repository before it records it.** Two requests
  at one moment may write two events, and the first one counts (owner,
  2026-12-24). A request that is tried again after a failed read can also
  write a second event.
- **A command that only reads records no repository.**
- **A folder that is no repository gets a name of the same form**, from its
  own path.
- **A linked worktree names the repository of its main checkout.**
- **A repository without a main checkout is refused with one line** (owner,
  2026-12-23), such as a bare clone with linked worktrees.
- **`git init --separate-git-dir` can put the git folder outside the main
  checkout.** A linked worktree of such a repository is refused too, because
  git does not know the main checkout there. Where the split-off folder is
  named `.git`, git takes the folder around it for the main checkout, and
  katai follows git.

## Rejected alternatives

- **A repository's folder by its host, owner and name**, as
  `repos/github.com/acme/feed/`, which record 0005 held. Rejected by the
  owner for the form under Decision. A remote name that is used again would
  have put two repositories into one folder.
- **The folder of a bare clone in place of the main checkout.** Rejected by
  the owner (2026-12-23), who wants support for such a repository later. The
  repository's settings would lie among git's own files.
- **A repository that is found by its remote where its folder is not
  known**, which record 0005 held. It kept the units of a checkout that was
  moved. Rejected by the owner (2026-12-23): "Directories are the
  identifier, don't complicate things". What the owner gives up: a moved
  folder starts with no units.

## Consequences

- A repository whose folder is moved, or renamed by more than the case of
  its letters, starts with no units and counts from 1. Its old units stay
  under the old name and come back when the folder is moved back. A command
  that takes over the units of a moved folder can be added when someone
  needs it.
- Another project that is cloned to a known path takes over the units of
  that path.
- An owner who works only in linked worktrees of a bare clone cannot use
  katai. To support that layout, it has to be decided which path names such
  a repository, because it has no main checkout. An owner who sets
  `safe.bareRepository=explicit` sees git's own refusal in place of katai's
  line.
- A repository whose git folder was split off to a folder named `.git` gets
  two names, one from its main checkout and one from a linked worktree. The
  two count as two repositories, so neither shows the units of the other.
- The read of a checkout needs git 2.31 or newer.
