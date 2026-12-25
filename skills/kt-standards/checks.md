# The checks after a change

The session that owns a change runs these checks after its last code commit
and before the change leaves the session. The checks run in the order of how
much their fixes change. The attack comes first, because a finding of it changes
what the code does. The audits of code and tests follow, because a row of
theirs changes code. The checks of comments follow, because they
read the code as it then is. Each check is a script's output or
another agent's answer, and the session saves each answer where the stage
says. Outside a stage, the session makes a folder for the change outside the
checkout, such as with `mktemp -d`, and saves each answer there as a file of
its own. Because the folder lies outside the checkout, no answer reaches a
commit, and the session's report names the folder. `<base>` is the revision
the change started from. `<scripts>` is the absolute path of the scripts
folder, as `SKILL.md` of this skill shows it in "The scripts". A check that
runs in a subagent has two moves: the command of `reader_task.py`, and the
start of the reader with the `prompt:` line that the command prints, as
`readers.md` says.

## Held to the owner's lines

Where the stage printed `owner: shared`, the checks judge only the lines that
the change adds or rewrites, because the rest of the code belongs to other
people. Where the stage printed `owner: own`, the checks of comments and
documents cover whole files, and the audits of code and tests still hold to
the lines that the change adds or rewrites. "What a change is held to" in
`SKILL.md` says when an `owner:` line counts as shared.

- The step check runs with `--lines <base>...HEAD`, in steps 1 and 6.
- A reader's stop on a line that the change does not touch is declined with
  the reason "outside the change", in step 3.
- The audit gets `--lines`, in step 5.
- A comment block that another author wrote stays as "What a change is
  held to" in `SKILL.md` says, and its finding is listed in the review
  under "Not acted on".

## The attack

Before every other check, run the attack: `reader_task.py attack-build
<base>...HEAD --out <file>`, and start its reader with the `prompt:` line
that the script prints. The attacker reads the changed code and tests and
what they say about themselves, and no plan. Save its answer verbatim. Close
each finding in one of four ways:

1. A fix, with the test that pins it where rule 7 of `tests.md` gives one.
   Where it fits, the test is a case of a test that exists. The test is left
   out where it needs support code written for it alone, such as a fake
   server, a simulated clock or a parser, or where it guards against a failure
   that nobody meets. Where a fix has no test, the closing line says `no test`
   and why. A generator of inputs and a file kept as test input are no such
   support code.
2. A question to the owner. A true case that is rare, and whose fix adds a
   mechanism such as a lock or a retry, is one, and "do nothing" is among its
   choices.
3. A decline, with the line of code or the test that refutes the case.
4. Set aside: the finding is true, and nothing is done about it.
   - `nobody does this`: no user or caller takes the step that the case needs,
     now or with work that is planned. The closing line names the step.
   - `test only`: the code is right and only a test is missing, and rule 7 of
     `tests.md` gives it none, the approved plan adds no test, the test needs
     support code written for it alone, or it guards against a failure that
     nobody meets. The last two grounds do not hold where no test reaches what
     the change was made for.

A fault of the code that a user meets in ordinary use, such as a mistyped input
or a write that loses data, is fixed or asked, not set aside. So is damaged
stored data of a user, and so is a security fault: someone who means harm reads,
changes, runs or crashes what they may not. A missing test is no such fault.

A finding that the change leaves a piece it supersedes or repeats beside the
new code is declined as rule 15 of `code.md` says. The attack runs once.

## Code and tests

Before the steps below, when the change adds or rewrites code, run the audit
`reader_task.py audit <base>...HEAD --lines --focus code`, and when it adds or
rewrites tests, the audit `reader_task.py audit <base>...HEAD --lines --focus
tests`. Each command takes `--out <file>`, and the session starts its reader
as for the attack. A change with a plan adds `--plan <plan>`, and the tests
audit then also holds each test against its entry in the plan's Tests part.
Both carry `--lines` in every repository, because code and tests are held only
to what a change adds or rewrites. Save each report verbatim. The report of
the code audit lists under `New names` each new name that crosses the system,
and a name that it marks `finding` has a row under `Code`. Where the change
has a plan, a name that it marks `no row` has no row in the plan's Rationale,
and it is a question to the owner. Close each row
in one of three ways: a commit that changes the code or the test, a question
to the owner, or a decline with its reason. A row about a line the change did
not add or rewrite is declined as outside the change.

