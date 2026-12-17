Ask the owner what you are unsure of. This step runs after the rules are
read, before the plans are written, and again after the plans are checked.
A resumed review and an answer that adds a work item lead here too. Where a
work item of the unit has no plan yet, this step comes before the plans.
Otherwise it comes after the checks.

First read the owner's review channel for the answers to the questions of
this unit that a session already sent, and write each answer you find down
as below. A question that waits unanswered ends your turn.

Before the plans, the questions come from each entry of the seed report's
Open questions at {{seed_report}}, among them each rule conflict that the
step `rules` added. They also come from each choice that you already see
the plans will need, from the seed report's Decisions and Existing pieces.
After the checks, they come from each question that the check step, the
attack and the audits left for the owner. After an answer adds a work
item to a unit whose plans are checked, some work items have plans and the
new one has none. Both sources then hold, and the step `write` after this
one writes the missing plan.

Ask a question where you are unsure and the choices differ in what the work
item delivers or in what it costs. Also ask each entry of the Open
questions whose choice is not yours to make, whatever you would pick: a
question the owner deferred to the planning, a choice that contradicts a
decision the owner settled, and a rule conflict. Every other choice is a
Rationale row of its plan marked `proposal`, which the approval settles. The
review shows such a row under "Proposed here:", or under "New names:" where
it is the row of a new name that crosses the system. An answer that leaves
the choice to you also becomes such a row. Send the questions one round per subject,
in the form that "Asking and reviews" in the frame gives, and end your turn
until the answers come.

Write each answer down where a cleared session finds it:

- An answer about a work item that has no plan yet goes into the seed report's
  Decisions section, as `settled by owner, <date>`, and its entry leaves the
  Open questions section. The answer to a rule conflict goes there too, and
  the step `answers` after the plans moves it where the owner ruled.
- An answer about a work item that has a plan becomes an owner row of the
  Rationale of that plan, and the plan changes as far as the answer reaches.

Once this step ends, no plan and no review holds an open question.

Correct: the seed report holds two open questions. One is a choice that is
yours to make, and it becomes a proposal row of its plan. The other decides
whether the work item changes the format on disk, so you ask it, the owner
answers, and the answer goes into the report's Decisions before the plans
are written.

Incorrect: the review ends with ten open questions, each with a
recommendation, for the approval to settle.
