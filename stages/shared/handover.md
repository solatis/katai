The work of this stage is done, and the unit goes on to the stage
`{{ current_stage }}`.

1. Check that each fact that a later stage needs is in the file of the unit where
   that stage reads it, such as `brief.md` or a plan. Write down what is missing.
   Among these facts are:
   - a decision of the owner
   - an answer that you gave yourself, with its mark, as the introduction to the run
     says
   - a view that turned out to be wrong, written beside the decision that replaced it

   Do not leave such a fact only in the note of point 2, because a session that is
   cleared later, or that the owner starts by hand, does not see that note. If you
   add a fact to a plan that the owner approved, mark it as added after the approval.

2. Write a handover note for the session that goes on with the unit. It has these
   parts:
   - The files of the unit to read first.
   - The decisions of the owner that the next stage builds on, and each view that
     turned out to be wrong.
   - What the owner was already told or asked, as far as the next session needs it to
     talk with the owner.
   - What failed and why, but only if the unit goes back to an earlier stage for a
     repair.
3. End the note with the command below, which starts the next stage. If the section
   "Hand over to a fresh session" follows, do what it says. Otherwise you go on with
   the unit yourself. Write the note into this conversation, and then run the command:
   `katai step {{ current_stage }} start --work-unit {{ work_unit_number }}`
