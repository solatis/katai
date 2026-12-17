# 0010. A stage's definition is a typed state machine in the program, and the texts are the ported files

Date: 2026-12-08

## Context

In the first katai a stage ran as steps. Each call of a stage's step script
printed one step, put together from part files in the stage's `steps/`
folder with the values that the script had read, and each step ended with
the command of each way it can end. A step took a part only where a fact of
the repository made it apply. The owner calls the prompts and the steps
good, and they are ported
([0001](0001-katai-is-one-program-with-a-web-view.md)).

What ran them had a cost that the port can end. The stages shared no code,
by the owner's decision of the time, so five scripts each held the reads of
git and GitHub, the reader of a plan's header and the same constants. The
seed decided a second time what the build and the merge decide about where
an issue stands. Every value was a line of text with a label, and a step
found a fact by searching that text. Each stage's tests printed every step
in every situation, so that a missing part and a misspelled placeholder
failed a test and no user's call.

The first katai named no coding agent in a stage text, and a step printed a
part for the handover where any installed agent had a handover tool. The
session then looked at its own tools. The program now knows which session
calls ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).

The owner asked for the texts to be in the binary and to be templates: "i
think it's best that these files are actually embedded into the rust
binary at compile time. they could also be more like rust templates,
right? i'm thinking of using a same type of template-rendering engine as a
webserver would" (owner, 2026-12-08). Shown one step of the first katai in
both forms, he picked one file per case: "putting if/else into templates
is a bit of a slippery slope to mix logic with templates. I think
iteration _may_ be ok, but conditionals seem one step too far" (owner,
2026-12-08).

## Decision

- **The texts are files of the repository**, one folder per stage:
  `stages/<stage>/frame.md`, `stages/<stage>/steps/<part>.md` and
  `stages/<stage>/tasks/<task>.md`. They are the texts of the first katai,
  moved, with the changes that this design asks for and no other.
- **Each text is a template of the engine that draws the web**, and the
  build puts it into the binary (owner, 2026-12-08)
  ([0002](0002-the-program-is-written-in-rust.md)). A text may name a
  value, as `{{ issue }}`, and may repeat a line for each entry of a list,
  such as one line per pull request. A text holds no condition (owner,
  2026-12-08). Which case applies is decided in the table of steps, which
  picks one file per case, as the first katai did: the build's step on CI
  prints `where.md`, then one of `ci-skill.md`, `ci-watch.md`,
  `ci-local.md` and `ci-unknown.md`, then `ci.md`.
- **The table of steps is Rust**, one module per stage. A stage declares
  its steps as one enum, and every step that a transition leads to is a
  value of that enum (owner, 2026-12-16). A command line and the log name
  a step by its text, and the program turns that text into the step where
  the text enters the program. A step has a name, a title, the function
  that gives its templates for a repository state, the values of its
  placeholders, and its transitions, each with the step it leads to and the
  options of its command. A transition's `values` is the one function that
  says whether the run offers the transition and gives the values that
  decide where its command leads and that fill the options it shows. It
  returns nothing where the run does not offer the transition (owner,
  2026-12-17).
  `katai step <stage> <step>` prints a step as before: the frame above the
  first step of a run, the templates, and under "Next" the command of each
  transition
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
- **A fact has a type.** What a run read from the repository is a value of
  a Rust type, and what a session reports with an option of a command is
  checked against the type of that option. The run state is one map from
  typed keys to values. `RunState` is the one type of the run's state, of a
  call's options once they are parsed and of a transition's values (owner,
  2026-12-17). The step engine lays a transition's values
  and the options of a call of a step over the run's state. The options of
  a call of `open` start the state of a new run. A stage declares each key
  once, with its name, its
  type and its scope, which is the run or the one step that the call names
  (owner, 2026-12-16). No step searches a text for a value of the run
  state.
- **The build checks every text.** A text that names a value which its
  step does not give, and a part that the table names and that has no
  file, stop the build, where the first katai found both by a test. A test
  still prints every step of every stage in each situation of its table,
  as the first katai's tests did, so that a change of a text shows as a
  change of what a session reads. A test refuses a text that holds a
  condition.
- **A step differs per agent by its parts.** A part can ask for a
  capability of the calling session
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)), as it can
  ask for a fact of the repository. The step's base text holds for every
  session, and such a part adds to it. The part on the handover is printed
  for a session that has the handover tool. Once the stages ask by
  messages, the step that posts a message says to every session that it ends its turn and that the stage resumes
  from the owner's reply, and the part for a session that can be woken
  adds that its next prompt names the reply and the command that prints
  it. No text names an agent, and no text
  exists per agent.
- **The stages keep the names that the owner types.** The stages are
  `seed`, `plan`, `build`, `postmortem` and `merge`. The owner's commands
  are the skills `katai-start` and `katai-start-next`, which run
  `katai step seed open` and `katai step seed open --next yes`, and
  `katai-plan`,
  `katai-build`, `katai-postmortem` and `katai-merge`.
- **The codebase analysis is ported too** (owner, 2026-12-15). It is the
  skill `katai-codebase-analysis`, which runs when the owner types it or
  asks for it, also outside a stage, with its steps as
  `katai step codebase-analysis <step>` and its subagent
  `katai-explorer`. It belongs to no unit.
- **The stages share the code that reads.** One module reads the checkout,
  git and GitHub, one reads a plan's header, and one decides where an issue
  stands and whether its pull request may merge. Each stage's module holds
  what is the stage's own: its table and its conditions.
