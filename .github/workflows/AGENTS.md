# .github/workflows/

- A workflow writes out each step in each job that uses it, with the
  action's pin and the runner's label in every copy, and the ruleset
  `default`, which covers `next`, lists the branch and the names of the required checks by hand.
  Both depart from rule 9 of `code.md` of the standards, one home per value:
  the usual form of a workflow writes each step out, and GitHub cannot take
  a ruleset's branch or required checks from a workflow. The notes at the
  triggers and at the runners of `ci.yml` name each copy, and a change edits
  every copy (owner, 2026-12-10).
