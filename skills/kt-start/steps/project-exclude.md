## The exclude line

Git does not ignore the note yet. Before the note is written, add the line
`.katai/` to {{exclude_file}}, the exclude file of the main checkout. A
linked worktree has no `.git/info` of its own, so the line always goes into
the main checkout's file, and it keeps the folder out of `git status` there
and in each linked worktree.
