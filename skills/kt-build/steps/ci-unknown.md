No skill takes the CI step, and the repository's CI could not be read
({{ci}}). Ask the owner whether a CI checks the pull requests here. Where one
does, watch the checks of the pull request of {{work_item}}:

- Where you can run a command in the background and are told when it ends,
  run `gh pr checks <n> --watch` there.
- Otherwise run `gh pr checks <n>`, and run it again while it exits 8, which
  says that a check is pending.

Where none does, run the build, lint and tests that the instruction files
name for the touched area, and keep their result for the build-stage message.
