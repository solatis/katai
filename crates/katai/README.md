# The rules of the crate

- Code may be merged before its caller where a work item of the same milestone
  brings that caller. Four things have a caller only in a later milestone. The
  first is the title in a plan's header. One function
  reads the whole header, and its other three fields, the branch, the base
  branch and the needs, are used already. The stage `build` will use the title. The title
  needs no mark, which is an attribute that allows unused code, because the
  comparison that `PlanHeader` derives reads it. The second is
  `apply_owner_settings_patch` in
  `src/settings.rs`, which changes the settings of the server, with
  `SettingsChangeOutcome`, which says what the write of a change did. The settings page
  will call the function and read the outcome. The module has a mark. The third is
  `Once`, `AfterFindingsClosed` and `WhenFileWritten` of `CheckTrigger` in
  `src/checks.rs`. A trigger is the rule by which a check has to run. The checks of
  the plan stage and of the build will have these three, and until then only checks of
  the tests do. The enum has a mark. The fourth is `review_change` of
  `StepInvoked` in `src/event/run.rs`, in which a step says that it showed the
  review of a pull request or that the owner asked for changes. The list of the
  work items reads it, and the stage `build` will write it. It needs no mark,
  because the read of an event fills it. Mark other waiting
  code too, or clippy fails the build:
  - On an item that a test uses, put `expect(dead_code)` under
    `cfg_attr(not(test), ...)`, with a reason that says what it waits for.
  - A module, and an item that no test uses, gets the same `expect` and also
    `allow(dead_code)` under `cfg_attr(test, ...)`. Clippy also lints the
    test build, where the `expect` is absent.

  The "Temporary:" note in `src/main.rs` explains the pair, and gives the
  command that lists each `expect` that is no longer needed and each item that
  still waits. Run it where a command starts to use waiting code, and remove
  each `expect` that it lists as unfulfilled, because the checks of CI can miss a
  leftover: the compiler can take the `expect` of a module for needed although every
  item in the module is used. This departs from the rule
  "Code that nothing reaches is deleted" of `code.md` of the standards (owner,
  2026-12-15, 2026-12-24 for the header of a plan, 2026-12-29 for the change of the
  server's settings, and 2027-01-01 for the triggers of a check and the change of a
  review). The root
  `AGENTS.md` says what the standards are and where that file lies.