## The steps

1. Run the step check over what the change touched, and fix and commit each
   finding:

   ```
   python3 <scripts>/check_steps.py \
     --deny '<record folder>' --deny '\(owner,' \
     --git-range <base>...HEAD --markdown-too [--lines <base>...HEAD] 2>&1
   ```

   `<record folder>` is the folder that the stage's `records:` line names,
   such as `doc/adr/`, and outside a stage the folder of the repository's
   decision records. Where the repository has no such folder, leave its
   `--deny` out. `--lines` is there where the checks are held to the
   owner's lines. Fix every finding, and run the check again until its last
   line reports 0 findings. Keep each line `skipped <path>: <reason>` for the review.
   The step check cannot read the file such a line names, and the readers
   of step 2 read it. A line for a directory, such as
   `skipped vendor/: 312 changed files in a skipped directory`, counts
   changed files of vendored or built code, which the readers leave out as
   well.

2. Run `python3 <scripts>/change_parts.py <base>...HEAD`. It prints the
   parts of the change, about 300 changed lines each. Then run the cold read
   of each part: `reader_task.py read <base>...HEAD <part> --out <file>`,
   and start its reader with the `prompt:` line that the script prints. The
   reads may run side by side. Save
   the answers verbatim in the order of the parts. A reader that gets a
   large change whole spreads its attention thin and reports little toward
   its end, so the first round reads the change in parts.
3. Note the head with `git rev-parse HEAD` before you close the first row.
   Wrong rows, `false` and `unmatched`, say that a text is wrong. Weak
   rows, the other six kinds, say that a text is missing or weak.
   Close each wrong row on its own. Close each weak row on its own too, or
   decline several weak rows together. Such a decline gives one reason of
   the kind that the fourth way below names, and the reason holds for each
   row it names. Test the four ways in this order, and use the first that
   answers the question:
   1. a rename or a restructuring that answers the question
   2. a comment written from evidence you can name
   3. a question to the owner
   4. a decline with its reason, when the question asks what the language
      or its standard library does, when the line already answers it, or,
      held to the owner's lines, when the change does not touch the line

   Rewrite or delete a comment that the reader said told it nothing or
   repeated its code. Rewrite each sentence of a `plain` row from what the
   code does, and explain the term of each `term` row where it first
   appears. Check a statement that the reader believed false, or could not
   match to the code, against the code, and correct the statement or the
   code. A row that a decline closes needs none of these rewrites.

4. Run a second round when step 3 changed code, by a rename, a
   restructuring or a fix, or when it corrected the statement of a `false`
   or `unmatched` row. List the parts of `<head>...HEAD`, with the head you
   noted in step 3, as one part: `change_parts.py <head>...HEAD --whole`.
   When the list has a part, run its cold read,
   `reader_task.py read <head>...HEAD 1 --whole --out <file>`, and start its
   reader as in step 2. One reader reads all the fixes, unlike step 2,
   because the fixes are small next to the change, and each further reader
   adds rows to close. Save its answer and close its rows as in step 3. When
   step 3 changed no code and corrected no such statement, or when the list
   has no part because the fixes only deleted lines, no reader runs. The
   session then saves, as the answer of the second round, one line that
   says why no round was due. The audit of step 5 reads the comments that
   step 3 wrote. No third round follows.
5. Run the audit `reader_task.py audit <base>...HEAD --plan <plan>` when
   the change has a plan, and without `--plan` when it has none, with
   `--out <file>` and the start of its reader. Held to the owner's lines,
   the command also takes `--lines`. Where the plan names a document that the
   change did not change, `--also <path>` names it. Save
   the report verbatim. Apply each row, or decline it with its reason. A row
   that rewrites lines outside the change applies only to a block the owner
   wrote.
