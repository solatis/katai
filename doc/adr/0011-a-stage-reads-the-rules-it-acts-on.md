# 0011. A stage runs as steps, and each rule has one home

Date: 2026-12-01

## Context

katai ran in Claude Code alone. Each stage was one skill text that ran a
script when it loaded, named its side files by a path that Claude Code
wrote in, and loaded other skills by name partway. The text read a list of
label lines that the script printed, and decided in prose which of its
instructions held for the run: "where the printed lines end with ...",
"where the line reads ...". Those three mechanisms are Claude Code's alone,
and the owner asked for katai to run in Codex and pi too (record 0016).

The text of a stage held every situation it could meet. The first start in
this repository loaded 8 files, 1223 lines and 69 kilobytes to ask the
owner three questions, and the seed of a unit 11 files, 1777 lines and 101
kilobytes before it read the repository. Most of it was about situations
that the turn was not in. The owner found the prompts "way too large, too
much prose tailored towards capturing all situations" (owner, 2026-11-30).

Before this record, a stage read the rules it acted on from one workflow
skill, `skills/workflow/SKILL.md`, and three side files beside it, and "What
a stage reads" in the standards held the one read list of the stages.

## Decision

Each stage is one skill in one folder, and nothing is shared between the
stages: each holds its own step script, its own reader of the repository
state and its own frame (owner, 2026-11-30: "One folder per stage, nothing
shared").

A stage runs as steps. Its `SKILL.md` holds one command, and each call of
`scripts/step.py` prints one step. A stage's step script is a state machine
(owner, 2026-12-17). The stage's definition declares each step with its
templates, its transitions and, for a step that a run may skip, a guard. The
step engine is the code of the script that reads the definition and answers
each call with one step. A step ends with the command of each transition,
which is a way the step can end, so the script decides the next step and
hands over its text. A shell command is one of the four things that katai
asks of an agent.

A step's text is put together from templates, one markdown file each in
`steps/`, and the script fills their `{{name}}` places with the template
values. The repository state is what the script read from git, GitHub and
katai's folders. The run state is what the session reported through the
options of its calls and what the script derived from them. A context is the
repository state and the run state that a step is printed for, and it
decides which templates the step takes. The stage's definition takes a
template into a step only where its context calls for it, by a plain
condition. A step's text then says what holds in its context and nothing
about the contexts it is not printed for, and a text that two steps need,
such as the values asked once, is one template that both take.

A step that a whole run has no use for, such as the step of the plan stage
that creates tickets in a repository without a tracker, carries a guard. The
command of a transition names the step it leads to, or, where that step's
guard fails, the first step after it whose guard passes. Text that a context
leaves out of a step stays a template.

The script reads the repository state once, when the stage opens, and keeps
it with the run state in a run file,
`~/.local/state/katai/runs/<stage>-<hash of the checkout's path>.json`. A
later call reads the run file, whose path follows from the checkout's folder
alone. The model says what it found through the command it runs next: the
way a step ended is the name of the next step, and a value such as the
unit's slug is an option of that command.

The frame of a stage, which is who the owner is, how a question is asked
and what the stage may write, is one text of that stage, printed once above
the first step of a run that seeds or reports. A stop and the project seed
print without it.

`kt-start-next` is the second command of the seed stage. Its `SKILL.md` runs
the step script of `kt-start` with `--next yes`, and finding the
candidates, the triage and the question are steps of that script.

The values that the old script printed as label lines reach the model only
in the step that uses them: the step `context` holds every value the unit
rests on, and the project seed and the candidates step hold the few they
act on.

A rule has one home, which is a template of a step's text. Where two steps
need a rule, both take the same template. Each step names the rule
files of the standards it reads by their paths, and the standards keep no
list of who reads what.

A step that judges a pull request, such as the review of the build and its
message, reads the owner's pull requests again before it prints, because
their checks and review states change after the stage opens. Every other
step prints from the run file.

The build watches CI with `gh pr checks <n> --watch` in the background where
the agent can run a command there and is told when it ends, and goes on to
the next work item meanwhile. In an agent without a background command, such
as pi, it runs `gh pr checks <n>` again while a check is pending, and there
the session waits for CI before it goes on to the next work item or to the
review.

Whether a pull request may merge is one function of the merge's step
script, and the step that lands a pull request asks it again from a fresh
read, because a squash rebases each child and pushes it. That step has one
template per merge style, picked by the plan's `Merge style:` line, so the
session reads nothing about the other styles. The postmortem is a stage of
its own ([0024](0024-the-postmortem-is-a-stage-of-its-own.md)), and a script
of that stage writes the task of its subagent into a file.

Once the merge also ran as steps, the skill `skills/workflow/SKILL.md`,
which had held the rules of every stage, and the scripts at the clone's root
were deleted. The frame and the steps of each stage hold its sentences.

## Rejected alternatives

- One workflow folder that every stage reads, and copies that the installer
  makes from one source. The owner picked neither.
- A load-time command, with skills loaded by name partway, which only
  Claude Code runs and which assembles the text while the stage runs.
- A step that a run has no use for, printed with a template that says there
  is nothing to do, which costs the session a turn. A function that leaves
  out every template of a step cannot drop the step either, because a step
  without a template still prints its title and its commands.
- The texts as strings in the script, as the codebase analysis holds them.
  Prettier, the prose rules and a reviewer read a markdown file as they
  read every other text of katai, and none of them reads a string.
- One text with "where X, else Y" for the model to decide, and one whole
  file per context, which holds what the contexts share once per file.
- A read of the repository per step, which is slow and can change under a
  stage, and every value on the command line, which the model would
  retype.
- The owner's argument passed to the script, which would then guess its
  kind.
- A step script of its own for `kt-start-next` that hands over at the pick.
  It cannot run the step `context` for the candidates and come back, and it
  needs a third reader of the repository state.
- The read list in the standards, with side files named by a path variable,
  which this record held before. Only Claude Code fills in that variable,
  and the list held every situation for every stage. Kept as an index, it
  would go stale with every step that changes what it reads.
- A fresh read of GitHub in every step, which costs seconds per call, or
  the repository state that `open` read for the review, which is stale by
  the time CI ended.
- The watch script of the github skill for the build's CI, which reads the
  runs of GitHub Actions only, where the build reads the checks of a pull
  request whatever CI made them.
- The words that the step scripts carried before: fact, outcome, pick,
  "applies", part, "the table of steps", and state for what a stage read.
  Rejected by the owner (2026-12-17), who wrote of them: "These old names,
  copied from the wording of the work, are still in use elsewhere and need
  the same treatment".
- "State machine" alone and "transition table" for what a stage declares and
  the code that reads it. Rejected by the owner (2026-12-17), who picked
  "Stage definition and step engine": one phrase named two things.
- "Snapshot" for what a stage reads. Rejected by the owner (2026-12-17), who
  picked "Repository state everywhere": katai's branch `next` already carries
  the name `RepoState` for it, and a second word for one of its readings
  would give one thing two names.

## Consequences

The reads of git and GitHub and the parse of a plan's header exist in
several scripts, one per stage, and only a review keeps them in step.

The conversion of the stages to steps left these for later. Each comes back
with a change, when the evidence after its entry shows the need, as rule 13 of
`code.md` asks of what a change leaves out:

- Rule files cut per step and per language: a review where a stage applied a
  rule meant for another step or language.
- The kind and size of the work as a value of the context that picks a
  template: a unit that followed a text meant for another kind or size of work.
- The owner's argument and ticket lists parsed by the script: a stage that
  misread the owner's argument or a ticket list.
- The answers of the checks saved by the script: a review whose check file is
  missing or not verbatim.
- The candidates of `kt-start-next` listed by the script: a run that missed or
  invented a candidate.
- The values of the step `context` cut per kind of work: a seed whose step
  `context` held values the unit never used and lacked one it needed.
- A check that pins the reads the stage readers copy, and the copies of the
  form in the four step scripts: a copy that drifted from the others.
- A prompt template per stage in pi: a stage that pi did not open when the
  owner typed it.

A reader of a step's text opens several template files, and a step is spread
over its entry in the stage's definition and its templates. The definition
holds a guard per step that a run may leave out.

A second session that runs the same stage in the same checkout overwrites
the run file. A call that names another unit than the run file holds is
refused and names `open`.

The script trusts what the model reports as the way a step ended and as
the kind of the owner's argument.

Measured on this repository, a `kt-start` with plans in flight printed 216
lines, where the plugin's `/kt:start` with no argument loaded
`skills/workflow/SKILL.md` whole, 563 lines, before its own text.
