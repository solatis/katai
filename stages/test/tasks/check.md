Check the work item `{{ work_item }}`. Start with the saved text `{{ input }}`.

The code is in `{{ worktree }}`, and you read it at the commit `{{ commit }}`.
{{ how_to_open }}

Before that, read these files, which say how work is done in the repository:
{% for f in instruction_files %}
- `{{ f }}`
{%- endfor %}

Read the owner's note on the repository too: {{ local_note }}.

If two of these texts differ, a rule of the repository holds first, then the owner's
instructions to their agent for every repository, and then the standards.
