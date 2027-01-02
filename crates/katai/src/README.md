# The rules of the source

- Before you change the append of `log.rs`, or what a call of a stage checks in
  `stage_calls.rs`, read `event_store/README.md`. The log's writer runs the
  append, and that file says where a check of an event goes and when a command
  waits for its turn before it checks.
- **Keep the dependencies between modules in one direction.** A module uses
  only modules on an earlier line of this list. The tests are outside this
  rule. A part keeps its logic and its input and output in one file, as
  `settings.rs`, `log.rs`, `read_model.rs`, `plan_header.rs` and
  `setting_sources.rs` do, and is not split for it (owner, 2026-12-11 for the
  settings, 2026-12-12 for the log, the events and the read model, 2026-12-24
  for a plan's header and the sources).

  1. `files.rs`, `programs.rs`, `word_enum.rs`, `slug.rs`, `url_host.rs`,
     `commit_id.rs`
  2. `agent_settings.rs`
  3. `adapter.rs`, `typed_key.rs`, `repository_location.rs`
  4. `repository_state.rs`
  5. `event.rs`
  6. `settings.rs`, `log.rs`, `session.rs`, `git_queries.rs`
  7. `stage_settings.rs`, `read_model.rs`, `artifacts.rs`, `agent_files.rs`,
     `check_answers.rs`
  8. `workflow.rs`, `plan_header.rs`, `event_store.rs`, `code_host.rs`,
     `work_unit_change.rs`
  9. `steps.rs`, `setting_sources.rs`, `branch_points.rs`, `lint.rs`,
     `merge_order.rs`
  10. `subagents.rs`
  11. `stage_calls.rs`, `setup.rs`, `pull_request_lookup.rs`, `checks.rs`
  12. `seed.rs`, `reader_worktrees.rs`, `checks_report.rs`
  13. `stage_registry.rs`, `work_item_activity.rs`, `status_correction.rs`,
      `follow_up_input.rs`, `work_item_report.rs`
  14. `server.rs`
  15. `client.rs`
  16. `command_context.rs`
  17. `step_command.rs`, `check_command.rs`, `work_item_command.rs`,
      `install.rs`
  18. `main.rs`

- **Add a check of a plan or of a change to `CHECKS` in `checks.rs`**, and not
  to the definition of a stage. The call of `katai check prepare` names no
  stage, so the command does not find a check that only a stage lists. A check
  that only the tests use does not go into `CHECKS`. The test gives the command a list
  of its own.
- **Add a rule to the linter only where a program can tell each breach of it.**
  The rule goes into `LintRule` in `lint.rs`. A rule whose diagnostics are often
  wrong makes its reader pass over the right ones too. Words such as "now" and
  "previously" are an example. They often mark a passage that tells how a thing
  was before, which the rule "A document reads as if it had always been so" of
  `documents.md` forbids. But most sentences that hold such a word are right, so
  the linter does not report it.
- **Name in the output of a command each state of a unit that it changed.**
  Read the unit before the first write and after the last one, inside the turn
  of the command, in which no other command writes, and pass both to
  `find_work_unit_changes` in `work_unit_change.rs`, as `correct_status` in
  `status_correction.rs` does. For the calls of every stage, `call_stage` in
  `stage_calls.rs` does so, so add nothing to a stage for it. The
  answer of the server carries the result, and the command prints it. A state
  that no kind of `WorkUnitChange` covers needs a new kind there. Otherwise a
  command changes something, such as the finish of the unit, that no output
  names, and the session learns of it only from the next refusal. Outside the
  turn, the comparison would also show what another command changed. Exception:
  a command that changes no unit, such as `katai settings set`, prints its own
  changes. A command that only records what happened to a work item, such as
  `katai check prepare`, changes no state that a `WorkUnitChange` covers, so it prints
  none
  ([0004](../../../doc/adr/0004-a-session-talks-to-the-program-by-the-command-katai.md)).

Each entry below departs from a rule of the standards, for the code that it
names. The root `AGENTS.md` says what the standards are. `code.md` is their
file on code, and `tests.md` is their file on tests. Where words follow the
file's name before "because", they are the entry's own and say which
sentence of the rule the code departs from.

- **`StateKey` and `SettingKey` are type aliases of `TypedKey`.** Declare a
  value of the run state, which a run of a stage keeps, with the first and a
  setting with the second, and add no alias for another type. This departs
  from the rule "What a change replaces ends" of `code.md`, no alias stays,
  because each alias says what the key is for and fixes the type of its
  attributes, which are the scope of a value of the run state or the
  definition of a setting (owner, 2026-12-24).
- **The ids take their random bits from the system**, through the `uuid`
  crate: the id of an event and the id of a kept copy of an artifact. This
  departs from the rule "A function gets what it uses as a parameter" of
  `code.md`, because no result of the program depends on those bits (owner,
  2026-12-12 for the id of an event, 2026-12-22 for the id of a copy).
- **A worktree's path, a session's working folder and the name of a
  repository's folder are read from a line of a log as text**, without a
  check of their form. The path of a file that an event names is checked.
  This departs from the rule "A value is checked once, where it enters" of
  `code.md`, because a log is taken as the program wrote it (owner,
  2026-12-12).
- **The new text of the settings is read back before it is written**,
  although no known input makes that fail. Keep the branch. It departs from
  the rule "A branch that no input reaches is deleted" of `code.md`, because
  the YAML crate is young and a settings file that does not read would stop
  the server (owner, 2026-12-11). Alternatives and costs:
  [0002](../../../doc/adr/0002-the-program-is-written-in-rust.md).
- **A refused `Host` or `Origin` whose bytes are no visible ASCII text
  carries no value in its refusal.** This departs from the rule
  "An error says what failed" of `code.md`, an error carries the value that
  caused it, because katai assumes clients that behave, and no check of
  security depends on the value (owner, 2026-12-15).
- **The server takes two names that a command sends of its agent as text**, and
  checks neither against the adapters. This departs from the rule
  "A value is checked once, where it enters" of `code.md`.
  - The agent's name in a request's header is not checked, because no route
    picks an adapter by that name yet. A route that delivers something to the
    session will need the adapter, and the first such route has to refuse a
    name that no adapter has (owner, 2026-12-24).
  - The name of the tool with which the session waits for a subagent, in a call
    of a step, is not checked, because only katai's own command sends it, from
    a constant of the adapter (owner, 2026-12-29).
- **The route that sets settings takes the path of the owner's settings file as
  text**, and does not check that it is absolute. This departs from the rule
  "A value is checked once, where it enters" of `code.md`, because only
  katai's own command sends the path, and it makes the path absolute first
  (owner, 2026-12-29). A client that is not katai and sends a relative path gets a file below the
  working folder of the server.
- **Six routes take the main worktree as text**: the route of `katai status`,
  the one that lists units, the one that lists the work items of a unit, the one
  that takes a report on a work item, the one that says whether the calling
  session holds a unit, and the one that corrects a status. They take it without
  a check that it is a resolved path. This departs from the rule
  "A value is checked once, where it enters" of `code.md`, because a path
  that names no recorded repository ends before anything is written. The status gives counts of
  zero for it, the list has no unit for it, and the other four say that the
  server has no such unit (owner, 2026-12-28 for the work items, the report and the
  holder, 2026-12-29 for the list and the correction). A route that writes to a worktree
  resolves its path first, as `set_settings` in `server.rs` does.
  The write makes each missing folder, so a wrong path would otherwise make a
  new folder instead of an error (owner, 2026-12-27). A route that records the
  repository, as `step` in `server.rs` does, resolves the path too, because the
  record stays for good, and a path in another form would record the repository
  a second time.
- **`repository_location.rs` tells two failures of git apart by git's message**: a
  folder of no repository, and a folder inside a git folder. This departs
  from the rule "An error says what failed" of `code.md`, a caller tells
  errors apart by their type or their code, because git exits with 128 for
  each failure (owner, 2026-12-23).
- **`code_host.rs` tells a host without drafts by the host's message**, which
  `open_pull_request` looks for in the error output of `gh`. This departs
  from the rule "An error says what failed" of `code.md`, a caller tells
  errors apart by their type or their code, because `gh` exits with 1 for each failure. If katai opened an
  ordinary pull request after every failure, it would also open one where the host
  has drafts, and nobody asked for that (owner, 2027-01-02).
- **The behaviors below have no test, and none is added for them**, also
  where a check of a stage reports that one has none:
  - No two texts of the step engine are equal. No test compares the text of
    each step and each refusal of the test stage, `steps/test_stage.rs`,
    the shared texts of `steps.rs` and the errors of a call of
    `steps/format.rs` with each other, so two templates that name one file
    print one text unnoticed.
  - The end of the serving, `outcome_of` in `server.rs`, keeps every
    warning of a task with its log and its offset, every panic of a task,
    and a stop that failed beside a panic. A stop that failed without a
    panic has a test.
  - A start of a unit whose folder cannot be made, `start_work_unit` in
    `event_store.rs`, fails with `AppendError::Claim` and starts no task.
  - `make_folder` in `files.rs` fails below a plain file, with
    `FileError::Io` whose `doing` is `FileOperation::MakeFolder`.
  - `RunId::started_by` in `event/run.rs` gives no id for an event that
    starts no run. That the start of a run gives the id of its event has
    tests.
  - The generators of `event/tests.rs` draw every kind of event. A kind
    that they stop drawing loses its round trip through a line unnoticed.
  - `uuid_at` in `event.rs` gives the time of 1970 to an id of a time
    before 1970. That an id of a later time sorts later has a test.

  The entry holds for these alone. Another behavior of the same code is
  tested as the standards say. This departs from the rule
  "A test is worth what its failure costs" of `tests.md` of the standards,
  which has the session weigh that cost for each behavior. Here the owner
  weighed it, and judged a mistake in each of them not worth a test (owner,
  2026-12-26).
