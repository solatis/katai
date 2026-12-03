# The plan document

## The plan is the issue's only memory

The build stage may run in another session, by an agent that has none of
this conversation: not the seed report, not the owner's answers, not what
was tried and dropped. The plan is the only thing that crosses that
boundary. It lives in the plans folder, outside every checkout, so it is
never committed, and the merge stage deletes it. A reason it carries is lost
unless it lands in a comment, a document or a decision record. Most of the
plan's reasons should land. Some should not: an answer the owner gave in the
conversation, or an alternative no reader of the code would propose. The
plan marks those `plan only`, and they die with it on purpose. Where the
repository has no tracker, the plan is also the issue's item. Write it for
that reader: an executor who writes every commit, every comment and every
document row from the plan alone, without guessing and without asking, and
who could defend each choice to the owner the way you can now.

The step that reads the rules has read the rule files of the standards that
the plans are held to. `comments.md`, `narrative.md` and
`placement.md` give the comment shape and the placement ladder the build
stage is held to, so the plan's comment specifications and homes name that
shape from the start rather than repaired after. The guide's vocabulary names the shapes; the
plan is still read by someone who has not loaded it, so every shape and
reason is said in plain words. "The comment rules" below are the rules of
`comments.md`. `code.md`, `names.md` and `tests.md` are what the Design,
its names and its tests are held to.

## Header

The plan starts with the header lines that this step lists before its shape,
then a blank line, then the sections:

```
Status: draft
Item: #42
Unit: cache-observability
Branch: cache-metrics
Base: cache-expiry
PR title: feat(cache): count hits and misses per region
Lands on: main
Reviewer: octocat
Merge style: squash
Merge when: host rule, checks passed
Commit checks: none
Invoked: none
Steps: tracker none, pull requests kt-github, CI none, merge kt-github
```

## Sections

These sections, in this order. A section with nothing to say says "none";
it is never dropped.

1. Outcome. What a caller, a user or a maintainer can do or rely on when
   the issue is merged, in the words of the issue, and which features wait
   for later issues, each named. It names no function, type or file,
   because the Design names the pieces.
2. Rationale. One row per decision the issue rests on:
   `| decision | why | rejected, and why | cost | settled by |`. A verdict
   about an existing piece is its row in the Design's table, and no
   Rationale row. The Rationale comes before the Design because the owner
   reads the plan top to bottom, and a choice they have not seen cannot be
   ruled on. "Settled by" is a path, "owner, <date>", or `proposal`. An
   owner row needs the decision, the owner's words or the label of the
   choice the owner picked, quoted, and the date; its "why" is the owner's
   reason when they gave one and "owner's call" otherwise. A proposal row is
   a choice the owner has not ruled on, so it carries the reason and the
   alternative that lost, or the owner is asked about it before the review.
   Every new type, route, table, column or module the owner did not name is
   a row marked `proposal`, so no choice hides in a sketch. The row of a new
   name says what sets the named thing apart, as `names.md` of the standards
   asks. "Rejected, and why" names the alternative that lost and what sank
   it, so that a later change that reopens it knows what it must answer.
   "Cost" is what the end state lacks or must now keep, such as a
   limitation, a slower path or a rule the code must keep, and a risk of the
   path that no test pins, such as a replacement that may answer
   differently. What rule 15 of `code.md` says keeps nothing is no reason
   and no cost. Put here everything the conversation established that the
   code will not show: a dependency's defect, an owner preference, a
   reversal of an earlier rule. A decision another plan of the unit also
   rests on is a row here too, worded the same.
