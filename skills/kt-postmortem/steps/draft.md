Write the postmortem's task for the pass `draft`, and start the subagent it
names with the `prompt:` line it prints, and no other word. Pass the subagent
the model that the script's `model:` line names for the coding agent you run
in, and no model where the line gives your agent the session's model, as "The
checks that run in a subagent" in `kt-standards/SKILL.md` says. The command:

```
python3 "{{postmortem_task}}" {{unit}} draft --out "{{task_file}}"
```

It returns the draft of the record of {{unit}}, and the record step writes
the draft as the subagent returned it. Where the subagent answers one line,
`no draft` or `no record`, write no record, and keep {{candidates_file}} and
{{handed_file}}, so that `kt-postmortem {{unit}}` resumes at this step. The
reader answers `no draft` where the owner's answer is missing from the
candidates file. The candidates pass found the owner's remarks on the unit's
reviews, so a `no record` here means that this pass could not reach them,
as where the session cannot reach the owner's review channel, and a later
resume may reach them.
Delete the task file, {{task_file}}: the command above writes it again when
this step runs again. Keep the line for the step `after`, which tells the
owner that the record of {{unit}} was not written and why.
