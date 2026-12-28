## The unit

This run works on unit {{ work_unit_number }}. A unit is the numbered container
of one piece of work. It holds the work items that the owner chose to do in one
go, and the files that the stages write for them. Pass
`--work-unit {{ work_unit_number }}` in every call of a step, as the printed
commands do, because katai never guesses the unit.

- A work item is a piece of the unit that can merge on its own. It has one
  branch, one pull request and one plan.
- A ticket is an entry in the repository's tracker, such as a GitHub issue. A
  work item has one ticket, or none where the repository uses no tracker.

The artifacts of the unit lie in `{{ artifacts_folder }}`. They are the files
that the stages write, such as `brief.md` and the plan of each work item.
