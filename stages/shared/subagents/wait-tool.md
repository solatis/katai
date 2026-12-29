While subagents run, go on with the work that does not need their answers. When
none is left, call the tool `{{ tool }}`. It can return before a subagent has
ended, so call it again until every subagent has ended. Do not end your turn
before that, not even to ask the owner, because the end of a subagent does not wake you.
