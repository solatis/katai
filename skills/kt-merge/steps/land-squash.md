The pull request of {{work_item}} as GitHub shows it now: {{pull}}. The entry
check, read again from that state and from the local branches: {{ready}}.
Where it waits or is stopped, land nothing. Report a stop and its reason
to the owner. A pull request that waits is left to the step `wait`, which
watches it. The pull requests stacked on it wait or stop with it. Before
this step, the step script read the pull requests and the heads of the
branches again from GitHub and the local branches, and that fresh read
gives the entry check above. Run the command under Next whose words say
what this step did with the pull request.

The branch is {{branch}}, the base {{base}}, and the checkout {{checkout}}.
The skill that takes the merge is {{merge_skill}}.

The base takes each pull request as one commit, with the subject `<PR title>
(#<n>)` and the body that "Branches and commits" in the frame gives from the
plan's `PR body:` line, empty by default, so the base holds one commit per
change. Never force a push of the base or of a release line.

For each pull request, in landing order:

1. Note the head SHA of the pull request above as `<old head>`, then squash it
   with the plan's `PR title:` as the title and that body, by the command of
   the skill that the plan's `Steps:` line names for the merge, such as
   {{merge_skill}}, "Squash-merge" ("Handing a step to a skill" below). That
   skill holds the command, and this file holds the order of the steps around
   it. With any skill's command, the branch goes in step 5, after step 3 has
   retargeted its children, so the squash takes no option that deletes the
   branch, such as `--delete-branch`. Tell a skill other than `kt-github` that
   this stage retargets the children and deletes the branch, so that it runs
   the squash and its check only.

2. Verify instead of assuming:

   ```
   gh api repos/<owner>/<repo>/pulls/<n> --jq '.merged, .merge_commit_sha'
   git fetch origin <base>
   git log -1 --format=%s <merge sha>
   ```

   The pull request is merged, and the subject is the one step 1 passed. A
   wrong subject or body on the base is shared history: report it, and do
   not rewrite it. The commit that landed is `<merge sha>`, and a release
   line takes it with `git cherry-pick <merge sha>`.

3. Retarget every open pull request whose base is this branch, before the
   branch goes, because GitHub closes a pull request whose base branch
   disappears: `gh pr edit <child> --base <base>`.
4. Rebase each child onto the base. After a squash the child is no
   fast-forward: its branch still holds the parent's commits, which the base
   holds as one other commit.

   ```
   git rebase --onto origin/<base> <old head> <child branch>
   git push --force-with-lease origin <child branch>
   ```

   Run the rebase in the checkout that holds the child's branch
   (`git -C <that worktree>`), or in this one where none does. The owner's
   invocation is the request for this push. A conflict is a stop for the
   child and for every pull request stacked on it. The child's CI runs again
   on its head and must pass, with the skill that covers CI or
   `gh pr checks <n> --watch`, and its merge state and review decision are
   read again before it lands by step 1.

5. Clean up. In the main checkout (the checkout above ends in `(main)`), first
   switch to the base and bring it to origin, so that the checkout ends on a
   current base; it skips this where another worktree holds the base:

   ```
   git switch <base>
   git merge --ff-only origin/<base>
   ```

   In a linked worktree, never check out the base. Then delete the branch
   locally where no worktree holds it, and on origin. `-D` is needed
   because git does not see a squashed branch as merged.

   ```
   git branch -D <branch>
   git push origin --delete <branch>
   ```

   A local branch that a worktree holds stays, and the closing line names
   it. Where GitHub deleted the branch on merge, nothing is left to delete
   on origin.

Correct: from a linked worktree on `cache-expiry`, you squash #20 with its
subject and an empty body, verify the subject on the base, retarget #21,
rebase `cache-metrics` onto the base with `--onto`, push it with lease,
wait for its CI and its merge state, and squash it the same way.

Incorrect: you squash with `--delete-branch` from a linked worktree, and the
command tries to check out the base there. Or: you squash #20 from the main
checkout with a skill's command that carries `--delete-branch`, and GitHub
closes #21 before step 3 retargets it. Or: you squash the child without
the `--onto` rebase, and its squash commit carries the parent's changes a
second time. Or: the subject on the base came out wrong, and you amend and
force-push the base.
