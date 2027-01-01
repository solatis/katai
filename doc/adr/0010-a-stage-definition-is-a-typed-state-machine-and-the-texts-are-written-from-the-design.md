# 0010. A stage's definition is a typed state machine in the program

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
failed a test and no owner's call.

On how a defect of katai's own code ends, the owner asked: "Please capture
more clearly in project docs / ADRs / agents.md that panic is the way to go
for code defects" (owner, 2026-12-26).

## Decision

What a stage's texts are stands in record
[0027](0027-a-stage-text-is-a-template-without-conditions.md), and the
names in record
[0028](0028-the-names-of-the-first-katai-and-what-replaced-them.md).

- **A text that a call of a stage can end with is a template, with two
  exceptions.** The code writes the sentence of a defect, and the one line of
  a failure from outside, such as an artifact that cannot be read or a write
  that fails
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  A defect is a fault of katai's own code that no session can
  mend, such as a stage's definition that breaks a rule of the step engine.
  The step engine panics with the
  sentence of a defect (owner, 2026-12-21). The call then ends as a crash
  of katai: the session reads the sentence on standard error, and the exit
  code is 101 and not the 2 of a refused call
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)). A
  defect is a bug of katai, so a crash is the right end, and no session tries
  to recover from it (owner, 2026-12-22).
- **A defect ends in a panic in all of katai's code, and not in the step
  engine alone** (owner, 2026-12-26: "panic is the way to go for code
  defects"). A defect is a state that only a mistake in katai's own code
  can bring about, such as a stage's definition that breaks a rule of the
  step engine, or a missing value that the code itself should have set. The
  message of the panic is one sentence. It names the defect, or, where it
  is the message of an `expect` or an `unreachable!`, it says what the code
  relies on. A defect has no error type, no case of an error enum and no
  line for the owner, because no caller can do anything about it, and such a
  type is code and tests that only a defect reaches. What an owner, a file,
  the network, the system or another program can bring about is no defect.
  It is an error value, and a command that it ends prints it as its reason
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  The server and the session are two processes, so a panic in the server does
  not reach the session by itself. The route of the step therefore catches the
  panic of a call, and its sentence is a value of the error answer,
  `ErrorResponse`.
  The root `AGENTS.md` holds the instruction for a change of katai, with an
  example of each kind. It also lists the places where the code departs
  from the rule: a state from outside that ends in a panic all the same,
  such as a write to standard output that fails, and a defect that is a
  value all the same, such as the one in `ErrorResponse`.
- A stage's own refusal says that the stage cannot run for the unit. Below
  it, the program names the stage that the unit waits for, if there is one, and
  tells the session to tell the owner and not to start that stage itself. The
  introduction to a run forbids that too, but a refused `start` prints no
  introduction. The refusals of a finished unit, of the unit of `setup` typed alone and of a
  `handover` without a next stage end with "Tell the owner" too. Without such a
  sentence the session knows why the call failed and not what to do next. A
  wrong call gets one of two kinds of text from `stages/shared/errors/`. A
  call that the run does not offer gets a refusal, whose template lies
  there. A call whose step or options do not parse gets an error of the
  call before any stage answers it. So does a call that lacks an option
  that it requires, such as a later stage's `start` without `--work-unit`,
  whose error tells the session to pass the number that it was given (owner,
  2026-12-22). Each of them tells the session how to recover (owner,
  2026-12-21). A refusal carries its finished text and, where the session
  can go on by a call of the run, those calls. The text for a call that the
  run does not offer names the step that the run is at, and its calls are
  those that the run offers. The calls stand below the text and are printed
  as the commands of a step are (owner, 2026-12-22). They stand below an
  error of the call too, where a run exists (owner, 2026-12-23). One
  function writes this list below a step, a refusal and an error of a call
  (owner, 2026-12-23). A stage's own refusal at `start` has no such calls
  where nothing in the stage can go on. The option
  `--pull-request`, by which a session hands in the state of a pull request, is
  an exception
  ([0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
  An error of this option shows the call that the session made, with a place for
  the refused answer, and not the calls of the run. The command prints the error
  before it asks the server, so it does not know the calls of the run. They would
  also lack the answers that were right.
- **A call that leads to a step that is not built is refused**, and nothing
  is recorded, so the log never says that a session did a step that does not
  exist (owner, 2026-12-23). A stage can name such a step before its texts
  are written, so that a transition can lead to it. The refusal is one line.
  It has no calls below it where the run is at another step, because a run
  that offered the refused call would send the session to the same step again.
- **A run that is at a step that is not built accepts the commands of that
  step's transitions** (owner, 2026-12-27). Only a log that was prepared by
  hand puts a run there, so that a step that is built can be tried before the
  steps that lead to it are. The step still has no text. A call that names the
  step again is refused with the same line, and the commands stand below it.
- **A stage's definition is a state machine, written in Rust**, one module
  per stage, in which a run moves from step to step by the transitions that
  each step offers (owner, 2026-12-17). The step engine is the code that
  reads a definition and answers a call of a step from it (owner,
  2026-12-17).
- A stage's definition uses the words of a state machine (owner,
  2026-12-17). A run has a run state. A step has texts, transitions and a
  guard. What a stage read from the repository, with what the session handed in
  about its pull requests, is its repository state.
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
  Where two transitions of a step lead to one target, a step or `start`, the
  program tells a call of them apart by the values that each command shows,
  and answers which transition the call took. Two such transitions that one
  call can match are a defect of the stage's definition (owner,
  2026-12-21). Any other call is answered with a refusal, whose text names
  the step that the run is at, and with each call that the run offers
  (owner, 2026-12-21). A call of the codebase analysis is answered from its
  step's definition alone, because the analysis keeps no run (owner,
  2026-12-20).
