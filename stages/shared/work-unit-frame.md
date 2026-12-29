## The unit

This run works on unit {{ work_unit_number }}. A unit is one numbered piece of work. It
holds the work items that the owner chose to do in one go, and the files that the
stages write for them.

- A work item is a part of the unit that can merge on its own. It has one branch, one
  pull request and one plan.
- A ticket is an entry in the repository's tracker, such as a GitHub issue. A work item
  has one ticket, or none if the repository uses no tracker.

Pass `--work-unit {{ work_unit_number }}` in every `katai step` command, as the printed
commands do. katai never guesses the unit.

The files of the unit, such as `brief.md` and the plan of each work item, are in
`{{ artifacts_folder }}`.
