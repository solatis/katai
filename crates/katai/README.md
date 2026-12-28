# The rules of the crate

- Code may land before its caller where a work item of the same milestone
  brings that caller. The title in a plan's header waits longer. One function
  reads the whole header, and its other two fields, the branch and the base
  branch, are used already. The stage `build`, which will use the title, comes
  in a later milestone. The title needs no mark, because the comparison that
  `PlanHeader` derives reads it. Mark other waiting code, or clippy fails the
  build:
  - On an item that a test uses, put `expect(dead_code)` under
    `cfg_attr(not(test), ...)`, with a reason that says what it waits for.
  - A module, and an item that no test uses, gets the same `expect` and also
    `allow(dead_code)` under `cfg_attr(test, ...)`. Clippy also lints the
    test build, where the `expect` is absent.

  The "Temporary:" note in `src/main.rs` explains the pair, and gives the
  command that lists each `expect` that is no longer needed and each item that
  still waits. Run it where a command starts to use waiting code, and remove
  each `expect` that it lists as unfulfilled, because the checks of CI do not
  report a leftover on a module. This departs from rule 14
  of `code.md` of the standards, code that nothing reaches is deleted (owner,
  2026-12-15, and 2026-12-24 for the header of a plan).
