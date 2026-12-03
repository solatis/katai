# Load context

The `AGENTS.md` hierarchy is the map. The root file says which document
answers which question, and the `AGENTS.md` of a directory says what that
directory is and how to change it. Where the repository has no `AGENTS.md`,
the instruction files the agent loaded, the `README` and the layout of the
top folders are the map. Follow that map rather than a list kept here, so
that this step stays correct as the repository changes.

First, scope. From the unit's issues and the structure of the repository as
its documents describe it, write down the set the unit touches:
directories, packages or modules, endpoints, config blocks, tests,
documents. This set decides what you read below; extend it when reading
reveals a dependency. Where the map and one search do not give the set, the
step `scouts` says which subagent finds it.

Then read, in this order, after the items where the unit has any, and
skipping what an earlier survey already covered:

1. The documents the map routes the unit's subject to, whole.
2. The `AGENTS.md` of every directory in the scoped set, and of each parent
   directory on the way there.
3. The code in the scoped set and what it depends on, read directly. Find it
   by searching the file names and the text of the scoped set. Read the
   functions the unit will touch whole, top to bottom, with their callers,
   their tests, and the parts of each dependency the unit will call. A summary
   of code, your own or a helper's, is a map and not evidence: a claim from it
   enters the report only after you have read it in the tree at a `path:line`.
4. The history of the scoped paths: `git log --oneline -- <paths>`, and the
   diffs of the commits that introduced or last changed the functions the
   unit will touch, so that you know why each piece the unit meets has its
   shape.
5. Plans in flight: every plan in the plans folder whose item is still
   open, as "What is in flight" below names them, for work the unit would
   collide with or build on.
6. Memory: any recalled note about this repository that bears on the unit,
   verified against the tree before you rely on it.

The seed hands a question to a subagent only as the step `scouts` says:
where something is, how a mechanism outside the scoped set works, or whether
something holds at every site of a large set. Run that step before the first
such question goes out. `kt-codebase-analysis` builds an understanding for
the owner to read, and a stage runs it only when the owner asks for it. A
scout's answer and that skill's summary are both maps, as step 3 says, so
the seed still reads in the order above.

When sources disagree, the tree wins over any document for what exists
today, and an `owner` claim wins over an `agent` claim for what should
exist. Between two `agent` claims, or between an `agent` claim and the
unit's description, there is no precedence. Every disagreement is drift,
and drift is a question in the challenge round, with both readings and
their paths. It is not resolved by assumption, nor by picking the newer
document.

Look actively for: settled decisions the unit must honor; a document whose
content moves next to the code the unit creates, where the instruction
files have such a rule; known gaps in the dependencies the unit will call;
what the existing tests and fixtures already pin; each note in the tree
that opens with "Temporary:", with whether the condition it names now
holds; and anything in the unit's description that contradicts a settled
decision.

## The values the unit rests on

Every later stage rests on a few values of the repository. The report's
Where section shows each with its source, so that a wrong reading meets the
owner before any plan is written. Where the owner invoked a skill for the
unit, open it by its name first and read what it says of each value
below. Run none of its steps, because the stages hand them one at a
time. Gather them now:

- The skill the owner invoked ({{invoked}}), and which skill takes each
  step, in the order of "Handing a step to a skill" below, with the local
  note's step skills before katai's defaults.
- The checkout, main or linked, and `owner:` own or shared, as the frame,
  the text printed above the first step, says.
- The base: the `base:` value, or a base the instruction files name for
  this work.
- The merge style: the skill the owner invoked or the instruction files,
  else the `merge style:` value ("Branches and commits", in the step
  `challenge`).
- The merge rule: the skill the owner invoked, the instruction files or the
  local note. Where none gives it, it is a value asked once ("The values
  asked once"), and the `host rule:` value and the `ci:` value give its
  recommendation.
- The forms of the names: the skill the owner invoked, the `recent:`
  values, the instruction files, the local note, and the skill that covers
  the tracker ("Names", in the step `shape`).
- The folder: whether the local note says that `.katai/` goes into the
  tracked `.gitignore`, for the Proposed commits of the report.
- The tracker and how items are made: the skill that covers it, or the
  tracker evidence ("The tracker" below).
- CI: the `ci:` value, or the skill that covers CI.
- The checks each commit runs ("Branches and commits", in the step
  `challenge`). Under a fast-forward or a merge commit they are the build,
  lint and test commands the instruction files name. Under a squash they are
  what the instruction files name to run for a change, such as a format
  command or a build of the touched code, and that may be nothing at all.
  Where the instruction files name no command, under either style, this value
  has no source.
- The release lines: each `release candidates:` value, and what the
  instruction files or a covering skill say about it.
- The pull request body: what "Branches and commits", in the step `challenge`,
  says it holds, from the first source of its list that names one. Where none
  does, the body is empty.
- The reviewer: the one the instruction files name, else the one the skill
  that covers pull requests names. Where neither names one, the
  `approvals:` value is history's answer, for the challenge round.
- The kinds of test the repository has, as `{{standards}}/tests.md` draws
  them: for each of unit, integration and end-to-end, where its
  tests live, the command that runs them and how a live system reaches
  them, each from an instruction file or from the tree. A kind the tree
  does not show is reported as absent, and the unit tests with the kinds
  that are there.
- How the language spells the standards: the library that draws test
  inputs and the lint that carries rules for code, from the dependency
  manifest and the lint configuration.
- Where the repository keeps its rules for comments, code and tests: the
  instruction file, the document or the decision records that hold them,
  each at `path:line`. The plan stage, which reads the rule files of the
  standards, holds these rules against them.
- Who outside the repository uses its code: what the instruction files, a
  release or a package manifest show. It is asked only where a row of the
  report's table would end or keep a public piece.
- For each existing item: the item, and the skill that read it.

Each value has a source: a value the step script read, an instruction file
at `path:line`, or the skill that supplied it. A value that has none of these
is asked once, in the challenge round.

## The orientation the root file lacks

Read the root instruction file ("Where a fact goes", in the step
`challenge`) for the
layout, the build, lint and test commands, the conventions of the code in
the scoped set, and who outside the repository uses its code. For each of
these that the file says nothing about, gather it from the tree: the layout
in a few lines, each command with the file that names it, each convention
with a path that shows it, and each outside consumer with the tag, the
manifest or the document that shows it. Gather
nothing where the local note says that the root file takes no orientation,
and nothing that a plan in flight already adds. The report lists the
orientation, and the plan stage lands it. The orientation holds nothing of
the workflow and nothing of katai. A rule of a skill the owner invoked,
such as its forms of names, is no convention of the repository and stays
out, because the next unit may run without that skill.

## What the step script read

What is in flight:

{{in_flight}}

The leftovers, which stay out of the report, and which the reply after the
report names:

{{leftovers}}

The values of the repository, each as `label: value`:

{{values}}

The local note, at {{note_path}}:

{{note_text}}
