Close the milestone that {{work_item}} completed. Where its ticket is a GitHub
issue, read its milestone with
`gh issue view <n> --json milestone -q .milestone.number`, and skip this step
when it has none. When `gh api repos/{{github}}/milestones/<m> -q .open_issues`
is 0, read the milestone's goals: its description holds them, as a list of
what is true when it is done where it has one. Check each goal, or each line
of that list, against the base as it is now. When every one is met, the
milestone closes with
`gh api -X PATCH repos/{{github}}/milestones/<m> -f state=closed`: without
asking where the instruction files say so, and after asking the owner where
they do not. When one is unmet, leave the milestone open, because the next
unit is cut from it.
