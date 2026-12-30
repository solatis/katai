# 0021. In every repository, a folder's `AGENTS.md` is an index, and the `README.md` beside it holds its rules and reasons

Date: 2026-12-24

## Context

- The `AGENTS.md` of a part of katai's own repository, which is a folder that
  the layout in the root `AGENTS.md` lists, held the table of all files of the
  part and its rules and reasons. That of `crates/katai/` had grown to 76 KB
  on 2026-12-24. Each task in the crate paid for all of it, and no row said
  when to open a file.
- The owner asked for an index "with clear trigger clauses", which say for
  which task to open a file, and for a README with what concerns the folder
  (owner, 2026-12-24).
- The first katai had such a rule for the repositories that it works in. The
  owner said that katai "should, by default, treat all projects equally"
  (owner, 2026-12-27).
- Each agent was run once in a scratch repository on 2026-12-24. An agent
  loads a file when its program puts the text before the model without a
  request, and it opens a file when the model asks for it. Claude Code
  2.1.357 loaded the `AGENTS.md` of a subfolder when it read a file there.
  Codex 0.178.0 did not. Given a task in that subfolder, both opened the
  `AGENTS.md` and the README that it names.

## Decision

- **The rule holds in every repository that katai works in**, katai's own
  included, and all are treated alike (owner, 2026-12-27).
- **The repository's own strategy wins.** Where a document of the repository
  says where its documents live, that holds, whichever document it is
  ([0019](0019-a-setting-has-a-scope.md)). Where none does, the first plan of
  a unit proposes such a strategy, with this rule. A repository that wants
  none says so in its own documents or in its local note, the file in which
  katai keeps the owner's answers on how they work there.
- **`AGENTS.md` is an index.** It holds one sentence on what the folder
  is, a table with the columns `File`, `What` and `When to open`, and the
  commands that are run for this folder alone (owner, 2026-12-24). Where the
  repository keeps its instructions under another file name, the index has
  that name.
- **`README.md` holds the instructions, invariants, reasons and departures
  that the code does not show.** It exists only where there are any
  (owner, 2026-12-24).
- **An instruction in a README is complete without its record**, and links
  the record by its number (owner, 2026-12-24).
- **Every folder is encouraged to have an `AGENTS.md`, and none is required
  to.** This holds for a folder with a single file too: "that keeps the
  logic simple" (owner, 2026-12-24). A change adds one where it creates the
  folder, where it gives the folder a README with rules, and where it works in
  a folder while other folders of the repository have an index.
- **Where a subfolder has no index, the nearest index above it lists its
  files.**
- **A subfolder that holds only the tests of a listed file gets no row
  where it has an index of its own** (owner, 2026-12-24). Its name is that
  of the file.
- **A session is told to open the index and the README.** Codex loads no
  `AGENTS.md` of a subfolder by itself, and no run showed that an agent loads
  a README. Each step of a stage that needs the two files names them, and
  [the stages document](../stages.md) says which steps read and keep them. In
  katai's own repository the root `AGENTS.md` says it too.
- **A `README.md` of a folder counts as an instruction file.** A departure
  from the standards stands there, also one that concerns a single file.
- **The index has a row for the README**, which names the changes that its
  rules bind.
- **The root and the documentation folder are outside the rule.** Their
  `AGENTS.md` also holds rules that every reader there needs, and the root
  `README.md` is for owners or users.
- **Two more kinds of folder keep their rules in `AGENTS.md`.** One is a
  folder whose `README.md` is for the users of the project, such as the public
  page of a package. The other is a folder whose `AGENTS.md` holds its rules
  already, and a new rule joins them.
- **The linter compares an index with its folder**, and reports a row without
  a file and a file without a row.
- The rule itself stands in `knowledge.md` of the standards. It also stands in
  the root `AGENTS.md` of katai's own repository, "Where each kind of
  knowledge lives", as long as the sessions that work there do not load the
  standards.

## Rejected alternatives

- **The rule for katai's own repository alone.** Rejected by the owner's
  decision to treat all projects equally (owner, 2026-12-27).
- **A question about whose the repository is**, with the rule only in the
  owner's own ones. Rejected by the owner, by the same words.
- **`AGENTS.md` as the name of the index everywhere.** Rejected: an agent that
  reads another name never finds the index, and two instruction files side by
  side drift.
- **Rules and reasons in `AGENTS.md`.** Rejected by the owner: every task
  pays for them.
- **A README that repeats a record's reasoning and links nothing.**
  Rejected: nobody finds the copy when the record changes.
- **A README with a bare instruction and a link.** Rejected: the reader
  cannot tell an exception from a breach.
- **An `AGENTS.md` required in each folder, or only in a folder with
  several files.** Rejected by the owner.
- **One rule for all folders, the root and the documentation folder
  included.** Rejected: the root `README.md` cannot serve both owners and
  agents, and every reader of the root and of the documentation folder needs
  the rules there.
- **The rules in the `README.md` also where that is the public page of a
  package.** Rejected: a rule for those who change the code does not belong on
  a page that a package registry publishes.
- **Relying on the agent to load the files.** Rejected: Codex does not.
- **Departures that stay in `AGENTS.md` or go into a comment.** Rejected:
  the first makes the index hold rules, and the audit, the stages' check of
  a change against the standards, takes no departure from a comment.
- **A fixed sentence on the README below each table.** Rejected: it cannot
  say for which tasks the rules matter.
- **A row for a subfolder without an index, and none for its files.**
  Rejected: the files are then listed nowhere.
- **`What it holds` as the name of the second column**, as in the tables of
  the root and of `doc/`. Rejected: it departs from the request, which
  names the three columns.

## Consequences

- An instruction with a record stands in two places. Whoever changes the
  record has to search for its number, and no check fails where they do
  not.
- Until the linter is built, only a review finds a row for a missing file, or
  a file without a row.
- Whoever adds an index to a subfolder moves the rows of its files out of
  the index above it.
- A reader opens one more file to reach a rule.
- A repository without a strategy gets a commit with the proposal of one in
  its first unit. Two units that run beside each other can both propose it.
