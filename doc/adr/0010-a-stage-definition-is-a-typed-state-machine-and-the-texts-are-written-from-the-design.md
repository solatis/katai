# 0010. A stage's definition is a typed state machine in the program, and the texts are templates written from the design of the stages

Date: 2026-12-08

## Context

In the first katai a stage ran as steps. Each call of a stage's step script
printed one step, put together from templates in the stage's `steps/`
folder with the repository state that the script had read. Each step ended
with the command of each transition, which is a way the step can end. A
step took a template only where the repository state called for it. The
owner calls the prompts and the steps of the first katai good
([0001](0001-katai-is-one-program-with-a-web-view.md)).

A design of the stages, made from measurements of the units that the first
katai ran, keeps what the owner sees and answers there. It changes the
steps, their names, the checks and what the stages share. The owner
approved it (owner, 2026-12-18).

What ran the steps had a cost that one program can end. The stages shared
no code, by the owner's decision of the time, so five scripts each held the
reads of git and GitHub, the reader of a plan's header and the same
constants. The seed decided a second time what the build and the merge
decide about where a work item stands. Every value was a line of text with
a label, and a step found a value by searching that text. Each stage's
tests printed every step with each repository state and run state that
they listed, so that a missing template and a misspelled placeholder
failed a test and no user's call.

The first katai named no coding agent in a stage text, and a step printed a
template for the handover where any installed agent had a handover tool. The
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

- **The texts are files of the repository.** Each of the six stages has
  one folder, with `stages/<stage>/frame.md`,
  `stages/<stage>/steps/<template>.md`,
  `stages/<stage>/tasks/<task>.md` and
  `stages/<stage>/refusals/<refusal>.md`. One more folder,
  `stages/shared/`, holds what the stages share, and its folder `errors/`
  holds the texts of a wrong call that any stage gives a session. The test
  stage is no real stage, and its texts lie in `stages/test/` beside the
  others, because it is part of the program and `katai serve` is to offer
  it (owner, 2026-12-22). It is a small stage with one step for each
  behavior that the real stages need, and the tests of the step engine run
  on it.
- **The texts are written for the steps of the stages document**
  ([stages.md](../stages.md)), and they are not the first katai's texts
  moved (owner, 2026-12-18). The design of the stages is, on this branch,
  the stages document and the records
  [0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md),
  [0019](0019-a-setting-has-a-scope.md) and
  [0020](0020-a-pull-request-gets-one-review.md).
- **What the owner sees or answers in the first katai stays, unless a
  decision record drops it** (owner, 2026-12-18). The table says where
  each kept behaviour is:

  | In the first katai                                                                  | Where it is now                                                   |
  | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
  | the project seed asks the repository's values, then the skills                      | `setup`: `confirm`                                                |
  | the seed with nothing typed reports the work in flight                              | seed `intake`                                                     |
  | the seed of the backlog (`kt-start-next`)                                           | `katai-start-next`: `backlog`, `triage`, `select`                 |
  | the seed of the backlog closes a milestone that is met                              | seed `backlog`                                                    |
  | the seed's questions, one per design choice                                         | seed `clarify`                                                    |
  | the brief is written and not reviewed                                               | seed `brief`                                                      |
  | the plan's questions before the plans and after the checks                          | plan `clarify`, reached twice                                     |
  | the plan review with new names, settled and proposed                                | plan `review`                                                     |
  | a remark that corrects a value of the repository is kept                            | plan `revise`, as a setting                                       |
  | an approval with remarks needs no second review                                     | `approved with remarks -> revise`, in the plan and the build      |
  | a deviation, a missing reason or an unnamed fake is asked first                     | build `implement`                                                 |
  | the owner decides on each comment of another reviewer                               | build `review`, before it is shown                                |
  | a remark that asks for a rule change                                                | build `rule-change`                                               |
  | the stage's last message                                                            | `report`, in the plan, the build, the retrospective and the merge |
  | the pick of the lessons, with no recommendation                                     | retrospective `select`                                            |
  | the lessons are written and not reviewed                                            | retrospective `record`                                            |
  | the merge asks nothing, and the owner may overrule it where it stops a pull request | merge `queue`, `wait`, `report`                                   |
  | a pull request that was merged outside the stages                                   | merge `land` finds it merged                                      |
  | a met milestone is closed, with his word where the repository asks                  | merge `close-milestone`                                           |
  | a stage in a fresh session, with a note from the one before                         | `handover`                                                        |
  | every version of each file of a unit is kept                                        | each step call                                                    |

  What changed and what was dropped stands in the record that decides it:
  the checks in record 0018, the settings in record 0019, the one review
  in record 0020, the `stop` steps below, and the question "which unit"
  with its answer "all of them" in record 0004 (owner, 2026-12-22).

- **The stages share a short part of the frame, two sets of rules, one step
  and two templates** (owner, 2026-12-18 and 2026-12-23). The frame of a
  stage has a part that every stage shares, written once, and a part that
  only that stage has. The step `handover` is defined once. The templates
  `setting` and `delegate` are written once. A sentence that stood word for
  word in every frame of the first katai goes into the shared part of the
  frame where every step needs it, and into a set of rules where only some
  steps do.
