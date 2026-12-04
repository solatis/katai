# 0025. The cold read closes its rows by tier, and a second round reads only fixes of code

Date: 2026-12-04

## Context

The cold read of `checks.md` sends a reader over each part of about 300
changed lines. The reader returns rows, one per place where it stopped, and
the session closes each row: by a rename, a comment, a question to the owner
or a decline with its reason. A second round then read what the closing
changed, whenever it changed a comment, a document or the code.

An analysis of about a hundred reader runs found that the closing work, and
not the number of readers, is what a build pays for:

- A reader returned about 18 rows. About a third of them were `term` rows,
  about a term that a comment used before any comment defined it, or
  `plain` rows, about a sentence that a reader could follow only with
  effort.
- Few rows led to a change in what the code does: about one stop in
  sixteen in the first round, and about one in a hundred in the second.
- A second round after comment changes stopped about as often per reader as
  the first, mostly at the comments written to close the first. It never ran
  out of stops, because it read the answers to the round before.
- The reader kept a stop that a later line of the same function answered,
  as its task asked, and the session then declined such stops one by one.
- Starting one more reader adds a fixed cost of about a twentieth of what
  the reader's own run costs in all. Most of the cost lies in the session, which
  closes the rows.

## Decision

- The reader looks for the answer to each stop in the same function, its
  comments and, in a test, the test's setup, and reports the stop only when
  it finds none there. A value whose meaning stands only in another function
  stays a stop, because a call whose meaning the line does not show is what
  the cold read is there to find (owner, 2026-12-04).
- The rows fall into two groups. Wrong rows say that a text is wrong:
  `false` and `unmatched`. The reader reports each, and the session closes
  each on its own. Weak rows say that a text is missing or weak: `stop`,
  `plan`, `empty`, `repeats`, `plain` and `term`. The reader reports at most
  about 8 of them per part, those that cost it most to get past (owner,
  2026-12-04).
- The reader holds the limit, and not the session after it, because only the
  reader knows which stops cost it most, and a limit after the answer saves
  nothing on the reader.
- The number 8 is set against the measured average of about 18 rows per
  reader, of which few led to a change. It keeps the rows that a session
  closes per part at about half of those 18. Nobody has measured how many of
  the stops that matter a reader still reports under the limit.
- The session may decline several weak rows together, on one line of the
  review, with one reason that holds for each of them. The reason is one of
  the reasons of a single decline: the language or its standard library,
  the line already answers it, or a line outside the change. A missing
  comment where a reader stops stays a defect, so a batch takes no other
  reason.
- `plan`, `empty` and `repeats` are weak rows, because each says that a
  comment is missing or weak and none says that one is wrong. A gap whose
  row the limit drops still reaches the audit, the reader of step 5 of
  `checks.md` that holds the change against the rules for comments. The
  audit lists each function that needs a walkthrough and has none, which a
  `plan` row would have named. A walkthrough is the comment at the top of a
  function's body that says how its steps work together. The audit also
  proposes to cut each comment that tells nothing or repeats its code, which an
  `empty` or a `repeats` row would have named.
- The second round runs only when the closing changed code, by a rename, a
  restructuring or a fix, or corrected the statement of a wrong row (owner,
  2026-12-04). `unmatched` counts with `false`, because a reader may file
  the same wrong sentence as either. One reader reads all of the fixes, and its
  weak rows share one limit. The part list takes `--whole` for it, which
  asks for one part. A `--size` passed through would be a number that the
  caller must pick large enough for each change. When no
  round is due, the session saves one line that says why, because a check
  counts as run only when its saved answer exists.
- Record [0003](0003-output-is-bounded-by-kind.md) rejected a cap on the
  words of a message, because a cap is a quantity where the defect is a
  kind. The limit here falls only on rows that the reader has already sorted
  by kind, and the kind that says a text is wrong has no limit.
- The `term` row of record [0002](0002-comments-say-what-the-code-does.md)
  stays, as a weak row.

## Rejected alternatives

- Bigger parts, so that fewer readers run. Rejected: fewer readers return
  fewer rows only because each reader notices less, and the part of 300
  lines keeps the recall that was measured for it.
- A shorter list of the constructs at which a reader stops. Rejected: it
  matters less once the limit holds, and the owner left it out.
- A second round after any changed comment. Rejected: it never runs out of
  stops, because it reads the answers to the round before.
- A limit that the session applies after the reader. Rejected: it saves
  nothing on the reader, and the session cannot judge which stops cost a
  reader most, because it already knows the code.
- Several readers in the second round, one per part. Rejected: the fixes are
  small next to the change, and each further reader adds rows to close.
- An answer anywhere in the files the reader opened. Rejected: it would drop
  the stop at a call whose meaning stands only in the body of the function
  it calls.
- A cheaper model for the cold reader. Rejected for now: nothing has
  measured it, and it may add the weak rows that this decision cuts. It
  comes back with a comparison of both models on the same parts: the total
  rows, the wrong rows found and the cost of closing them.

## Consequences

- A comment written to close a row of the first round is read again only by
  the audit, unless code changed too.
- A gap that falls below a reader's limit reaches only the audit.
- A stop that a later line of the same function answers is no longer
  reported, so a line that makes a reader wait for its answer goes unmarked.
- One reader over large fixes reads past the part size whose recall was
  measured, and its weak rows share one limit.
- A repair of existing code and documents changes no code, so its second
  round runs only when it corrected a statement that a wrong row named.
- Each build saves a second-round file, also when no round was due.
