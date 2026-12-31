# 0039. A reader is a subagent with one stance

Date: 2026-12-31

## Context

A session has work read by someone who did not write it. The checks of a plan
and of a change run this way, and record
[0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) says which
checks run, on what, and how a session closes their rows. The codebase analysis
sends several subagents into a codebase that the session does not know yet
([0010](0010-a-stage-definition-is-a-typed-state-machine-and-the-texts-are-written-from-the-design.md)).
Neither says how such a subagent thinks.

In the first katai all readers first shared one subagent, whose text was four
sentences. How each reader thinks stood in the skill that started it. The cold
reader is useful only while it knows no rule, and the auditor only while it
cites one, so the first katai then gave each stance a subagent of its own. Those
that read a plan or a change had tools to read files and no shell, and the
session saved each answer for them.

## Decision

- **A subagent's text holds a stance and the form of a row.** The stance is how
  it thinks and what it leaves out. The form of a row is what an answer has for
  each finding.
- **The task brings the rest**: what is read, which instruction files hold for
  it, and the command that takes the answer. The session names the place of the
  task in the prompt.
- **There are four stances**, each a file in `skills/subagents/`:

  | Subagent      | What it does                                                                                | What it leaves out                                  |
  | ------------- | ------------------------------------------------------------------------------------------- | --------------------------------------------------- |
  | `attacker`    | takes each claim for false and looks for the case that breaks it                            | style, names and the repair                         |
  | `auditor`     | holds one text against another: rules or a plan against a change, or repairs against theirs | what it would write differently and breaks nothing  |
  | `cold-reader` | reads without context and says what it takes each thing for, and where it had to stop       | every rule and plan, a judgement, and a new wording |
  | `explorer`    | reports the facts of one area of a codebase, each with its place and how it was found out   | the areas of the others, and what a name promises   |

- **A reader has a shell in every agent** (owner, 2026-12-31: "Yes, with a
  shell"). It reads with it, and it hands in its answer by the command that its
  task names.
- **A reader changes no file and decides nothing.** Its text says so.
- **A text names no stage, no step and no coding agent.** The same text goes into
  each agent, in the form that the agent reads
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).

A subagent that writes code is no reader. It comes with the work item that needs
it.

## Rejected alternatives

- Tools to read files and no shell, as in the first katai. Rejected by the owner
  (2026-12-31): the session would have to save each answer. What the owner gives
  up is that the agent itself keeps a reader from writing.
- One reader for all checks. Rejected by the session: a text that serves the cold
  reader may name no rule, and one that serves the auditor has to.
- The task in the subagent's text. Rejected by the session: an install writes the
  text once for every repository, and what a reader reads differs in each run.

## Consequences

- Only its text keeps a reader from changing a file. An agent that does not
  follow it can write wherever its session can.
- The names of the four are working names. A new name renames the file in
  `skills/subagents/`, and the next install writes the new file and removes the
  old one.
- No step starts one of the four yet. The steps and the tasks come with the
  stages that need them.