- **A call of the step that the run is at is answered by the first of these
  cases that fits.** A repeat prints the step again and writes no event
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)),
  so a command whose answer was lost can be run again. The owner kept that
  call, because the stages are to stay somewhat dynamic (owner,
  2026-12-20).
  1. The call is a command that the step printed to lead back to itself, and the
     run no longer offers that command. A step that asks for a missing setting
     prints one, and the run no longer offers it once the setting is recorded.
     The call prints the step's own text and writes the event of the step,
     because that text was never printed before. The text comes from what this
     call read of the repository or, where it read nothing, from the latest
     state that the run recorded. This case comes before the next one, because
     a session can run the command before the setting is recorded. The step then
     asks for the setting again, and the command is now also the call that led
     to the step. Run once more after the setting is recorded, it still has to
     get the step's own text.
  2. The call equals the last one, which led to the step. It is a repeat. This
     case comes before the commands, because a step can have a transition to
     itself. The stage `seed` has one at `backlog`, the step that looks for work
     in the lowest open milestone. After it closed a milestone, `backlog` leads
     to itself, to look in the next one. With the commands first, a call whose
     answer was lost would count as a second pass. A real second pass with
     exactly the options of the first counts as a repeat too. So the command of
     such a transition carries an option whose value differs on each pass,
     which at `backlog` is the milestone that was closed.
  3. The call matches a command that the run offers. It takes that transition
     and writes an event.
  4. The last call was a `start`, and the call names the step with the options
     of that `start`. Nothing in such a call disagrees with the run, so it is a
     repeat.
  5. Any other call is refused, with the refusal of a call that the run does
     not offer (owner, 2026-12-26: "Refuse the call"). This holds also for a
     call that leaves out an option of the last call (owner, 2026-12-26).

  The event of a step keeps the call that led to it and the commands to itself
  that the step printed, because the recorded values do not show either
  ([0005](0005-the-state-is-one-event-log-per-unit.md)). A command to itself
  that leaves an option to the agent is not kept, so it is refused once the run
  stops offering it. No stage has one.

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
  transition. Where the call changed a state of a unit, the list of these changes
  stands above all of it
  ([0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)).
  A `start` that picks a run up prints the frame too, where the program
  cannot tell that the session still holds it
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
  Each value that the program fills in a command is quoted for a POSIX
  shell, so that a session can copy the command as it stands.
- **`start` is the command word that starts a run of a stage or picks it
  up** (owner, 2026-12-18). It computes the first step from the status of
  the unit, its files, its events and a review that waits.
