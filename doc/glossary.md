# The words of katai

For a thing of git, katai uses git's word with git's meaning. The same holds
for the words of the code host, of Rust and of its libraries. Such a word is
listed here only where there was a choice between several that fit.

A word is listed where both of these hold:

- Someone who knows the field could get it wrong, because katai means something
  narrower by it or picked it among several words that fit.
- It is used in more than one place, such as two modules, or code and a document.

An entry has the word, where it holds, one sentence on what it means, an example,
and the words that are not used for it. "Everywhere" means the code, the
documents, the texts of the stages and what katai prints. "Checks" means the same
places, but only where they are about the checks of a plan or of a change, and "code"
means the code alone. A change that brings in
such a word, or replaces one, edits this file in the same commit
([0043](adr/0043-a-glossary-defines-the-words-that-can-be-got-wrong.md)).

`stages.md` defines the words that only the stages need, such as a restack and
the merge order, and they are not repeated here.

## The work and who does it

- **Owner** (everywhere): the person who installs katai, starts its server, types
  the skill of a stage in a session, and answers each question and approves each
  review on the web.
  - Example: the owner types `katai-start add paging to the feed`.
  - Not used: "person", and "user", which means a user of the program that the
    owner builds, or an account of the operating system.
- **Session** (everywhere): one conversation of a coding agent in a terminal.
  - Example: a conversation in Claude Code or in Codex, the two agents that katai
    serves.
- **Work unit**, in short **unit** (everywhere): the numbered container of one
  piece of work and its conversation, with the messages, the owner's replies, the
  event log, the files, and the work items that the owner chose to do in one go.
  - Example: unit 41 with three work items. A unit without one is a report that a
    session posts outside a stage, `setup` typed alone, or a seed without a brief.
  - Not used: "thread".
- **Work item** (everywhere): a piece of a unit that can be merged on its own, with
  one branch, one pull request and one plan.
  - Example: `page-cursor`, whose plan is `page-cursor-plan.md`.
- **Ticket** (everywhere): an entry in the repository's tracker, of which a work
  item has one or none.
  - Example: a GitHub issue.
- **Stage** (everywhere): one of setup, seed, plan, build, retrospective and merge,
  which runs as steps that katai prints into the session one at a time.
  - Example: the plan stage writes the plan of each work item.
- **Start** (everywhere): to make a run of a stage, or to take up the work on a work
  item.
  - Example: `katai work-item start`, and "started at 9e01d4a" in `katai status`.
  - Not used: "begin" and "open". A pull request is opened.
- **Merge** (everywhere): to bring a pull request, and with it its work item, into its
  base branch, also where that is a fast-forward.
  - Example: the step `merge-pull-request`.
  - Not used: "land".

## What the owner and a session exchange

- **Artifact** (everywhere): a file of any kind that a stage writes for its unit.
  - Example: the brief or a plan. Most are Markdown.
- **Message** (everywhere): one document that a session posts for the owner, which
  holds any mix of prose, code, diffs, figures, questions and proposals, and may ask
  for a decision.
  - Example: a review that asks for "Looks good". A stage posts its questions and its
    reviews as messages, and any session may post one outside a stage.
- **Reply** (everywhere): what the owner sends back on a message, which is picks,
  notes, comments on passages, a decision, and words of their own.
  - Example: "Looks good" with a comment on one passage.

## The repository

- **Worktree** (everywhere): the folder that holds the files of a branch or of a
  commit.
  - Example: the folder that `git worktree add` makes.
  - Not used: "checkout". To check a branch out is a verb.
- **Main worktree** (everywhere): the worktree that git lists first, which
  `git clone` or `git init` made.
  - Example: `.katai/config.yaml` lies in the main worktree.
  - Not used: "main checkout".
- **Reader worktree** (everywhere): a worktree at one commit and on no branch, which
  katai makes for the readers of a change.
  - Example: `page-cursor@9e01d4a`.
- **Base branch** (everywhere): the branch that a pull request goes into. The pull
  requests of a unit build on each other, and the base branch of the unit is that of
  the first one.
  - Example: the base branch of a work item can be the branch of the work item below
    it. The plan names it on the line `Base:`.

## The checks

- **Check** (checks): one question about a plan or about a change that a reader
  answers.
  - Example: the code audit, which asks where a change breaks the rules on code. For
    the code host, a check is what the host shows on a
    pull request, such as a run of the CI.
- **Reader** (checks): a subagent that reads something, such as a plan, a change or the
  owner's remarks, and reports what it found, and that changes no file of the
  repository.
  - Example: the auditor.
- **Task** (checks): the file that tells one reader what to check, with its input
  beside it. The input is a copy of the plan or of the diff, and for a follow-up read
  it is what changed since an earlier reader.
  - Example: `page-cursor-code-audit-task.md`. In the code of the server, a task is one
    of the async runtime.
- **Answer** (checks): what a reader hands in for its task.
  - Example: a file with three findings, or with the line `no findings`.
  - Not used: "reply", which is what the owner sends.
- **Finding** (checks): what a reader reports in its answer as wrong or as a question.
  Each has a number and is open until a line closes it. A claim of
  the plan or of the change that the reader tried to disprove and could not is no
  finding. It stands below the heading `## Notes` of the answer.
  - Example: "5 of 21 findings open".
  - Not used: "row", which is a line of a table, and "diagnostic", which is what the
    linter reports.

- **Initial reader** (checks): a reader of a check that has to run once for a plan or a
  change. Together the initial readers read all of it.
  - Example: the readers of the attack, of the two audits and of the cold reads.
- **Follow-up read** (checks): a check whose reader gets only what changed since an
  earlier reader.
  - Example: the read of the repairs, after the findings of the initial readers are
    closed.
- **Branch point** (checks): the commit at which the branch of a work item left the
  branches below it. The diff that a reader gets starts there.
  - Example: the last commit of the work item below, where that one got no commit since.
  - Not used: "fork point", which is the answer of one git command, and "base", which is
    a branch.

## The code

- **Context** (code): the values that something is given for one call and that do not
  change, where the word before it says who is given them.
  - Example: `StepContext` is given to a step.
- **Input** (code): what was read in order to compute a result, where the word before
  it says for what.
  - Example: a command makes its `CommandContext` from a `CommandInput`.
  - Not used: "context". The input is what a result is computed from, and here the
    context is that result.