6. Run the step check again, fix each finding, and repeat until its last line
   reports 0 findings.

A question to the owner from steps 3 to 5 is asked before the commit that
needs the answer, as "Who writes" in `SKILL.md` says. A comment that waits
for an answer is written after it arrives.

## What the files keep

The saved answer of each check is the record of how it ran, read by the
sessions and readers after this one: below the answer, one line per finding
or row says how it was closed. Each row of the cold read gets one of these
lines, and the last one closes several weak rows:

```
<path>:<line> | rename <sha>
<path>:<line> | comment <sha>
<path>:<line> | fix <sha>
<path>:<line> | question
<path>:<line> | decline: <reason>
<path>:<line>, <path>:<line>, ... | decline together: <reason>
```

A decline together names only weak rows. Its reason is one that the fourth
way of step 3 accepts: the language or its standard library, a line that
already answers the question, or a line outside the change.

A check counts as run only when its saved answer exists. A session that
reports a check without the saved answer reports a check that did not run.

## What the review shows

The owner reads the review and not the files, so the review's "Not acted on"
holds only what the checks left that the owner may overrule, one line each,
the decision before its reason:

- each finding of the attack that was declined, unless a line of the program
  or a passing test alone shows that the case cannot happen, with the
  attacker's case and the ground of the decline. One refuted that way stays
  in the file, because it leaves nothing to overrule;
- each finding of the attack that was set aside as `nobody does this`, with
  the case and the step in ordinary words and without the label. It counts as
  a declined one from there on. One set aside as `test only` stays in the file;
- each row of the audits of code and tests, and of the audit of step 5, that
  was declined, with the rule and the reason;
- each finding left in a block of another author;
- each finding of the step check at the pushed head, and each `skipped`
  line;
- each check whose saved answer is missing, as not run.

What a check fixed or applied, every row of the cold read with its
closure, the counts, the first lines of the audits and the last line
of a step check with no finding stay in the files.

Incorrect: the review's last section lists the six findings of the attack
that commits fixed, "reader round 1: 3 parts, 11 stops, 11 closed" and the
first line of each audit, so the owner reads the work of the checks to find
the one declined finding that is theirs to overrule.

## Examples

Correct: the session lists two parts of `main...HEAD`, runs the cold reads
of parts 1 and 2 side by side, and saves the answers, which hold 2 wrong
rows and 13 weak rows. The session corrects the code that one `false` row
showed wrong, and declines the other `false` row with the line that shows
the statement true. It renames one variable, writes eight notes from the
code and the tests, and asks the owner about a constant. It declines three
`stop` rows together, because each asks what the standard library does,
which the reader's task counts as no stop. The code changed, so one reader reads
`<head>...HEAD` in a second round and finds one note that told it nothing,
which the session rewrites. The audit proposes four rows, and the session
applies three and declines one with its reason.

Correct: the session closes the rows of the first round with notes alone,
so no second round runs. The session saves, as the answer of the second
round, the line that no round was due because step 3 changed only comments
and corrected no statement of a wrong row.

Correct, held to the owner's lines: the step check runs with `--lines` and
prints `skipped CMakeLists.txt: no comment syntax known for .txt`, which the
review lists. A reader stops at a line of a function that the change did not
touch, and the session declines the stop as outside the change. The change
adds a sentence to a walkthrough item that another author wrote, and the
audit proposes to rewrite the whole walkthrough. The session keeps its own
sentence and the rest of the block as they are, and the review lists the
row as a finding left in a block of another author.

Incorrect: the session reads its own comments again and reports that it
found no gaps. It already knows what each line does, so it cannot see where
a reader stops. Or the session adds a hint to the line it passes to the
reader, such as "the parser is the risky part". A hint tells the reader
what the author knows, and the `prompt:` line that `reader_task.py` prints
is passed alone. Or the session asks a subagent to write the
missing comments. The subagent does not know the reasons, so it writes
paraphrases and guesses.
