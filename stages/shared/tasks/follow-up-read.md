# Read what changed since the other readers

Other readers have read the {{ subject }} of the work item `{{ work_item }}`. Since then
something changed, and nobody has read the result. Read what changed, and take everything
else as context.

- What to read: `{{ input }}`. It holds what changed, also what was taken out, and the
  parts that the changed lines name.
- The code: the commit {{ commit }} in the folder `{{ worktree }}`. If the folder has
  another commit checked out, open a file with `git show {{ commit }}:<path>`.
- The rules. Read them before you judge a line:
{% for f in instruction_files %}
  - `{{ f }}`, in the repository at that commit
{%- endfor %}
  - the owner's note on the repository: {{ local_note }}
  - the standards of katai: `{{ standards_folder }}/code.md` and
    `{{ standards_folder }}/tests.md`

If two rules contradict each other, follow the one of the repository first, then the
owner's note, then the instructions that the owner gives their agent for every repository, if
you have them, and then the standards of katai.

Ask of what changed:

- Is it right? Follow each changed place to what uses it and to what it uses. Look also at
  what was taken out: does something still need it?
- Is each changed comment and each changed statement true? Take it as a claim, and look for
  the case that breaks it. If `{{ input }}` has a part "How it works", which explains the
  change to the owner, do the same with that part.

A changed line that makes an unchanged line wrong is a finding. Name the unchanged line in
it. Look for faults and for false statements. That a text could read better is no finding.
