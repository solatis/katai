## The unit goes to the build stage

The build takes the unit from its approved plans in the unit's folder,
{{unit_folder}}, and from nothing else of this session. A build that the
owner types later in a cleared session reads the same plans. So where this
session holds a fact that the build needs and a plan lacks, add it to that
plan now, in the section it belongs to, before anything below. Such a fact
is one the plans already rest on, such as a value the owner gave in the
review. A new decision goes to the owner first.

The plan-stage message, which the step `approve` wrote, is the message for the
owner. The step read these plans of the unit from the unit's folder, each as
approved:

{{plans}}

Where the chain stops before the build's first step, as when a handover
fails or the session ends, `kt-start` with no argument lists each approved
plan as waiting for `kt-build`.
