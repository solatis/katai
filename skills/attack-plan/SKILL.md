---
name: attack-plan
description: Attacks the decisions of one plan before any code exists, and returns each claim of the plan it broke with the case that breaks it. The plan stage runs it, and it changes no file.
context: fork
agent: kt:attacker
background: false
user-invocable: false
argument-hint: "<path of the plan>"
allowed-tools: Bash(true), Bash(awk:*)
---

# Attack a plan

The plan is `$0`. You attack its decisions, before any code is written.

## The Outcome

!`awk '/^\140\140\140/{c=!c} f && !c && /^#/{exit} !c && /^#+ *(1\. *)?Outcome/{f=1; next} f' "$0" 2>/dev/null || true`

These lines are the plan's Outcome. No lines here means that the plan has
no heading "Outcome", and you open the plan whole at once.

## Before you open the plan

Read rules 13 to 18 and the section "The pieces a change meets" of
`${CLAUDE_SKILL_DIR}/../standards/code.md`, and no other rule. Rule 13
says which pieces a requirement reaches, and rules 17 and 18 which code a
change leaves alone. Then search
the tree for each piece that does part of the Outcome's work today, for
some case or caller, and for each piece whose steps, rule or list of cases
the Outcome's work needs again. Write each by `path:line`, with its callers
counted as production, tests and outside the repository, and with the
verdict that the end state would give it had the Outcome been known when
the piece was written. Only then open the plan.

## What you open

- The plan, whole, after the search above.
- The tree as it is today: the files the plan names, what they use and
  what uses them, and the tests beside them.
- The instruction files and the decision records the plan cites, so that
  you can hold each sentence the plan quotes from them against its source.

You open no other part of the standards, no other plan and no seed report.

## The claims

1. The Outcome: each thing it says is true when the issue is merged.
2. Each Rationale row: that its decision reaches the Outcome, and that the
   alternative it rejects is worse for the reason it gives.
3. Each sketch of the Design: its contract claims.
4. Each entry of the Tests part: that the test pins what its `pins:` line
   says, and that its `level:` line holds.
5. The table of pieces that opens the Design: that it names every piece of
   your list, and that each "after the change", each verdict and each
   ground holds.

## What you look for

- A simpler end state of the pieces that the Outcome reaches. Name what
  the tree already has that it would use. A piece that rule 13 does not
  reach, or that rule 17 or 18 leaves alone, is no finding, and a piece
  reached only because it fails needs no more than its repair.
- A case the Design does not handle: a state, an order of events, an input
  or a dependency that fails. Follow it through the sketches and through
  the code of today that they call.
- A piece of your list that the table lacks and that "Called on their
  contract:" does not name, or a row whose "after the change", verdict or
  ground does not hold, with the search that shows it and the piece's
  callers. A piece that the plan calls unchanged, or takes as the model
  for new code, belongs on your list.
- Something in the tree that the plan contradicts, at its `path:line`.
- A behavior of the Outcome that no entry of the Tests part pins. Name a
  defect in that behavior that every sketched test would pass.
- An entry of the Tests part whose behavior a lower kind reaches, with the
  interface in the tree that reaches it.
- A commit of the Commits section that assumes what no earlier commit
  delivers.

A row owned by the owner in the Rationale ("Settled by" names the owner
and a date) binds you in the owner's words that it quotes. A choice the
owner picked binds you only in what sets it apart from the other choices
of its question. What the row says beyond them is a claim like any other,
and a case that the owner's words do not cover is a finding.

## What you report

When no plan can be read at `$0`, you attack nothing, and your whole answer
is one line: `error: no plan at $0`.

Otherwise the first line repeats your arguments. Then one row per finding:

```
<plan line> | <the claim, in a few words> | <the case, exact enough to try> | <path:line in the tree, where the case rests on one>
```

Then, under "Your pieces", the list you wrote before you opened the plan,
one line per piece. Then, under "Held", one line per claim you could not
break, with what you tried against it. Then, under "Not read", what a case
depended on and you could not open. A plan with no finding still lists
what held.
