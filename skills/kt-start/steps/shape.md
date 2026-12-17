## Shape each work item

Before you shape the first work item, read rules 13 to 18 and the section
"The pieces a change meets" of `{{standards}}/code.md`, because each work
item's shape holds that table.

The report explains the unit to the owner before it lists anything, so
settle its shape before writing. From what you read, decide for each work
item:

1. The outcome: what a caller, a user or a maintainer can do or rely on
   when the work item is merged, and which features wait for a later work
   item.
2. The end state: what each piece that the work item reaches would be had
   this requirement been known when the piece was written, in plain
   sentences, one per piece that it ends, merges or leaves beside the new
   code. Write them first. Then the table of `code.md`, "The pieces a change
   meets", with a verdict in each row.
3. Its base: the repository's base, or the work item whose code it needs,
   which makes it a stacked branch on that work item's branch. Stack only
   when the code needs the other work item's commits, or when the owner
   would never merge one without the other; an independent work item can
   merge alone.
4. Each design choice it requires: the option you take, the alternative it
   beats, the reason, and what settles it. A choice an `owner` source settles
   carries that path. A choice that only `agent` sources settle, or that the
   sources leave open, goes to the owner in the challenge round, the step
   after this one. What the owner answers is settled by the owner. What the
   owner leaves to you is a proposal: you still pick, you say that the pick is
   yours, and the approval of the plan review settles it. A choice that
   contradicts a settled decision, or that would make a work item materially
   different work, is not yours to make; it goes under Open questions.
5. Each constraint it must honor: a settled decision, a rule of the
   instruction files, or a gotcha of the tree, with its path and its
   provenance. A constraint binds a piece only where its condition holds
   for that piece, and the row of that piece cites it in its "because".
   The report folds each other constraint into a decision.

A choice two work items share, such as one error type for two commands, is
settled once, for the unit, and both work items carry it.