- **A step prints the shared rules that it needs.** One set holds the rules
  for asking the owner, and the other the rules for writing to the owner. A
  step's definition lists the sets that the step needs, also where it needs
  none, and the step prints them below its own texts (owner, 2026-12-23). So
  a session gets a rule when it needs it, also after the start of a long
  session was summarized away. A step that asks lists both sets, because a
  question is a message to the owner too. The stages document shows the sets
  of every step ([stages.md](../stages.md)).
- **A short text that a step always needs is printed by the step.** A long
  text, or one that a session needs only in part, is a file of a skill,
  which the step names (owner, 2026-12-23). A session cannot leave out a
  text that the step prints, and that text has the version of the program.
- **Each text is a template of the engine that draws the web**, and the
  build puts it into the binary (owner, 2026-12-08)
  ([0002](0002-the-program-is-written-in-rust.md)). A text may name a
  value, as `{{ work_item }}`, and may repeat a line for each entry of a
  list, such as one line per pull request. It may also hold a comment. A
  text holds no condition (owner, 2026-12-08), and also no filter and no
  call, because either can hide one. A text that needs a joined list or
  another prepared value gets it from the code. Which case holds is decided
  in the stage's definition, which names one template per case, as the
  first katai did: its build's step on CI printed `where.md`, then one of
  `ci-skill.md`, `ci-watch.md`, `ci-local.md` and `ci-unknown.md`, then
  `ci.md`.
- **Each template has a type in Rust that is written by hand** (owner,
  2026-12-22), as `AskTemplate` for the step `ask` of the test stage. The
  type names the file once, by its path from `stages/`, and has one field
  per value. The code names a text only by this type, so no bare name is
  looked up in two folders (owner, 2026-12-22).
- **Every text that a stage gives a session is such a template**, a
  refusal included (owner, 2026-12-21). The code names the template and
  gives its values, and never builds the sentence. The step engine answers
  with finished texts, because a step's values come from the repository
  state and the run state, which are both read before the text is put
  together. The compiler checks that the template's type has each value that
  the template names. It cannot see that a run state lacks a value or that a value
  fails to print. A template that cannot be filled in for such a reason is a
  fault of katai's code and stops the call as a defect does (owner,
  2026-12-22). Only a hard,
  unexpected failure is a sentence that the code writes. Such a failure is
  a fault of katai's own code that no session can mend, such as a defect of
  a stage's definition. The step engine panics with the sentence of a defect (owner,
  2026-12-21). The call then ends as a crash of katai: the session reads
  the sentence on standard error, and the exit code is not the 2 of a
  refused call. A defect is a bug of katai, so a crash is the right end,
  and no session tries to recover from it (owner, 2026-12-22).
- **A stage's refusals are templates in `stages/<stage>/refusals/`**, and
  the texts of a wrong call, which any stage gives a session, are
  templates in `stages/shared/errors/` (owner, 2026-12-21). A stage's own
  refusal says that the stage cannot run for the unit. A wrong call gets
  one of two kinds of text from `stages/shared/errors/`. A call that the run does
  not offer gets a refusal, whose template lies there. A call whose
  step or options do not parse gets an error of the call before any stage
  answers it. So does a call that lacks an option that it requires, such
  as a later stage's `start` without `--unit`, whose error tells the
  session to pass the number that it was given (owner, 2026-12-22). Each
  of them tells the session how to recover (owner, 2026-12-21). A
  refusal carries its finished text and, where the session can go on by a
  call of the run, those calls. The text for a call that the run does not
  offer names the step that the run is at, and its calls are those that the
  run offers. The calls stand below the text and are printed as the commands of a step are
  (owner, 2026-12-22). They stand below an error of the call too, where a
  run exists (owner, 2026-12-23). One function writes this list below a
  step, a refusal and an error of a call (owner, 2026-12-23). A stage's own
  refusal at `start` has no such calls where nothing in the stage can go on.
- **A call that leads to a step that is not built is refused**, and nothing
  is recorded, so the log never says that a session did a step that does not
  exist (owner, 2026-12-23). A stage can name such a step before its texts
  are written, so that a transition can lead to it. The refusal is one line
  and has no calls below it. Where a run offered the refused call, its calls
  would send the session to the same step again.
- **A stage's definition is a state machine, written in Rust**, one module
  per stage, in which a run moves from step to step by the transitions that
  each step offers (owner, 2026-12-17). The step engine is the code that
  reads a definition and answers a call of a step from it (owner,
  2026-12-17).
- A stage's definition uses the words of a state machine (owner,
  2026-12-17). A run has a run state. A step has texts, transitions and a
  guard. What a stage read from the repository is its repository state.
- A stage declares its steps as one enum, and every step that a transition
  leads to is a value of that enum (owner, 2026-12-16).
- A command line and the log name a step by its text, and the program turns
  that text into the step where the text enters the program.
- A step has a name, a title, the options that a call of it accepts, its
  texts, its transitions, and a guard, which makes a run skip the step where
  it fails. Its texts are the function that gives its own texts for a run and
  the list of the shared rules that it needs, or the mark that the step is
  not built.
