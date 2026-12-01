## Branches and commits

- The base is the branch the `base:` value names, or a base the instruction
  files name for this work instead. Where `base:` reads `unknown` and no
  instruction file names one, ask the owner.
- A release line is a branch other than the base that takes some of the
  base's merges. The plan's `Lands on:` line names the release lines its
  change is carried to.
- Commits are small and each does one thing. A commit message takes the
  commit form of "Names", which the step `shape` printed. katai's default
  is one line,
  `type(scope): subject`: the type is one of feat, fix, chore, refactor,
  docs, test, perf, build and ci, the subject is imperative and lowercase,
  and there is no body.
- Where a stage names a commit by its type, such as a `docs` commit, it
  means a commit of that kind, written in the unit's commit form.
- The merge style is how the base takes a pull request: squash, fast-forward
  or merge commit. It is the style that a skill the owner invoked names, else
  the one the owner's instructions name, else the one the `merge style:` value
  gives. katai picks no style by itself. The seed finds the style this way,
  and each plan carries it on its `Merge style:` line, which is the style of
  the build and merge stages. The owner is asked for the style once in a
  repository, because the checks of each commit depend on it. Where no skill
  the owner invoked and no instruction names one, the project seed asks it,
  with the style that the `merge style:` value gives as its recommendation. A
  unit's seed whose note lacks the style asks it only where the value reads
  `unknown`. The seed writes the answer into the local note ("Where a fact
  goes", below). A later stage whose plan has no `Merge style:` line asks the
  same question, before the step that needs it, and writes the answer into the
  local note and into the plan's line.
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
