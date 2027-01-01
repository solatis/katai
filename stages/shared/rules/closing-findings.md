## Closing findings

A finding is open until a line closes it, and one with the line `question` stays open
until the owner's answer is carried out. Close each finding of every answer, and
start with the first answer that comes. What stands below `## Notes` is no finding and
needs no line.

Write the line into the answer file, below the heading `## Closed`. If the file has no
such heading, add it below the last finding and the notes. A line names one or more
findings by their numbers, then a colon, then one of the forms below it. It stays one
line, however long the reason is:

<example type="correct">
## Closed

1: fixed 9e01d4a
2, 4-6: declined: refuted, `get` compares the length at `store.c:126`
3: ticket
</example>

- `applied <commit>`: the commit made the change that the finding asks for.
- `fixed <commit>`: the commit repaired the defect that the finding shows.
- `applied in the plan`: the same two for a finding on a plan, which has no commit.
- `ticket`: the defect is on the list of tickets that the owner gets to confirm.
- `declined: <reason>`: nothing changes, on one of the four grounds below.
- `question`: the owner decides.

Name the commit that holds the repair and no other, because katai tells from it which
commits a reader has still to read. katai takes a line of any other form for a mistake,
and the finding stays open.

### How to decide

Go through these steps in order for each finding, and stop at the first that fits:

1. The owner has decided this very case, for example that a defect is not repaired. Do
   what they decided. If that is to leave the defect, decline the finding and name the
   decision. The decision covers no case that is only similar, and its
   exceptions stay exceptions.
2. The finding is wrong. Decline it as refuted, and name the place that refutes it.
3. The finding shows a security hole, lost or damaged data, a wrong result or a lost
   warning that nobody is told of, or it shows that something a person asked for is
   missing. Never leave such a finding alone, even if the case is rare. Repair it. Only
   if it is a security hole or lost data and the repair costs more than the harm, close
   it as `question` and ask the owner.
4. The finding asks for the reason of a value that an agent chose, and there is no
   deeper reason. Decline it and say so.
5. The case needs a step that no user and no caller takes, now or with work that is
   planned. Decline it as left alone, and name the step.
6. The repair costs more than the harm. Decline it as proposed: you propose to the
   owner to leave it, and they can still ask for the repair. Name the harm and the cost
   in the reason, and write the finding as a line of your next review message.
   Some findings show no defect and only say that no test would notice a mistake. That
   nothing tests a behavior is no harm. Add the test only if the mistake would do what
   step 3 names. A mistake that stops somebody, or that they see at once, gets no test
   here: decline it, however small the test is.
7. Otherwise repair it.

Where the owner has decided nothing, steps 2, 4, 5 and 6 give the four grounds of
`declined`. There is no fifth. That the
line of the finding lies outside the change is no ground. If step 7 says to repair a
defect there, do it in a commit of its own where one commit can hold the repair and
there is one right way to do it. Otherwise close the finding as `ticket`.

<example type="incorrect">
3: declined: this change does not touch `clock.py`
</example>

<example type="correct">
3: ticket
</example>

<example type="correct">
3: declined: left alone, every caller passes the monotonic clock, which never runs back
</example>

Decide each finding yourself, unless step 3 or the rules for asking make it a question.
A finding that you closed as `question` stays open. Once the owner's answer is carried
out, add a second line for it in any other form.

### The order

Among the answers that are there, first close the findings that ask whether a new type, a
new stored value or a new setting is needed at all. If it goes, the other findings on it
close with it. Do not wait for a reader because of this order. If such a finding comes
later and the piece goes, leave the lines that closed the other findings on it as they
are.