- **A call of a stage names `start`, the step that the run is at, or a
  step that a transition of that step leads to**, and the program refuses
  any other call (owner, 2026-12-19). A call of a step that a transition
  leads to carries the options of that transition's command: the values
  that the command fills, and each answer that it requires of the agent.
  Where two transitions of a step lead to one target, a step or `start`, the program tells a
  call of them apart by the values that each command shows, and answers
  which transition the call took. Two such transitions that one call can
  match are a defect of the stage's definition (owner, 2026-12-21). Any
  other call is answered with a refusal, whose text names the step that
  the run is at, and with each call that the run offers (owner,
  2026-12-21). A call of the codebase analysis is answered from its step's
  definition alone, because the analysis keeps no run (owner, 2026-12-20). A call of the step that the run is at prints
  its text again and writes no event
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  so a command whose answer was lost can be run again. The owner kept that
  call, because the stages are to stay somewhat dynamic (owner,
  2026-12-20). A step can have a transition to itself, as a review that
  leads to the next review. A call that matches that transition's command
  takes the transition and writes an event. The same call run again repeats
  the run's last call, so the program compares a call with the last one
  first, and the repeat writes no event.
- A transition has a label, the step it leads to, the options of its
  command and its values. A transition's `values` is the one function that
  says whether the run offers the transition and gives the values that
  decide where its command leads and that fill the options it shows. It
  returns nothing where the run does not offer the transition (owner,
  2026-12-17).
- The values that fill the placeholders of a step's templates are the
  step's template values.
- `katai step <stage> <step>` prints a step: the frame above the first
  step of a run, the templates, and under "Next" the command of each
  transition
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  A `start` that picks a run up prints the frame too, where the program
  cannot tell that the session still holds it
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
  Each value that the program fills in a command is quoted for a POSIX
  shell, so that a session can copy the command as it stands.
- **`start` is the command word that begins a run of a stage or picks it
  up** (owner, 2026-12-18). It computes the first step from the status of
  the unit, its files, its events and a review that waits.
- **Every call whose step and options parse answers with a step or a
  refusal** (owner, 2026-12-21). A refusal tells the session why the call
  gets no step. A call that does not parse gets an error of the
  call, as the bullet on the texts of a wrong call says. Where the stage
  cannot run for the unit, `start` answers with a refusal of the stage,
  whose text gives the reason and the stage that the unit waits for. A
  refusal is no step.
- **A `start` for a unit whose run of the stage is not finished picks that
  run up and begins no new one.** It writes no event that starts a run, so
  the run keeps its id and its events. It drops only the recorded run
  state, which is the values that the run kept between its calls. So the
  step that the run picks up at is computed from the unit's events and
  files, and the values per work item are derived again.
- **The program holds the pipeline once**: one table of the stages in
  order, with the status of a unit that each waits for.
- "Next stage" is a destination of a transition. It leads to the step
  `handover` of the pipeline, and no stage text names another stage.
- "The stage that was started" is the destination of the last step of
  `setup`. It leads back to the `start` that led to `setup`.
- A stage declares the typed settings that it reads, and `start` runs
  `setup` first where one that is asked at `setup` is missing
  ([0019](0019-a-setting-has-a-scope.md)).
- The step engine holds the type of a value of the run state that keeps
  one value per work item, and no stage defines that type for itself,
  because the build and the merge both keep such values.
- **The repository state and the run state are typed.** What a stage read
  from the repository for a call, its repository state, is a value of a
  Rust type, and what a session reports with an option of a command is
  checked against the type of that option. The run state is one map from
  typed keys to values. `RunState` is the one type of the run's state, of a
  call's options once they are parsed and of a transition's values (owner,
  2026-12-17). The step engine lays a transition's values
  and the options of a call of a step over the run's state. The options of
  a call of `start` start the run state, of a new run or of a run that it
  picks up. A stage declares each key
  once, with its name, its
  type and its scope, which is the run or the one step that the call names
  (owner, 2026-12-16). A stage also lists every key of its run state, so
  that a recorded value is read back through the key of its name. No step
  searches a text for a value of the run state.
- **The build of the binary checks every text.** A text that names a value
  which its template's type lacks, and a type that names a file which does
  not exist, stop the build, where the first katai found both by a test. A
  test still prints every step of every stage in each context, as the first
  katai's tests did. A context is what a step is printed for: the
  repository state, the run state and the capabilities of the calling
  session. A change of a text then shows as a change of what a session
  reads. A test fails for a template that holds a block other than a loop,
  such as an `if`.
- **A step differs per agent by its templates.** A template can ask for a
  capability of the calling session
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)), as it can
  ask for a value of the repository state. The step's base text holds for
  every session, and such a template adds to it. The template on the
  handover is printed for a session that has the handover tool. Once the
  stages ask by messages, the step that posts a message says to every
  session that it ends its turn and that the stage resumes
  from the owner's reply, and the template for a session that can be woken
  adds that its next prompt names the reply and the command that prints
  it. No text names an agent, and no text
  exists per agent.