- **A stage opens the next stage of its unit** with the command
  `katai step <next stage> open --unit <unit>`, in a fresh session where the
  session has the handover and else in the same one. The unit's thread
  comes along with the handover, which is a clear, and a session that the
  owner started by hand takes it with its `open`
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **The other scripts of the first katai become commands of the program**
  when their stage is ported: the writers of a reader's task, the check of
  a pull request's steps, the list of a change's parts, the watchers of
  checks and reviews, and the command that records the model of a
  subagent's role, which becomes `katai models set` and writes a key of the
  settings file
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
- **The rule files of the standards stay files that a session opens.** The
  installer writes them into each agent as a skill, as before, and a step
  names the rule files it reads by their paths.

The texts change in these places, and each change belongs to a record of
this design. A stage is ported first for parity with the first katai
([0014](0014-the-new-katai-is-built-beside-the-old-one.md)), with every
change of the table except the two rows of record 0008 and the row on
resuming a review from the channel: its asking and its reviews stay the
first katai's, "ask the owner" and "show this for review", and the session
reports the owner's answer and approval by the options of the step's
command. The stages on the web make those three changes later.

| Text                                                                        | Change                                                                | Record                                                                             |
| --------------------------------------------------------------------------- | --------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| The part of each frame on asking, and each text that names a review channel | A question and a review are a message, posted by `katai message post` | [0008](0008-a-document-is-markdown-with-marked-parts.md)                           |
| Each text that tells the session to write a `Status:` line                  | The program writes the state when the step is called                  | [0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md) |
| Each text that says which reply approves                                    | The decision of the owner's reply says it                             | [0008](0008-a-document-is-markdown-with-marked-parts.md)                           |
| Each command under "Next"                                                   | `katai step <stage> <step>`                                           | [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)                |
| Each text on resuming a review from the channel                             | The program reads the message's state and prints the step that fits   | [0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md) |
| The names of the skills and subagents                                       | `katai-<name>` where the first katai wrote `kt-<name>`                | [0014](0014-the-new-katai-is-built-beside-the-old-one.md)                          |

## Rejected alternatives

- The texts as strings in Rust. Rejected in the first katai for its script
  and for the same reason here: a formatter, the prose rules and a reviewer
  read a Markdown file as they read every other text.
- The texts in a folder beside the binary, read at each call. Rejected: a
  binary and a folder of texts of two versions could meet, and a missing
  part would show at a user's call again.
- Conditions inside the texts, with one file per step that holds every
  case. Rejected by the owner: it mixes logic with templates. The first
  katai chose a part per case for the same reason, and the port keeps it.
- No engine, and a function of katai's own that fills `{{name}}`. Rejected
  by the owner, who asked for the engine of the web. What it would have
  kept: a text that can be tried without a build.
- One table of steps as data, such as a TOML file per stage. Rejected: the
  parts of a step are picked by conditions, which are code, and the types
  of the facts would be lost.
- Stages that share nothing, as the first katai had it. Rejected for the
  code: one program has one reader of git and of a plan. It stays for the
  texts: a sentence that several stages follow stands in the frame of each.
- A text per agent, or an agent named in a text. Rejected, as before.
- The names of the steps as text, as the first katai had them, with a test
  that every step a transition leads to exists. Rejected by the owner: a
  typo then shows in a test and not in the build.
- One struct of run state per step, which would prove that a step's
  required values are present. Rejected by the owner: it needs about 60
  types, and the log would hold one shape of run state per step. With one
  map, the server's check of a call's options, the events, the printed
  commands and the web view handle one form for every stage.
- A type of its own for the options of one call and for the values that a
  transition passes, beside the run state. Rejected by the owner
  (2026-12-17), who kept the one type as it was proposed: the run's state,
  a call's options and a transition's values hold values of the same keys
  in the same form, so that the step engine can lay a transition's values,
  or the options of a call of a step, over the run's state.
- A guard of a transition, which would say whether the run offers it,
  beside its values, as a step has a guard that makes a run skip it.
  Rejected by the owner (2026-12-17), who kept the one function as it was
  proposed: one lookup cannot disagree with itself about whether the
  transition is offered, and a guard and a values function can.

## Consequences

- A change to a text needs a build to be seen, also while katai itself is
  worked on, because the engine reads a text when the program is compiled.
- The engine gives each template a type in Rust that names its values. How
  the many part files get their types without a type written by hand for
  each is decided by the issue that builds the steps.
- The engine itself allows a condition in a template. Only the test above
  keeps one out of a step text.
- The placeholders of the first katai's texts have the engine's form, so a
  text is ported without a change to them.
- The run's state, a call's options and a transition's values have one
  type, so a function that takes two of them, such as the one that returns
  the run state that a call sees, tells them apart only by the names of its
  parameters.
- A transition has no guard of its own, so a reader who knows a step's
  guard finds the condition of a transition only in what its `values`
  returns.
- The port of a stage is a table written again in Rust and texts moved.
  The first katai's tests print each step in each situation and check
  single phrases of it. The port takes over their situations, prints each
  step with the first katai's script for the first snapshot, and the
  review of that port reads each difference between that print and the
  new one.
- The record of the first katai that each stage shares nothing with another
  ends for the code.
- The program still trusts the session on how a step ended.
- The compiler does not prove that a value of the run state is present at
  a step, so each read of a value handles the case of a missing one.
- The keys of one stage must have different names, because the run keeps
  each value under its key's name. A read through a key of the wrong type
  stops the program. Nothing checks the names yet. The events that store
  the run state read it back by name, and they bring the check when they
  are built.
- A capability that the table of an adapter gets wrong prints a part to a
  session that cannot follow it. The part on the handover still tells the
  session to go on in the same session where it finds no such tool.
- The worktree of a unit is named by the number of the unit's thread, as
  `unit-0041`, so two units never share a worktree, whatever they are
  called.
