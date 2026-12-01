---
name: kt-standards
description: The standards of the katai stages -- one rule file per subject, how a repository departs from a rule, the checks after a change, and the repair of existing code and documents. Loaded before code, a plan or a document is written.
---

# Standards

This skill is a guide. A standard is a rule file in this skill's directory
for one subject, one set for every repository. The guide says how the
standards are applied, checked and departed from, and its references show
examples. Read the rule file of a subject before you write anything of that
subject: "Files" says when, and "What a stage reads" says which files each
katai stage reads.

Where documents live and what they hold is the repository's own policy. It is
the "Documentation strategy" section of the root `AGENTS.md`, which the
stage's `root AGENTS.md:` line shows, and the `AGENTS.md` of the
documentation folder that the section names (`doc/` or `docs/`). Read them
where they exist.

## Where a repository departs from a rule

A rule file here is the default. A sentence in the repository's instruction
files outranks a sentence in the owner's own configuration, and both outrank
a rule file here. A departure is one sentence that names the rule it departs
from, says what holds instead and why, and carries its date.

What the code or the tests of a repository already do is never a rule,
however often they do it. Where they do what a rule here forbids and no
sentence says so, the change follows the rule in what it adds, and a design
that follows the existing code instead is a Rationale row of the plan marked
`proposal`.

A sentence that conflicts with a rule here and does not name it may be a
departure or may be older than the rule. It is a question for the owner,
asked once, when a commit of the unit would meet the conflict. The answer is
kept as one sentence, so that it is not asked again. The seed's report says
where this repository keeps its rules for the subject, and the sentence goes
there.

## What a change is held to

- Comments and documents: whole files where `owner: own`, and the lines the
  change adds or rewrites where `owner: shared`. There a comment block that
  another author wrote, as `git blame` shows, is not rewritten whole: a
  finding in it is listed in the review's "Checks" and left, and rule 13 of
  `comments.md`, which rewrites a touched block whole, holds for the
  owner's own blocks. "Held to the owner's lines" in `checks.md` says how
  each check is held to those lines.
- Code and tests: what the change adds or rewrites, in every repository.
  Rule 18 of `code.md` and rule 17 of `tests.md` say so. Bringing existing
  code or tests under the rules changes what the code does or what is
  verified, so it is work of its own and never part of another change. A
  piece that rule 15 of `code.md` ends is part of the change that
  supersedes it, and that is no such repair.
- Names: the names the change introduces.

How the language spells a rule, such as the library that draws test inputs
or the lint that carries a rule for code, is read from the tree. A fact of
one repository, such as a port, a fixture or a command, lives in its
instruction files. Neither is written into a rule file here.

The guide works from what the stage printed. Where no stage printed an
`owner:` line, or the line reads `unknown`, the repository counts as
shared.

## Where a reason lands

A reason lands on the rung of the ladder in `placement.md` that covers its
subject. The stage's `owner:` line decides where a change may write.

- `owner: own`: every rung that the "Documentation strategy" lays out, such
  as the code comments, the Why entries of a component `AGENTS.md` and the
  decision records.
