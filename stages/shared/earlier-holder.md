## Another session worked on this unit before

The last session that held this unit was not yours. The unit's log has this on
it:

- its coding agent: `{{ agent }}`
- the id of the session: `{{ session }}`
- the time of its last entry in the log: `{{ last_event_at }}`
- the stage that it was at: `{{ stage }}`
- the step that it was at: `{{ step }}`
- the folder in which it ran that step: `{{ working_folder }}`

This is usual after a handover, and after the owner cleared the session. The
change of the session itself then needs nothing from you.

Subagents of that session may still be at work in this unit. katai refuses the
next command by which one of them reports what happened to a work item, such as a
push. It cannot see what they do until then. Before you change a branch of this
unit, look whether it has commits or changes that do not follow from the
unit's artifacts, such as the plan of the work item. Where it has, ask the owner.
