You work in {{worktree}}, on the branch {{branch}}, which the step script
brought there. Every git command, check and edit of this step runs in that
folder, as `cd {{worktree}} && <command>` or with paths below it. Before you
turn to another issue, commit or discard what this one changed, because the
script switches the worktree to another branch only when it holds no change.
