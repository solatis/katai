# .github/workflows/

- Each job of a workflow writes out every step it runs, with the action's
  pin and the runner's label in every copy. The ruleset `default`, which
  covers `next`, lists the branch and the names of the required checks by
  hand. Both depart from rule 9 of `code.md` of the standards, one home per
  value: the usual form of a workflow writes each step out, and GitHub
  cannot take a ruleset's branch or required checks from a workflow. The
  notes at the triggers and at the runners of `ci.yml` name each copy, and a
  change edits every copy (owner, 2026-12-10).
