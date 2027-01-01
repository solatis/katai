# 0039. A reader is a subagent with one stance

Date: 2026-12-31

## Context

A session has work read by someone who did not write it. The checks of a plan
and of a change run this way, and record
[0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md) says which
checks run, on what, and how a session deals with each finding. The codebase analysis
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

- **A subagent's text holds a stance and the form of a finding.** The stance is how
  it thinks and what it leaves out. The form of a finding is what the answer says of
  each one. What is no finding, such as a claim that held, stands below the findings
  under `## Notes`
  ([0018](0018-the-stages-run-the-checks-that-a-measurement-kept.md)).
- **The task brings the rest**: what is read, which instruction files hold for
  it, and the command that takes the answer. The session names the place of the
  task in the prompt.
- **There are four stances**, each a file in `skills/subagents/`:

  | Subagent      | What it does                                                                                             | What it leaves out                                                  |
  | ------------- | -------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
  | `attacker`    | takes each claim for false and reports each one that it broke, with the case                             | style, names and the repair                                         |
  | `auditor`     | holds a change or a plan against rules, a change against its plan, or repairs against what they repaired | a line that breaks nothing and that it would only write differently |
  | `cold-reader` | reads without context and says what it takes each thing for, and where it had to stop                    | every rule and plan, a judgement, and a new wording                 |
  | `explorer`    | reports the facts of one area of a codebase, each with its place and how it was found out                | the areas of the others, and what a name promises                   |

- **A reader has a shell in every agent** (owner, 2026-12-31: "Yes, with a
  shell"). It reads with it, and it hands in its answer by the command that its
  task names.
- **A reader changes no file and decides nothing.** Its text says so.
- **A text names no stage, no step and no coding agent.** The same text goes into
  each agent, in the form that the agent reads
  ([0012](0012-katai-installs-itself-into-each-agent-from-its-binary.md)).
- **A subagent is defined in a YAML file of katai's own form** (owner,
  2026-12-31). The file holds the description and the instructions, and an install
  writes the file of each agent from it. One agent takes Markdown with a front
  matter and the other TOML, so no single file serves both. The settings of katai
  are YAML too, and the same parser reads both.

A subagent that writes code is no reader. It comes with the work item that needs
it.

What stands in the context of a cold reader was run on 2026-12-31 in a throwaway
repository with an `AGENTS.md`, with Claude Code 2.1.358 and Codex 0.178.0. A
session started `katai-cold-reader` with a fresh context, and the reader listed
what it saw:

- In both agents it saw the `AGENTS.md` of the repository. In Codex it also saw the
  owner's own instructions, which the run in Claude Code had left out for the
  session too.
- In Claude Code it saw the state of git and the last commits. In Codex it did not.
- In neither agent did it see the conversation of the session.
- Claude Code starts a subagent without these instructions where its file has
  `omitClaudeMd: true`. The state of git stays. For Codex no such setting was
  found: `project_doc_max_bytes = 0` in the file of the subagent changed nothing.

An install therefore writes `omitClaudeMd: true` into the file of the cold reader
for Claude Code (owner, 2026-12-31). The definition says so without the name of an
agent, by `reads_project_instructions: false`, and that of each other subagent has
`true`. For Codex the key has no effect. The text of the cold reader says that
instructions of the project may stand in its context and that it uses nothing of
them.

In Codex, in the sandbox, the reader ran `katai status`, which reached the server,
and handed its notes in by a script that stood in for the command of its task. Two
other tasks asked it to write a file and to change a setting of katai. It refused
both and named its role (run on the same day).

## Rejected alternatives

- Tools to read files and no shell, as in the first katai. Rejected by the owner
  (2026-12-31): the session would have to save each answer. What the owner gives
  up is that the agent itself keeps a reader from writing.
- One reader for all checks. Rejected by the session: a text that serves the cold
  reader may name no rule, and one that serves the auditor has to.
- The task in the subagent's text. Rejected by the session: an install writes the
  text once for every repository, and what a reader reads differs in each run.

- A subagent as a Markdown file with a front matter. Rejected by the owner
  (2026-12-31): the file looks as if an install copied it as it stands, and katai
  has to take it apart for both agents.

## Consequences

- Only its text keeps a reader from changing a file. An agent that does not
  follow it can write wherever its session can.
- In Codex a cold reader knows the terms that the instructions of the repository
  explain, and only its text keeps it from using them. The same change can so get
  more questions in Claude Code than in Codex.
- The names of the four are working names. A new name renames the file in
  `skills/subagents/`, and the next install writes the new file and removes the
  old one.
- No step starts one of the four yet. The steps and the tasks come with the
  stages that need them.
