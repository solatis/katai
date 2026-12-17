The unit {{unit}} has landed its last pull request, and the build made its
worktree, {{worktree}}. Remove it, without `--force`, so that git keeps a
worktree that holds changes, which may be the owner's:

```
git worktree remove "{{worktree}}"
```

Then delete each local branch of the unit, {{branches}}, that no worktree
holds now, with `git branch -D <branch>`, because git does not see a squashed
branch as merged. `git worktree list --porcelain` names the branch of each
worktree.

Where git refused to remove the worktree because it holds changes, leave it,
and go on with the command of the transition "git refused", with the
worktree's path in place of `<kept-worktree>`. That records the worktree for
the closing lines, the report at the end of this merge. Otherwise go on with
the command of the transition "the worktree is removed".
