Write the postmortem's task for the pass `candidates`, and start the subagent
it names with the `prompt:` line it prints, and no other word. Pass the
subagent the model that the script's `model:` line names for the coding agent
you run in, and no model where the line gives your agent the session's model,
as `kt-standards/readers.md` says. The
command:

```
python3 "{{postmortem_task}}" {{unit}} candidates --out "{{candidates_task}}"
```

The reader has not seen this session. It returns the candidate lessons, or
one line that starts with `no record`. Do not tell it which remarks you think
matter, so that it does not sort them the way the session that built the code
sees them.

On `no record`, write the record, {{record_file}}, in place of the record
that reads `Status: waiting`. It holds three lines: `Status: recorded`, the
line `Unit: {{unit}}` and the reader's `no record` line. The unit then no
longer waits for its postmortem. Delete no file. The task and `asked.md` in
{{unit_folder}}, which lists the rule changes the owner asked for during the
unit, stay in the unit's folder. Keep the reader's `no record` line for the
step `after`, and go on with the command of the transition "the reader answered
`no record`" below.

Otherwise write the candidates as they came into {{candidates_file}}. The
file is how a session whose conversation was cleared finds where the
postmortem stands: `kt-postmortem {{unit}}` resumes at the pick.
