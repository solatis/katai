# The plan document

## The plan is the work item's only memory

The build may run in another session that has none of this conversation, and
the plan is all that crosses over. It lives outside every checkout and is
never committed. The merge marks it merged once the work item lands, and no
reader of the code opens it then, so a reason it carries is lost to the code
unless it lands in a comment, a document or a decision record. Mark
`plan only` a reason that should die with the plan, such as an alternative
no reader of the code would propose. Where the repository has no tracker, the
plan is also the work item's ticket. Write for an executor who writes every
commit, comment and document row from the plan alone, without guessing or
asking, and who could defend each choice to the owner.

The plan's comment specifications and homes take the shape of `comments.md`,
`narrative.md` and `placement.md` from the start, and its Design, names and
tests answer to `code.md`, `names.md` and `tests.md`. Its reader has not
loaded those files, so every shape and reason is said in plain words. "The
comment rules" below are the rules of `comments.md`.

## Header

The plan starts with the header lines that this step lists before its shape,
then a blank line, then the sections:

```
Status: draft
Ticket: #42
Branch: cache-metrics
Base: cache-expiry
PR title: feat(cache): count hits and misses per region
Lands on: main
Reviewer: octocat
Merge style: squash
Commit checks: none
Invoked: none
Steps: tracker none, pull requests kt-github, CI none, merge kt-github
```

## Sections

These sections, in this order. A section with nothing to say says "none";
it is never dropped.

1. Outcome. What a caller, a user or a maintainer can do or rely on when
   the work item is merged, in the words of the work item, and which
   features wait for later work items, each named. It names no function,
   type or file, because the Design names the pieces, and a word that it
   takes from the ticket is no name for any of them.
2. Rationale. One row per decision the work item rests on:
   `| decision | why | rejected, and why | cost | settled by |`. A verdict
   about an existing piece is its row in the Design's table, and no
   Rationale row. The name that a `renamed to` row gives a piece is a new
   name all the same, and it gets the row of a new name here where it
   crosses the system. "Settled by" is a path, "owner, <date>", or
   `proposal`. An owner row needs the decision, the owner's words or the
   label of the choice the owner picked, quoted, and the date; its "why" is
   the owner's reason when they gave one and "owner's call" otherwise. The
   quoted words settle the decision. A word of them names a thing of the
   plan only where the question put that name to the owner, and else the
   name gets its own row. A proposal row is a choice the owner has not
   ruled on, so it carries the reason and the alternative that lost, or the
   owner is asked about it before the review. Every new type, route, table,
   column or module the owner did not name is a row marked `proposal`, so
   no choice hides in a sketch. So is every new name that crosses the
   system, as the opening of `names.md` of the standards draws it, whatever
   its kind. A case of an enum, a constructor, a constant, a field, an
   option of a command or a key of a stored file gets a row as a type does.
   A name that the plan takes over from the ticket, from a decision record,
   from the words of an owner's answer or from code that the change ports
   is new where the code of the tree does not carry it for the thing. One
   row may hold a type with its cases and its constructors, and
   it then says of each what the row of a name says. The row of a new name
   says what kind of thing it names and what the field calls a thing of
   that kind, or that the field has no term for it, and then what sets the
   named thing apart, as rule 1 of `names.md` of the standards asks. Its
   "rejected" cell names the field's next term for the thing, where the
   field has one. The row of a new type, stored value or setting says in
   its "rejected" cell first what the plan would be without the piece: what
   the tree, the language or a library already has that would do its work,
   or that its work would be left out, and what the plan would then lose.
   Another name for the piece is no such alternative. Where the plan would
   lose nothing, the piece is not planned. Where it would lose something,
   the piece is planned in the smallest form that keeps that: visible only
   to the code that needs it, with nothing on it that the loss does not ask
   for, in place of no code that works without it, and not beside a piece
   of the tree that stands for the same thing. A set of cases that code
   branches on is a type with a case for each, in the form that the
   language has for it, and a text or a flag that code compares in its
   place is no smaller form. The "cost" of such a row names the piece and
   what exists only for it, and is never "none". "Rejected, and why" names
   the alternative that lost and what sank it, so that a later change that
   reopens it knows what it must answer.
   "Cost" is what the end state lacks or must now keep, such as a
   limitation, a slower path, a rule the code must keep or the types and
   functions that exist only for this decision, and a risk of the path that
   no test pins, such as a replacement that may answer differently. What
   rule 15 of `code.md` says keeps nothing is no reason and no cost. Put
   here everything the conversation established that the code will not show:
   a dependency's defect, an owner preference, a reversal of an earlier
   rule. A decision another plan of the unit also rests on is a row here
   too, worded the same.
