# 0010. katai's defaults give way to the repository and the owner, and an unknown merge style is asked once

Date: 2026-11-29

## Context

katai has defaults of its own: a one-line `type(scope): subject` commit
with no body, and a pull request with an empty body. The commit form was
fixed "in every repository", and the empty body had no override, so a
repository's own form and its pull-request template lost to katai.

How the base takes a pull request was read from the counts of the `merge:`
line, and each stage read it its own way. Where no style had more than
half, the build held each commit to the fast-forward rule, which is a style
that katai picked by itself. The merge stage asked the owner which of two
style files to follow, and wrote the answer nowhere, so the next merge
asked again. A repository that merges with merge commits had no style
file, and the merge stage offered it squash or fast-forward, neither of
which it uses.

## Decision

A default of katai holds only where the repository and the owner name
nothing else. The templates "Names" and "Branches and commits" of the seed
stage, and the frames of the stages after it, hold each rule.

- The commit form is the one a skill the owner invoked names, else the one
  the owner's instructions name, else katai's default. History does not
  change it, because the `recent:` lines show the titles of merged pull
  requests and no commit of a branch.
- A pull request's body is the first that names one of: a skill the owner
  invoked, the repository's tracked instruction files or the local note,
  the owner's own configuration, and the repository's pull-request
  template. Else it is empty. Such a template is filled in from the plan
  and the change, and a checklist item is checked only where the change
  does what it says. The body of a squash commit follows the same list
  without the template.
- The merge style is the one a skill the owner invoked names, else the one
  the owner's instructions name, else the one the `merge style:` line
  prints. The owner is asked for the style once in a repository. The project
  seed of [0015](0015-the-project-seed-runs-before-the-first-unit.md) asks
  it, with that line's style as the recommendation. A unit's seed whose note
  lacks the style takes the line's style where the line prints one, and asks
  in its challenge round only where the line reads `unknown`. Each answer
  goes into the local note as a workflow fact
  ([0009](0009-what-a-stage-learns-goes-by-its-kind.md)). A later stage that
  still finds no style asks the same question and writes the answer the same
  way. katai picks no style.
- A repository that merges with merge commits has its own style file,
  the template `land-merge-commit.md` of `kt-merge`, and `kt-github` has the
  command for it.
  The merge commit takes the message the repository's settings give, a
  stacked child needs no rebase, and each commit passes what a fast-forward
  asks, because every commit lands on the base as it is.

## Rejected alternatives

- Reading the commit form from the base's history. A history of many
  authors shows many forms, and the lines the stage prints carry none.
- Ignoring a pull-request template. The repository's reviewers would get a
  pull request without the parts they ask for.
- Letting the template outrank the owner's own configuration. A template
  is a convention that the repository shows, as its history is, and a form
  the owner's instructions name wins over what the repository shows. An
  owner who wants the template in one repository says so in its local
  note.
- Holding each commit to the fast-forward rule where the style is unknown.
  That picks a style for the repository.
- Asking for the style at the merge only. The build would have to guess
  what each commit must pass.
- Landing a repository that uses merge commits by squash or fast-forward.
  Either lands the change in a way the repository does not use.
- A subject of katai's for the merge commit. The repository's settings
  already say what the message is.

## Consequences

The seed of a repository with no merged pull request asks one question
more, and the local note keeps the answer for every later unit.

A pull request may carry a filled template, and the checked items are the
build's claims about the change.

The merge stage reads one of three style files.
