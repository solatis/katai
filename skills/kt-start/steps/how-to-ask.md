## How to ask

Ask the owner every open question, one question per choice. Group the
questions by subject, one round per subject: the questions of a subject go
out together, and the next round and the report wait for their answers.
The values asked once are a subject of their own.

The context you loaded is not in front of the owner. So the question text
carries the context first, before it asks anything: what the thing is and
what it does today, in plain words ("a client reads the feed one page at a
time, and each answer carries a cursor the client sends back for the next
page"); what the work item changes about it and why that raises a choice
("this work item adds the first cursor, and every client stores it, so its
form is fixed now"); then the question. An identifier appears only after
the sentence that explains it, in parentheses, so that the owner can find it
in the code. The question runs three to six sentences; a one-line question
is a sign that the context was left out.

The choices follow the same rule. Each choice is a label in plain words, not
in identifiers ("the last item's id", not "next_cursor() -> u64"), followed by
what it does, what it costs and what it keeps open, naming an identifier only
after saying what it is. The choices are: the approach the sources record,
named by its path; the end state of Shape each work item, where it differs;
a third where a real one exists. Each choice names the pieces it ends and
those it leaves beside the new code. What rule 15 of
`{{standards}}/code.md` says keeps nothing is no cost of a choice and no
reason of a recommendation. Keep them in that order, with your
recommendation after them, on a line of its own with its reason in one
clause, and never in a choice's label. The owner can always answer in words
of their own.
