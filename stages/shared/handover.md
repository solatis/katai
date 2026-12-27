The work of this stage is done, and the unit goes on to the stage
`{{ current_stage }}`.

1. Check that each fact that a later stage needs stands in the file of the unit
   where that stage reads it, such as `brief.md` or a plan. Write what is
   missing. A decision of the owner is such a fact, and so is a view that
   turned out to be wrong, which you write beside the decision that replaced
   it. A session that is cleared later, or that the owner starts by hand, does
   not see the note of the next point, so write no such fact only there. Where
   the owner approved the plan that you add a fact to, mark the fact as added
   after the approval.
2. Write a handover note for the session that goes on with the unit. It has
   these parts:
   - The files of the unit that the session reads first.
   - The decisions of the owner on which the next stage builds, and each view
     that turned out to be wrong.
   - What the owner was already told or asked, as far as the session needs it to
     talk with the owner.
   - What failed and why, where the unit goes back to an earlier stage for a
     repair. Leave this part out otherwise.
3. End the note with the command below, which starts the next stage. Where the
   section "Hand over to a fresh session" follows, do what it says. Otherwise
   run the command in this session now:
   `katai step {{ current_stage }} start --work-unit {{ work_unit_number }}`
