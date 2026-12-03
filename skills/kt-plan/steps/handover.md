## The unit goes to the build stage

The build takes the unit from its approved plans in the plans folder,
{{plans_folder}}, and from nothing else of this session. A build that the
owner types later in a cleared session reads the same plans. So where this
session holds a fact that the build needs and a plan lacks, add it to that
plan now, in the section it belongs to, before anything below. Such a fact
is one the plans already rest on, such as a value the owner gave in the
review; a new decision goes to the owner first.

The owner's message is the message that the step `approve` wrote. The plans
of the unit, each read from the plans folder as approved:

{{plans}}

Where the handover stops, such as when the session ends before the build's
first step, `kt-start` with no argument lists each approved plan as waiting
for `kt-build`.
