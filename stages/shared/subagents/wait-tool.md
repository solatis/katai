While subagents run, go on with the work that does not need their answers. When
none is left, call the tool `{{ tool }}`. It can return before a subagent has
ended, so call it again while one still runs. A subagent has ended once its answer
has come, also where the answer is not what you expected. Do not call the tool when
every subagent has ended, because it then waits for nothing until its time runs out.
Do not end your turn while a subagent runs, not even to ask the owner, because the
end of a subagent does not wake you.
