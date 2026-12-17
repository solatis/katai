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

The base takes each pull request as a merge commit whose second parent is the
pull request's head, so every commit of the branch lands on the base with its
SHA, and the merge commit records the pull request. The build stage therefore
made each commit build and pass lint and tests on its own. The merge commit
takes the message that the repository's settings give. Never force a push of
the base or of a release line.

For each pull request, in landing order:

1. Note the head SHA of the pull request above as `<head sha>`, then merge it
   by the command of the skill that the plan's `Steps:` line names for the
   merge, such as {{merge_skill}}, "Merge commit" ("Handing a step to a skill"
   below). That skill holds the command, and this file holds the order of the
   steps around it. With any skill's command, the branch goes in step 5, after
   step 3 has retargeted its children, so the merge takes no option that
   deletes the branch, such as `--delete-branch`. Tell a skill other than
   `kt-github` that this stage retargets the children and deletes the branch,
   so that it runs the merge and its check only.

2. Verify instead of assuming:

   ```
   gh api repos/<owner>/<repo>/pulls/<n> --jq '.merged, .merge_commit_sha'
   git fetch origin <base>
   git rev-parse <merge sha>^2
   ```

   The pull request is merged, and the merge commit's second parent is
   `<head sha>`, the reviewed head. The commits that landed are
   `<merge sha>^1..<merge sha>^2`, and a release line takes them with
   `git cherry-pick <merge sha>^1..<merge sha>^2`, which keeps each
   commit's subject.

3. Retarget every open pull request whose base is this branch, before the
   branch goes, because GitHub closes a pull request whose base branch
   disappears: `gh pr edit <child> --base <base>`.
4. A child needs no rebase. The base now holds the parent's commits with
   their SHAs, so the child's diff against the base shows only its own
   commits. Its merge state and review decision are read again before it
   lands by step 1, because its base changed.
5. Clean up. In the main checkout (the checkout above ends in `(main)`), first
   switch to the base and bring it to origin, so that the checkout ends on a
   current base; it skips this where another worktree holds the base:

   ```
   git switch <base>
   git merge --ff-only origin/<base>
   ```

   In a linked worktree, never check out the base. Then delete the branch
   locally where no worktree holds it, and on origin:

   ```
   git branch -d <branch>
   git push origin --delete <branch>
   ```

   A local branch that a worktree holds stays, and the closing line names
   it. Where GitHub deleted the branch on merge, nothing is left to delete
   on origin.

Correct: from a linked worktree on `cache-expiry`, you merge #20 with a
merge commit, see that its second parent is the reviewed head, retarget
#21, delete the branch on origin and leave the local branch to the
worktree. #21 is not rebased; once its merge state reads `CLEAN` against
the base, you merge it the same way.

Incorrect: you rebase `cache-metrics` onto the base after #20 merged, and
its commits get SHAs that no review named. Or: you merge #20 with
`--delete-branch`, and GitHub closes #21 before step 3 retargets it. Or:
the base would take #20 as a fast-forward, and you push it so, and the base
loses the merge commit that this repository keeps for each pull request.
Or: you pass a subject of your own, and the merge commit departs from the
message the repository's settings give.
