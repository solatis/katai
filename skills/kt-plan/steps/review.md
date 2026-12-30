Show all of the unit's draft plans for review in one message, in landing
order, so that the owner sees a plan before the plan that stacks on it. Then
end your turn.

The review is for the owner to read, and it holds what the owner decides or
may overrule. The work of the checks stays in their files: the step check's
last line, each finding of the attack and each row of the audits that a
change to the plan closed, each finding of the attack that a line of the
program or a passing test alone refutes or that was set aside as `test only`,
the searches, and the counts of pieces. A check reaches the review only
through what it left for the owner: a decision that the plan keeps although
the check found against it, which is a proposal until the owner settles it.
One repair of a check is shown all the same: a name that the audit's second
look found poorly chosen says under "New names:" what became of it, also
where a change to the plan closed its row.

The body, per plan in landing order: one line saying what the work item
delivers, then five labeled lists, in this order.

- "New names:" one line per name that the plan introduces and that crosses
  the system, from the rows of new names of the plan's Rationale: what the
  thing is in plain words, then its name, and why this word, which is the
  field's term for that kind of thing or, where the field has none, what
  sets the thing apart. The plain words hold for an engineer who has read
  neither the code nor the plan, so they explain no name only by another new
  name. Where the thing has a value that a user or a caller meets, the line
  gives a real one, such as a line of a file or a command with its
  arguments, and a function is told by what it does to what, such as "rounds
  an amount to two decimals". A name that replaces another adds
  "was `<old name>`". Where another piece, new or existing, has a similar
  name or task, the line says how the two differ. A type with its cases is
  one line, and an example that shows only some of the cases says so. The line
  of a new type, stored value or setting ends with what the plan would use
  without it and what that loses, from the "rejected" cell of its row. A name
  that the owner picked says so, with the date. A name with a rival that a
  reader could expect in its place, such as a second term of the field or a
  word of the tree that fits this thing too, ends with "instead of `<rival>`,
  because <reason>", in plain words. A name that the audit's second look
  found poorly chosen says what became of it: "first `<old name>`, which
  read alone was taken for <what the auditor took it for>; now `<name>`", or
  "kept, because <reason>" where the session declined the finding. The list
  comes first, because the owner who does not know what a name stands for
  cannot rule on a decision that uses it.
- "Settled by you:" one line per owner row of the plan's Rationale that
  stands under no "New names:" line, per piece kept beside the new code on
  an `owner:` ground, and per declined finding whose line in its check's
  file reads `owner, <date>`: the decision and the date, nothing else.
  A rule of the project, a general preference of the owner for it, or a
  reason of the owner that the plan writes down instead shows the sentence
  as the plan writes it, in quotes, and the file it goes into, so that the
  owner can correct it: "New rule in `templates/README.md`: "A template only
  formats what it is given."" Where the search of the frame found an earlier
  remark of the owner that says the opposite, the line quotes it under the
  sentence, with its date. Where another instruction of the repository says
  the opposite, the line names that text and says that the plan rewrites it,
  or that it stays, where "Where a reason lands" in the shape of a plan
  keeps the change from writing there. Where one only pulls against the new
  sentence, the line names it, and it stays as it is until the owner
  decides. Code that breaks the rule and that the work item does not touch
  is named too, and it stays.
- "Proposed here:" one line per decision the plan made that the owner may
  overrule: the decision, what it gains and what it costs, such as a copy,
  more memory or a guarantee given up, then "instead of <alternative>,
  because <reason>", so the owner rules on it here and not at the code.
  Where the decision adds code that the alternative does not need, the cost
  names that code, such as "a type and its two conversions". These are the
  proposal rows of the Rationale, and the decisions that the plan keeps
  although a check found against them, each where the owner has not settled
  it:
  - a `kept beside` row of the Design's table, with its ground: "<piece>
    stays beside the new code", instead of ending it;
  - a piece kept after a finding of the attack, and a rule, list of cases or
    order of calls that a sketch holds and the tree or another sketch holds
    too, with the attacker's case as the alternative;
  - a finding of the attack that was declined, unless a line of the program
    or a passing test alone shows that the case cannot happen, with the
    attacker's case as the alternative and the ground, with its place, as
    the why;
  - a finding of the attack that was set aside as `nobody does this`, in
    ordinary words and without the label, with the attacker's case as the
    alternative and the step as the why; it is settled as a declined one;
  - a row of the audits that was declined, with the rule as the alternative
    and the reason as the why.

  A row of a new name that crosses the system stands under "New names:" and
  not here, and so does a declined finding of the audit's second look.

  Any line of this list or of "New names:" that adds a type, an interface
  or a memory layout also gets, under it, the sentence that "Output" in the
  frame asks for and a fenced block that shows a caller building one and
  reading a value from it in the language of the code, or a drawing of its
  bytes for a layout.

- "Removed or renamed:" one line per `ended`, `merged into`, `renamed to` or
  `moved to` row of the Design's table: the existing piece, what happens to
  it, and where its callers and tests go.
- "Where:" the values of `Ticket:`, `Lands on:`, `Reviewer:`, `Steps:` and the
  merge style. Those that the local note or an instruction file holds share
  one line, "as recorded". Each other value gets a line with its source: a
  value of the repository state or the covering skill. A wrong value meets the
  owner here, before any code. Below them, each sentence that the step
  which writes down the owner's answers wrote, with where it went.

A label with no rows is left out. One decision per line, the decision
before its reason, in words the owner reads without opening the plan: a
label of the plan's table, such as `kept beside` or `ended`, becomes what it
says about the piece. The review holds no open question, because the step
`questions` asked each one before it. The approval settles the proposals.
Where the saved answer of the attack or of an audit is
missing, one line after the lists names that check as not run.

Correct: the attack listed ten findings; nine changed the plan, and a line of
the program refuted one, which stays in its file. The review gives the work
item's line, two names under "New names:", the first as "What tries a failed
upload again is `UploadRetrier`. The field has no term for it, and the name
says what it does" and the second as "The largest body that a request may
send, `1048576` bytes, is `MaxBodyBytes`. The field says maximum for an upper
limit", one owner row under "Settled by you:", four proposals under
"Proposed here:", and one "Removed or renamed:" line: "`maxBodyBytes`
becomes `MaxBodyBytes`; its one caller, `readBody`, follows."

Incorrect: the review opens with "Attack:" and the nine findings that the
plan already absorbed, "Step check: 0 findings in 1 file", and "Left beside
the new code: nothing. Searched: <two grep commands>", so the owner reads
the work of the checks before reaching the four decisions to rule on.

Incorrect: "What brings an amount into the form the invoice wants is
`round_to_cents`." Only the author knows which form that is. Correct: "What
rounds an amount of money to two decimals, so that `2.346` gives `2.35`, is
`round_to_cents`."
