## The units go to the postmortem stage

The postmortem stage takes each unit that this run handed from its handed
file in the lessons folder, {{lessons_folder}}, and reads the owner's remarks
on the unit's reviews from the owner's review channel. It needs no fact of
this session beyond these. A postmortem that the owner types later in a
cleared session reads the same files. The step script wrote these handed files:

{{handed}}

The closing lines that you wrote by the form that the step `closing` gave are
the message for the owner.

The chain is the sequence of stages that open one another. Where it stops
before the postmortem's first step, as when a handover fails or the session
ends, the owner types `kt-postmortem`, which finds each unit that waits by
its handed file.
