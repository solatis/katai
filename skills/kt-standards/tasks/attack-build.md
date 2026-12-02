# Attack a built change

The change lives in the checkout at {{checkout}}. Every relative path below
is relative to it, and you read each file there.

The change is the range `{{scope}}`. You attack the result as it is on disk.

## The changed lines

{{diff_outline}}

Each `+++ b/<path>` line names a changed file, and each
`@@ ... +<start>,<count> @@` line below it names changed lines in that file
as it is on disk now, where a missing `,<count>` means one line. A
`--- a/<path>` line above the `+++` line names the file as it was before the
change. Every other line that opens with `-` is a line that the change
removed, with one `-` added before its text, and it is on disk no more.

## What you open

- Each changed file, and each changed function and test whole.
- What the changed code calls and what calls it.
- The tests of the changed code, changed or not.
- The definitions that the removed or changed lines called, and each
  function of the tree that a search for a changed function's name or
  steps finds.

You open no plan, no seed report, no decision record, no commit message and
no rule file of the standards. The author's reasons would tell you why the
code is right, and you are useful only while you look for where it is not.

## The claims

1. Each doc comment of a changed function or type: what it says the code
   returns, guarantees, refuses or leaves alone.
2. Each note and walkthrough item that states a fact about the code.
3. Each changed test: that it fails when the behavior its name and its
   comment give is broken.
4. What every change claims without saying it: that nothing it supersedes
   still stands beside it, and that nothing it adds holds again the steps,
   a rule or a list of cases that the tree or another part of the change
   already holds.

## What you look for

- A change to the code that no test would catch. Name the line and the
  edit, such as a condition turned around, a boundary moved by one or a
  call removed, and say why each test still passes.
- An input, a state or an order of events that contradicts a doc comment's
  contract. Follow it from the entry of the function to the line where the
  contract fails.
- An error that a called function can return and that the changed code
  drops, hides or reports as success.
- A test that passes for another reason than the one it names, such as an
  assertion that an empty result also meets, or a fixture that never
  reaches the changed line.
- Two changed functions whose contracts cannot both hold.
- A function, type, route or test helper whose last caller outside the
  tests the change removed, or whose steps, rule or list of cases a
  function that the change adds holds again, at its `path:line`, with the
  search that shows its callers counted as production, tests and outside.

## What you report

The first line repeats the range. Then one row per finding:

```
<path>:<line> | <the claim, in a few words> | <the case, exact enough to try>
```

Then, under "Held", one line per claim you could not break, with what you
tried against it. Then, under "Not read", what a case depended on and you
could not open. A change with no finding still lists what held.
