## Report, then plan

Write exactly these sections into the report, in this order. Every value,
candidate, decision and code claim carries its source, for example
`merge style:`, `doc/architecture.md` or `<path>:42-46`. A claim without a
source is not made. Do not summarize the documents; report only what the
unit must honor. The plan stage may run in a cleared session or another
checkout and reads this report from disk as its whole input, so the report
says everything the plans need.

Each section is a markdown heading, `# Name`, on a line of its own with a
blank line before and after it. Sections carry no numbers. A numbered list
appears only where a section asks for one, and it starts at 1. The
Candidates section belongs to `kt-start-next` only. When its step did not
run in this seed, it is omitted, not written as "none". The
Orientation section is omitted the same way where the seed gathered none.

- `# Where` -- The section has no line for the unit's slug, because the
  report's folder, {{unit_folder}}, names its unit. First the `invoked:`
  line, the skill the owner invoked or `none`, with the owner's words as
  its source, and the `steps:` line, the skill that takes each step or
  `none`, in the form of the plans' `Steps:` line, as
  `steps: tracker <skill | none>, pull requests <skill>, CI <skill | none>, merge <skill>`.
  Then one line per value the unit
  rests on ("The values the unit rests on", in the context step), with its
  source: a value of the repository state, an instruction file at `path:line`,
  the skill that supplied it, or `settled by owner, <date>` for a value asked
  once. The milestone this seed closed, if any, is a line here with its
  evidence.
- `# Candidates` (`kt-start-next` only) -- a table, one row per candidate, in
  the order they were offered:
  `| candidate | source (path or ticket) | tree check (landed / blocked / ready / not read) | verdict |`
  A candidate that the owner did not pick from a list of existing tickets is
  `not read`.
- `# Brief` -- prose for the owner to read, at most 200 words, no tables,
  no paths: the one section whose claims the sections below evidence
  instead of carrying paths themselves. Three paragraphs: what the unit is
  and what is true when its work items are merged; how it will be done, the
  end state in plain words, naming each piece it ends or merges and each
  piece it leaves beside the new code; how it fits the milestone's goals
  where there is one and what is in flight, why it comes now, and which
  features it leaves for later. Written for a reader who has not opened the
  sources.
- `# Work items` -- one block per work item, in landing order:

  ```
  <n>. <Ticket title>   (<ticket> existing, or "new", or "no ticket")
       slug: <slug>   branch: <branch>   base: <base> | <branch it stacks on>
       PR title: <PR title>
       <one line: what the work item delivers>
  ```

  Each branch name was checked free in this clone and on origin, as
  "Names", in the step `shape`, says. Where a name carries the key of a
  ticket that does not exist yet, the key's place stays open.

- `# Decisions` -- a numbered list, one entry per design choice and per
  constraint of Shape each work item that binds no piece, one to three lines
  each: the work items it applies to, the choice or the constraint, the
  alternative it beats where there is one, the reason, its provenance
  (owner, tree or agent), and `settled by <path>` (an `owner` or `tree`
  source), `settled by owner,
<date>` (the challenge round) or `proposal`. A verdict about an existing
  piece is its row in Existing pieces and no entry here. Write "none" if the
  unit leaves no choice to make.
- `# Existing pieces` -- per work item, under its slug: the end state in plain
  sentences, then the table of `{{standards}}/code.md`, "The pieces a
  change meets", with
  its "Called on their contract:" and "Searched:" lines. Below them, one
  line per other file, package or directory in the scoped set, with what
  the unit does there. A plan stage in a cleared session reads this in
  place of the context load, so it names every piece and every file a plan
  will name.
- `# Orientation` -- what "The orientation the root file lacks", in the
  context step, gathered: the file it goes into, or a new root `AGENTS.md`, then
  one fact per line, in the words it will have there, each with the path it
  comes from.
- `# Open questions` -- a numbered list of everything the unit's tickets or
  sources contradict or leave open, every stale entry or gap the survey
  found, every choice Shape each work item found was not yours to make, every
  question the owner deferred, each "Temporary:" note whose condition now
  holds. Resolve none by assumption. Before it writes the plans, the plan
  stage asks the owner each entry that it cannot settle as a proposal, and
  makes every other entry a proposal row of a plan. Write "none" if there
  are none.

- `# Proposed commits` -- per work item, under its slug, numbered commit
  subjects in the commit form of "Names", in the order you would land them:
  the outline the plan will refine. Where the local note says that `.katai/`
  goes into `.gitignore`, the tracked `.gitignore` lacks that line and no
  plan in flight adds it, the first work item's list opens with a `chore`
  commit that adds it. Without the last condition, two units seeded before
  the first one merges would both add the line. Where the Orientation
  section exists, the first work item's list goes on with the `docs` commit
  that lands the orientation.

Here is an example of a Where section:

```
invoked: none -- kt-start names no way of working
steps: tracker none, pull requests kt-github, CI none, merge kt-github
checkout: linked worktree, main checkout /src/widget -- checkout:
owner: shared -- owner:
base: main -- base:
merge style: squash -- merge style:
names: branch ab-<n>/<slug>, PR title "AB-<n> - <title>" -- recent: #812, #809, #806
tracker: AB keys, no skill covers it; the owner makes each ticket, settled by owner, 2026-03-02
checks per commit: make fmt -- AGENTS.md:14
CI: github-actions, ci.yml -- ci:
release-2.x: never, settled by owner, 2026-03-02
reviewer: none, settled by owner, 2026-03-02
```

A value asked once carries `settled by owner, <date>` as its source, as
the `release-2.x:` and `reviewer:` lines show.

## The two writes

1. The seed report. Write it to `{{unit_folder}}/seed.md`, with
   `Status: seeded` and `Seeded: <today>` as its first two lines, then a
   blank line and the sections. The plan stage changes the status to
   `planned` when the owner approves the plans. The step script created the
   unit's folder when it printed this step for the first time. A resumed
   run, or a reshape after the report, prints this step again, and it names
   the same folder, so the report goes into the folder the run claimed.
2. The answers to the values asked once, which the challenge round wrote
   into the local note as they came, at {{note_path}}, also when this
   session runs in a linked worktree. Where the note lay at the earlier
   place, its move to that path came first.

Nothing else is written. The orientation waits in the report for the plan
stage, which lands it through a commit.

Correct: the brief says the server stamps the receive time on each event
before it appends the event to the log, so a client with a wrong clock
cannot reorder the log. It names trusting the client's timestamp as the
alternative and says why it lost, and the decision entry repeats the choice
with what settles it.

Incorrect: the brief says "add event ingestion, 2 work items, 11 commits", and
the owner learns what ingestion does from the commit subjects. Or: the
session runs in a linked worktree, and the answer about a release line goes
to the worktree's own `.katai/AGENTS.md`, where no later seed reads it.
Or: the orientation names the unit's folder and the local note, so the root
`AGENTS.md` that other people read tells them about katai.