- **The stages are named for what they do, and the skills for what the
  owner types** (owner, 2026-12-18). The stages are `setup`, `seed`,
  `plan`, `build`, `retrospective` and `merge`. For the stages, the owner
  types one of seven skills: `katai-setup`, `katai-start`, `katai-start-next`,
  `katai-plan`, `katai-build`, `katai-retrospective` and `katai-merge`.
  Each skill runs `katai step <stage> start`, and `katai-start-next` runs
  `katai step seed start --next yes`. The skill of a later stage runs it
  with `--unit <unit>`, which the session fills (owner, 2026-12-22).
- The names of the steps, the files and the statuses are those of the
  stages document ([stages.md](../stages.md)). Names that two stages share
  name the same act in both: `clarify`, `verify`, `review`, `revise`,
  `report`, `queue`, `select`. `draft` is in the plan and in the
  retrospective: in both, the first version of the stage's document is
  written.
- There is no status `landed`. A pull request that is merged while its
  work item is not yet `merged` is read from GitHub and from the unit's
  events.
- **The codebase analysis is ported** (owner, 2026-12-15). It is the
  skill `katai-codebase-analysis`, which runs when the owner types it or
  asks for it, also outside a stage, with its steps as
  `katai step codebase-analysis <step>` and its subagent
  `katai-explorer`. It stands outside the katai workflow: it runs without
  a unit, writes no event, not even the root log's event
  of a session that the program sees for the first time, and keeps no
  state (owner, 2026-12-20). The program answers each of its step calls
  from the step's definition alone, with no check against a run, and
  prints its frame with the step that its definition lists first (owner,
  2026-12-20). Its texts lie in
  `stages/codebase-analysis/`, a folder of its own beside those of the
  six stages.
- **The stages share the code that reads.** One module reads the checkout
  through git, one reads GitHub, one reads a plan's header, and one decides
  where a work item stands and whether its pull request may merge. Each
  stage's module holds what is the stage's own: its definition and its
  conditions.
- **A stage hands its unit to the next stage by the one shared step
  `handover`.** The step has the session write a handover note for the
  next session, with what it learned that no file of the unit holds. It
  then starts the next stage with
  `katai step <next stage> start --unit <unit>`, in a fresh session where
  the session has the handover and else in the same one. The unit
  comes along with the handover, which is a clear, and a session that the
  owner started by hand takes it with its `start`
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- **The other scripts of the first katai become commands of the program**
  when their stage is built: the writers of a reader's task, the linter,
  which is `katai lint`, the list of a change's parts, the watches of
  checks and reviews, and the command that records the model of a
  subagent's role, which is `katai models set` and writes a key of the
  settings file
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)).
  The command that prepares a check also saves the exact text that the
  check reads, beside the check's task, because a session can change a plan
  between two checks of one step (owner, 2026-12-22). The work item that
  builds the command names it.
- **The rule files of the standards stay files that a session opens.** The
  installer writes them into each agent as a skill, as before, and a step
  names the rule files it reads by their paths.
- **A stage is built for parity first**
  ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)). Until the
  stages ask on the web, a step says "ask the owner" and "show this for
  review", and the session takes the transition that fits the owner's
  answer. On the web, the program also checks that the latest message of
  the review holds the owner's approval before it writes `approved` or
  `reviewed`.

The table says what a text of this branch holds, with the record that
decides each row. The first, the third and the fifth row hold once the
stages ask on the web. Until then a text says "ask the owner" and "show
this for review", as the bullet on parity says.

| Text                                  | What it says                                                                                     | Record                                                                             |
| ------------------------------------- | ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| A question and a review               | Each is a message, posted by `katai message post`                                                | [0008](0008-a-document-is-markdown-with-marked-parts.md)                           |
| A status                              | The program writes the state when the step is called, and no text tells the session to write one | [0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md) |
| Which reply approves                  | The decision of the owner's reply says it                                                        | [0008](0008-a-document-is-markdown-with-marked-parts.md)                           |
| Each command under "Next"             | `katai step <stage> <step>`                                                                      | [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)                |
| A review that waits                   | The program reads the message's state and prints the step that fits                              | [0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md) |
| The names of the skills and subagents | `katai-<name>`                                                                                   | [0014](0014-the-new-katai-is-built-beside-the-old-one.md)                          |

## Rejected alternatives

- The texts as strings in Rust. Rejected in the first katai for its
  script, and here by the session that wrote this record for the same
  reason: a formatter, the prose rules and a reviewer
  read a Markdown file as they read every other text.
- The texts in a folder beside the binary, read at each call. Rejected by
  the session that wrote this record: a
  binary and a folder of texts of two versions could meet, and a missing
  template would show at a user's call again.
- Conditions inside the texts, with one file per step that holds every
  case. Rejected by the owner: it mixes logic with templates. The first
  katai chose a template per case for the same reason, and this branch
  keeps one file per case.
- No template engine, and a function of katai's own that fills `{{name}}`.
  Rejected by the owner, who asked for the engine of the web. What it would
  have kept: a text that can be tried without a build.
