# 0027. A stage text is a template without conditions

Date: 2026-12-08

## Context

In the first katai a step was put together from templates, and it took a
template only where the repository state called for it
([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).

The first katai named no coding agent in a stage text, and a step printed a
template for the handover where any installed agent had a handover tool. The
session then looked at its own tools. The program now knows which session
calls ([0006](0006-katai-identifies-each-session-and-reaches-it.md)).

The owner asked for the texts to be in the binary and to be templates: "i
think it's best that these files are actually embedded into the rust
binary at compile time. they could also be more like rust templates,
right? i'm thinking of using a same type of template-rendering engine as a
webserver would" (owner, 2026-12-08). Shown one step of the first katai in
both forms, the owner picked one file per case: "putting if/else into templates
is a bit of a slippery slope to mix logic with templates. I think
iteration _may_ be ok, but conditionals seem one step too far" (owner,
2026-12-08).

## Decision

- **The texts are files of the repository.** Each of the six stages has
  one folder, with `stages/<stage>/frame.md`,
  `stages/<stage>/steps/<template>.md`,
  `stages/<stage>/tasks/<task>.md` and
  `stages/<stage>/refusals/<refusal>.md`. One more folder,
  `stages/shared/`, holds what the stages share. Its folder `errors/`
  holds the texts of a wrong call that any stage gives a session, and its
  folder `refusals/` what the refusal of every stage can say. The test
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
  [0020](0020-a-pull-request-gets-one-review.md). What the owner sees or
  answers in the first katai stays, by the rule of record
  [0014](0014-the-new-katai-is-built-beside-the-old-one.md).
- **The stages share a short part of the frame, three sets of rules, one step,
  the texts on subagents, and each template that more than one stage needs.** The frame of a stage has a
  part that every stage shares, written once, and a part that only that stage
  has. The step
  `handover` is defined once. The templates `missing-setting` and `delegate`
  are written once (owner, 2026-12-18 and 2026-12-23, for all of these). So is
  `missing-pull-request-state`, the request to the session of record
  [0031](0031-katai-reads-what-it-decides-on-and-the-agent-reads-the-rest.md).
  `stages/shared/AGENTS.md` lists the others that exist, such as the errors.
  The texts on how a session starts a subagent and waits for it are those of
  the component of record
  [0003](0003-katai-serves-two-agents-and-adapts-to-each.md).
  A sentence that stood word for word in every
  frame of the first katai goes into the shared part of the frame where every
  step needs it, and into a set of rules where only some steps do.
- **A step prints the shared rules that it needs.** One set holds the rules
  on when the agent answers itself and how it asks the owner
  ([0032](0032-the-agent-answers-what-it-can-and-asks-the-owner-the-rest.md)),
  one the rules for writing to the owner, and one the rules for closing the
  findings of a check
  ([0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)). A
  step's definition lists the sets that the step needs, also where it needs
  none, and the step prints them below its own texts (owner, 2026-12-23). So
  a session gets a rule when it needs it, also after the start of a long
  session was summarized away. A step that asks lists the first two sets, because a
  question is a message to the owner too. The stages document shows the sets
  of every step ([stages.md](../stages.md)).
- **A short text that a step always needs is printed by the step.** A long
  text, or one that a session needs only in part, is a file of a skill,
  which the step names (owner, 2026-12-23). A session cannot leave out a
  text that the step prints, and that text has the version of the program.
- **The rule files of the standards stay files that a session opens.** The
  installer writes them into each agent as a skill, as before, and a step
  names the rule files it reads by their paths.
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
  the template names. It cannot see that a run state lacks a value or that a
  value fails to print. A template that cannot be filled in for such a
  reason is a defect of katai's code and ends the call in a panic
  (owner, 2026-12-22). Record
  [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)
  says what a defect does.
- **A stage's refusals are templates in `stages/<stage>/refusals/`**, and
  the texts of a wrong call, which any stage gives a session, are
  templates in `stages/shared/errors/` (owner, 2026-12-21). A refusal that
  does not depend on the stage, such as that of a finished unit, is a
  template in `stages/shared/refusals/`. Record
  [0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)
  says which call gets which text.
- **The build of the binary checks every text.** A text that names a value
  which its template's type lacks, and a type that names a file which does
  not exist, stop the build, where the first katai found both by a test. A
  test still prints every step of every stage in each context, as the first
  katai's tests did. The context of a step, `StepContext` in the code, is the set
  of values that the step is given for one call and that does not change: the
  repository state, the settings, the run state, the unit, the capabilities of
  the calling session and how it waits for its subagents, and for a run of
  `setup` also the `start` that led to it. A change of a text then shows as a
  change of what a session reads. A test fails for a template that holds a
  block other than a loop, such as an `if`.
- **A step differs per agent by its templates.** A template can ask for a
  capability of the calling session
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)), as it can
  ask for a value of the repository state. The step's base text holds for
  every session, and such a template adds to it. The template on the
  handover is printed for a session that may have the handover tool. Once the
  stages ask by messages, the step that posts a message says to every
  session that it ends its turn and that the stage resumes
  from the owner's reply, and the template for a session that can be woken
  adds that its next prompt names the reply and the command that prints
  it. The wait for a subagent has no base text. How the calling session waits
  picks one of two texts, and every session gets one of them
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)). No text names an
  agent, and apart from these two no text exists per agent.

