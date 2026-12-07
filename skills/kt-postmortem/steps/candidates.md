Write the postmortem's task for the pass `candidates`, and start the subagent
it names with the `prompt:` line it prints, and no other word. Pass the
subagent the model that the script's `model:` line names for the coding agent
you run in, and no model where the line gives your agent the session's model,
as `kt-standards/readers.md` says. The
command:

```
python3 "{{postmortem_task}}" {{unit}} candidates --out "{{task_file}}"
```

The reader has not seen this session. It returns the candidate lessons, or
one line that starts with `no record`. Do not tell it which remarks you think
matter, so that it does not sort them the way the session that built the code
sees them.

On `no record`, delete the task file, {{task_file}}, and then
{{handed_file}}, because the unit no longer waits for its postmortem. Keep
`asked.md` in {{unit_folder}} where it exists, the list of rule changes the
owner asked for during the unit, because no record carries its entries. A unit
without a record gets a new handed file at the build's next message, and the
postmortem that opens then reads them. Keep the reader's `no record` line for
the step `after`, and go on with the command of the outcome "the reader answered
`no record`" below.

Otherwise write the candidates as they came into {{candidates_file}}. The
file is how a session whose conversation was cleared finds where the
postmortem stands: `kt-postmortem {{unit}}` resumes at the pick.
