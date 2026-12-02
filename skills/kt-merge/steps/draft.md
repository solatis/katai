Write the postmortem's task for the pass `draft`, and start the subagent it
names with the `prompt:` line it prints, and no other word. Pass the subagent
the model that the script's `model:` line names for the coding agent you run
in, and no model where the line gives your agent the session's model, as "The
checks that run in a subagent" in `kt-standards/SKILL.md` says. The command:

```
python3 "{{postmortem_task}}" {{unit}} draft --out "{{task_file}}"
```

It returns the draft of the record of {{unit}}. Show the draft for review. A
redirect is folded in: apply the owner's words to the draft, or where they
change which lessons are picked, append them to `## Owner's answer` in
{{candidates_file}} and run this step again, then show the result for review
again.
