# The rules of the crate

- Code may land before its caller where a work item of the same milestone
  brings that caller. Mark it as waiting, or clippy fails the build:
  - On an item, use `expect(dead_code)` under `cfg_attr(not(test), ...)`,
    with a reason that says what it waits for.
  - On a module, add `allow(dead_code)` under `cfg_attr(test, ...)` beside
    it, because the tests may use every item.

  The "Temporary:" note in `src/main.rs` explains the pair. Once a command
  uses the last waiting item, the compiler reports the `expect`, and you
  remove the attributes. This departs from rule 14 of `code.md` of the
  standards, code that nothing reaches is deleted (owner, 2026-12-15).