- `owner: shared`: a comment on the lines the change adds or rewrites, or a
  file in the repository that the owner already keeps there, such as a
  decision record the owner wrote, changed in the change's pull request.
  `git log --diff-filter=A -- <file>` shows who added a file. Nothing is
  written into a document or an instruction file that another person keeps,
  such as a root `AGENTS.md` that others maintain, except the code
  orientation that a `docs` commit adds to it (`kt:workflow`, "Where a fact
  goes"), and in code the change comments only its own lines.

Where the repository has no "Documentation strategy":

- In the owner's own repository, the first unit's plan proposes the base
  structure as a `docs` commit, and the owner approves it with the plan. The
  structure is a root `AGENTS.md` with a "Documentation strategy" section,
  and the `AGENTS.md` files with their Map tables that the ladder of
  `placement.md` assumes.
- In a shared repository, a documentation structure is work of its own. The
  owner starts it as a unit, and it reaches the repository through a pull
  request that the others see. Until then a reason lands as `owner: shared`
  says above.
- The repair of existing code and documents, `repair.md`, does not run.

## Files

| File                      | Read it                                                                                         |
| ------------------------- | ----------------------------------------------------------------------------------------------- |
| `comments.md`             | before you write or change code or a sketch: the rules for comments                             |
| `prose.md`                | before you write a sentence of a comment or a document                                          |
| `narrative.md`            | before you write or change code, or the sketches of a plan                                      |
| `narrative-languages.md`  | before you write or change code: the examples of `narrative.md` in languages                    |
| `placement.md`            | before you write or move a document, or a comment that holds knowledge                          |
| `names.md`                | before you name a type, an interface, a function, a field, a module or a file                   |
| `code.md`                 | before you sketch or write a function, a type or a module                                       |
| `tests.md`                | before you sketch or write a test                                                               |
| `checks.md`               | after a change is complete, before it leaves the session                                        |
| `repair.md`               | when you are asked to bring existing code and documents under the rules                         |
| `scripts/check_steps.py`  | the step check: it checks walkthrough numbers, back-references and denied marks                 |
| `scripts/change_parts.py` | the part list: it splits a change, or the files under given paths, into parts for the cold read |
| `scripts/reader_task.py`  | writes the task of a reader into a file, as "The checks that run in a subagent" says            |
| `tasks/`                  | the texts of the readers' tasks, which `reader_task.py` puts together                           |

### What a stage reads

An author reads each rule file its work is held to, before the first work
of that subject, and no file more. Each katai stage reads at these points:

- The seed, before it shapes the first issue: rules 13 to 18 and the
  section "The pieces a change meets" of `code.md`, because its report
  holds that table.
- The plan stage, before it writes the first plan: `comments.md`,
  `prose.md`, `narrative.md`, `names.md`, `code.md`, `tests.md` and
  `placement.md`. Its sketches, the claims and names of its Rationale and
  Design, its Tests part and the homes of its reasons are of these
  subjects. Its audits hold the Design to `code.md` and `names.md` and the
  Tests part to `tests.md`, its step check holds the sketches to the
  numbering of `comments.md`, and the build's audit holds its claims to the
  cut pass of `narrative.md`. The plan does not read
  `narrative-languages.md`, whose examples are of code in languages, which
  the build writes.
- The build stage, before the first commit of the session: `comments.md`,
  `prose.md`, `narrative.md`, `narrative-languages.md`, `placement.md`,
  `names.md`, `code.md` and `tests.md`. Its commits carry code, tests,
  comments and documents, and its audits hold them to each of these files. It reads `checks.md` after
  the last code commit of its first issue, before the first check.
- A reader reads what its task names. The cold reader and the attacker of
  a built change read no rule file. The attacker of a plan reads rules 13
  to 18 and the section "The pieces a change meets" of `code.md`, because
  the plan's table states its claims in their terms. The auditor reads the
  rule files of its subject, which its task names: those of comments and
  documents without `--focus`, and those of code or tests with it.
- A session outside the stages reads by the table above.

## The scripts

The scripts are in `{{skill_dir}}/scripts/`, the absolute path that the
installer wrote in. The other files of this skill and the stages run the
scripts by the path that this guide shows here, so that they work in any
checkout and any directory. The step check runs in one of five forms:

```
python3 "{{skill_dir}}/scripts/check_steps.py" --plan <plan.md>
python3 "{{skill_dir}}/scripts/check_steps.py" [--deny REGEX]... [--warn] <path>...
python3 "{{skill_dir}}/scripts/check_steps.py" [--deny REGEX]... --git-range <base>...<rev> [--markdown-too] [--lines <base>...<rev>]
python3 "{{skill_dir}}/scripts/check_steps.py" --markdown <file.md>
python3 "{{skill_dir}}/scripts/check_steps.py" --words <any words>
```

`--plan` checks the sketches of a plan as `--markdown` does, and also its
Tests part: each test sketch names its kind, what it pins, why it has its
level and its fakes. It also checks that the Design holds its `Searched:`
line and that its table of pieces has the form of `code.md`, a ground
included for each `kept beside` row. Step 1 of `checks.md` names the deny
patterns.
`--lines <range>` keeps only the findings on the lines that
`git diff -U0 <range>` adds or changes. For a git range, the check prints
one line `skipped <path>: <reason>` on stderr, before the findings, for
each changed file whose comment syntax it does not know, such as a build
file or a test script, and for each directory it leaves out, such as
`vendor/`, with the count of its changed files. The last line on stdout is
`check_steps: <n> findings in <m> files`. Exit status 0 means no finding, 1
means findings, and 2 means a usage or git error. A skipped file is no
finding.

## The checks that run in a subagent

Three readers run as subagents: `kt-cold-reader`, `kt-auditor` and
`kt-attacker`. Their files lie in `subagents/` of this skill, and the
installer writes each into the folder for subagents of each agent that an
install names. The cold reader knows no rule and no plan and reports where it
stops. The auditor knows the rules and reports each line that breaks one. The
attacker knows the claims, and of the rules only the terms that its task
names, and reports each claim it broke with the case that breaks it. A
subagent's file says how its reader thinks, and its task says what it reads
and how it answers.

The session runs a check in two steps. First it runs `reader_task.py`,
which writes the reader's task into a file:

```
python3 "{{skill_dir}}/scripts/reader_task.py" read <range or paths> <part> --out <file>
python3 "{{skill_dir}}/scripts/reader_task.py" audit <scope> [--lines] [--plan <plan>] [--focus code|tests] [--also <path>]... --out <file>
python3 "{{skill_dir}}/scripts/reader_task.py" attack-build <base>...HEAD --out <file>
```

The script prints three lines. `task:` names the file it wrote, which the
session keeps with the answer, `subagent:` names the reader, and `prompt:`
holds the line for the reader. Then the session starts the subagent that
the `subagent:` line names, and passes the text of the `prompt:` line as
the subagent's whole task, with no other word.
The subagent sees none of the conversation, and its last message comes back
to the session. This guide calls the three checks the cold read, the audit
and the attack.

- `read` takes the range of a change, or one or more paths joined by commas,
  and the number of one part. For paths, the parts hold the tracked files
  under them whole. The part list, `change_parts.py`, leaves out lock files,
  binary files and the files of skipped folders, for paths as for a range.
  It splits a range into parts of about 300 changed lines, and paths into
  parts of about 300 lines. One reader reads each part. A reader who has not
  seen the change reads the files of its part as they are on disk, every
  text file of the part included. It returns
  one row for each place where it stopped, and each row names the kind of
  the stop.
- `audit` takes a range or one path. `--lines` holds it to the lines the
  change adds or rewrites. It may also take a plan to reconcile against with
  `--plan`, and with `--also` the paths of documents that belong to the
  task, which the subagent reads itself. It returns the report of the
  "Report" section below, with each change it proposes as a row. Without
  `--focus` it audits comments and documents. With `--focus code` it holds
  the scope against `code.md` and `names.md`, and with `--focus tests`
  against `tests.md`, each in a run of its own, so that no run reads every
  rule file. The scope of those two is a range held to `--lines`, or the
  path of a plan, whose Design and Tests part are then audited before any
  code exists.
- `attack-build` takes the range of a change that is committed. It returns
  one row per finding, then under "Held" each claim it could not break with
  what it tried, and under "Not read" what it could not open.

The attack on a plan and the postmortem are checks of their stages, and the
stage that runs each says how it is called.

`--out` names the file of the task. In a stage, the task lies beside the
answer that the stage saves, and its name is the answer's name with `-task`
before `.md`. A read adds the number of its part after `-task`, because the
cold reads of the parts of one change run side by side. An example is
`fix-read-1-task-2.md` beside `fix-read-1.md`. Outside a stage, it is any path
that the session can write and the reader can read, such as a file in the
folder of the change's answers.

A call that cannot work, such as one with a range that git does not know,
fails at the command. The script exits 2 with one line
`reader_task: <reason>` on stderr, writes no file and prints no line that
starts a reader. The session corrects the call and runs the command again.

The caller of every check passes the `prompt:` line and adds no word,
because the reader is useful only while it does not know what the author
knows. The caller of the audit adds facts about the task only through the
options of `reader_task.py audit`, such as `--plan` and `--also`, and never
its view of the result.

## Who writes

The session that owns a change writes its comments and documents. It writes
each reason from evidence it can name: a line of code, a test, a document it
moves or a commit. It asks the owner for a reason it has no evidence for. Ask
the owner the way the owner's instructions say, and end your turn until the
answer comes. Where they say nothing, ask in this conversation. An agent that
the session starts reports and writes nothing. Where an agent can limit a
subagent to reading, a reader gets no tool that writes. In every agent, the
reader's text says that it changes no file.

## Hard limits

These limits hold for the comments and documents of a change and for their
repair.

1. Comments and documentation files only. When existing code is repaired,
   never change what code does: no renames, no reordering, no refactors, no
   formatting sweeps. If code should change (a function that needs
   splitting, a misleading name, dead code), put it in the report.
2. Never invent rationale. A comment may only state what you verified from the
   code, the tests, the docs you are moving, or git history. If the "why" is
   unknown, write the "what" and ask the owner for the reason.
   The audit lists the gap under "Rationale unknown" as a question.
   Every "why" you intend to write names its evidence in the plan table of
   `narrative.md` or `placement.md`: a `file:line`, a test, the passage being
   moved, or a commit. The evidence stays in the plan and does not
   go into the comment.
3. A wrong comment is worse than none. Verify every existing comment you touch
   against the code. Fix or delete stale ones, and never leave one you know
   is wrong. A comment that reads as a patch on an earlier version, or that
   mentions a plan, a review, an issue or the conversation, counts as wrong
   even when each clause is true. It is rewritten whole from the code. Held
   to the owner's lines, this holds for the owner's own blocks, and a block
   of another author is reported as "What a change is held to" says.
4. Code that needs a comment gets it. A missing note at a line where the
   reader stops is as much a defect as a note that repeats its line. A
   function that qualifies for a walkthrough under `comments.md` gets one,
   whether or not any reader stopped in it. Deleting a comment that fails the
   cut pass in `narrative.md` is as much the job as writing a missing one.
5. ASCII only. Match the comment syntax, doc-comment convention and line width
   of the surrounding file.
6. Moving is cut-and-paste, not copy. After a move the knowledge exists once,
   at the most local place, and every other mention is a pointer or is gone.

## Report

Keep the report short, and list its rows. The audit writes the Run
line first, then its plan tables, then each other section as proposed
changes. A session that repairs code writes each section as changes made.

- Run: one line that repeats the caller's words verbatim, as the task
  shows them, then the scope, the
  last line of the step check, and the number of functions at each level
  (bare, notes, walkthrough).
- Moved: from -> to, one line each.
- Commented: functions whose comments were written or rewritten.
- Removed: stale, duplicate, historical or noise comments and doc passages.
- Discoverability: `AGENTS.md` Map rows added or changed.
- Wording: sentences in comments or documents that break the rules of
  `prose.md`, each with the rule it breaks.
- Rationale unknown: places where the why could not be verified, each as a
  question for the owner.
- Unlanded from the plan: reasons the plan document promised that no comment
  or document states. The section says "none" when a plan was given and all
  landed.
- Dropped on purpose: plan promises that failed the cut pass, one line each
  with the defect.
- Code, Tests: with `focus: code` or `focus: tests`, one row per line that
  breaks a rule, as `<path>:<line> | <rule file> rule <n> | <what is
there> | <the change, or the question>`. A line that breaks no rule the
  reader can cite gets no row.
- Needs a human: code-level findings outside this skill's limits (split
  candidates, misleading names, dead or commented-out code, doc budget
  overruns that cannot be fixed by moving).
