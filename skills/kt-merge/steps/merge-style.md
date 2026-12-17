The plan of {{work_item}}, {{plan}}, has no `Merge style:` line. Ask the owner,
before its pull request lands, how the base takes a pull request here:
squash, fast-forward or merge commit. katai picks no style by itself.

Write the answer into the local note, {{note_path}}, as one plain sentence,
as "Where a fact goes" below says, and into the plan's `Merge style:` line.
Whether git ignores the note reads `{{note_excluded}}`. Where it reads `no`,
add the line `.katai/` to the main checkout's `.git/info/exclude` first.
Then run the command below with the answer, `squash`, `fast-forward` or
`merge commit`.
