# Load context

The `AGENTS.md` hierarchy is the map. The root file says which document
answers which question, and the `AGENTS.md` of a directory says what that
directory is and how to change it. Where the repository has no `AGENTS.md`,
the instruction files Claude Code loaded, the `README` and the layout of the
top folders are the map. Follow that map rather than a list kept here, so
that this skill stays correct as the repository changes.

First, scope. From the unit's issues and the structure of the repository as
its documents describe it, write down the set the unit touches:
directories, packages or modules, endpoints, config blocks, tests,
documents. This set decides what you read below; extend it when reading
reveals a dependency. Where the map and one search do not give the set,
`scouts.md` beside this file says which agent finds it.

Then read, in this order, skipping what the caller's survey already
covered:

1. The items: each existing item's title and body, and the description of
   its milestone where it has one. This is the tracker step of
   `kt:workflow`, "Handing a step to a skill". Where no skill takes it,
   read a GitHub issue with
   `gh issue view <n> --json number,title,body,state,milestone,comments`.
   An item that neither can read is a question to the owner: its title and
   what it asks for.
2. The documents the map routes the unit's subject to, whole.
3. The `AGENTS.md` of every directory in the scoped set, and of each parent
   directory on the way there.
4. The code in the scoped set and what it depends on, read directly. Find
   it with Grep and Glob from the scoped set. Read the functions the unit
   will touch whole, top to bottom, with their callers, their tests, and the
   parts of each dependency the unit will call. A summary of code, your own
   or a helper's, is a map and not evidence: a claim from it enters the
   report only after you have read it in the tree at a `path:line`.
5. The history of the scoped paths: `git log --oneline -- <paths>`, and the
   diffs of the commits that introduced or last changed the functions the
   unit will touch, so that you know why each piece the unit meets has its
   shape.
6. Plans in flight: every plan in the plans folder whose item is still
   open, as the `plan:` lines name them, for work the unit would collide
   with or build on.
7. Memory: any recalled note about this repository that bears on the unit,
   verified against the tree before you rely on it.

The seed hands a question to an agent only as `scouts.md` says: where
something is, how a mechanism outside the scoped set works, or whether
something holds at every site of a large set. Read `scouts.md` before the
first such question goes out. `kt:codebase-analysis` builds an understanding
for the owner to read, and a stage runs it only when the owner asks for it.
A scout's answer and that skill's summary are both maps, as step 4 says, so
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
unit, load it through the Skill tool first and read what it says of each
value below. Run none of its steps, because the stages hand them one at a
time. Gather them now:

- The skill the owner invoked, or none, and which skill takes each step,
  in the order of `kt:workflow`, "Handing a step to a skill", with the
  local note's step skills before katai's defaults.
- The checkout, main or linked, and `owner:` own or shared (`kt:workflow`,
  "Own and shared").
- The base: the `base:` line, or a base the instruction files name for
  this work.
- The merge style: the skill the owner invoked or the instruction files,
  else the `merge style:` line (`kt:workflow`, "Branches and commits").
- The forms of the names: the skill the owner invoked, the `recent:` lines,
  the instruction files, the local note, and the skill that covers the
  tracker (`kt:workflow`, "Names").
- The folder: whether the local note says that `.katai/` goes into the
  tracked `.gitignore`, for the Proposed commits of `report.md`.
- The tracker and how items are made: the skill that covers it, or the
  tracker evidence (`kt:workflow`, "The tracker").
- CI: the `ci:` line, or the skill that covers CI.
- The checks each commit runs (`kt:workflow`, "Branches and commits").
  Under a fast-forward they are the build, lint and test commands the
  instruction files name. Under a squash they are what the instruction
  files name to run for a change, such as a format command or a build of
  the touched code, and that may be nothing at all. Where the instruction
  files name no command, under either style, this value has no source.
- The release lines: each `release candidates:` line, and what the
  instruction files or a covering skill say about it.
- The pull request body: what `kt:workflow`, "Branches and commits", says
  it holds, from the first source of its list that names one. Where none
  does, the body is empty.
- The reviewer: the one the instruction files name, else the one the skill
  that covers pull requests names. Where neither names one, the `approvals:`
  line is history's answer, for the challenge round.
- The kinds of test the repository has, as `tests.md` of `kt:standards`
  draws them: for each of unit, integration and end-to-end, where its
  tests live, the command that runs them and how a live system reaches
  them, each from an instruction file or from the tree. A kind the tree
  does not show is reported as absent, and the unit tests with the kinds
  that are there.
- How the language spells the standards: the library that draws test
  inputs and the lint that carries rules for code, from the dependency
  manifest and the lint configuration.
- Where the repository keeps its rules for comments, code and tests: the
  instruction file, the document or the decision records that hold them,
  each at `path:line`. The plan stage, which reads the rule files of
  `kt:standards`, holds these rules against them.
- Who outside the repository uses its code: what the instruction files, a
  release or a package manifest show. It is asked only where a row of the
  report's table would end or keep a public piece.
- For each existing item: the item, and the skill that read it.

Each value has a source: a printed line, an instruction file at
`path:line`, or the skill that supplied it. A value that has none of these
is asked once, in the challenge round (`challenge.md`).

## The orientation the root file lacks

Read the root instruction file (`kt:workflow`, "Where a fact goes") for the
layout, the build, lint and test commands, the conventions of the code in
the scoped set, and who outside the repository uses its code. For each of
these that the file says nothing about, gather it from the tree: the layout
in a few lines, each command with the file that names it, each convention
with a path that shows it, and each outside consumer with the tag, the
manifest or the document that shows it. Gather
nothing where the local note says that the root file takes no orientation,
and nothing that a plan in flight already adds. `report.md` lists the
orientation, and the plan stage lands it. The orientation holds nothing of
the workflow and nothing of katai. A rule of a skill the owner invoked,
such as its forms of names, is no convention of the repository and stays
out, because the next unit may run without that skill.