- **Every call whose step and options parse, and that has each option it
  requires, answers with a step or a refusal** (owner, 2026-12-21), or with a
  request to the session where the command lacks the state of a pull request. A
  refusal tells the session why the call gets no step. The command prints the
  request before it sends the call, so the server never sees that call. The
  session's next call has an option with the state, which the command removes
  before it sends the call. The rules here on the options of a call therefore do
  not concern that option
  ([0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
  Any other call gets an error of the call, as the bullet on the texts of a
  wrong call says.
  Where the stage cannot run for the unit, `start` answers with a refusal of
  the stage, whose text gives the reason. A `start` for a unit that waits for
  another stage is refused. The `start` of the retrospective is no exception
  (owner, 2026-12-20). A refusal is no step.
- **A `start` for a unit whose run of the stage is not finished picks that
  run up and starts no new one.** It writes no event that starts a run, so
  the run keeps its id and its events. It drops only the recorded run
  state, which is the values that the run kept between its calls. So the
  step that the run picks up at is computed from the unit's events and
  files, and the values per work item are derived again.
- **The program holds the workflow once**: one table of the stages in
  order, with the status of a unit that each waits for
  ([stages.md](../stages.md), "The map").
- **The stage that a unit waits for is read from the unit's statuses and
  from which of its pull requests have a green head**. The head is the last
  commit, and record
  [0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)
  says which heads count as green. The first stage whose condition holds
  wins. The stage that follows a stage is read in the same way when that
  stage ends, so no stage has a fixed next one (owner, 2026-12-25: "Yes,
  this is the flow").
- **Once the lessons are recorded, a unit waits for the merge whatever its
  checks say** (owner, 2026-12-25: "Always the merge"). Only a withdrawn
  approval sends the unit to the build again, or keeps it there where the build
  itself withdrew it. The owner takes
  the merge as "one atomic unit, ie all PRs merged are considered, not each
  individually". That is about which stage the unit waits for, and not about
  what is merged together.
- **The merge stage merges each pull request that is ready**, also while another one
  of the unit is repaired or waits (owner, 2026-12-27: "Land what is ready").
- **The merge makes a small repair of a failed check itself, and for a
  complicated one it withdraws the owner's approval of that pull request**
  (owner, 2026-12-25). A small repair keeps the design of the plan. After a
  withdrawal the work item is `approved` again, and the unit waits for the
  build.
- **The build finds the repair in the events of the unit**, so a new session
  after a crash finds it too, and the handover note adds what failed and why
  (owner, 2026-12-25). A complicated repair departs from the plan, so the
  build asks the owner about it, also where it is confident of the answer
  ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)).
  It writes the answer into the plan and then changes the code.
  The amended plan gets no review of its own (owner, 2026-12-25). The
  lessons stay as they are recorded.
- **One step of the build, `implement`, holds all work items of the unit.** The run
  has one position, and several work items are in progress at once
  ([0041](0041-each-work-item-has-a-worktree-of-its-own.md)), so no step that
  covers only a part of the work would be true for all of them. The program derives
  where each work item stands.
- **The build goes on to the review only once the checks passed**, wherever
  they run.
- **The owner's word wins over what a stage does by default**, for the work
  that it names: "I can waive what I want, the workflow should not be too
  strict and follow a user's instructions on these kind of things. It's a case
  by case basis" (owner, 2026-12-27). The introduction to a run says so once
  for every step. The session leaves the thing out, takes the transition that
  fits as if it had been done, and tells the owner what was left out. The
  program refuses none of it. It offers no option for it, with one exception:
  once the stages ask on the web, the command after a review can report that the
  owner left the review out. An instruction that concerns a later step or stage
  goes into `brief.md`, where a cleared session finds it.
- "Next stage" is a destination of a transition. It leads to the step
  `handover` of the workflow, and no stage text names another stage. Each
  stage that hands its unit over lists `handover` among its steps, with the
  definition that all of them share, and names it to the step engine.
  `setup` hands its unit to no stage and names none.
- "The stage that was started" is the destination of the last step of
  `setup`. It leads back to the `start` that led to `setup`. The event that
  starts the run of `setup` names the stage and the options of that `start`,
  and the last step of `setup` prints the `start` again from this event. A
  `setup` typed alone prints no such command.
- A stage declares the typed settings that it reads, and `start` runs
  `setup` first where one that is settled at `setup` is missing
  ([0019](0019-a-setting-has-a-scope.md)). The stage is asked first whether
  it can run, so a `start` that the stage refuses is refused also where a
  setting is missing. The definition of a stage says which stage settles the
  missing settings, by a value that it finds or by a question to the owner. This
  is always `setup`, but a test stage can name a stage of the tests in its place.
- The step engine holds the type of a value of the run state that keeps
  one value per work item, and no stage defines that type for itself,
  because the build and the merge both keep such values.
- **The repository state and the run state are typed.** The repository
  state of a call is a value of one Rust type that all stages share (owner,
  2026-12-28). It holds what the command read from the repository and what the
  session handed in about a pull request
  ([0024](0024-a-units-folder-holds-its-artifacts-and-every-version-of-them.md)).
  A stage names the properties of the repository that it needs and the steps at
  which they are read again. A `start` always reads them. A step without a read
  of its own sees the latest state that the run recorded, because its text and
  its transitions can depend on a pull request that an earlier step read. A
  repeat prints the step from the state that it was printed from, also where the
  call brings a newer one.
  What a session reports with an option of a command is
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
- **A value of the run state and a setting have one kind of typed key.** The
  key holds the name, the type of the value, and what its use adds: the
  scope of a value of the run state, or the definition of a setting
  ([0019](0019-a-setting-has-a-scope.md)).
- For a time a pull request is merged and its work item does not have the status
  `merged` yet. No status tells this. It is known from the state of the pull
  request, as record
  [0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)
  says, and from the unit's events.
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
- **The stages share the code that reads.** One module reads the worktree
  through git, one reads a code host, one reads a plan's header, and one decides
  where a work item stands and what the state of its pull request allows.
  Whether a reviewer asked for a change is no part of that state. The agent
  reads it at the merge's `queue` and `merge-pull-request` and reports it. Each stage's
  module holds what is the stage's own: its definition and its conditions.
- **A stage hands its unit to the next stage by the one shared step
  `handover`.** Each fact that a later stage needs stands in the file of the
  unit where that stage reads it, so that the fact is there after a clear too,
  and where the agent has no handover. The step that learns the fact writes
  it, and `handover` has the session check that none is missing. The owner's
  answers in the seed's `clarify` are the one exception: the session keeps them
  in its context until `brief` writes them (owner, 2026-12-27), and with them the
  answers that it gave itself. The handover
  note for the next session points to these files. It repeats from them the
  owner's decisions on which the next stage builds and each view that turned
  out to be wrong, and it says where the talk with the owner stands. After a
  withdrawn approval it also says what failed and why, as above, which a
  session without the note finds out again by itself.
  The step then starts the next stage with
  `katai step <next stage> start --work-unit <work-unit>`, in a fresh session where
  the session has the handover and else in the same one. The unit
  comes along with the handover, which is a clear, and a session that the
  owner started by hand takes it with its `start`
  ([0022](0022-a-unit-is-held-by-one-session.md)).
- **The other scripts of the first katai become commands of the program**
  when their stage is built: the list of a change's parts, the watch of the
  checks, and the command that records the model of a subagent's role,
  which is `katai settings set`
  ([0019](0019-a-setting-has-a-scope.md)). The watch of the reviews becomes no
  command, because the agent reads the reviews
  ([0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md)).
  The linter is built, as `katai lint`.
  The writers of a reader's task are one command, `katai check prepare`, which
  is built. It also saves the exact text that the check reads, beside the check's task, because a session can
  change a plan between two checks of one step (owner, 2026-12-22). It is one of
  five commands on a work item that are no steps: `katai work-item list`,
  `katai work-item start`, `katai work-item push`, `katai check prepare` and
  `katai check submit-answer`
  ([0041](0041-each-work-item-has-a-worktree-of-its-own.md)).
- **A stage is built for parity first**
  ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)). Until the
  stages ask on the web, a step says "ask the owner" and "show this for
  review", and the session takes the transition that fits the owner's
  answer. On the web, the program also checks that the latest message of
  the review holds the owner's approval before it writes `approved` or
  `reviewed`. It does not check this where the session reports that the owner
  left the review out. Two kinds of step also write one of them without that
  check. `withdraw-approval`, of the merge and of the build, writes `approved`,
  because it takes an approval back and gives none. The build's `report` writes
  `reviewed` for a pull request that was merged outside the stages
  ([0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md)).

