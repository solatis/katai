# Names and facts

Temporary: the frame and the steps of each stage skill replace this file. It
goes when no `SKILL.md` under `skills/` names `kt:workflow`.

`SKILL.md` beside this file is the katai workflow, and the three sections
below belong to it. The seed and the plan stage read them, and any other
stage reads them before it writes a workflow fact.

## Names

Names are fixed once, in the seed report, and copied verbatim afterwards;
they are never retyped or reworded. A session without the seed report reads
them from the plan's header lines.

Their forms come from the repository. Read them from the `recent:` lines,
which show the head branch and the title of the last merged pull requests,
from the owner's instructions, and from the skill that covers the tracker
where one does. A form the owner's instructions name wins over history. A
form that neither shows takes the default below. History does not change
the commit form, because the `recent:` lines show no commit of a branch:
the commit form is the one the owner's instructions name, else the
default. Where the owner invoked a skill for the unit, its forms win over
all of these, also for commits, and the seed loads it to read them.

| Name       | Default form                                        | Example                                  |
| ---------- | --------------------------------------------------- | ---------------------------------------- |
| Unit slug  | kebab-case, 2 to 5 words                            | `upload-retries`                         |
| Issue slug | kebab-case, 2 to 5 words, unique among the branches | `upload-retries`                         |
| Item title | imperative or noun phrase, capitalized, no period   | `Retry failed uploads`                   |
| Branch     | the issue's slug, no prefix                         | `upload-retries`                         |
| PR title   | `type(scope): subject`, one line                    | `feat(uploader): retry failed uploads`   |
| Commit     | `type(scope): subject`, one line, no body           | `feat(uploader): add a backoff schedule` |

- A unit of one issue takes the issue's slug as its own.
- Where a form carries the item's key, such as a branch `ab-<n>/<slug>` and
  a title `AB-<n> - <title>`, and the item does not exist yet, the seed
  report leaves the key's place open, as `ab-<n>/upload-retries`. The plan
  stage fills it in when it makes the item, and nothing else of the name
  changes.
- An existing item keeps its own title. Its branch takes the issue's slug in
  the branch form, as `ab-123/upload-retries`, even where the item has
  branches of its own already.
- A branch name is free only where neither this clone nor origin has it:
  `git show-ref --heads <name>` and `git ls-remote --heads origin <name>`
  both print nothing. Where the key's place is still open, run both on the
  slug alone; they match the end of a branch name, so they find the slug
  under any key. A name that is taken gets another slug.

Correct: the `recent:` lines show `#812 ab-4410/upload-timeout "AB-4410 -
Upload timeout"` and four more of that shape, and no instruction names a
form. The seed report names the branch `ab-<n>/upload-retries` and the PR
title `AB-<n> - Retry failed uploads`, and the plan stage puts the new
item's number in both.

Incorrect: the same history, and the seed report names the branch
`upload-retries` and the PR title `feat(uploader): retry failed uploads`,
because those are the defaults.

## Where a fact goes

What a stage learns goes to one place by its kind, the same where own and
where shared:

- A workflow fact goes into the local note: the tracker and how items are
  made, the milestones, where candidates come from, the base, the merge
  style, the release lines and the merges each takes, the reviewer, the
  checks each commit runs, the forms of names, which of the owner's skills
  takes each step here, whether `.katai/` goes into `.gitignore`, and a
  departure from a default of the workflow, such as another commit form.
  Every answer of the owner to a value asked once is a workflow fact, except
  the answer to a conflict with a rule of `kt:standards`, which goes where
  the owner rules. The stage that gets the answer writes it at once, as one
  plain sentence, a "no" included, so that the next unit's seed reads it,
  also while this unit is in plan or build. A stage writes no workflow fact
  into a tracked file, so nothing of the workflow reaches a file other
  people keep.
- Code orientation goes into the root instruction file: the tracked root
  `AGENTS.md`, or the tracked root `CLAUDE.md` where the repository has
  that and no `AGENTS.md`. It is what any person or coding assistant needs
  to work in the code: the layout, the build, lint and test commands, the
  conventions of the code, and what code outside the repository uses of
  it. The seed gathers what the file lacks from
  the tree, and the unit's first plan lands it in a `docs` commit of its
  pull request, which the owner and the repository's other reviewers see.
  Where the repository has no such file, the commit proposes a root
  `AGENTS.md`. The owner may drop the commit at the plan review, and the
  drop is a workflow fact, so no later unit proposes it again. Orientation
  names nothing of katai: no stage, plan or local note, no workflow fact,
  and no sentence that asks anyone to use katai or a coding assistant, or
  to keep items or milestones through one. A seed that runs before the
  commit lands reads the code from the tree, as every seed does, and finds
  the commit in the plan in flight, so it gathers nothing twice.
- A lesson goes into the lessons folder only ("Lessons and rule changes").
- A rule of a skill the owner invoked stays in the seed report and the
  plans, because the next unit may run without that skill. So does the
  skill that takes a step for one unit, on its `steps:` line.

## The local note

The local note is `<main checkout>/.katai/AGENTS.md`, where the main
checkout is the path the `checkout:` line names. The line `.katai/` in
`<main checkout>/.git/info/exclude` keeps the folder out of `git status` in
the main checkout and in each of its linked worktrees. A linked worktree
has no `.git/info` of its own, so the line always goes into the main
checkout's file. The script asks git whether it ignores the note, so a line
in the tracked `.gitignore`, the global excludes and the line
`.katai/AGENTS.md` count too.

Where the repository has no note, the seed's project seed writes the first
one. There `repo_state.py --note` ends with the line
`project seed: required`, and the first `/kt:start` or `/kt:start-next`
seeds the project and nothing else (`kt:workflow`, "What the stage
printed"). The project seed adds the exclude line before it writes the
note. It also asks
whether `.katai/` goes into the tracked `.gitignore` as well, and writes
the answer as a sentence of the note. Where the note says that it does, the
next unit's first pull request adds the line in a commit of its own, as
`report.md` of `kt:seed` says.

The note is small: each sentence in it is a workflow fact ("Where a fact
goes"), which a stage wrote down from the owner's answer or the owner wrote
in. A stage that writes it appends one sentence per answer, creates the
file and its folder where they are missing, and adds the exclude line where
the script printed `local note: none` or `excluded no`.

Only the seed reads the note. `/kt:start` and `/kt:start-next` print its
text after the `local note:` line, and every other stage prints that line
alone. The seed carries each fact of the note that the unit rests on into
the Where section of its report, with `local note` as its source, and the
plan stage carries them into the plans' header lines (`kt:workflow`,
"Plans"). Claude Code loads no file in `.katai/`, so the note reaches no
other stage. A later stage that writes the note reads the file to append
to it, and takes no value from it.

Where the line reads `local note: none (earlier note at <path>)`, the note
is still at `<main checkout>/.claude/AGENTS.md`, where an earlier version
of katai kept it. The seed reads the printed text as the note, moves the
file to `.katai/AGENTS.md` before it writes anything else, and in the
exclude file replaces the line `.claude/AGENTS.md` with `.katai/`, or
adds that line where the old one is missing. The seed then asks what the
moved note lacks in the unit's own challenge round, from "The values asked
once", and runs no project seed.
