## Report, then plan

Write exactly these sections into the report, in this order. Every value,
candidate, decision and code claim carries its source, for example
`merge style:`, `doc/architecture.md` or `<path>:42-46`; a claim without a
source is not made. Do not summarize the documents; report only what the
unit must honor. The plan stage may run in a cleared session or another
checkout and reads this report from disk as its whole input, so the report
says everything the plans need.

Each section is a markdown heading, `# Name`, on a line of its own with a
blank line before and after it. Sections carry no numbers. A numbered list
appears only where a section asks for one, and it starts at 1. The
Candidates section belongs to `kt-start-next` only; when its step did
not run in this seed, it is omitted, not written as "none". The
Orientation section is omitted the same way where the seed gathered none.

- `# Where` -- first, one line naming the unit's slug, which names this report
  and fills the plans' `Unit:` line. Then the `invoked:` line, the skill the
  owner invoked or `none`, with the owner's words as its source, and the
  `steps:` line, the skill that takes each step or `none`, in the form of the
  plans' `Steps:` line, as
  `steps: tracker <skill | none>, pull requests <skill>, CI <skill | none>, merge <skill>`.
  Then one line per value the unit
  rests on ("The values the unit rests on", in the context step), with its
  source: a value the step script read, an instruction file at `path:line`,
  the skill that supplied it, or `settled by owner, <date>` for a value asked
  once. The milestone this seed closed, if any, is a line here with its
  evidence.
- `# Candidates` (`kt-start-next` only) -- a table, one row per candidate, in
  the order they were offered:
  `| candidate | source (path or item) | tree check (landed / blocked / ready / not read) | verdict |`
  A candidate that the owner did not pick from a list of existing items is
  `not read`.
- `# Brief` -- prose for the owner to read, at most 200 words, no tables,
  no paths: the one section whose claims the sections below evidence
  instead of carrying paths themselves. Three paragraphs: what the unit is
  and what is true when its issues are merged; how it will be done, the end
  state in plain words, naming each piece it ends or merges and each piece
  it leaves beside the new code; how it fits the milestone's goals where
  there is one and what is in flight, why it comes now, and which features
  it leaves for later. Written for a reader who has not opened the sources.
- `# Issues` -- one block per issue, in landing order:

  ```
  <n>. <Item title>   (<item> existing, or "new", or "no item")
       slug: <slug>   branch: <branch>   base: <base> | <branch it stacks on>
       PR title: <PR title>
       <one line: what the issue delivers>
  ```

  Each branch name was checked free in this clone and on origin, as
  "Names", in the step `shape`, says. Where a name carries the key of an item
  that does not exist yet, the key's place stays open.

- `# Decisions` -- a numbered list, one entry per design choice and per
  constraint of Shape each issue that binds no piece, one to three lines each:
  the issues it applies to, the choice or the constraint, the alternative it
  beats where there is one, the reason, its provenance (owner, tree or agent),
  and `settled by <path>` (an `owner` or `tree` source), `settled by owner,
<date>` (the challenge round) or `proposal`. A verdict about an existing
  piece is its row in Existing pieces and no entry here. Write "none" if the
  unit leaves no choice to make.
- `# Existing pieces` -- per issue, under its slug: the end state in plain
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
- `# Open questions` -- a numbered list of everything the unit's items or
  sources contradict or leave open, every stale entry or gap the survey
  found, every choice Shape each issue found was not yours to make, every
  question the owner deferred, each "Temporary:" note whose condition now
  holds. Resolve none by assumption. The plan stage asks the owner each
  question that would make an issue materially different work before it
  writes the plans, and carries every other one into the plans with a
  recommendation. Write "none" if there are none.

- `# Proposed commits` -- per issue, under its slug, numbered commit
  subjects in the commit form of "Names", in the order you would land them:
  the outline the plan will refine. Where the local note says that `.katai/`
  goes into `.gitignore`, the tracked `.gitignore` lacks that line and no
  plan in flight adds it, the first issue's list opens with a `chore` commit
  that adds it. Without the last condition, two units seeded before the
  first one merges would both add the line. Where the Orientation section
  exists, the first issue's list goes on with the `docs` commit that lands
  the orientation. Each list closes with its Verify step, which is not
  counted as a commit.

A Where section, for example:

```
unit: upload-retries
invoked: none -- kt-start names no way of working
steps: tracker none, pull requests kt-github, CI none, merge kt-github
checkout: linked worktree, main checkout /src/widget -- checkout:
owner: shared -- owner:
base: main -- base:
merge style: squash -- merge style:
names: branch ab-<n>/<slug>, PR title "AB-<n> - <title>" -- recent: #812, #809, #806
tracker: AB keys, no skill covers it; the owner makes each item, settled by owner, 2026-03-02
checks per commit: make fmt -- AGENTS.md:14
CI: github-actions, ci.yml -- ci:
release-2.x: never, settled by owner, 2026-03-02
reviewer: none, settled by owner, 2026-03-02
```

## The two writes

1. The seed report. Write it to `{{plans_folder}}/{{unit}}-seed.md`. Create
   the folder with `mkdir -p` where it does not exist yet.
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

Incorrect: the brief says "add event ingestion, 2 issues, 11 commits", and
the owner learns what ingestion does from the commit subjects. Or: the
session runs in a linked worktree, and the answer about a release line goes
to the worktree's own `.katai/AGENTS.md`, where no later seed reads it.
Or: the orientation names the plans folder and the local note, so the root
`AGENTS.md` that other people read tells them about katai.

## The handoff

After the two writes, reply to the owner with the report's path, one line
per issue with its number, its title and its branch, and one line per kind
of leftover with its count and its names. The leftovers the step script
found:

{{leftovers}}

Then run this command in the same turn, and follow what it prints:

```
python3 "{{plan_script}}" open --unit {{unit}}
```

From there the plan stage's frame holds, and the seed's limits on what it
writes no longer apply. Where the handoff stops, such as when the session
ends before the plan stage's first step, `kt-start` with no argument lists
the report as waiting for `kt-plan`.
