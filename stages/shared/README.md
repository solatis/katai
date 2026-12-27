# The rules of the shared texts

The types of these templates are in `crates/katai/src/steps.rs` and
`crates/katai/src/steps/format.rs`. The frame is the introduction to a run,
above its first step. A refusal is the answer that a call gets in place of a
step, because the stage cannot run for the unit, the unit has no run for the
call, the run does not offer the call at its step, or the step is not built.
An error is the answer to a call that names no unit where it has to, or whose
step or options do not parse, or whose run is at a step that cannot be read
back.

- `refusals/` holds the texts that refuse a call because of the state of its
  unit, in the same words for every stage. At `start` the program first
  checks the unit, and prints `work-unit-finished.md` or `setup-alone.md`
  where one of them applies. Only where neither applies does it ask the stage
  whether it can run. For a step
  it prints `work-unit-finished.md` or `no-unfinished-run.md`. A stage's own
  reason lies in `<stage>/refusals/`. Do not name another stage there. The
  stage prints `refusals/current-stage.md` below its reason, and the program
  fills in the stage that the unit waits for. Otherwise the text names a wrong
  stage once the workflow changes.
- `errors/` holds the texts of a wrong call: each error, and the two refusals
  `call-not-offered.md` and `step-not-built.md`. A text there says why the
  call got no step and how the session goes on. Do not write the
  commands that the run offers into it. Where the program knows them, it
  prints them below the text, so a session would read them twice. It prints
  none below `missing-work-unit.md`, `unreadable-run.md` and
  `step-not-built.md`.
- Keep `errors/step-not-built.md` on one line, because the design makes this
  refusal one line and a wrapped text would print as two. The program prints
  no command below it, because the run's commands would send the session to
  the same step again. Alternatives and costs:
  [0010](../../doc/adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md).
- `doc/stages.md`, "The shared rules", says which step prints which file of
  `rules/`.
- What a template may hold and how a list is written is in
  `stages/test/README.md`, and holds here too. A test reads this README as
  well, so quote no block in it other than a loop.