The table says what a text of this branch holds, with the record that
decides each row. The first, the third and the fifth row hold once the
stages ask on the web. Until then a text says "ask the owner" and "show
this for review", as the bullet on parity in record
[0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)
says.

| Text                                  | What it says                                                                                      | Record                                                                     |
| ------------------------------------- | ------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| A question and a review               | Each is a message, posted by `katai message post`                                                 | [0008](0008-a-document-is-markdown-with-marked-parts.md)                   |
| A status                              | The program writes the status when the step is called, and no text tells the session to write one | [0026](0026-a-run-is-found-by-its-unit-and-its-status-is-in-the-events.md) |
| Which reply approves                  | The decision of the owner's reply says it                                                         | [0008](0008-a-document-is-markdown-with-marked-parts.md)                   |
| Each command under "Next"             | `katai step <stage> <step>`                                                                       | [0004](0004-a-session-talks-to-the-program-by-the-command-katai.md)        |
| A review that waits                   | The program reads the message's state and prints the step that fits                               | [0005](0005-the-state-is-one-event-log-per-unit.md)                        |
| The names of the skills and subagents | `katai-<name>`                                                                                    | [0014](0014-the-new-katai-is-built-beside-the-old-one.md)                  |

## Rejected alternatives

- **The texts as strings in Rust.** Rejected in the first katai for its
  script, and here by the session that wrote record 0010 for the same
  reason: a formatter, the prose rules and a reviewer read a Markdown file
  as they read every other text.
- **The texts in a folder beside the binary, read at each call.** Rejected
  by the session that wrote record 0010: a binary and a folder of texts of
  two versions could meet, and a missing template would show at an owner's
  call again.
- **Conditions inside the texts, with one file per step that holds every
  case.** Rejected by the owner: it mixes logic with templates. The first
  katai chose a template per case for the same reason, and this branch
  keeps one file per case.
- **No template engine, and a function of katai's own that fills
  `{{name}}`.** Rejected by the owner, who asked for the engine of the web.
  What it would have kept: a text that can be tried without a build.
- **One list of values per step, from which a macro of katai's own makes
  the types of all its texts.** Rejected by the owner (owner, 2026-12-22),
  who picked a type per text: the compiler's warning about a value that no
  text uses would have to be switched off.
- **A test of katai's own that a missing file or a missing value stops the
  build.** Rejected by the owner (owner, 2026-12-22): it would test the
  template engine and the compiler, and katai itself does not compile with
  such a mistake.
- **Every common rule in the shared part of the frame**, which record 0010
  held (owner, 2026-12-18). Rejected by the owner (owner, 2026-12-23): a
  session reads the frame long before it needs the rule.
- **The shared rules as a skill.** Rejected by the owner (owner,
  2026-12-23): a session can skip a skill, and the installed copy can be
  older than the program.
- **A command that prints the shared rules.** Rejected by the owner (owner,
  2026-12-23): a session can leave the command out.
- **The texts of the first katai, moved, with the changes that this branch
  asks for and no other**, which record 0010 held. Rejected by the owner
  (owner, 2026-12-18): the design renames, merges and drops steps, so a
  text is written for a step of the design.
- **Texts that the stages do not share**, as the first katai had it.
  Rejected for the texts by the owner (owner, 2026-12-18), after record
  0010 had kept it for them: the sentences that every frame repeated are
  written once.
- **A refusal as one line that the code writes.** Rejected by the owner
  (owner, 2026-12-21): every text that a stage gives a session goes
  through a template.
- **The rule that every text is a template for every text that a session
  reads, the errors of the client included.** Rejected by the owner (owner,
  2026-12-21): the errors of a command that finds no server stay one line
  `katai: <reason>` that the code writes, and no work item plans to change
  them.
- **A text per agent, or an agent named in a text.** Rejected by the
  owner's requirement 30 ([requirements.md](../requirements.md)), which the
  first katai held too: no stage text names a coding agent, and no text
  exists per agent. The two texts on the wait for a subagent are the one
  exception, and neither names an agent.

## Consequences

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
- A stage is a definition written in Rust and texts written from its
  table in the stages document. No print of the first katai is compared
  with the new one. The table of what is kept, in record
  [0014](0014-the-new-katai-is-built-beside-the-old-one.md), and the review
  of each stage are then the only check that what the owner sees or answers
  stays.
- A run whose steps ask several times prints the rules for asking each time.
- A session outside a stage gets the shared rules only once the skill on
  posting a message holds them.
- No test finds a step that does not list a set of rules that it needs. The
  review of each stage compares its definitions with the table of the stages
  document.
- A session reads two forms of error text: the template of a stage, and
  the line of a command that failed.
- A capability that the table of an agent's adapter
  ([0003](0003-katai-serves-two-agents-and-adapts-to-each.md)) gets wrong
  prints a template to a session that cannot follow it. The template on the
  handover still tells the session to go on in the same session where it
  finds no such tool.
