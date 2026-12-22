# .github/workflows/

`ci.yml` checks each pull request, whatever its base, and each push to
`master`:
formatting, lints and tests on Linux, macOS and Windows, and the licences
and advisories of the dependencies.

- Each job of a workflow writes out every step it runs, with the action's
  pin and the runner's label in every copy. The ruleset `default`, which
  covers `master`, lists the branch and the names of the required checks by
  hand. Both depart from rule 9 of `code.md` of the standards, one home per
  value. The usual form of a workflow writes each step out. GitHub cannot
  take a ruleset's branch or required checks from a workflow. The notes of
  `ci.yml` at each copy name the other copies, and a change edits every copy
  (owner, 2026-12-10).
