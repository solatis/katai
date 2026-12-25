Check the plans. A why you cannot verify, or a function you cannot place
under the comment rules, is always a question for the owner, because a
reason is never invented. The step `questions` after this one asks it, and
its answer goes into the plan.

Read each plan as the executor would: for each commit, can each comment be
composed from its specification alone, with every claim traceable to its
evidence, and can each of its choices be defended from the Rationale alone?
Each "no" is a gap in the Design, Rationale or Knowledge section, filled
now. Then read the plans side by side: a decision two plans rest on is a row
in both, worded the same; a stacked plan's `Base:` names the other plan's
branch, and its commits assume only what the other plan's commits deliver.

## The step check

Run the step check on each plan:

```
python3 "{{standards}}/scripts/check_steps.py" --plan "{{unit_folder}}/<slug>-plan.md"
```

Fix every finding in the sketches, the table of pieces and the Tests part,
and run the check again until its last line reports 0 findings. A finding on
a `kept beside` row is fixed by its ground or by another verdict.

## The attack

Then attack each plan, before the audits, because a finding of the attacker
changes the design that they would check. The step check runs first, so that
the attacker reads every ground the plan gives. Write the attacker's task, and
start the subagent it names with the `prompt:` line it prints, and no other
word. Pass the subagent the model that the script's `model:` line names for
the coding agent you run in, and no model where the line gives your agent the
session's model, as `kt-standards/readers.md` says. The command:

```
python3 "{{attack_script}}" "{{unit_folder}}/<slug>-plan.md" --out "{{checks_folder}}/<slug>-plan-attack-task.md"
```

Save the answer verbatim as `<slug>-plan-attack.md` in {{checks_folder}}.
Close each finding in one of four ways: a change to the plan, a question
for the step `questions`, a decline with the `path:line` in the tree
that refutes the case, or set aside, on a ground and within the limits of
"The attack" in `{{standards}}/checks.md`, whose limits on tests and on rare
cases hold for a change to the plan and for a question too; an entry of the
Tests part counts as a test. That the plan adds no test is no ground here,
because the owner has not approved it yet. A row of the plan refutes no
finding, because the plan's author wrote it, except an owner row in the
owner's words that it quotes. A finding about
an existing piece closes as rule 15 and the section "The pieces a change
meets" of `code.md` say, and a piece that the plan keeps beside the new code
after a finding goes to the review with the attacker's case. Append one line
per finding to the file, `<plan line> | changed`, `<plan line> | question`,
`<plan line> | declined: <reason>` or
`<plan line> | set aside: <ground>, <the step or the test>`. A decline
without a line that refutes the case is no decline. The attack runs once per
plan, and again after a redirect or an answer of the step `questions` only
when it changes the Design, the Rationale or the Tests part. Run the step
check again on each plan that the closures changed, until its last line
reports 0 findings.

Then read every sketch whose style line says `bare`. Its `because:` line
says why none of the function's lines makes the reader stop. When a sketch
lacks that reason, write it if it holds for every line of the function.
Otherwise sketch the notes or the walkthrough the function needs and change
its style line.

## The audits

Then audit each plan against the standards for code and tests, one run per
subject, before any code exists. Write each auditor's task, and start the
subagent it names with the `prompt:` line it prints, and no other word, on
the model that its `model:` line names, as for the attack:

```
python3 "{{standards}}/scripts/reader_task.py" audit "{{unit_folder}}/<slug>-plan.md" --focus code --out "{{checks_folder}}/<slug>-plan-audit-code-task.md"
python3 "{{standards}}/scripts/reader_task.py" audit "{{unit_folder}}/<slug>-plan.md" --focus tests --out "{{checks_folder}}/<slug>-plan-audit-tests-task.md"
```

Each row is closed in one of three ways: a change to the plan, a Rationale
row marked `proposal` that names the rule the plan departs from and why, so
that the owner rules on it in the review, or a decline with its reason. The
answer of the code audit lists under `New names` each new name that crosses
the system. A name that the list marks `no row` gets its row in the plan's
Rationale. A row about a name proposes one name or two, or that the type
goes. Weigh them, and any better word that you know, by `names.md`, and take
the best one. The old name stays only with a decline that says why the
finding is wrong, or with a `proposal` row where rule 2 of `names.md` leaves
the rename to the owner. Where the name crosses the system, the "rejected"
cell of its Rationale row holds the strongest name that lost, with what sank
it. A row that a piece is left beside the new code is declined as rule 15 of
`code.md` says. Save each answer verbatim as `<slug>-plan-audit-code.md` and
`<slug>-plan-audit-tests.md` in {{checks_folder}}, and append one line per
row, `<row> | changed`, `<row> | proposal` or `<row> | declined: <reason>`.
The review shows the declined rows as proposals. The audits run once per
plan, and again after a redirect or an answer of the step `questions` only
when it changes the Design, the Rationale or the Tests part.