## Rejected alternatives

- After the lessons, the build for every unit with a head that is not green.
  Rejected by the owner (2026-12-25): a rebase during the merge runs the
  checks again, and the merge would be refused meanwhile.
- After the lessons, the build for a unit with a failed check, and the merge
  while the checks still run. Rejected by the owner (2026-12-25), who takes
  the merge as one unit.
- Nothing is merged until every pull request of the unit is ready. The base branch
  would never hold half a unit, and one failure would hold back finished work.
  Rejected by the owner (owner, 2026-12-27).
- A shorter route for a small change, which skips the plan review and runs
  fewer checks, proposed by the seed or asked for by the owner. Rejected by the
  owner (owner, 2026-12-27: "One route for everything"). The owner can still
  leave out a part of a unit case by case.
- Every repair in the merge. Rejected by the owner (2026-12-25): a
  complicated change would be merged without a review.
- Every repair in the build. Rejected by the owner (2026-12-25): the owner
  would review a small repair again.
- A fixed next stage for each stage. Rejected by the owner (2026-12-25):
  after a repair the build would lead to a retrospective that has nothing to
  do.
- The plan stage again for a repair that departs from the plan, with its
  checks and an approval. Rejected by the owner (2026-12-25): it is one more
  stage and one more review for each such repair.
