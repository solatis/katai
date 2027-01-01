# The rules of the shared texts

The types of most of these templates are in `crates/katai/src/steps.rs` and
`crates/katai/src/steps/format.rs`. The types of those in `subagents/` are in
`crates/katai/src/subagents.rs`, those of the texts in `tasks/` are in
`crates/katai/src/checks.rs`, and the types of those on the state of a pull
request are in `crates/katai/src/pull_request_lookup.rs`. The frame is the
introduction to a run, above its first step. Below it stands
`earlier-holder.md`, where a `start` takes the unit and another session held it
last. A refusal is the answer that a call gets in place of a step, because the
stage cannot run for the unit, the unit has no run for the call, the run does
not offer the call at its step, or the step is not built.
An error is the answer to a call that names no unit where it has to, or whose
step or options do not parse, or whose run is at a step that cannot be read
back.

- `refusals/` holds the texts that refuse a call because of the state of its
  unit, in the same words for every stage. At `start` the program first
  checks the unit, and prints `work-unit-finished.md` or `setup-alone.md`
  where one of them applies. Only where neither applies does it ask the stage
  whether it can run. Once the stage can run, the program looks for a missing
  setting among those that the stage declares and that are settled at `setup`, and
  runs `setup` first where it finds one. For a step it prints `work-unit-finished.md` or
  `no-unfinished-run.md`, and for a run at `handover` also `no-next-stage.md`.
  A stage's own reason lies in `<stage>/refusals/`. Do not name another stage
  there. Otherwise the text names a wrong stage once the workflow changes. The
  stage prints `refusals/current-stage.md` below its reason. The program fills in
  the stage that the unit waits for, and the text says what the session does
  next, so a stage's own reason does not say it. Where the unit waits for no
  stage, that text is left out, and the session reads the reason alone.
- `errors/` holds the texts of a wrong call: each error, and the two refusals
  `call-not-offered.md` and `step-not-built.md`. A text there says why the
  call got no step and how the session goes on. Do not write the
  commands that the run offers into it. Where the program knows them, it
  prints them below the text, so a session would read them twice. It prints
  none below `missing-work-unit.md` and `unreadable-run.md`, and below
  `step-not-built.md` only where the run is at the step that is not built.
  Below `invalid-pull-request-value.md` and `duplicate-pull-request-answer.md`
  it prints the call that the session made, with a place for the refused
  answer, and not the commands of the run. So these two texts may point to the
  command under "Next".
- Keep `errors/step-not-built.md` on one line, because the design makes this
  refusal one line and a wrapped text would print as two. Do not write into
  it that the session can or cannot go on. Where the run is at the refused
  step, the program prints the commands that lead on from it below the text.
  For every other call it prints none, because the run's commands would send
  the session to the same step again. Alternatives and costs:
  [0010](../../doc/adr/0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md).
- Name no stage in `handover.md` and `handover-fresh-session.md`. The program
  fills the stage that the unit waits for into `handover.md`, and the other
  text needs none. A stage that is written into a text is wrong once the
  workflow changes. Name no coding agent there either, and no
  tool that hands a session over, because a stage text speaks only of what
  every agent has. `handover-fresh-session.md` is printed for each session of a
  coding agent that can start a fresh session. katai does not know whether this
  session has the tool for it, so keep the sentence there on what a session
  without the tool does. Alternatives and costs:
  [0003](../../doc/adr/0003-katai-serves-two-agents-and-adapts-to-each.md).
- Name no coding agent in `earlier-holder.md`. The program fills in the one of
  the earlier session, and a name in the text would be wrong for a session of
  another agent.
- Name no product in `missing-pull-request-state.md`, neither a code host nor a
  tool that reads one. katai prints this text also for a host that it has no
  reader for, and a session there would look in the wrong place. The program
  fills in the host of the repository and the reason why katai could not read,
  and only these may name a product. Alternatives and costs:
  [0031](../../doc/adr/0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md).
- Keep the command that starts the next stage at the end of `handover.md`. The
  program prints no command below the step, because that command belongs to a
  run of another stage. Without it in the text, the session has no way on.
- Do not write into the text of a step how a session starts a subagent or waits
  for one. Take both from `crates/katai/src/subagents.rs`:
  `format_subagent_start` for each subagent, and `format_subagent_wait` once,
  below the last start. One agent wakes its session at the end of a subagent, and
  the other does not. A text that lets the session end its turn is right for the
  first one, and leaves a session of the second one waiting for ever. A step may
  say in its own words why it needs the subagent and what to do with the answer.
  Where a step needs another kind of start, such as one whose prompt the session
  adds to, write a function and a template for it in `subagents.rs`, and no text in
  the step.
  Alternatives and costs:
  [0003](../../doc/adr/0003-katai-serves-two-agents-and-adapts-to-each.md).
- List the setting of the subagent's role, such as `judge_model`, among the
  settings of a stage that starts one. Otherwise `setup` never settles it, and the
  subagent runs on the session's model without a word to the owner.
- Name no tool and no model in `subagents/`. The program fills in the tool from
  the adapter of the agent and the model from the owner's settings, and a name in
  the text would be wrong for another agent or another owner.
- The rule on when a session answers itself and when it asks the owner stands in
  full in `rules/asking.md` and in short in `frame.md`. Edit both files when you
  change it. Otherwise two steps of one run give a session two different rules. The
  short form is there because some steps print no rules on asking, and a session at
  such a step has only the introduction from the start of the run. This departs
  from the rule "One home for a rule or a value" of `code.md` of the standards
  (owner, 2026-12-29). The root `AGENTS.md` says what the standards are and
  where that file lies.
  Alternatives and costs:
  [0032](../../doc/adr/0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md).
- `doc/stages.md`, "The shared rules", says which step prints which file of
  `rules/`.
- What a template may hold and how a stage text is written is in
  `stages/test/README.md`, and holds here too. A test reads this README as
  well, so quote no block in it other than a loop.
