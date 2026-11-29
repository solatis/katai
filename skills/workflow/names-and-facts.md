# Names and facts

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

- In katai's default commit form, the type is one of feat, fix, chore,
  refactor, docs, test, perf, build and ci, and the subject is imperative
  and lowercase.
- A unit of one issue takes the issue's slug as its own.
- Where a stage names a commit by its type, such as a `docs` commit, it
  means a commit of that kind, written in the unit's commit form.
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
  checks each commit runs, and a departure from a default of the workflow,
  such as another commit form. Every answer of the owner to a value asked
  once is a workflow fact, except the answer to a conflict with a rule of
  `kt:standards`, which goes where the owner rules. The stage that gets the
  answer writes it at once, as one plain sentence, a "no" included, so
  that the next unit's seed reads it, also while this unit is in plan or
  build. A stage writes no workflow fact into a tracked file, so nothing of
  the workflow reaches a file other people keep.
- Code orientation goes into the root instruction file: the tracked root
  `AGENTS.md`, or the tracked root `CLAUDE.md` where the repository has
  that and no `AGENTS.md`. It is what any person or coding assistant needs
  to work in the code: the layout, the build, lint and test commands, and
  the conventions of the code. The seed gathers what the file lacks from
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
- Which skill takes a step, and a rule of a skill the owner invoked, stay
  in the seed report and the plans, because the next unit may run without
  that skill.

## The local note

The local note is `<main checkout>/.claude/AGENTS.md`, where the main
checkout is the path the `checkout:` line names. The line
`.claude/AGENTS.md` in `<main checkout>/.git/info/exclude` keeps it out of
`git status` in the main checkout and in each of its linked worktrees. A
linked worktree has no `.git/info` of its own, so the line always goes into
the main checkout's file.

The note is small: each sentence in it is a workflow fact ("Where a fact
goes"), which a stage wrote down from the owner's answer or the owner wrote
in. A stage that writes it appends one sentence per answer, creates the
file where it is missing, and adds the exclude line where the script
printed `local note: none` or `excluded no`.
