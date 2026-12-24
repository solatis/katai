# 0033. A directory's `AGENTS.md` is an index, and the `README.md` beside it holds the rules and reasons

Date: 2026-12-24

## Context

- The ladder of `skills/kt-standards/placement.md` put the invariants, the
  reasons and the recipes of a directory into its `AGENTS.md`, beside the
  table of its files, and listed a README as misplaced knowledge.
- In one repository that katai builds, the `AGENTS.md` of a component grew to
  76 KB in two weeks. Every task in the component paid for all of it, and
  its table explained each file at length and said for none when to open it.
- The owner asked that `AGENTS.md` work mainly as an index "with clear trigger
  clauses", that a `README.md` hold what concerns the directory, and that
  decision records and the documentation folder stay for what crosses
  directories (owner, 2026-12-24).
- Two agents were each run once in a scratch repository on 2026-12-24.
  Claude Code 2.1.357 loaded the `AGENTS.md` of a subdirectory when it read a
  file there, and Codex 0.178.0 did not. Given a task in that subdirectory,
  both opened the `AGENTS.md` and the README that it names.

## Decision

- The `AGENTS.md` of a directory below the root is an index: a sentence, a
  table that says of each file what it is and when to open it, and the
  directory's own commands (owner, 2026-12-24).
- The `README.md` beside it holds the instructions, the invariants, the
  reasons and the departures that concern the directory and that its code
  does not show.
- Every directory is encouraged to have an `AGENTS.md`, also one with a single
  file, and none is required to: "that keeps the logic simple" (owner,
  2026-12-24).
- Where a decision record holds the decision behind an instruction, the README
  says what to do, what goes wrong otherwise and which exceptions there are,
  and links the record by its number for the alternatives and the costs
  (owner, 2026-12-24).
- The seed and the build tell the session to open these files, and do not rely
  on the agent to load them.
- The root and the documentation folder are outside the rule, because their
  `AGENTS.md` also holds rules that every reader there needs.
- The "Documentation strategy" of a repository decides where it differs.
- The rule lives in `skills/kt-standards/placement.md`, in the part "The index
  and the README of a directory".

## Rejected alternatives

- The rules and reasons in `AGENTS.md`, the form before. Rejected by the
  owner: the file is an indirection.
- A README that repeats the whole reasoning of a record and links nothing.
  Rejected: a record is rewritten in place when its decision changes, and
  without a link nobody finds the copies that have to change with it.
- A README that holds the bare instruction and a link. Rejected: a reader who
  does not open the record cannot tell an exception from a breach, such as a
  check that has to stay in a function that "checks nothing".
- An `AGENTS.md` required in each directory, or only in directories with
  several files. Rejected by the owner, who wants it encouraged everywhere.

## Consequences

- An instruction with a record stands in two places. A change to the record
  has to search the READMEs for its number, and no check fails when it does
  not.
- No script checks that a table matches its directory. The audit of comments
  and documents reports a row that does not.
- A repository whose own strategy puts reasons into `AGENTS.md` keeps doing so
  until its owner changes the strategy.
- katai's own folders on this branch get no such files, because the branch is
  replaced.
