Write the postmortem's task for the pass `candidates`, and start the subagent
it names with the `prompt:` line it prints, and no other word. Pass the
subagent the model that the script's `model:` line names for the coding agent
you run in, and no model where the line gives your agent the session's model,
as "The checks that run in a subagent" in `kt-standards/SKILL.md` says. The
command:

```
python3 "{{postmortem_task}}" {{unit}} candidates --out "{{task_file}}"
```

The reader has not seen this session. It returns the candidate lessons, or
one line that starts with `no record`. Do not tell it which remarks you think
matter, so that it does not sort them the way the session that built the code
sees them.

On `no record`, keep that line for the closing lines, and go on with its
command below. Otherwise write the candidates as they came into
{{candidates_file}}, and create the folder where it does not exist. The file
is how a cleared session finds where the postmortem stands.
