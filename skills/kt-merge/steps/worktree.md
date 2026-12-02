The unit {{unit}} has landed its last pull request, and the build made its
worktree, {{worktree}}. Remove it, without `--force`, so that git keeps a
worktree that holds changes, which may be the owner's:

```
git worktree remove "{{worktree}}"
```

Where git refuses because the worktree holds changes, leave it, and go on
with the command of that outcome, with the worktree's path, which records it
for the closing lines. Then delete each local branch of the unit that no
worktree holds now, with `git branch -D <branch>`, because git does not see a
squashed branch as merged.
