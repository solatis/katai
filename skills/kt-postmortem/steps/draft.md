Write the postmortem's task for the pass `draft`, and start the subagent it
names with the `prompt:` line it prints, and no other word. Pass the subagent
the model that the script's `model:` line names for the coding agent you run
in, and no model where the line gives your agent the session's model, as
`kt-standards/readers.md` says. The command:

```
python3 "{{postmortem_task}}" {{unit}} draft --out "{{draft_task}}"
```

It returns the draft of the record of {{unit}}. Save its answer verbatim as
{{draft_answer}}, also where it is one line, before anything else. The record
step writes the record from that file, and `kt-postmortem {{unit}}` resumes
at the record step where the file holds a draft.

Where the subagent answers one line, `no draft` or `no record`, write no
record, so that the record still reads `Status: waiting` beside
{{candidates_file}}, and `kt-postmortem {{unit}}` resumes at this step. The
reader answers `no draft` where the owner's answer is missing from the
candidates file. The candidates pass found the owner's remarks on the unit's
reviews, so a `no record` here means that this pass could not reach them,
as where the session cannot reach the owner's review channel, and a later
resume may reach them.
Keep the line for the step `after`, which tells the owner that the record of
{{unit}} was not written and why.