3. Verified facts. What you checked against dependencies, a library's
   documentation, a running tool or the documents, each with its evidence
   (`path:line`, a commit, a command's output, a dated session), so the
   executor neither re-verifies nor trusts what was never verified.
4. Design. It opens with the table of `code.md`, "The pieces a change
   meets", from the seed report's Existing pieces, and a row that the plan
   adds or changes says why in its "because". A commit of the Commits
   section names the piece of each `ended`, `merged into`, `renamed to` and
   `moved to` row. Then every function, type and constant the work item
   adds, changes or ends, in the file order they will have. Shared steps are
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

   The sketch fixes the shape and the claims, not the wording: the build
   rewrites each comment with the code in view and keeps every bullet as a
   claim. A remark of the owner about comments rewrites the sketches it
   concerns, not a paragraph beside them, because the build follows the
   sketches. Where the work item changes existing code, the sketch names the
   comment blocks the change touches. In a repository the owner shares with
   others, a block another author wrote is named with what the change does
   to it, and the build leaves its wording. Document rows, such as an
   instruction of a `README.md` or a paragraph of a document, are sketched
   the same way: a fenced block of bullets under the heading they will join.

   The Design ends with a part under the heading "Tests", which "The tests"
   below describes. A plan whose work item adds or changes no test writes
   "none" there, with the reason.

5. Knowledge. Per commit, where each why of sections 2 and 4 lands: the
   commented functions with the evidence for each reason of every claim;
   the instruction-file sections and documents the commit changes; every
   fact with no home yet, with the home it gets and the commit that gives
   it. When the work item creates a component directory and the
   repository's "Documentation strategy" moves knowledge into it, that move
   is listed here, in the same commit. Every Rationale row, and every row of
   the Design's table that keeps a piece on an `owner:` ground, names its
   landing place here, which is one of five. A decision that shapes more
   than one component lands in a decision record in the repository's record
   folder.
   One that shapes a single component lands in the `README.md` of that
   component's directory. A reason about a whole step of a function lands in that step's
   walkthrough item. A reason that explains one line lands as a note at
   that line. A reason the code will not raise again, such as an alternative
   no reader would propose, is marked `plan only` and dies with the plan.
   A reason that the owner gave is `plan only` where the code shows it or no
   later reader would ask for it, and otherwise it lands at the thing that it
   explains, by the places above. A reason for leaving something out is about
   the component, and it lands at a line only where rule 12 of `comments.md`
   allows the alternative there. A row settled by "owner, <date>" keeps that
   trace in a document or a record, and in a comment it reaches no mark of who
   decided or when.

   A rule of the project is never `plan only`. It has one home: the file that
   the "Documentation strategy" names for the instructions of the lowest
   directory that holds everything it concerns, which is the `README.md` there
   where it names none, or, where it crosses the components, the place that
   the strategy gives such a decision. A decision record is written beside it
   only where the row has an alternative that a later reader would propose
   again, and it links the rule and does not repeat it. One sentence is
   enough where the rule has no exception. Search the instruction files and
   the decision records for the things that the rule names; a sentence that
   says the opposite is a row here and is rewritten in the same commit, as far
   as "Where a reason lands" lets the change write there. Code that breaks the
   rule and that the work item does not touch is named in the review and
   stays.

   Two rows accompany these. Where a decision record gives a directory an
   instruction that its code does not show, the `README.md` there gets the
   instruction as well, in the form that `placement.md` gives it. Each file
   that a commit adds, renames or removes, and each new directory, has its
   Map row listed here with that commit, where the directory has an
   `AGENTS.md` or the plan gives it one.

   In a repository the owner shares with others, a reason lands as "Where a
   reason lands" in the guide of the standards says. In every repository, each fact of
   the seed report's Orientation section is a row here that lands in the
   root instruction file with a `docs` commit, as "Where a fact goes", in the
   step that writes down the owner's answers, says.

6. Commits. The numbered list, one subject each in the commit form that
   the seed report gives, in landing order. The checks, the push and the CI
   are the build's own steps and no entry here. In the owner's own
   repository, when the work item changes a file whose comments do not pass
   the step check, the list holds one `docs` commit that brings that file's
   comments into the shape of the comment rules, before the first commit
   that changes the file. There the step check reads the whole of each file
   a branch changed, so the build cannot reach the push without that
   commit. In a shared repository the step check reads only the lines the
   change adds or changes, and the list holds no such commit.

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
work item tries the loser again. Or the walkthrough items are one word each
and the explanations sit at the numbers in the body, so the reader meets the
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
;; through: the router, with a live database
;; fake: none
(deftest <name>
  <pseudo-code anchor, illustrative>)
```

- `kind:` is `unit`, `integration` or `end-to-end`, by what the test
  touches, as rules 2 to 4 of `tests.md` draw them.
- `pins:` says what a caller can rely on after this test passes.
- `through:` names the interface the test drives and the real systems it
  runs against. For a unit test below the caller's interface it also says
  why the caller's interface reaches its cases only slowly or by
  roundabout inputs, as rule 2 of `tests.md` says.
- `fake:` is `none`, or the decision cell of the Rationale row that allows
  the fake, word for word. A sketch has one `fake:` line per fake.

A property test names in its sketch what is drawn and what holds for each
drawn value. An example test names in its sketch why a generator
would rarely draw its case, why its scenario is hard to simulate, or that
its input is a real sample, a file kept from an earlier version of a
stored format, or a fixed defect, as rule 9 of `tests.md` says. A new case
in an existing structure of tests names that structure instead of a new
shape. A behavior the change adds and no test of the plan reaches is named
below the blocks with the reason, such as "the exit code: only the process
shows it, and the repository has no end-to-end tests" or "a mail server
that hangs up in the middle of a message: a test needs a fake server, and
the case is rare". The first test of a kind the repository does not have
is a Rationale row marked `proposal`.

`check_steps.py --plan` checks the form: the heading, the four lines of
each block, and that each fake names a Rationale row. Whether the kind is
the right one is for the audit of the plan and for the owner.

Incorrect: the plan says "tests: cover the new route", so the build
decides the kind, and the owner meets a test that starts the program only
in the pull request. Or: every handler gets a unit test against a fake
store, and no Rationale row names the fake. Or: the `through:` line says
"the real system", which names no interface and no dependency.
