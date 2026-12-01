# 0004. One skill holds the frame of every standard, and one agent per stance reads

Date: 2026-11-28

## Context

katai had a standard for comments and prose, in a skill named
`doc-discipline`, with a step check, two cold reads and an audit. It had no
standard for code or tests beyond a short file of naming rules. Repositories
that used katai wrote their own, each in other words, and where such a rule
had no check it drifted.

A second skill beside `doc-discipline` would have repeated what is not about
comments at all: what a standard is, how a repository departs from one, what
a change is held to, and how a finding is closed. The comment rules are one
standard among several, and the skill that held them was the frame with one
subject in it.

Both reader skills ran on one agent whose prompt was four sentences. The way
each reader thinks was written in its skill, so the cold reader and the
auditor shared a prompt although one must know no rule and the other must
cite one. Each reader was a skill that Claude Code forked, and the skill ran
the part list, the step check and `git diff` when it loaded.

## Decision

`kt:standards` replaces `kt:doc-discipline`. Its `SKILL.md` holds the frame
once, and one rule file per subject sits beside it: `comments.md`,
`prose.md`, `names.md`, `code.md` and `tests.md`.

A rule file is the default. A sentence in the repository's instruction files
outranks the owner's own configuration, and both outrank a rule file. A
departure is one dated sentence that names the rule it departs from. What a
repository's code already does is never a rule. katai fixes no place for a
departure: the seed finds where the repository keeps its rules for the
subject, and the plan stage, which has read the rule files, asks the owner
once about each conflict that a commit of the unit would meet and proposes
that place.

Comments and documents are held to whole files in the owner's own repository
and to the changed lines in a shared one. Code and tests are held to what a
change adds or rewrites, in every repository, because bringing existing code
under a rule changes what it does. A piece that a change supersedes is part
of that change (record 0013), and ending it is no such repair.

A subagent's file says who reads, and a task, the file that the reader is
given, says what is read and how the answer is formed. The cold read runs on
`kt-cold-reader`, which knows no rule and reports where it stops. The audit
runs on `kt-auditor`, which writes a row only for a line that breaks a rule it
can cite, and takes one subject per run.

A script of the standards, `reader_task.py`, writes a reader's task into a
file. It puts the task together from fragments in `tasks/`, each taken
where its condition holds, such as the changed lines for a range, and fills
in what the reader is to see, such as the spans of a part or the output of
the step check. The session then starts the reader with the one line that
the script prints and adds no word to it. A wrong call of the script, such
as one with a range that git does not know, fails there, before a reader
starts. Only Claude Code runs a command when it loads a skill, so the
script runs the part list, the step check and `git diff` itself, and the
reader needs no tool that runs a command.

## Rejected alternatives

- The session writes the reader's whole prompt from spans it gathered
  itself. That puts the reader's text in the caller's hands, where the
  script leaves the caller one fixed line.

- A sibling skill for code and tests beside `doc-discipline`. It would have
  written the frame twice, and the two copies would have drifted.
- The standards in the owner's own configuration and not in katai. A
  standard whose sentences name kinds of things and no product, language or
  repository works unchanged for a stranger, and a repository that disagrees
  departs by a sentence.
- A fixed home for departures, such as one section of the root `AGENTS.md`.
  Repositories keep their rules in different places, and a shared repository
  may not take a sentence there at all.
- The seed asks about a conflict in its challenge round. The seed reads
  only rules 13 to 18 of `code.md` and its section on pieces, for the table
  of record 0013, so it cannot see most conflicts, and a read of every rule
  file for this alone would add to every seed what the plan stage reads
  anyway.
- One agent for both readers. The cold reader is useful only while it knows
  no rule, and the auditor only while it cites one.
- A repair of existing code and tests to the standard as part of a change.
  It would widen every change in a repository older than the standard.

## Consequences

Every stage that named `kt:doc-discipline`, `kt:doc-read`, `kt:doc-audit` or
`kt:doc-reader` names the standards, the cold read, the audit, and
`kt-cold-reader` or `kt-auditor`, each stage once it is converted to the
installer. A repository's instruction file that names
the old skills by name needs the new names.

Record 0006 adds a third stance, the attacker. Record 0012 adds the three
scouts of the seed, which read the tree before any change is made.
