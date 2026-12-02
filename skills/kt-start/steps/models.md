katai starts each subagent on the model of the subagent's role. The roles
are three:

- explore finds and reads files cheaply.
- trace follows code across files.
- judge judges a plan or a change critically.

An install gives a coding agent default models for some roles, and the
owner's own models replace them. Each installed agent below has roles that
neither a default nor the owner gives a model. Until the owner names a model
for such a role, its subagents run on the session's model.

{{agents}}

Ask the owner once, in one round, for a model per agent and role. Each model
is written in the form that its agent takes when it starts a subagent, such
as an alias or `provider/model-id`, or as `session` for the session's model.
Recommend no model, because katai knows no model of these agents. Ask the
owner the way the owner's instructions say, and end your turn until the
answer comes. Where they say nothing, ask in this conversation.

Record the answers of each agent with one command. A role that the owner
leaves without an answer is recorded as `session`, so that the seed does not
ask for it again:

```
python3 "{{role_models}}" set <agent> <role>=<model> ...
```

An exit other than 0 prints one line `role_models: <reason>`. Show that line
to the owner and stop the seed, with no command after it.

Where every command exits 0, run the command of `open` below with the
options that the first call of `open` in this run had: `--next yes` where
`kt-start-next` opened the run, and `--invoked` where the owner's argument
named a skill. This session ran that call, so its options are in this
conversation.