- One list of values per step, from which a macro of katai's own makes the
  types of all its texts. Rejected by the owner (owner, 2026-12-22), who
  picked a type per text: the compiler's warning about a value that no text
  uses would have to be switched off.
- A test of katai's own that a missing file or a missing value stops the
  build. Rejected by the owner (owner, 2026-12-22): it would test the
  template engine and the compiler, and katai itself does not compile with
  such a mistake.
- The calls that the run offers as a loop inside the text of a refusal.
  Rejected by the owner (owner, 2026-12-22): one function prints the
  commands below a step and below a refusal.
- Every common rule in the shared part of the frame, which this record held
  (owner, 2026-12-18). Rejected by the owner (owner, 2026-12-23): a session
  reads the frame long before it needs the rule.
- The shared rules as a skill. Rejected by the owner (owner, 2026-12-23): a
  session can skip a skill, and the installed copy can be older than the
  program.
- A command that prints the shared rules. Rejected by the owner (owner,
  2026-12-23): a session can leave the command out.
- A normal answer, which moves the run, for a call that leads to a step that
  is not built. Rejected by the owner (owner, 2026-12-23): the log would then
  say that a session did a step that does not exist.
- An error of a call without the commands of the run. Rejected by the owner
  (owner, 2026-12-23): a session that lost track would get no command to
  copy.
- A stage's definition as data, such as a TOML file per stage. Rejected by
  the session that wrote this record: the templates of a step are chosen by conditions, which are code, and the
  types of the run state and of the repository state would be lost.
- A value per work item that is generic over its key. Rejected by the
  session that moved the type into the step engine: a run is for one unit,
  also in the merge (owner, 2026-12-20), so two work items of one run never
  share a slug, and no requirement asks for another key.
- The texts of the first katai, moved, with the changes that this branch
  asks for and no other, which this record held. Rejected by the owner
  (owner, 2026-12-18): the design renames, merges and drops steps, so a
  text is written for a step of the design.
- Stages that share nothing, as the first katai had it. Rejected for the
  code: one program has one reader of git and of a plan. Rejected for the
  texts by the owner (owner, 2026-12-18), after this record had kept it
  for them: the sentences that every frame repeated are written once.
- A step of its own in each stage that hands the unit on. Rejected with
  the design (owner, 2026-12-18): one step of the pipeline does it, and
  what only one boundary needs is done in the last step of the stage
  before it.
- The five `stop` steps of the first katai. Rejected with the design
  (owner, 2026-12-18): a refusal gives the owner the text that a `stop`
  step gave, and a refusal is not a step.
- A refusal as one line that the code writes. Rejected by the owner
  (owner, 2026-12-21): every text that a stage gives a session goes
  through a template.
- The rule that every text is a template for every text that a session
  reads, the errors of the client included. Rejected by the owner (owner,
  2026-12-21): the errors of a command that finds no server stay one line
  `katai: <reason>` that the code writes, and no work item plans to change
  them.
- A template for each defect of a stage's definition. Rejected by the
  owner (owner, 2026-12-21): only a katai developer reads that text, so it
  stays a sentence that the code writes.
- A flag of a step for whether a call may name it. Rejected with the
  design (owner, 2026-12-18): the program refuses a call of a step that is
  neither the run's current step nor one that a transition of it leads
  to, so no step needs a flag
  of its own.
- A step that is reached only through a skipped guard, and a template that
  is printed only above the first step of a run. Rejected with the design
  (owner, 2026-12-18): the merge's `after` was the only such step, and
  `complete` is also reached by a transition. Such a template belongs in
  the frame.
- A block of steps that runs once per work item. Tried in the design and
  failed: a revise goes back to CI, a restack sends the work items above
  back to CI, and the merge lands what is ready in
  another order than the planned one.
- A text per agent, or an agent named in a text. Rejected by the owner's
  requirement 30 ([requirements.md](../requirements.md)), which the first
  katai held too: no stage text names a coding agent, and no text exists
  per agent.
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
- The words that the first katai's step scripts carried: "fact" for a value
  of the run state and for what a stage read, "outcome" for a transition,
  "pick" for a transition's values, "applies" for a guard and "part" for a
  template. Rejected by the owner on 2026-12-17, who decided the names of
  this record and wrote of the old ones: "These old names, copied from the
  wording of the work, are still in use elsewhere and need the same
  treatment". In a review of the same day he asked of one of them: "Why is
  a "fact" called a fact? Is that the answer to a question? Or what is
  it?"
- "The table of steps" for what a stage declares and for the code that
  reads it, and "state machine" alone or "transition table" in its place.
  Rejected by the owner on 2026-12-17, who picked "Stage definition and step
  engine". The phrase had named both things.
- "Snapshot" for what a stage reads from git, GitHub and katai's folders.
  Rejected by the owner on 2026-12-17, who picked "Repository state
  everywhere".
- "Situation" for what a test prints a step in. Rejected by the session
  that wrote this record, with no decision of the owner on the word:
  `Context` names the repository state, the run state and the capabilities
  that a step is printed for, and the code and the record share one word.