- The handover note alone to tell the build of a repair. Rejected by the
  owner (2026-12-25): the note is lost with the session that got it.
- The lessons as `waiting` again after a repair. Rejected by the session
  that wrote the workflow: the unit would go through the retrospective a
  second time, and its record would be written over.
- A case for a head whose checks run, failed or could not be read, beside
  green. Rejected by the session that wrote the workflow: no condition of
  the table tells the three apart.
- A green head only where a check passed. Rejected by the session that
  wrote the workflow: a repository without any check would never leave the
  build.
- The calls that the run offers as a loop inside the text of a refusal.
  Rejected by the owner (owner, 2026-12-22): one function prints the
  commands below a step and below a refusal.
- The step again for each call of the step that the run is at, whatever its
  options. Rejected by the owner (2026-12-26): a session whose value katai
  dropped would believe that it counted.
- A repeat for every call whose options all agree with the last one, also where
  it leaves one out. Rejected by the owner (owner, 2026-12-26): a session that
  takes an approval back by leaving out `--approved` would read the step again
  and believe that the approval is gone, while the recorded one stands.
- The comparison of a call with the recorded values, and not with the last
  call. Rejected by the session that wrote the rule: the values also hold what
  earlier calls passed and what the stage derived, so a repeat would look like
  another call.
- A normal answer, which moves the run, for a call that leads to a step that
  is not built. Rejected by the owner (owner, 2026-12-23): the log would then
  say that a session did a step that does not exist.
- An error of a call without the commands of the run. Rejected by the owner
  (owner, 2026-12-23): a session that lost track would get no command to
  copy.
- A stage's own refusal that ends with the command to start the stage that the
  unit waits for, and not with "Tell the owner". Rejected by the session that
  planned "Tell the owner": with the command, a session could start a stage that
  the owner did not ask for.
- A stage's definition as data, such as a TOML file per stage. Rejected by
  the session that wrote this record: the templates of a step are chosen by
  conditions, which are code, and the types of the run state and of the
  repository state would be lost.
- A type of the repository state per stage, which this record held. Rejected by
  the owner (2026-12-28): the build and the merge read the same pull requests,
  and only the stage itself could read what the log holds. With one form, the
  log is checked as every other event is, and code that all stages share can
  read it, such as the code that finds the stage that a unit waits for.
- A repeat for the call back to a step that asked for a missing setting, once
  the setting is recorded, which this record held. Rejected by the session that
  planned the repository state: the text would come from an old read, or from a
  new one that no event holds.
- A repeat that prints from what the repeated call read. Rejected by the same
  session: the commands of the run could change under a session that only lost
  an answer.
- A value per work item that is generic over its key. Rejected by the
  session that moved the type into the step engine: a run is for one unit,
  also in the merge (owner, 2026-12-20), so two work items of one run never
  share a slug, and no requirement asks for another key.
- Stages that share no code, as the first katai had it. Rejected: one
  program has one reader of git and of a plan.
- A step of its own in each stage that hands the unit on. Rejected with
  the design (owner, 2026-12-18): one step of the workflow does it, and
  what only one boundary needs is done in the last step of the stage
  before it.
- The five `stop` steps of the first katai. Rejected with the design
  (owner, 2026-12-18): a refusal gives the owner the text that a `stop`
  step gave, and a refusal is not a step.
- A template for each defect of a stage's definition. Rejected by the
  owner (owner, 2026-12-21): only a katai developer reads that text, so it
  stays a sentence that the code writes.
- An error type for the defects, such as an enum with a case for each
  defect of a stage's definition and the sentence as the text of the case.
  Rejected by the owner: no caller can do anything about a defect, so the
  type is code and tests that only a defect reaches.
- A call target of its own for `handover`, beside `start` and the steps of
  a stage, which no stage would list. Rejected by the session that planned
  the step: every step that a transition leads to is a value of the stage's
  enum of steps, and a call of it is held against the run and recorded as
  that of every other step.
- The options of the `start` that led to `setup` in the event of each step of
  `setup`, or as a value of its run state. Rejected by the session that
  planned the way to `setup`: each step would copy them forward, and a session
  could pass such a value itself as an option of the `start` of `setup`.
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
  back to CI, and the merge stage merges what is ready in
  another order than the planned one.
