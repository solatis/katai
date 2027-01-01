# Build the work item `{{ work_item }}`

You build one work item of unit {{ work_unit_number }}. Nobody else changes files in its
worktree.

- Worktree: `{{ worktree }}`, on the branch `{{ branch }}`
- Plan, with the owner's answers on it: `{{ plan }}`
- Below it: {{ below }}. It was cut from `{{ cut_from }}` at {{ cut_at }}.
- Rules. A rule of the repository wins over the others.
{% for f in instruction_files %}
  - `{{ worktree }}/{{ f }}`, a rule of the repository
{%- endfor %}
  - the owner's note on the repository: {{ local_note }}
  - the standards of katai: `{{ standards_folder }}/SKILL.md`, which says when to open which
    of the rule files beside it
- State of the work item:
{% for line in state_lines %}
  {{ line }}
{%- endfor %}

Use full paths, `git -C {{ worktree }}` and `cd {{ worktree }} && ...`, because each command
may start in another folder. Change nothing outside the worktree except the files of this
work item in `{{ artifacts }}`.
