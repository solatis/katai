# 0006. An attacker tries to break the claims of each plan and each built change

Date: 2026-11-28

## Context

The cold reader says whether a change can be read, and the auditor whether
it follows the rules. Neither asks whether what the change says about itself
is true. A function can be readable, follow every rule and still return
success on a failed write, and a test can be of the right kind and still
pass when the behavior it names is broken. A plan can pass its form check
and its audits and still build a type the tree already has.

## Decision

A third agent, `kt-attacker`, assumes each claim is false and looks for the
case that shows it. A finding is a case the author can check without the
attacker: an input, a state, an order of events, a change to the code or a
simpler design. For each claim it could not break it says what it tried, so
that a claim that held can be told from one that was not attacked.

Two checks run on it, because the claims of a plan and of a built change
differ, and so does what the attacker may open:

- The attack on a plan, whose task `attack_task.py` of `kt-plan` writes,
  attacks decisions: the Outcome, the Rationale rows, the table of pieces,
  the contracts of the sketches and the entries of the Tests part. Its task
  holds the plan's Outcome alone. It searches the
  tree for the pieces that the Outcome's work meets and writes what the end
  state does with each before it opens the plan, so that the author's
  reasons do not shape that list. Then it reads the plan and the tree of
  today.
- The attack on a built change, the task `attack-build` of
  `reader_task.py`, attacks the result: the doc comments and the tests of
  the changed code, and the claim that every change makes without saying
  it, that nothing it supersedes stands beside it and nothing it adds
  repeats the tree. It reads no plan, because the author's reasons would
  tell it why the code is right.

The attack on a built change reads no rule file. The attack on a plan reads
rules 13 to 18 of `code.md` and its section on pieces, because the plan's table
states its claims in their terms. It also reads rule 7 of `tests.md`, because
it reports a missing test only where that rule gives one. It reads no other
rule. Each runs first among the checks of its stage that read the design,
because its findings change the most. A finding is closed by a change, a
question to the owner, a decline that names the line that refutes the case, or
it is set aside: it is true, and nothing is done, because nobody takes the step
that it needs or because only a test is missing that is not worth its cost.
Without that way a session built each true finding, whatever it was worth. A
row of the plan refutes no finding, except an owner row in the owner's words
that it quotes. The answers are saved as `<slug>-plan-attack.md` and
`<slug>-build-attack.md`, each finding with how it was closed. The reviews show
only the findings that were declined on another ground than a line of the
program or a passing test, or set aside because nobody takes the step, as
decisions the owner may overrule, as record 0003 says.

## Rejected alternatives

- One skill that takes a plan or a range. The auditor can do that because
  its rules are the same for both. The attacker's claims, what it opens and
  the form of a finding all differ.
- The attacker's questions as a focus of the auditor. An auditor that cites
  rules reports departures from rules, and a case that breaks a claim breaks
  no rule.
- A build attacker that reads the plan. It would inherit the reasons and
  stop finding what the author missed.
- A second attack after the fixes. The fixes carry their tests, or a line that
  says why there is none, and the audits and the readers still read them.
- Adding the attacker only after a unit had been built under records 0004
  and 0005, so that one change is judged at a time. The owner chose to land
  the whole design at once, so the first units judge the three readers
  together.
- A designer agent at the seed that writes the end state from a brief
  without code. Its isolation rests on its prompt, it would outrank the
  session that read the code without a ground, and it adds a run to every
  seed. The plan attack's list before it opens the plan gives a second end
  state from a context that the author's reasons have not reached.
- An attacker that knows no term of the rules. The plan's table claims that
  a piece stays on a ground of rule 15, and a claim whose terms the
  attacker cannot read cannot be attacked.

## Consequences

A plan stage and a build stage each start one more agent run per work item. The
attack reads more of the tree than the other readers, so it costs the most
of them.

The prompts of the attacker rest on no unit built with them. The first
units show whether its findings are cases or opinions, and the examples in
`skills/kt-standards/subagents/kt-attacker.md` are the place to correct
that.

`attack_task.py` of `kt-plan` cuts the plan's Outcome into the attacker's
task, because an attacker that reads the plan whole has the Design in its
context before it searches. The attack on a plan is the plan stage's own
check, so its task lives in `kt-plan`. The audits of a plan run through
`reader_task.py` of the standards beside `kt-plan`.
