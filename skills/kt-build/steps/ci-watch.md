No skill takes the CI step, and the repository shows a CI ({{ci}}). Watch the
checks of the pull request of {{work_item}}, whatever CI made them:

- Where you can run a command in the background and are told when it ends,
  run `gh pr checks <n> --watch` there, and go on to the next work item
  without waiting.
- Otherwise run `gh pr checks <n>`, and run it again, a minute or so apart,
  while it exits 8, which says that a check is pending. The next work item
  and the review wait until it ends.
