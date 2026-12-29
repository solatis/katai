## Another session worked on this unit before

This is usual after a handover, or after the owner cleared the session. The change of
the session itself needs nothing from you. The log of the unit says this about the last
session that held it:

- its coding agent: `{{ agent }}`
- the id of the session: `{{ session }}`
- the time of its last entry in the log: `{{ last_event_at }}`
- the stage that it was at: `{{ stage }}`
- the step that it was at: `{{ step }}`
- the folder in which it ran that step: `{{ working_folder }}`

Subagents of that session may still be working on this unit. If one of them reports to
katai what happened to a work item, such as a push, katai refuses the command, because
your session holds the unit now. It cannot see what they do before that.

So before you change a branch of this unit, check whether it has commits or changes
that do not follow from the files of the unit, such as the plan of the work item. If it
has, find out what made them. Ask the owner if you cannot find out, or if a subagent
of the earlier session made them and may still be running.
