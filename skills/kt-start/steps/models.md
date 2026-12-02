katai starts each subagent on the model of the subagent's role. The roles
are three:

- explore finds and reads files cheaply.
- trace follows code across files.
- judge judges a plan or a change critically.

An install gives an agent default models for some roles, and the user's own
models replace them. These installed agents have roles without a model, and
until the owner names one, a subagent of such a role runs on the session's
model:

{{agents}}

Ask the owner once, in one round, for a model per agent and role. Each model
is written in the form that its agent takes when it starts a subagent, such
as an alias or `provider/model-id`, or as `session` for the session's model.
Recommend no model, because katai knows no model of these agents. Ask the
owner the way the owner's instructions say, and end your turn until the
answer comes. Where they say nothing, ask in this conversation.

Record the answers of each agent with one command:

```
python3 "{{role_models}}" set <agent> <role>=<model> ...
```

An exit other than 0 prints one line `role_models: <reason>`. Show that line
to the owner and stop the seed, with no command after it.
