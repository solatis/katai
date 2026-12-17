Carry {{work_item}} to its release lines, {{release_lines}}, by {{merge_skill}},
the skill that takes the merge, which gets the line and the commits that the
merge landed in words. A skill other than `kt-github` supplies the conflict
rules and the check a line needs before its push. `kt-github` carries it by
its "Cherry-pick after merge", with the commands of the plan's
`Commit checks:` line, {{commit_checks}}, as the check before the push. That
section holds the path of the temporary worktree and its removal.

Resolve only trivial conflicts: generated or vendored files, lock files,
whitespace, adjacent additions. A conflict in hand-written code is aborted
and reported with its files. A failing check or a rejected push is reported
the same way. In each of these cases the line stays as it is, and the owner
decides; never force a release line.
