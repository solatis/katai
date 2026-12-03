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
  the answer to a conflict with a rule of the standards, which goes where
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
- A lesson goes into the lessons folder only, the folder beside the plans
  folder, outside every checkout, where the postmortem stage writes the
  record of each unit's lessons.
- A rule of a skill the owner invoked stays in the seed report and the
  plans, because the next unit may run without that skill. So does the
  skill that takes a step for one unit, on its `steps:` line.

## The local note

The local note is `<main checkout>/.katai/AGENTS.md`, here {{note_path}}. The
line `.katai/` in `<main checkout>/.git/info/exclude` keeps the folder out of
`git status` in the main checkout and in each of its linked worktrees. A
linked worktree has no `.git/info` of its own, so the line always goes into
the main checkout's file. The step script asks git whether it ignores the
note, so a line in the tracked `.gitignore`, the global excludes and the line
`.katai/AGENTS.md` count too.

Where the repository has no note, the project seed writes the first one:
the first `kt-start` or `kt-start-next` in the repository seeds the project
and nothing else. The project seed adds the exclude line before it writes
the note. It also asks whether `.katai/` goes into the tracked `.gitignore`
as well, and writes the answer as a sentence of the note. Where the note
says that it does, the next unit's first pull request adds the line in a
commit of its own, as the report says.

The note is small: each sentence in it is a workflow fact ("Where a fact
goes"), which a stage wrote down from the owner's answer or the owner wrote
in. A stage that writes it appends one sentence per answer, creates the
file and its folder where they are missing, and adds the exclude line where
the step script found no note, or found that git does not ignore it.

Only the seed reads the note. The context step of this stage shows its text,
and no other stage does. The seed carries each fact of the note that the unit
rests on into the Where section of its report, with `local note` as its
source, and the plan stage carries them into the plans' header lines. No agent
loads a file in `.katai/`, so the note reaches no other stage. A later stage
that writes the note reads the file to append to it, and takes no value from
it.
