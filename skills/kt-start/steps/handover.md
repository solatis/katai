## The unit goes to the plan stage

The seed report is at {{seed_report}}. The plan stage takes the unit from
that report and from the unit's folder, {{unit_folder}}, and from nothing
else of this session. A plan stage that the owner types later in a cleared
session reads the same report. So where this session holds a fact that the
plans need and the report lacks, add it to the report now, in the section it
belongs to, before anything below.

The owner's message names the report's path, one line per work item with
its number, its title and its branch, and one line per kind of leftover with
its count and its names. The work items of the report:

{{work_items}}

The leftovers the step script found:

{{leftovers}}

Where the handoff stops, such as when the session ends before the plan
stage's first step, `kt-start` with no argument lists the report as waiting
for `kt-plan`.