- A run that has no unit writes the events of its steps into the root
  log, for `setup` typed alone and for a seed that has no work yet, which
  the owner decided in the morning of 2026-12-20. Rejected by the owner
  the same day, who gave every run a unit from its `start` instead. With
  it went three points that such a run left open: how its step calls name
  it, at which step a seed makes its unit, and how it asks the owner on
  the web.
- A codebase analysis whose skill carries its steps as its own text and
  calls no katai command. Rejected by the owner (owner, 2026-12-20), who
  kept the port with its steps as `katai step codebase-analysis <step>`.
- The names of the first katai. Rejected by the owner with the design
  (owner, 2026-12-18): a name is the field's term for its thing, or it
  says what the step does. The three tables give each name of the first
  katai, the name here and the reason.

The stages and the commands:

| The first katai                              | Here                                         | Reason                                                                                                                                                                                        |
| -------------------------------------------- | -------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the project seed (the seed's step `project`) | the stage `setup`, `katai-setup`             | The field's word for configuring something once. It is a stage of its own in the map of the stages document.                                                                                  |
| `start` beside "the seed"                    | the stage `seed` and the skill `katai-start` | The owner's choice. The stage is named for what it does. The skill is what he types to start work.                                                                                            |
| `kt-start-next`                              | `katai-start-next`                           | The owner's choice. Its own skill, because what follows `katai-start` is read as a description of work.                                                                                       |
| `postmortem`, `kt-postmortem`                | `retrospective`, `katai-retrospective`       | The owner's choice. The field's word for the look back at finished work. A postmortem follows a failure.                                                                                      |
| `kt-plan`, `kt-build`, `kt-merge`            | `katai-plan`, `katai-build`, `katai-merge`   | The stages keep their names. The prefix is that of this branch.                                                                                                                               |
| `open`                                       | `start`                                      | The owner's choice. The word an engineer expects for the first call of a run. It means one act with the skill `katai-start`: to start. He starts work, and a session starts a run of a stage. |
| `handover` (a step in four stages)           | `handover` (one step of the pipeline)        | The word stays for what it is: the session is handed over.                                                                                                                                    |

The steps:

| The first katai                                                                                                          | Stage            | Here                | Reason                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------------------------------------ | ---------------- | ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `stop`                                                                                                                   | all              | none                | A refusal with its reason is not a step.                                                                                                                                 |
| `models`                                                                                                                 | seed             | none                | A setting of the user.                                                                                                                                                   |
| `project`                                                                                                                | seed             | `detect`, `confirm` | What the two steps of `setup` do: read what the repository says, then have the owner confirm and fill the rest.                                                          |
| `argument`                                                                                                               | seed             | `intake`            | The field's word for taking in a request and deciding what it is.                                                                                                        |
| `resume`                                                                                                                 | seed             | none                | It resumed nothing. `intake` reports the work in flight.                                                                                                                 |
| `candidates`                                                                                                             | seed             | `backlog`           | The field's word for work that is not started.                                                                                                                           |
| `triage`                                                                                                                 | seed             | `triage`            | The field's word. It stays.                                                                                                                                              |
| `ask`                                                                                                                    | seed             | `select`            | The owner selects the work.                                                                                                                                              |
| `context`, `scouts`                                                                                                      | seed             | `research`          | The field's word for reading before a plan. `Context` is a type of the engine.                                                                                           |
| `shape`                                                                                                                  | seed             | `breakdown`         | The field's word for cutting work into pieces. "Shape" meant three things.                                                                                               |
| `challenge` (seed), `questions` (plan)                                                                                   | seed, plan       | `clarify`           | One name for one act in two stages: the field says clarification of requirements.                                                                                        |
| `report`                                                                                                                 | seed             | `brief`             | It writes the brief.                                                                                                                                                     |
| `unit`                                                                                                                   | plan, postmortem | none                | The session names the unit with `--unit`, and `start` lists no unit (owner, 2026-12-22).                                                                                 |
| `write`                                                                                                                  | plan             | `draft`             | It writes plans whose status is `draft`.                                                                                                                                 |
| `answers`                                                                                                                | plan             | none                | The program keeps a setting when it is answered. A change to the repository's own documents that the brief asks for is a commit of the first plan, which `draft` writes. |
| `check` (plan), `checks` (build)                                                                                         | plan, build      | `verify`            | One name in both. "Checks" is also GitHub's word for the results of CI.                                                                                                  |
| `answer` (plan), `how-it-works-answer`, `answer` (build)                                                                 | plan, build      | none                | `review` takes the reply, and the transition says how it ended.                                                                                                          |
| `redirect`                                                                                                               | plan, build      | `revise`            | It applies the changes that a review asked for.                                                                                                                          |
| `approve`                                                                                                                | plan             | none                | The program writes the status. The message is `report`.                                                                                                                  |
| `work-items`                                                                                                             | build            | `queue`             | It lists the items of the run in landing order with where each stands, as the merge's `queue` does.                                                                      |
| `merge-style`                                                                                                            | build, merge     | none                | A setting of the repository.                                                                                                                                             |
| `branch`, `commits`                                                                                                      | build            | `implement`         | It writes the code of the plan.                                                                                                                                          |
| `push`                                                                                                                   | build            | `open-pr`           | It opens the pull request.                                                                                                                                               |
| `how-it-works`, `review`                                                                                                 | build            | `review`            | One review per pull request. Its first part keeps the title "How it works".                                                                                              |
| `message` (build), `closing` (merge), `after` (postmortem), the "plan-stage message", the "closing lines"                | four stages      | `report`            | The stage reports to the owner. `summary` is taken on this branch by a unit's summary.                                                                                   |
| `candidates`                                                                                                             | postmortem       | `collect`           | The reader collects candidate lessons.                                                                                                                                   |
| `pick`                                                                                                                   | postmortem       | `select`            | The owner selects the lessons, as he selects the work in the seed.                                                                                                       |
| `pulls`                                                                                                                  | merge            | `queue`             | The field says merge queue.                                                                                                                                              |
| `outside`                                                                                                                | merge            | none                | `land` finds the pull request merged and goes on.                                                                                                                        |
| `release-lines`                                                                                                          | merge            | `backport`          | The field's word for bringing a merge to a release branch.                                                                                                               |
| `builds`                                                                                                                 | merge            | `trigger-ci`        | It makes sure the builds are started and watches nothing, so it is not the build's `ci`.                                                                                 |
| `ticket`                                                                                                                 | merge            | `close-ticket`      | It closes the ticket. The plan's `tickets` creates them.                                                                                                                 |
| `milestone`                                                                                                              | merge            | `close-milestone`   | It closes the milestone.                                                                                                                                                 |
| `cleanup`                                                                                                                | merge            | `complete`          | It completes the work item: the status `merged`. It deleted nothing.                                                                                                     |
| `after`                                                                                                                  | merge            | none                | It only routed. `complete` routes on from a step that has work.                                                                                                          |
| `worktree`                                                                                                               | merge            | `remove-worktree`   | It removes the worktree.                                                                                                                                                 |
| `unit-completed`                                                                                                         | merge            | none                | An event of the program.                                                                                                                                                 |
| `tickets`, `rules`, `review` (plan); `ci`, `rule-change` (build); `draft`, `record` (postmortem); `land`, `wait` (merge) | their stages     | unchanged           | Each says what its step does. `record` is the verb. The noun "record", which meant two things, is gone.                                                                  |

The templates, the files and the statuses:

| The first katai                                                                                    | Here                                          | Reason                                                                                                                                         |
| -------------------------------------------------------------------------------------------------- | --------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| the template `handing`                                                                             | `delegate`                                    | The field's word for giving work to another. It no longer sits beside a step `handover` per stage.                                             |
| `plan-shape.md`                                                                                    | `plan-format.md`                              | The form that a plan has. "Template" is the engine's word for a step's text.                                                                   |
| `facts.md`, `asked-once.md`, "value asked once", "workflow fact"                                   | the template `setting` and the word "setting" | One word, the one that this branch uses for what a user sets. A setting has a scope.                                                           |
| the seed report, `seed.md`                                                                         | the brief, `brief.md`                         | The field's word for what tells the next person what to do and why.                                                                            |
| `<work-item>-how-it-works.md`                                                                      | `<work-item>-review.md`                       | The review of a pull request is one document.                                                                                                  |
| `candidates.md`                                                                                    | `lesson-candidates.md`                        | "Candidates" also meant candidate work in the seed.                                                                                            |
| `postmortem.md`, "the unit's record"                                                               | `lessons.md`, "the lessons"                   | It holds lessons. "Record" also meant a decision record.                                                                                       |
| `checks/postmortem-draft.md`                                                                       | `checks/lessons-draft.md`                     | It follows the file that it drafts.                                                                                                            |
| `asked.md`                                                                                         | `rule-changes.md`                             | It lists the rule changes that a unit asked for.                                                                                               |
| `<work-item>-audit.md`                                                                             | `<work-item>-reconcile.md`                    | What stays of that audit is the reconcile.                                                                                                     |
| "the step check", `check_steps.py`                                                                 | the linter, `katai lint`                      | It is a linter.                                                                                                                                |
| "the entry check" of a pull request                                                                | the readiness of a pull request               | It says whether the pull request is ready to land.                                                                                             |
| `--reviewed`, `--kept`, `--kept-worktree`                                                          | none                                          | The transition says it, and the program writes the status.                                                                                     |
| the statuses `seeded`, `planned`, `draft`, `approved`, `reviewed`, `merged`, `waiting`, `recorded` | unchanged                                     | They are the states that an event records on this branch ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)). |

