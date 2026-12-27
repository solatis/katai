# The rules of the source

- Before you change the append of `log.rs`, or what a call of a stage checks in
  `stage_calls.rs`, read `event_store/README.md`. The log's writer runs the
  append, and that file says where a check of an event goes and when a command
  waits for its turn before it checks.

Each entry below departs from a rule of the standards, for the code that it
names. The root `AGENTS.md` says what the standards are. `code.md` is their
file on code, and `tests.md` is their file on tests.

- **A part keeps its logic and its input and output in one file.**
  `settings.rs`, `log.rs`, `read_model.rs`, `plan_header.rs` and
  `setting_sources.rs` hold both, and `event.rs` uses two types of
  `files.rs`. Keep the dependencies in one direction: the read model
  uses the log, the log uses the events, each of them and the settings use
  `files.rs`, and `files.rs` uses none of them. The settings also use
  `adapter.rs`, `event.rs` for the effort, `programs.rs` for the escape of
  control characters, and `word_enum.rs`, and none of these four uses the
  settings. The step engine, `steps.rs`, uses the stages' settings,
  `stage_settings.rs`, and those use `settings.rs` for the type of the model
  that a subagent's role runs on, the test for a single word and the list of
  keys in a message. `settings.rs` uses neither of the two, and
  `stage_settings.rs` does not use the step engine. `steps.rs` and
  `stage_settings.rs` build their keys on `typed_key.rs`, which uses no
  settings and no step engine. The reader of a plan's header,
  `plan_header.rs`, uses `settings.rs` for `ParseError`, the error that a
  settings file and a plan's header share, `stage_settings.rs` for the types
  of the values, `files.rs` for the read of the file, `typed_key.rs` and
  `word_enum.rs`, and none of them uses it. The sources of the settings,
  `setting_sources.rs`, use `settings.rs`, `stage_settings.rs`,
  `plan_header.rs`, `adapter.rs`, `files.rs` and `word_enum.rs`, and none
  of them uses the sources. The workflow, `workflow.rs`, uses the read model,
  the events, `slug.rs` and `word_enum.rs`, and none of them uses it. The step
  engine uses the workflow for the stage that a unit waits for, the
  events for the call that led to a step and for the work items and statuses
  that a step gives, and the read model for the unit that gets them. None of
  the three uses the step engine. The event store, `event_store.rs`, uses the
  read model, the log, the events and `files.rs`, and none of them uses it. The
  calls of the stages, `stage_calls.rs`, use the event store, also for their
  turns, the step engine, the workflow, the parts that these three use, and
  `artifacts.rs`, and none of them uses the calls of the stages. The server,
  `server.rs`, uses the event store, `setting_sources.rs` and
  `stage_settings.rs`, and none of the three uses the server.
  This departs from rule 12 of `code.md`, a
  module of logic does not depend on a module of input and output, because
  the crate keeps each part in one file (owner, 2026-12-11 for the settings, 2026-12-12 for the
  log, the events and the read model, 2026-12-24 for a plan's header and the
  sources).
- **`StateKey` and `SettingKey` are type aliases of `TypedKey`.** Declare a
  value of the run state, which a run of a stage keeps, with the first and a
  setting with the second, and add no alias for another type. This departs
  from rule 15 of `code.md`, no alias stays, because each alias says what
  the key is for and fixes the type of its attributes, which are the scope
  of a value of the run state or the definition of a setting (owner,
  2026-12-24).
- **The ids take their random bits from the system**, through the `uuid`
  crate: the id of an event and the id of a kept copy of an artifact. This
  departs from rule 3 of `code.md`, a function gets what it uses as a
  parameter, because no result of the program depends on those bits (owner,
  2026-12-12 for the id of an event, 2026-12-22 for the id of a copy).
- **A checkout's path, a session's working folder and the name of a
  repository's folder are read from a line of a log as text**, without a
  check of their form. The path of a file that an event names is checked.
  This departs from rule 8 of `code.md`, a value is checked where it enters the
  program, because a log is taken as the program wrote it (owner,
  2026-12-12).
- **The new text of the settings is read back before it is written**,
  although no known input makes that fail. Keep the branch. It departs from
  rule 5 of `code.md`, a branch that no input reaches is deleted, because
  the YAML crate is young and a settings file that does not read would stop
  the server (owner, 2026-12-11). Alternatives and costs:
  [0002](../../../doc/adr/0002-the-program-is-written-in-rust.md).
- **A refused `Host` or `Origin` whose bytes are no visible ASCII text
  carries no value in its refusal.** This departs from rule 6 of `code.md`, an error carries the
  value that caused it, because katai assumes clients that behave, and no
  check of security depends on the value (owner, 2026-12-15).
- **The server takes the agent's name in a request's header as text** and
  does not check it against the adapters. This departs from rule 8 of
  `code.md`, a value is checked where it enters the program, because no
  route picks an adapter by that name yet. A route that delivers something
  to the session will need the adapter, and the first such route has to
  refuse a name that no adapter has (owner, 2026-12-24).
- **`checkout.rs` tells two failures of git apart by git's message**: a
  folder of no repository, and a folder inside a git folder. This departs
  from rule 6 of `code.md`, a caller tells errors apart by their type or
  their code, because git exits with 128 for each failure (owner,
  2026-12-23).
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
    `FileError::Io` whose `doing` is `Operation::MakeFolder`.
  - `RunId::started_by` in `event/run.rs` gives no id for an event that
    starts no run. That the start of a run gives the id of its event has
    tests.
  - The generators of `event/tests.rs` draw every kind of event. A kind
    that they stop drawing loses its round trip through a line unnoticed.
  - `uuid_at` in `event.rs` gives the time of 1970 to an id of a time
    before 1970. That an id of a later time sorts later has a test.

  The entry holds for these alone. Another behavior of the same code is
  tested as the standards say. This departs from rule 7 of `tests.md`, a
  behavior gets a test where a mistake in it costs someone, because the
  owner judged a mistake in each of them not worth a test (owner,
  2026-12-26).
