## The unit goes to the build stage

The build takes the unit from its approved plans in the plans folder,
{{plans_folder}}, and from nothing else of this session. A build that the
owner types later in a cleared session reads the same plans. So where this
session holds a fact that the build needs and a plan lacks, add it to that
plan now, in the section it belongs to, before anything below.

The owner's message is the plan-stage message of the step before. The plans
of the unit, each read from the plans folder as approved:

{{plans}}

Where the handoff stops, such as when the session ends before the build's
first step, `kt-start` with no argument lists each approved plan as waiting
for `kt-build`.
