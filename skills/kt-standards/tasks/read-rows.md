## How many rows

Your rows fall into two groups:

- Wrong rows say that a text is wrong: `false` and `unmatched`. Report each
  one.
- Weak rows say that a text is missing or weak: every other kind of row.
  Report at most about 8 weak rows, the ones that cost you most to get past.

The author closes each of your rows, so each row costs the author work. A
reader without a limit returned about 18 rows per part of a change, and few
of them led to a change in the code. The limit of 8 keeps that work at about
half.

`<found>` in the first line of your answer counts every weak row you found,
also those past the limit. You are done when you have written every wrong
row and at most about 8 weak rows.
