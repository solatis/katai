# The rules of the workflows

- Each job writes out every step it runs, with the action's pin and the
  runner's label in every copy. When you change one, edit every copy, or a
  job goes on with the old version. The notes of `ci.yml` at each copy name
  the others.
- The ruleset `default` on GitHub lists the branch `master` and the names of
  the required checks by hand. Change it with a change of a job's name or of
  a runner's label. A required check that no job reports blocks every pull
  request.
- Both depart from the rule "One home for a rule or a value" of `code.md` of
  the standards.
  The usual form of a workflow writes each step out, and GitHub cannot take
  a ruleset's branch or required checks from a workflow (owner, 2026-12-10).
  The root `AGENTS.md` says what the standards are and where that file lies.
