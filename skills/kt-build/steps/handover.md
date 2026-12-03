## The unit goes to the postmortem stage

The postmortem takes the unit from its handed file, {{handed_file}}, which
the step `message` wrote, and the owner's remarks from the owner's review
channel. The postmortem then opens the merge of the unit. The merge takes the
unit from its reviewed plans in the plans folder, {{plans_folder}}, and from
GitHub, and from nothing else of this session. A merge that the owner types
later in a cleared session reads the same plans. So where this session holds
a fact that the merge needs and a plan lacks, add it to that plan now, in the
section it belongs to, before anything below. Such a fact is one that the
owner already gave in this session, such as a release line that the owner
named in a review. A choice that the owner has not made yet is a new
decision, and it goes to the owner first.

The build-stage message, which the step before wrote, is the message for the
owner. The step read these plans of the unit, each of which reads
`Status: reviewed`:

{{plans}}

The chain is the sequence of stages that open one another. Where it stops
before the postmortem's first step, as when a handover fails or the session
ends, `kt-start` with no argument names `kt-postmortem {{unit}}` for the
unit's reviewed plans, and that command opens the postmortem by the unit's
handed file.
