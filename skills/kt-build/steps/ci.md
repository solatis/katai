The pull request of {{work_item}} as the run read it: {{pull}}.

Where CI runs, a CI watch that ends says what comes next:

- Passed: green. Read the runs back from GitHub for the build-stage message
  (`gh pr checks <n>`), never from memory of having started them.
- Failed: red. Read the failure, such as `gh run view <run> --log-failed` for
  GitHub Actions. A failure the branch causes is fixed with further small
  commits on it, pushed, watched again, restacked, and its pull request
  reviewed again, because the owner has not seen the fix. A failure that the
  same CI also shows on the base's head, or an outage, is reported with the
  evidence; the owner decides.
- Nothing ran: CI is configured, yet nothing ran for this head, because its
  triggers do not cover this branch or pull request. Stop and report; the
  work item cannot end without a run.
- Still running when the watch ended: watch the same head again.

A watch that ends while the session waits for a review wakes the session
too: handle it as this list says, report it in the conversation, and end
your turn again.

Restack: when a branch gets further commits and other branches of the unit
stack on it, rebase each of them onto its parent's head
(`git rebase --onto <parent branch> <old parent head> <child branch>`) in
{{worktree}}, push it with `git push --force-with-lease origin <child
branch>`, and start CI for each child head as this step does. The rebase
leaves the worktree on the child's branch, and the next step of a work item
brings it back to that work item's branch. Reviews run bottom-up. A child
that the owner has not approved yet gets its review on its new head, also
where the run showed it a review before. A rebase that conflicts is stopped
and reported; the owner decides.
