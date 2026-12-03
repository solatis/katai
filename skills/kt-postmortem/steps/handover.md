## The unit goes to the merge stage

The merge takes the unit from its reviewed plans in the plans folder,
{{plans_folder}}, and from GitHub, and from nothing else of this session. A
merge that the owner types later in a cleared session reads the same plans.
So where this session holds a fact that the merge needs and a plan lacks,
add it to that plan now, in the section it belongs to, before anything
below. Such a fact is one that the owner already gave in this session, such
as a release line that the owner named in a review. A choice that the owner
has not made yet is a new decision, and it goes to the owner first.

The message for the owner is {{message}}.

The chain is the sequence of stages that open one another. Where it stops
before the merge's first step, as when a handover fails or the session ends,
the owner types `kt-merge`, which lands the reviewed plans of the unit.
