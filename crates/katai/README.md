# The rules of the crate

- Code may be merged before its caller where a work item of the same milestone
  brings that caller. Five things have a caller only in a later milestone. The
  first is the title in a plan's header. One function
  reads the whole header, and its other two fields, the branch and the base
  branch, are used already. The stage `build` will use the title. The title
  needs no mark, which is an attribute that allows unused code, because the
  comparison that `PlanHeader` derives reads it. The
  next two are routes of the server: the one by which a session reports on a
  work item, and the one that says whether it holds a unit. The stages `build`
  and `merge` will have the commands that call these routes. The milestone of those
  stages adds the commands and leaves the server as it is. The
  routes need no mark either, because the router uses them. The fourth is
  `src/subagents.rs`, the texts by which a session starts a subagent and waits
  for it. The first step or command that needs a subagent will print them. They
  are merged before it because the first katai already shows what a start needs, and
  the stages can then all build on one form. Until
  then only the test stage does, a stage that exists in the test build alone, so
  the module has a mark. The fifth is `apply_owner_settings_patch` in
  `src/settings.rs`, which changes the settings of the server, with
  `ChangeOutcome`, which says what the write of a change did. The settings page
  will call the function and read the outcome. The module has a mark too. Mark other waiting
  code too, or clippy fails the build:
  - On an item that a test uses, put `expect(dead_code)` under
    `cfg_attr(not(test), ...)`, with a reason that says what it waits for.
  - A module, and an item that no test uses, gets the same `expect` and also
    `allow(dead_code)` under `cfg_attr(test, ...)`. Clippy also lints the
    test build, where the `expect` is absent.

  The "Temporary:" note in `src/main.rs` explains the pair, and gives the
  command that lists each `expect` that is no longer needed and each item that
  still waits. Run it where a command starts to use waiting code, and remove
  each `expect` that it lists as unfulfilled, because the checks of CI do not
  report a leftover on a module. This departs from the rule
  "Code that nothing reaches is deleted" of `code.md` of the standards (owner,
  2026-12-15, 2026-12-24 for the header of a plan, 2026-12-28 for the two
  routes, and 2026-12-29 for the texts on subagents and for the change of the
  server's settings). The root `AGENTS.md` says what the standards are and
  where that file lies.
