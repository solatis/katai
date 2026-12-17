## Triage

This is for existing tickets. Each is on a subject of its own, so the context
of one serves no other: reading the tree for every candidate costs one
context load per candidate, and the owner picks one or two. So the seed
reads the tree for the pick, and nothing reads it before.

What is in flight, which is no candidate:

{{in_flight}}

Triage from what the listing printed: each ticket's key, its title and what
else the listing shows, such as a label, a milestone or a parent ticket.
Read a ticket's body only where its title does not say what the ticket asks
for.
Read no code, no document and no source outside the repository. The one
read of the tree is a search, of the files or of `git log`, for a name that
a title gives, where the title reads as work that may have landed. A
candidate that this search shows as landed, or whose title or body places
its work in another repository, is reported in one line and not offered.
Whether an offered ticket is blocked, and how large it is, the seed finds
for the pick.

The label of such a choice is the ticket's key and its title in a few words,
with no commit count. The description is one sentence: what the ticket asks
for, in plain words. Recommend the first candidate in the order they were
found, or a set whose titles share a subject, with that as the reason.
