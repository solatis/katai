# The rules of the crate

- Code may land before its caller where a work item of the same milestone
  brings that caller. Two fields of a plan's header, the branch and the
  title, may land earlier than that. One function reads the whole header, and
  the header's third field, the base branch, is needed first. The stage
  `build`, which will use the two fields, comes in a later milestone. Mark
  waiting code, or clippy fails the build:
  - On an item that a test uses, put `expect(dead_code)` under
    `cfg_attr(not(test), ...)`, with a reason that says what it waits for.
  - A module, and an item that no test uses, gets the same `expect` and also
    `allow(dead_code)` under `cfg_attr(test, ...)`. Clippy also lints the
    test build, where the `expect` is absent.

  The "Temporary:" note in `src/main.rs` explains the pair. Once a command
  uses the last waiting item, the compiler reports the `expect`, and you
  remove the attributes. This departs from rule 14 of `code.md` of the
  standards, code that nothing reaches is deleted (owner, 2026-12-15, and
  2026-12-24 for the two fields of a plan's header).