- A position of the run per work item, so that each work item would have a current
  step of its own. Rejected by the session that wrote this entry, because a call is
  accepted only from the current step of the run.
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
- Each answer of the seed's `clarify` written into `brief.md` as it comes.
  Rejected by the owner (owner, 2026-12-27), who has the session keep the
  answers in its context, because `brief` follows in the same session and a
  seed whose session was cleared starts again anyway.

## Consequences

- The merge has to tell a small repair from a complicated one, and its
  session decides which one it is.
- The merge can meet a red base, an outage of CI or a conflict in a rebase. No log
  of a check says what to do then, such as which side of a conflict is right. The
  merge decides it where it is confident, and asks the owner otherwise. The
  same holds for another reviewer's request for changes, but only the owner refuses
  one ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)). The
  first katai's merge did not ask about a failed check
  ([0014](0014-the-new-katai-is-built-beside-the-old-one.md)).
- The owner sees a plan that a repair amended only through the question of
  the build and through the pull request.
- What a repair teaches is in no lesson, because the lessons are recorded
  before it.
- Where a command cannot read the checks, it asks the session for them, and the
  workflow does not guess a stage.
- A session that runs its last call again does not learn whether a pull request
  changed, because a repeat prints from the recorded state. A stage that waits
  for a check needs a command that differs from the last one, or it sends the
  session through `start`.
- A step that reads nothing can show a repository state that is hours old. A
  step that judges a pull request therefore has to be among the steps at which
  its stage reads again.
- A step that asked for a missing setting stands in the log twice, once with the
  request and once with its own text.
- A property of the repository that one stage alone needs stands in the type
  that all stages share.
- Where `ci_provider` is `local`, a later session does not see a local check
  that failed after the review. Such a check runs, for example, after a
  restack, which puts a branch on top of a changed branch below it.
- The unit is no option of a stage, and no stage declares an option named
  `work-unit`. The program finds the run of the unit that `--work-unit` names
  before the step engine answers the call, and the step engine writes
  `--work-unit` into each command that it prints for a run with a unit. A
  stage's option of that name would clash with it.
- The run's state, a call's options and a transition's values have one
  type, so a function that takes two of them, such as the one that returns
  the run state that a call sees, tells them apart only by the names of its
  parameters.
- A transition has no guard of its own, so a reader who knows a step's
  guard finds the condition of a transition only in what its `values`
  returns.
- The text of the build's `implement` is long, because it holds all work items. The
  steps in the trail of a unit do not show which work item was at its checks or at
  CI.
- The first katai's record that says that no stage shares anything with
  another does not hold on this branch, for the code or for the texts.
- A session can call a step that is not built while its run is at another step.
  The refusal then prints no command. If the run offers another way to go on,
  the session finds it only in the text of the step that it already read.
- A value in a printed command is not quoted for PowerShell or cmd, so a
  session whose shell is one of them reads some values wrong.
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
  The seed keeps its candidates in the run state, and its session keeps the
  owner's answers in its context until it writes the brief (owner,
  2026-12-27), as it does with its own answers. So a seed that is picked up after
  a cleared session starts again, as in the first katai (owner, 2026-12-20).
  Answers that the owner gave on the web stay as replies of the unit,
  and the `start` that picks the seed up prints those that wait
  ([0029](0029-a-reply-is-delivered-at-least-once-by-the-agents-adapter.md)).
- A call of the codebase analysis that names a wrong step is not refused,
  because no run says which step is current.
- The keys of one stage must have different names, because the run keeps
  each value under its key's name. The step engine checks the names when
  it reads a recorded run state back for a stage, and panics where two keys
  share one. A stage whose recorded values are never read back is not
  checked, and a key that a stage leaves out of its list is found only when
  its value is read back.
- A `handover` that is printed for a unit which waits for no stage is a
  defect and ends in a panic, because a stage offers the way to the next
  stage only where one exists. A correction of a status can complete the work of
  an archived unit whose run is at `handover`, and that is no defect. So a
  repeat of `handover` is refused where the work of the unit is done (owner,
  2026-12-29, who picked "Fix it now").
- A defect has no type, so a test of a defect compares the message of the
  panic with the sentence that the test holds, and a change of a sentence
  changes its test.
- Four things happened in units of the first katai and belong to no
  stage: a ticket of katai opened in the middle of a unit, an approval for
  a whole session, a design deck inside a plan review, and a standing
  preference that reached neither the local note nor a rule.
