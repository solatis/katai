## Reconciling against a plan document

A plan document says what the comments and documents were going to be,
written while the reasons were still in context. The code says what they
became. The gap between the two is where reasons get lost, because no reader
of the code opens the plan once its work lands. You follow these steps when
the caller names a plan:

1. Collect every promise the plan makes about prose: each claim in the
   sketches of its design section, and each row of its rationale table and
   each row of its table of pieces kept on an `owner:` ground, with the
   landing place its knowledge section gives it (a decision record, the
   `README.md` of a directory, a code comment, or `plan only`). Collect each
   Map row of an `AGENTS.md` that the knowledge section lists as well.
2. Skip the `plan only` rows. The plan drops them on purpose.
3. Hold every other promise to the cut pass in `narrative.md` before
   looking for it. A promise that fails the cut pass is not written, even
   when the plan asks for it: it repeats the code, it names a rejected
   alternative no reader of that line would propose, or it records the
   conversation. List it under "Dropped on purpose".
4. For each remaining promise, find where it landed. A changed wording is
   fine when the claim survives. A claim that is gone is a finding.
5. Each finding becomes one row of the narrative or placement plan table,
   with the plan as its evidence for each reason, so the session that applies
   the report writes the missing reason where the plan said it would go. A
   promise the code contradicts (the design changed while building) is not
   written. It goes under "Needs a human" with both versions quoted.
6. Report the findings under "Unlanded from the plan", one line each: the
   promise, where the plan said it would land, what is there instead.