## Consequences

- The unit is no option of a stage, and no stage declares an option named
  `unit`. The command layer resolves `--unit` to its run before the step
  engine answers, and each printed command carries `--unit` from the print
  of a step on. A stage's option of that name would clash with it.
- A change to a text needs a build to be seen, also while katai itself is
  worked on, because the template engine reads a text when the program is
  compiled.
- A type per template costs about five lines of Rust for each text.
- The template engine itself allows a condition in a template. Only the
  test above keeps one out of a step text. It looks only at the word that
  opens a block, so a filter, a call, or a condition in the tag of a loop is
  left to the review of a change. A check that finds those too has to parse
  the template, and would need tests of its own.
- No test sees three mistakes in the few lines of a template's type, and
  they are left to the review of a change: a stage that builds a text in
  the code or writes it into the type in place of a file, two types that
  each name the other's file, and a loop over a value that may be missing.
  Such a loop prints its line only where the value is there, so it is a
  condition.
- The run's state, a call's options and a transition's values have one
  type, so a function that takes two of them, such as the one that returns
  the run state that a call sees, tells them apart only by the names of its
  parameters.
- A transition has no guard of its own, so a reader who knows a step's
  guard finds the condition of a transition only in what its `values`
  returns.
- A stage is a definition written in Rust and texts written from its
  table in the stages document. No print of the first katai is compared
  with the new one. The table of what is kept and the review of each stage
  are then the only check that what the owner sees or answers stays.
