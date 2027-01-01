# 0025. A file is written whole and changed under a lock

Date: 2026-12-11

## Context

With the settings file, the program got its first file that it reads,
changes and writes back while another process may do the same. The owner
asked for a lock around such a change and for none around a read: "pure
reads (e.g. startup config read or whatever) do not acquire locks, nor
check for locks. Only "read before write" acquire locks, before the read"
(owner, 2026-12-11). They asked for one place that does it: "This logic for
managing writes to files should be written as a general-purpose utility: I
can imagine this to be come our standard way to apply edits to files"
(owner, 2026-12-11).

## Decision

- **A file that the program writes is written whole or not at all.** It
  writes a file beside its target path and renames it, so no reader meets
  half a file.
- **A log is the one file that it appends to**
  ([0005](0005-the-state-is-one-event-log-per-unit.md)).
- **A file that is read, changed and written back is changed under a lock.**
  The change takes the operating system's lock on a lock file beside the
  file, which is named after the file with `.lock` added and is never
  removed. The change holds the lock from before its read until after its
  rename, and the system gives it back when the process ends. So two
  processes that change one file do not lose each other's change.
- **A change of two files takes both locks before it writes one file, and
  always in the same order.** In two orders, two changes could each hold one
  lock and wait for the other. `katai settings set` makes such a change,
  of the owner's settings file and then that of a repository, and record
  [0019](0019-a-setting-has-a-scope.md) says why one call may change both files.
- **An install or an uninstall takes its locks one after the other.** It takes the
  lock of the manifest first and holds it for the whole run. It then changes the
  settings file of one agent after the other, each under a lock of its own. Two
  such runs cannot each hold one lock and wait for the other, because a run takes
  the lock of a settings file only while it holds the lock of the manifest.
- **One utility of the module `files` does this**, and it is the way to
  change such a file (owner, 2026-12-11).
- **A read that no write follows takes no lock and looks at none**, because
  the file is replaced by a rename and is never half written (owner,
  2026-12-11).

## Rejected alternatives

- **A file that is read, changed and written back without a lock.** Rejected
  by the owner (2026-12-11): two processes that both read and then both
  rename lose one change.
- **A lock that is the existence of a file.** Rejected by the session,
  because a crash leaves the file and the next change then waits for ever.
- **A function that takes the change as a closure, in place of a value that
  holds the lock.** Rejected by the session, because it needs an error type
  that wraps the caller's.
- **A lock file beside a link**, where the file that changes is reached
  through one. Rejected by the session, because two links to one file would
  not exclude each other.
- **A crate for file locks.** Rejected by the session, because the standard
  library has the lock.

## Consequences

- A lock file stays beside each file that is changed under a lock, as
  `config.yaml.lock` beside the settings file. A program that is not katai,
  such as an editor, takes no lock, so what it saves while katai changes the
  file can be lost.
- An install leaves `settings.json.lock` and `config.toml.lock` in the folders of
  the agents. An agent does not know this lock. Claude Code still wrote its
  `settings.json` with such a file beside it (run on 2026-12-31 with Claude Code
  2.1.358).
- `katai check prepare` takes one lock per work item, although it changes no file
  that it read. Two calls at once would otherwise choose the same names for their
  tasks, and where both add the same reader worktree, both fail.
- The data folder lies on a disk of the machine. A lock that is not seen by
  a second machine, as on some shared filesystems, and a rename that is no
  single step are not supported, and the server does not fall back to a
  copy.
- **On Windows** a rename onto a file that another program holds open fails.
  A file that is written beside its target path and renamed, such as the
  settings file, is therefore not written where the rename failed, and the
  change that wrote it fails. A log is never renamed. A test that holds a
  file open and renames onto it runs on Windows in CI.
