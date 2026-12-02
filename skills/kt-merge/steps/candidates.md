Write the postmortem's task for the pass `candidates`, and start the subagent
it names, on the model that the `model:` line gives for your agent, or on
none where it gives the session's model, with the `prompt:` line it prints,
and no other word:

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
