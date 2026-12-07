### The `candidates` pass

Sort the marks, name what failed and the homes, and write the two summary
lines, as above. Take no before and after yet. Number the lessons `L1`,
`L2` and on, classes first and then places, because the owner picks them
by number and the `draft` pass keeps the numbers:

```
Unit: <unit>
Repository: <host>/<owner>/<repo>, <own | shared>
Issues: <slug> (<item>, branch <branch>, #<n> at <head sha>); ...
Seeded: <the `Seeded:` line of the seed report>
Plans approved: <the `Plans approved:` line of the seed report>
Reviewed: <the `Date:` line of the waiting record>
Recorded: <YYYY-MM-DD>
Review channel: <the reference of each review conversation of the unit>; ...
Marks: <n> in <m> reviews: <k> decisions, <p> places, <c> in classes
Went right: <one sentence>
Went wrong: <one sentence>

- L<n>. Class: <the kind of defect, in a few words>
  Assessment: <one sentence: what the work kept doing and why that is a defect>
  Marks: "<the owner's words>" (<review>); ...
  What failed: <one of the four>; home: <katai | this repository | the owner's configuration>
  Asked: yes, where an entry of `asked.md` is among its marks
- L<n>. Place: <what was wrong, in a few words>
  Assessment: <one sentence>
  Mark: "<the owner's words>" (<review>, <kind of place>)

Decisions: "<the owner's words>" (<review>); ...
```

Shorten a long mark to the words that carry it, with `...` where you cut.
The header lines from `Repository:` to `Review channel:` take their values
as "The header lines" above says, so that a record without a picked lesson
carries them too.