- The first katai's record that says that no stage shares anything with
  another does not hold on this branch, for the code or for the texts.
- The code differs from this record until the work items that keep a run
  between its calls and pick an unfinished run up land. Until then a
  `start` always begins a new run, and no command refuses a call of a step
  that the run's step does not offer, although the step engine has the rule.
- A run whose steps ask several times prints the rules for asking each time.
- A session outside a stage gets the shared rules only once the skill on
  posting a message holds them.
- A session that has another way to go on after the refusal of a step that
  is not built finds it only in the step that it already read.
- No test finds a step that asks and does not list both sets of rules. The
  review of each stage compares its definitions with the table of the stages
  document.
- A value in a printed command is not quoted for PowerShell or cmd, so a
  session whose shell is one of them reads some values wrong.
- The text of the refusal at `start` has no values until the pipeline
  lands, so until then it cannot name the stage that the unit waits for.
- A step, a refusal and an error of a call show nothing to a session until
  the command `katai step` lands.
- A session reads two forms of error text: the template of a stage, and
  the line of a command that failed.
- The value per work item is keyed by the slug of a work item. A stage that
  needs another key for such values changes the type.
- The program still trusts the session on how a step ended.
- The compiler does not prove that a value of the run state is present at
  a step, so each read of a value handles the case of a missing one. Where a
  step requires a value and its text names it, the program panics when the
  value is missing (owner, 2026-12-22). A checked call of the step always
  has the value, so only a fault of katai's code gets there. An example is
  code that asks for the text of the step that a run is at, and passes the
  run state of a new call of `start`. That state holds the options of
  `start` and what the stage derives from them, and it can lack the work
  item that the run kept.
- A `start` that picks an unfinished run up drops the recorded run state.
  The seed keeps its candidates and the owner's answers in the run state
  until it writes the brief, so a seed that is picked up after a cleared
  session begins again, as in the first katai (owner, 2026-12-20).
  Answers that the owner gave on the web stay as replies of the unit,
  and the `start` that picks the seed up prints those that wait
  ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).
- A call of the codebase analysis that names a wrong step is not refused,
  because no run says which step is current.
- The keys of one stage must have different names, because the run keeps
  each value under its key's name. The step engine checks the names when
  it reads a recorded run state back for a stage, and panics with the
  defect where two keys share one. A stage whose recorded values are never
  read back is not checked, and a key that a stage leaves out of its list
  is found only when its value is read back.
- A capability that the table of an agent's adapter
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)) gets wrong
  prints a template
  to a session that cannot follow it. The template on the handover still
  tells the session to go on in the same session where it finds no such
  tool.
- The worktree of a unit is named by the number of the unit, as
  `unit-0041`, so two units never share a worktree, whatever they are
  called.
- Four things happened in units of the first katai and belong to no
  stage: a ticket of katai opened in the middle of a unit, an approval for
  a whole session, a design deck inside a plan review, and a standing
  preference that reached neither the local note nor a rule.
- The checks of the design's documents found sixteen cases that the
  design of the stages left open. The owner asked that each be decided
  where it can be (owner, 2026-12-20). The session decided eleven of them
  in the stages document ([stages.md](../stages.md)), and the owner five
  (owner, 2026-12-20): a `start` for a unit that waits for another stage
  is refused, also the retrospective's, a restack takes no approval back
  ([0020](0020-a-pull-request-gets-one-review.md)), a pull request that
  was merged outside the stages is still backported, every run has a
  unit from its `start`
  ([0005](0005-the-state-is-one-event-log-per-thread-and-the-units-markdown-files.md)),
  and the skill `katai-setup` stays.
- These names concern the stages and are not settled:
  - "the frame"
  - "the guide" for two things
  - the plan sections "Knowledge" and "Where"
  - "mark" beside "remark"
  - "finding", "row" and "stop" for one thing
  - "reader" for a subagent and for a script
  - `Invoked:`
  - "owner", "user" and "person" for one human
- "Scope" names two things until the step engine's enum of that name is
  renamed: the level at which a setting holds
  ([0019](0019-a-setting-has-a-scope.md)), and how long a value of the run
  state holds.