3. Verified facts. What you checked against dependencies, a library's
   documentation, a running tool or the documents, each with its evidence
   (`path:line`, a commit, a command's output, a dated session), so the
   executor neither re-verifies nor trusts what was never verified.
4. Design. It opens with the table of `code.md`, "The pieces a change
   meets", from the seed report's Existing pieces, and a row that the plan
   adds or changes says why in its "because". A commit of the Commits
   section names the piece of each `ended`, `merged into`, `renamed to` and
   `moved to` row. Then every function, type and constant the issue adds,
   changes or ends, in the file order they will have. Shared steps are
   sketched once, where they will live, and no sketch takes another piece
   as its model. Each entry is a sketch: one fenced block
   in the language of the code, holding the doc comment where the language
   puts it, the signature, and a body made of comments where the real
   comments will sit. The first body comment names the shape as a `style:`
   line from the vocabulary the example below fixes, followed by a
   `because:` line giving the reason for it in plain words a reader without
   the guide can follow ("one match over the message kinds"; "the request
   is validated whole before anything is written, and three checks can
   fail on the way"). Below it, one claim per comment bullet, each ending
   with its evidence in brackets (`path:line`, a test, a Rationale row).
   The doc comment holds one to three contract facts. A function that
   qualifies for a walkthrough under the comment rules is sketched with the
   walkthrough in full, its items as rule 3 of `comments.md` gives them.
   Below the walkthrough, the sketch puts one back-reference per item at
   the place where its step will begin, as rule 6 gives it, and a
   back-reference carries no claim and no evidence. A note claim sits at
   the line or construct it explains and says what rule 7 asks of a note. A
   rejected alternative appears at a line only where rule 12 allows it. A
   pseudo-code statement may anchor a step
   (`expired = entries_older_than(region, ttl)`) and is illustrative: the
   code commit follows the signature and the claims, not the sketch's
   statements. A claim is one sentence, and two claims never share a
   bullet.

   The sketch is the shape and the claims, not the wording. The executor
   rewrites every comment at build time, with the code in view, in the
   shape the comment rules define. It keeps every bullet as a claim and
   drops the evidence brackets, which stay in the plan. The claims are the
   least the code carries. The build adds a note at every line that makes
   the reader stop and that the sketch did not foresee. A remark of the
   owner about comments rewrites the sketches it concerns: their style
   lines, walkthroughs and notes. The plan does not record the remark as a
   paragraph beside the sketches, because the build follows the sketches
   and not the paragraph. Where the issue changes existing code, the sketch
   names the comment blocks the change touches, and the build rewrites them
   whole from the code as it then is. In a repository the owner shares
   with others, that holds for the owner's own blocks; a block another
   author wrote is named with what the change does to it, and the build
   leaves its wording. Document rows (an `AGENTS.md` bullet, a paragraph of
   a document) are sketched the same way: a fenced block of bullets under
   the heading they will join.

   The Design ends with a part under the heading "Tests", which "The tests"
   below describes. A plan whose issue adds or changes no test writes
   "none" there, with the reason.

5. Knowledge. Per commit, where each why of sections 2 and 4 lands: the
   commented functions with the evidence for each reason of every claim;
   the instruction-file sections and documents the commit changes; every
   fact with no home yet, with the home it gets and the commit that gives
   it. When the issue creates a component directory and the repository's
   "Documentation strategy" moves knowledge into it, that move is listed
   here, in the same commit. Every Rationale row, and every row of the
   Design's table that keeps a piece on an `owner:` ground, names its
   landing place here, which is one of five. A decision that shapes more
   than one
   component lands in a decision record in the repository's record folder.
   One that shapes a component lands in that component's `AGENTS.md`. A
   reason about a whole step of a function lands in that step's
   walkthrough item. A reason that explains one line lands as a note at
   that line. A reason the code will not raise again, such as an owner's
   answer in the conversation or an alternative no reader would propose,
   is marked `plan only` and dies with the plan. A row settled by "owner,
   <date>" keeps that trace in a document or a record, and in a comment it
   reaches no mark of who decided or when.

   In a repository the owner shares with others, a reason lands as "Where a
   reason lands" in the guide of the standards says. In every repository, each fact of
   the seed report's Orientation section is a row here that lands in the
   root instruction file with a `docs` commit, as "Where a fact goes", in the
   step that writes down the owner's answers, says.

6. How the knowledge lands. One line: the build stage is `kt-build`,
   which writes every comment and document row from sections 4 and 5 in
   the same commit as the code and has the audit reconcile the code
   against this plan before the push. Below it, only what is specific to
   this issue: a commit whose comments depend on a fact the executor must
   check first, a document row that must land before a code commit can
   cite it, a reason the executor must ask the owner for if the code turns
   out a certain way.
7. Commits. The numbered list, one subject each in the commit form that
   the seed report gives, in landing order: the build commits, then the
   comment checks the build stage makes after the last of them (the step
   check, the reader rounds and the audit, whose commits depend
   on their findings), then the Verify step, last. In the owner's own
   repository, when the issue changes a file whose comments do not pass the
   step check, the list holds one `docs` commit that brings that file's
   comments into the shape of the comment rules, before the first commit
   that changes the file. There the step check reads the whole of each file
   a branch changed, so the build cannot reach the push without that
   commit. In a shared repository the step check reads only the lines the
   change adds or changes, and the list holds no such commit.
8. Open questions and recommendations. Every question the owner has not
   answered, and each entry of the seed report's Open questions, with your
   recommendation, one line each. An entry goes into the plan of the issue
   it concerns, and an entry that concerns no single issue goes into the
   unit's first plan. An entry that would make an issue materially different
   work is asked of the owner before the plans are written, and the answer
   becomes a Rationale row settled by the owner. The review's approval
   settles the rest, each as its recommendation says.

## The sketch

Correct: each Design entry is a sketch in this form, with its style named
in the first comment of the body:

```python
def <name>(<params>) -> <result>:
    """<contract claim> [evidence]
    <contract claim> [evidence]
    """
    # style: walkthrough
    # because: <reason for this style in plain words>
    #
    # <what the function does and how> [evidence].
    #
    # 1. <what step 1 does> [evidence].
    #    <why step 1 exists or comes at its place> [evidence].
    # 2. <what step 2 does> [evidence].
    # 3. <what step 3 does> [evidence].
    #    <why step 3 exists or comes at its place> [evidence].

    # 1. <a few words from step 1>
    <pseudo-code anchor, illustrative>

    # 2. <a few words from step 2>
    <pseudo-code anchor, illustrative>
    # at <line or construct>: <reason or what the line achieves> [evidence]
    <pseudo-code anchor, illustrative>

    # 3. <a few words from step 3>
    <pseudo-code anchor, illustrative>
```

```go
// <Name> <contract claim> [evidence]
func <Name>(<params>) (<result>, error) {
    // style: notes
    // because: <reason, e.g. one switch over the message kinds>
    //
    // at <line or construct>: <reason or what the line achieves> [evidence]
}
```

The sketches of this file are examples in Python, Go and Clojure. A plan
writes each sketch in the language of the code, with that language's
comment and doc-comment syntax. Its fence names that language, because the
step check reads only a fenced block whose language it knows. The style
line names the level of the comment rules: `bare`, `notes` or
`walkthrough`. Any of them may add `+ Note: on <ownership | allocation |
I/O>`. The planner tests the levels in the order the comment rules give. A
function at the level `bare` has a sketch with the signature and the two
lines `style:` and `because:`, and a doc comment only where the language's
convention for public items wants one. Its `because:` line says why none of
its lines makes the reader stop, such as "it copies the request's fields
one to one". A claim of a walkthrough ends with a period
after its evidence bracket, because the step check reads a number as a new
item only after a line that ends a sentence. A back-reference in a sketch is
one line. The line below it is code, an empty line or a note whose text
starts in the column of the back-reference's number, so that
`check_steps.py --markdown` reads the sketch as it will read the code. A
rejected alternative at a line cites its Rationale row. A question the plan
cannot answer is asked before the review, never written as a claim.

Incorrect: the plan pastes the comments as finished code and tells the build
to type them in, so the wording is frozen before the function exists; or it
describes the comments in prose ("a doc comment and a numbered walkthrough;
claims: ...; ..."), so a reviewer rebuilds the function in their head to see
what is covered; or the style line says "commented (rule 3)" and nothing
else; or the Rationale says what was chosen and not what lost, so the next
issue tries the loser again. Or the walkthrough items are one word each and
the explanations sit at the numbers in the body, so the reader meets the
approach in fragments. Or a number appears twice in the body, or a
back-reference is a bare number with no words, so the build copies a
numbering that the step check rejects. Or a walkthrough item states a fact
about one line, which belongs in a note at that line. Or a parser of thirty
functions carries a handful of note claims, so the build lands those and
leaves the closures and patterns of the helpers bare. Or every item names a
rejected alternative, so the code reads like the planning session.

## The tests

Tests are designed in the plan as functions are, under the rules of
`tests.md` of the standards. The Design's part under the heading "Tests"
holds one fenced block per test, or per group of tests that share a
fixture and a kind. Each block is the test's sketch, in the form of "The
sketch" above, and carries four lines:

```clojure
;; kind: integration
;; pins: a record stored through the router is read back unchanged
;; level: the route needs the real store, and no unit holds this logic
;; fake: none
(deftest <name>
  <pseudo-code anchor, illustrative>)
```

- `kind:` is `unit`, `integration` or `end-to-end`, by what the test
  touches, as rules 2 to 4 of `tests.md` draw them.
- `pins:` says what a caller can rely on after this test passes.
- `level:` says why this kind reaches the behavior and the kind below it
  does not. For a unit test it says why the logic stands alone and is easy
  to get wrong.
- `fake:` is `none`, or the decision cell of the Rationale row that allows
  the fake, word for word. A sketch has one `fake:` line per fake.

A property test names in its sketch what is drawn and what holds for each
drawn value. A new case in an existing structure of tests names that
structure instead of a new shape. A behavior the change adds and no test
of the plan reaches is named below the blocks with the reason, such as
"the exit code: only the process shows it, and the repository has no
end-to-end tests". The first test of a kind the repository does not have
is a Rationale row marked `proposal`.

`check_steps.py --plan` checks the form: the heading, the four lines of
each block, and that each fake names a Rationale row. Whether the kind is
the right one is for the audit of the plan and for the owner.

Incorrect: the plan says "tests: cover the new route", so the build
decides the kind, and the owner meets a test that starts the program only
in the pull request. Or: every handler gets a unit test against a fake
store, and no Rationale row names the fake. Or: the `level:` line says
"integration tests are more realistic", which is true of every test and
says nothing about this one.

## The plan ends with a verified head

Local checks cover one machine; the pipeline covers what CI runs. So the
Commits section closes with one final step that is not a commit, written
out in the plan itself:

> N. Verify: push `<branch>`, open its pull request against `<base>`, watch
> the CI of its head. Green: report the runs. Red: fix with further small
> commits on this branch, push, watch again. No CI in the repository: run
> the local build, lint and tests that the instruction files name, and say
> that no CI ran.

A plan that changes only documents still gets the step. How the runs are
watched, and what a red run means, is the build stage's to say.

Incorrect: the plan lists only commits, so nothing at build time says to
push and watch the runs.
