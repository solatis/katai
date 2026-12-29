Start the subagent `{{ name }}` with a fresh context, so that it sees nothing of
this conversation. If your tool for subagents passes the conversation on by
default, turn that off. The subagent's prompt is the text between the two tags
below, without the tags. Change nothing in it and add nothing to it.

<subagent_prompt>
{{ prompt }}
</subagent_prompt>
