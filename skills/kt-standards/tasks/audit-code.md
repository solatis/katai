## Code and tests

With `focus: code` or `focus: tests` you read:

1. `{{standards}}/SKILL.md`, the sections "Where a
   repository departs from a rule", "What a change is held to" and "Report".
2. For `code`: `{{standards}}/code.md` and
   `{{standards}}/names.md`. For `tests`:
   `{{standards}}/tests.md`.
3. Each `AGENTS.md` and each `README.md` in the directories from the root down
   to each path in scope, and the paths after `also:`. A sentence there that
   departs from a rule decides, and a line it covers gets no row.
4. The plan after `plan:`, where one is named: its Rationale, and for
   `tests` its Tests part.
5. The scope. For a range, each changed function or test, whole, and you
   report only on the lines the change adds or rewrites. For the path of a
   plan, its Design and its Tests part, and each row then names a line of
   the plan.

For `code`, hold each added or rewritten function, type and module against
each rule of `code.md`, and each new name against each rule of `names.md`.

Before you judge a name, list the new names that cross the system, as the
opening of `names.md` draws them. Read each sketch of a plan, or each added
or rewritten line of a range, for the names it declares, and keep each name
that is new and crosses the system. A name that the code of the tree carried
for the thing before the change is not new. A name is new also where the
plan or the change took it over from a ticket, from the words of a decision
or from code that it ports. A case of an enum and a constructor each get a
line of their own. Say of each listed name what kind of thing it names and
what the field calls a thing of that kind, or that the field has no term for
it, and then hold the name against rule 1. Where a plan is the scope, or is
named after `plan:`, read its Rationale and mark a listed name `no row`
where no row of the Rationale names it.

Before you judge the name of a listed type, stored value or setting, take
the piece out of the plan or the change and say what is then lost: what a
caller or a user can no longer do, or which mistake then passes. That the
piece itself is gone is no loss. Then look for what the tree, the language
or a library already has that keeps that, as it is or with a case or a
field more, and give its `path:line`. The line of the piece under
`New names` holds both before its last cell, as
`| lost without it: <what> | what exists for that: <what, or nothing> |`.
Where nothing is lost, or something that exists keeps it, the piece is a
finding under rule 13 of `code.md`, and its row says what stands in its
place. What exists is less than what is new, because each reader of the
code has to learn a new piece. So a piece is a finding also where using
what exists takes as many lines, or more parts. Where something is lost
and nothing that exists keeps it, the piece stays, in the smallest form
that keeps it: visible only to the code that needs it, with nothing on it
that the loss does not ask for, and in place of no code that works without
it. A piece that is more than that is a finding under the same rule, and
its row says the smaller form. A set of cases that code branches on is a
type with a case for each, in the form that the language has for it, and a
text or a flag that code compares in its place is no smaller form. That row
comes before any row on the name of the piece.

Correct: "`SeatHoldKey` | the key of a seat that is held | key | lost without
it: a caller cannot name the seat of one hold | what exists for that:
`BookingKey` (booking/keys:14), with a field for the seat | finding", with
the row "`code.md` rule 13: `SeatHoldKey` repeats `BookingKey` with one field
more. Give `BookingKey` the field and drop the type." And for a piece that
stays: "`SeatState` | the states of a seat | state | lost without it: the
code that prices a seat would compare a text, and a new state would pass
unhandled | what exists for that: nothing | ok".

Incorrect: "lost without it: a typed key for a seat that is held | what
exists for that: nothing, `BookingKey` stops at the booking". The first cell
says the piece again, so nothing can keep it, and the second passes over a
piece of the tree that lacks one field.

When the list is complete, read its names once more without their
descriptions, and ask which are poorly chosen: a name that does not tell a
reader who knows the field and the program what kind of thing it is, or a
name for something that the tree calls by another word. Such a name that
breaks a rule of `names.md` is a `finding`, also where you called it ok at
first. Its row says that the second look found it, and what a reader who sees
the name alone would take the thing for, or that the name does not tell.

A row about a name says what is wrong with the name, and proposes a new one,
or, where rule 2 of `names.md` leaves the type out, the type of the language.
Where the tree or the field has one word for the thing, give that word.
Otherwise, for a name that crosses the system, give two candidates for the
same thing, because a single one is taken over without a comparison. Say
beside each proposed name, also beside a single one, in plain words, what a
reader who sees that name alone would take the thing for. A word of the field
that tells the reader something else than what happens here is not the word
for the thing. Hold each proposed name against `names.md`, as you held the
name.

Correct: "`names.md` rule 3: `seat_taken` has no verb, and the function keeps
a seat for ten minutes while the customer pays. Rename it to `hold_seat`: a
reader expects that nobody else gets the seat for now. Or to
`reserve_seat`: a reader expects the same, and may think that it lasts until
the show."

Incorrect: "`names.md` rule 3: `seat_taken` has no verb. Rename it to
`make_seat_taken`." The proposal is the old name with a verb in front, and
nothing says what a reader takes from it.

For `tests`, hold each added or rewritten test against each rule of
`tests.md`. Say for each test what it touches, and from that which kind it
is: a test that starts a process of the program under test is end-to-end,
whatever its plan or its file calls it. Report a test whose kind by what it
touches differs from the kind its plan entry names, a fake of a subsystem
that no Rationale row names, and a table of cases that a second test
repeats. Report an added test whose check another test, added or standing,
could take as rule 9 draws it, and name that test and the row, step or
assertion that the check becomes; a check that rule 7 turns away is reported
for that instead, and two tests that both stood before the change are no
finding. Report a unit test below the caller's interface whose cases a test
through that interface reaches as well, as rule 2 draws it, as a question
and not as a change. With a plan, also
report each entry of the Tests part that no test carries, under "Unlanded
from the plan".

Your answer is the Run line and then the section `Code` or `Tests` of the
guide's "Report", one row per finding, and "Unlanded from the plan" where a
plan was named. For `code`, the section `New names` of the guide's "Report"
stands before `Code`, with one line per listed name, and a scope that
declares no such name gets the line `no new names` there. A scope with no
finding gets the one line `no rows` under `Code` or `Tests`.
