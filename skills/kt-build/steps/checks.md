After the last code commit of {{work_item}}, read `{{standards}}/checks.md` and
run its checks, in its order and as it writes them: the attack, the audits of
code and tests, then its steps 1 to 6. Run each check through the command it
names, in {{worktree}}, so that each reader's task names the folder where the
change lives. Its range is `{{range}}`, its plan is {{plan}}, and the two
audits of code and tests take `--plan {{plan}}`. The deny patterns of its step
1 come from the decision records, {{records}}, and the repository is
{{owner}}, which says whether the checks hold only the lines that the owner
wrote, as `checks.md` says in "Held to the owner's lines". Each task file goes
into {{checks_folder}}. `checks.md` holds the procedure, and the build adds
this:

- Each answer is saved verbatim in {{checks_folder}} before any of its
  findings is closed: the attack as `{{work_item}}-build-attack.md`, the
  audits of code and tests as `{{work_item}}-audit-code.md` and
  `{{work_item}}-audit-tests.md`, the answers of the first reader round, in
  the order of the parts, as `{{work_item}}-read-1.md`, the answer of the
  second round, or the line that no second round was due, as
  `{{work_item}}-read-2.md`, and the audit of step 5 of `checks.md` as
  `{{work_item}}-audit.md`. An audit with nothing to read,
  such as the tests audit of a change that adds no test, is skipped, and the
  review says so.
- Below each answer, without changing it, one line per finding says how it
  was closed. In the attack's file: `<path>:<line> | fixed <sha>`,
  `<path>:<line> | fixed <sha>, no test: <why>`,
  `<path>:<line> | question`, `<path>:<line> | declined: <reason>` or
  `<path>:<line> | set aside: <ground>, <the step or the test>`; a
  decline without a line that refutes the case is no decline. In the files
  of the audits of code and tests: `<path>:<line> | applied <sha>`,
  `<path>:<line> | question` or `<path>:<line> | declined: <reason>`. In the
  two reader files: the lines of "What the files keep" in `checks.md`. In
  the audit's file: `<section>: <finding> | applied <sha>` or
  `<section>: <finding> | declined: <reason>`.
- A rename or a restructuring is a `refactor` commit of its own, and comments
  and documents land in one `docs` commit per file. The findings of the last
  step check, step 6 of `checks.md`, are fixed in one more commit. Each commit
  of the checks passes what the step that landed the commits asks of a commit.
- A finding of the attack that only a design change answers is a deviation
  from the plan and is asked of the owner. There is no second attack.
- A comment that closes a reader's stop is written from a `path:line`, a
  test, a Rationale row of the plan or an answer of the owner, and it answers
  the question without copying its words. A statement a reader believed
  false is fixed, or it stays with the line that shows it true as the reason.
- In the audit of step 5 of `checks.md`, a proposal to cut a note that closed
  a reader's stop is declined, with that stop as the reason. An "Unlanded
  from the plan" finding lands in a commit, or it is declined with the reason
  it was dropped. The merge stage marks the plan merged only when each
  "Unlanded from the plan" finding has its line. A "Rationale unknown"
  finding is a question to the owner.
  "Dropped on purpose" and "Needs a human" findings get no commit.
- Ask the questions of the reader rounds and of the audit together, before
  step 6 of `checks.md`, in one message for the work item, one question per
  question, and end your turn until the answers come. Each answer lands in
  the `docs` commit of the file it concerns.
- The work item reaches the push only when all of this step has run: the
  attack, both audits of code and tests, steps 1 to 6 of `checks.md`, and
  the questions above.

Incorrect: you do the cold read and the audit yourself from the rule files,
without starting their readers. The review says "reader: no stops, audit:
clean", and `{{work_item}}-read-1.md` does not exist, so nothing shows the owner
that no reader ran.
