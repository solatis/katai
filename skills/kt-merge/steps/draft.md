Write the postmortem's task for the pass `draft`, and start the subagent it
names, on the model that the `model:` line gives for your agent, or on none
where it gives the session's model, with the `prompt:` line it prints, and
no other word:

```
python3 "{{postmortem_task}}" {{unit}} draft --out "{{task_file}}"
```

It returns the draft of the record of {{unit}}. Show the draft for review. A
redirect is folded in: apply the owner's words to the draft, or where they
change which lessons are picked, append them to `## Owner's answer` in
{{candidates_file}} and run this step again, then show the result for review
again.
