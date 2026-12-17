The step script switched {{worktree}} to the branch {{branch}}, and you work
there. Every git command, check and edit of this step runs in that folder, as
`cd {{worktree}} && <command>` or with paths below it. Before you turn to
another work item, commit or discard what this one changed, because the
script switches the worktree to another branch only when it holds no change.
