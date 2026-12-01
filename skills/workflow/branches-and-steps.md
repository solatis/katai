# Branches and steps

Temporary: the frame and the steps of each stage skill replace this file. It
goes when no `SKILL.md` under `skills/` names `kt:workflow`.

`SKILL.md` beside this file is the katai workflow, and the three sections
below belong to it. `/kt:start-next`, the seed and the plan, build and merge
stages read them.

## Branches and commits

- The base is the branch the `base:` line names, or a base the instruction
  files name for this work instead. Where `base:` reads `unknown` and no
  instruction file names one, ask the owner.
- A release line is a branch other than the base that takes some of the
  base's merges. The plan's `Lands on:` line names the release lines its
  change is carried to.
- Commits are small and each does one thing. A commit message takes the
  commit form of "Names". katai's default is one line,
  `type(scope): subject`: the type is one of feat, fix, chore, refactor,
  docs, test, perf, build and ci, the subject is imperative and lowercase,
  and there is no body.
- Where a stage names a commit by its type, such as a `docs` commit, it
  means a commit of that kind, written in the unit's commit form.
- The merge style is how the base takes a pull request: squash,
  fast-forward or merge commit. It is the style that a skill the owner
  invoked names, else the one the owner's instructions name, else the one
  the `merge style:` line prints. katai picks no style by itself. The seed
  finds the style this way, and each plan carries it on its `Merge style:`
  line, which is the style of the build and merge stages. The owner is
  asked for the style once in a repository, because the checks of each
  commit depend on it. Where no skill the owner invoked and no instruction
  names one, the project seed asks it, with the style that the
  `merge style:` line prints as its recommendation. A unit's seed whose
  note lacks the style asks it only where the line reads `unknown`. The
  seed writes the answer into the local note ("Where a fact goes", in
  `names-and-facts.md`). A later stage whose plan has no `Merge style:`
  line asks the same question, before the step that needs it, and writes
  the answer into the local note and into the plan's line.
- What a commit must pass depends on the merge style. Under a fast-forward
  or a merge commit, each commit builds and passes lint and tests on its
  own, because every commit lands on the base as it is. Under a squash, each
  commit runs what the instruction files name for a commit, which may be
  nothing, and the head of the pull request must be green in CI, because
  only one new commit reaches the base. The commands are the ones the
  instruction files name; where they name none, the seed asks the owner
  once, in the project seed or where the local note lacks them. Each plan
  carries them on its `Commit checks:` line, which the build and merge
  stages run.
- A pull request's body is empty, unless the first of these that names a
  body gives it: a skill the owner invoked, by its own rule; the
  repository's tracked instruction files or the local note; the owner's
  own configuration; the repository's pull-request template, such as
  `.github/pull_request_template.md`, filled in from the plan and the
  change, with a checklist item checked only where the change does what it
  says. An owner whose configuration names a body and who wants the
  template in one repository says so in its local note. The seed finds the
  body by this list, and each plan carries it on its `PR body:` line, which
  the build fills in. The body of the commit that a squash lands is empty
  unless the plan's `PR body:` line names a source other than the
  template.
- Never force-push a base or a release line. Shared history is reported,
  never rewritten. A feature branch is rebased and pushed with
  `--force-with-lease` only where a stage skill says so, and the owner's
  command that opened that stage is the request.

## The tracker

The tracker item of an issue is made by the plan stage, and only there,
as its tracker step ("Handing a step to a skill"). Where no skill takes
that step, the tracker evidence that the stage printed decides, in this
order:

1. Another tracker: `item keys:` shows keys such as `AB-<n>` in the branch
   names or titles of merged pull requests. Make no item yourself. How
   items are made here is a value asked once: the instruction files or the
   local note may say it, and otherwise the seed asks the owner, in the
   project seed or in a unit's challenge round, and the plan stage follows
   the answer.
2. GitHub issues: `milestones:` shows an open milestone, or `issues:` shows
   issues opened or closed in the last 90 days. The plan stage makes one
   GitHub issue per issue that has none.
3. No tracker: the evidence shows neither. No item is made, the plan is the
   item, and its `Item:` line says `none`.

katai creates a GitHub issue nowhere else, so that a wrong reading of the
tracker cannot create a stray item.

## Handing a step to a skill

A stage says what has to happen, and a skill may say how it happens. Four
steps can be handed over: the tracker, the pull requests, CI and the merge.
A stage text names each of these steps where it comes and refers here, and
at each one this holds:

"If a skill covers this repository's <tracker | pull requests | CI |
merge>, use it for this step. The stage keeps the order of the steps and
the gates; the skill supplies how the step is done."

A skill covers a step when the unit's steps line names it for that step:
the `steps:` line of the seed report, and after it the `Steps:` line of
each plan. A later stage reads that line and decides nothing again from
the skill descriptions. A skill the line names that this session does not
list is a stop; the owner decides.

Before that line exists, `/kt:start`, `/kt:start-next` and the seed decide
it once for the unit, and the seed report records it. One skill takes each
step, in this order:

1. A skill the owner invoked for the unit, by naming a way of working with
   the command that started it, as `/kt:start` reads the argument. The
   seed report's `invoked:` line and the plan's `Invoked:` line name it. It
   takes each step that its description covers, also a step that
   `kt:github` covers, because a skill the owner chose overrules a default
   of katai.
2. The skill the local note records for the step in this repository.
   Where the note records that no skill of the owner takes the step,
   katai's own way takes it: `kt:github` for the pull requests and the
   merge, and no skill for the tracker and CI. A step that the note says
   nothing about goes on to the next item.
3. `kt:github`, katai's own skill, for the pull requests and the merge in
   every repository.
4. For the tracker and CI, the skill whose description says that it does
   that kind of step for what this repository uses, as the printed lines
   show it: the tracker of the tracker evidence, or the CI of the `ci:`
   line. The seed puts the choice of that skill to the owner, also where
   one skill covers the step, as `challenge.md` of `kt:seed`, "The values
   asked once", says, and writes the answer into the local note.

Where the unit's skill for a step differs from the one the note records,
because the owner invoked a skill that covers the step or because the
session's listing does not hold the note's skill, the seed says so and asks
whether the note changes (`challenge.md` of `kt:seed`, "The values asked
once").

A stage loads the skill that takes a step through the Skill tool before the
first of its steps. It says which step it hands, and gives in words the
values that the seed report and the plan fixed for it, such as the item and
whether the unit made it, the title, the slug, the branch, the base, the
reviewer, the pull request and the lines the change lands on. The skill
uses them and makes none of its own. It needs to know no katai file,
header line or command, so the stage names none: it says "the branch
`upload-retries` onto `main`", not "the plan's `Branch:` and `Base:`".

`none` on the steps line means that no skill takes the step, and the stage
does it itself:

- The tracker, as "The tracker" says.
- CI, with `gh pr checks <n> --watch` in the background, where `ci:` names
  a CI.

The merge follows the merge stage's style file, and the skill that takes it
supplies the commands of that style.

Each stage names in its output which skill took each step, such as
`tracker: <skill>`, `pull requests: kt:github` or
`CI: no skill, gh pr checks`, so that a missed hand-off shows.
