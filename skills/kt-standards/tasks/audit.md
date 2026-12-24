# Audit against the standards

The change lives in the checkout at {{checkout}}. Every relative path below
is relative to it, and you read each file there.

The caller's words: {{words}}

You audit the scope against the rule files of one subject. Without a
`focus:` of `code` or `tests`, the subject is comments and documents.

## The step check

{{step_check}}

A line whose rule is `W1`, `W2` or `W3` is a warning, and you judge whether
it calls for a row. A line `skipped <path>: <reason>` names a changed file
that the step check cannot read, or a directory of changed files that it
leaves out. You read each such file that the scope holds like every other
file in scope.

## The caller's words

- The first word is the scope: a range `<base>...HEAD`, or one path of a file
  or a directory.
- `lines`, after the scope, holds the audit to the lines that the change adds
  or rewrites, because the repository belongs to other people as well. A row
  names only a line that the block of changed lines covers, and a finding of
  the step check on another line is no row. A row whose change reaches lines
  outside the change, as rule 13 of `comments.md` asks for a touched
  comment block, names those lines, and the caller decides on it. You propose
  no move into a document that the change does not touch.
- `plan:` is followed by the path of the plan to reconcile against. You read
  the plan from that path.
- `focus:` is followed by `code` or `tests`, and without it you audit
  comments and documents.
- `also:` is followed by the paths of documents that belong to the task. You
  read each of them.
- The scope leaves out generated code, vendored code, lock files and every
  file that git ignores. For a path in scope, you still read the `AGENTS.md`
  and the `README.md` of each directory from the root down to it, but you
  report only knowledge that concerns that path.
