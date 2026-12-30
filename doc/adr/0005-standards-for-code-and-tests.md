# 0005. Code and tests have standards, and a test's kind is what it touches

Date: 2026-11-28

## Context

Record 0004 gives every standard one frame. This record is about what the
two new rule files say and how they are made to hold.

Without a standard for tests, a plan said "tests are designed the same way"
and left the kind of each test to the build. Two defects followed. A build
wrote tests named integration tests that built the program and started it
from the test framework, although the component was reachable in the test
process. Another wrote a unit test against a hand-written fake for each
function that only forwarded a call. Both passed every check katai had.

Rules that existed only as prose in a repository drifted, and rules that a
lint or a script carried held.

## Decision

Tests run against real systems, with no mock, fake or simulated
environment. A behavior gets a test for what a mistake in it would cost
someone, and where it touches a dependency, that is an integration
test with that dependency. `tests.md` draws the kinds of test by what a
test touches. A unit test
touches nothing outside the test process. An integration test drives a
component in the test process with its real dependencies, and it starts no
process of the program under test. An end-to-end test is the only kind that
starts the program, and it lives apart. A file the repository keeps as a
test's input is input and sets no kind. A behavior is tested through the
interface its callers use, as high as a failing test still names what
broke, and that test may check the results of the logic beneath it. A unit
test is for logic whose cases the caller's interface reaches only slowly or
by roundabout inputs, and a table of cases stands in one test. The kinds a
repository has are its own decision, and
the first test of a kind is a proposal the owner rules on.

A fake of a subsystem is a Rationale row of the plan. A test is a property
test wherever one can state what holds for drawn inputs, and an example
test covers only a case that a generator would rarely draw, such as a file
kept from an earlier version of a stored format, or a scenario
that is hard to simulate. A few tests that each check several aspects of a
component are preferred over many small ones, and a check that is worth
having goes into the test of the same component that has its set-up. Glue
gets no unit test.

`code.md` gives the shape of code in any language: a function computes from
its arguments, input and output sit at the edges, a value is checked once
where it enters, and an interface exists for implementations the tree has
or that a published contract invites. Implementations that only the tree
adds, that hold no data and that differ only in the values they return are
a closed set, and a closed set is one type with a case for each (owner,
2026-12-30). The line between logic and input or
output runs between functions, and one module may hold both. An edge
function may branch on the outcome of its own input or output, a layer may
wrap an error with context, and logging, metrics and tracing are reached
without a parameter. A
rule that a linter can check belongs in the repository's lint and not in a
sentence. Its rules 13 to 15 say what a change ends and on what ground a
piece stays beside new code, as record 0013 decides.

`names.md` holds what a name owes its reader: the field's term where the
field has one and else what sets the thing apart, one name for a concept, a
verb that says what the function does, and a short local name where the
function's name gives the role. A name leaves out what each place that uses
it already says, such as the value that a field is asked of, and it keeps
the word for its kind. A name that seems to need one more word shows a thing
that is moved or split (owner, 2026-12-30). One name for a concept also
means that a
change declares no type of its own for a value that may be absent or for the
answer of a function that can fail, where the language has a type for it; a
type that names a state, or that needs a layout of its own, stays, because
the type of the language does not say or do that. Rule 1 of `names.md`, the
field's term, holds for each name that crosses the system, as the opening of
`names.md` draws it, whatever kind of thing the name is for (owner,
2026-12-17). A name that stays inside one function or one file is held to
rules 2 to 4. A name that a change takes over from a ticket, from the words
of a decision or from code that it ports is a new name where the code of the
tree does not carry it for the thing. The owner's answer to a design
question settles a name only where the question put the name to the owner.

`code.md` also asks that a call shows what
its arguments mean, that states which exclude one another are one type, and
that no error is dropped without a note. A value shows what its parts mean
as a call does: where a comment has to say what the parts are, or which of
them to read, the value gets a type that says it (owner, 2026-12-30). A
branch that asserts that a case cannot come stays where its reason stands in
the same function, and else the type becomes narrower, so that the case does
not exist (owner, 2026-12-30). `tests.md` asks that a test's name
says the behavior and that cases which differ only in their values are rows
of one table.

A rule enters either file only if a reader can point at the line that breaks
it. Both files state kinds and no quantities.

Three checks carry the two standards:

1. The plan has a Tests part. Each test sketch names its kind, what it pins,
   what it runs through and its fakes, and `check_steps.py --plan` checks
   that form, and the form of the table of pieces that opens the Design.
2. The plan stage audits each plan against `code.md` and `tests.md` before
   any code exists.
3. The build stage audits the built change against both, before the checks
   of comments, because the rows of these audits change code.

In checks 2 and 3, the answer of the code audit lists each new name that
crosses the system, with the kind of thing it names, the field's term for
that kind and a verdict (owner, 2026-12-17). A finding on a name proposes the
field's or the tree's word, or else two candidates, and the session that asked
for the audit picks. A single proposal was taken over without a comparison.
The message that shows a plan for review lists the plan's new names before its
decisions, each with what it stands for and why the word was chosen (owner,
2026-12-17).

A new type, stored value or setting is weighed before it is named (owner,
2026-12-30). Its row in a plan's Rationale says what the plan would be
without it and what the plan would then lose. Where the plan would lose
nothing, the piece is not planned, and else it is planned in the smallest
form that keeps what would be lost. The code audit writes the same two
things on the line of the piece before it judges the name, and it counts
what the tree, the language or a library already has as less than a new
piece. The message that shows a plan for review ends the line of such a
piece with what the plan would use without it.

How a language spells a rule, such as the library that draws inputs, is read
from the tree. The facts of one repository, such as how a live system
reaches a test, stay in its instruction files, and the seed gathers them
with their sources.

## Rejected alternatives

- Kinds drawn by speed or by size. Neither says whether a test may start the
  program, which is the defect the kinds are there to stop.
- A count or a share, such as a share of property tests or a length limit
  for a function. A quantity is met by code that misses the point, and
  record 0002 dropped the last one for comments.
- A language binding in katai, such as one property library per language.
  The tree already shows it, and a list in katai would go stale.
- The audit of code and tests in the same run as the audit of comments. One
  run would read every rule file, and its rows would be harder to close.
- A rule that every dependency sits behind an interface. It produces the
  interface with one implementation that `code.md` forbids, and a function
  that gets its store as a parameter is tested without one.
- A rule that a branch on the type of a value moves into the type. It is
  the idiom of one family of languages and wrong in others.
- A level of severity on each finding, and a marker in a comment that
  switches a rule off. A finding is fixed or declined with its reason, and
  a note in plain words says why a line departs.
- The tests standard before the code standard. A test is code, and the rule
  that sets a fake apart from an interface needs both files.
- Logic and input or output in separate modules, so that a module of
  logic depended on no module that does input or output. Rejected by the
  owner on 2026-12-13: every new module that parsed a file and read it had
  to depart from the rule, while the split between functions that rules 2
  and 4 ask for already keeps the logic testable.
- A property test only where a behavior holds for a set of inputs, with
  example tests for the rest. Rejected by the owner on 2026-12-13: nearly
  every behavior holds for a set of inputs, and the owner wants generative
  tests wherever one can state what holds.
- A name that is only a description of what sets its thing apart. Rejected
  by the owner on 2026-12-16: the audits that held names to it turned the
  sentences of a plan into names, and a reader from the field had to
  translate each one back into the field's term.
- A names rule that reaches a list of kinds of names. Rejected by the owner
  on 2026-12-17: the list named no case of an enum and no constructor, a
  plan read it as closed, and what matters is how far a name travels.
- A script that reads the declared names out of a plan's sketches and
  refuses a plan whose Rationale lacks one. Rejected by the owner on
  2026-12-17: the change is one of prompts, and a script shows that a row
  exists and not that it is right.
- The audit of names with no list in its answer. Rejected by the owner on
  2026-12-17: its task already asked for each new name, and nothing showed
  the names that it passed over.
- The question alone, to the attack or to the audit, what a plan would be
  without a new piece. In replays of saved plans on 2026-12-30 a check wrote
  the smaller design down and kept the piece, because a design of the same
  size was no finding.
- The measure in rule 13 of `code.md` alone, that what exists is less than
  what is new. In the same replays no check applied it without a line per
  piece in its task.
- The loss in the audit's own words, with no say on what counts as one. In
  the same replays a check then named the piece itself as the loss, so
  nothing that exists could keep it, and it passed over a piece of the tree
  that lacked one field.
- The same weighing for each new function. Rejected by the owner on
  2026-12-30: in the replays it dropped small functions with one caller.
- A rule by which what exists always wins. Rejected by the owner on
  2026-12-30: it puts a text or a flag that code compares in the place of a
  type with a case for each.
- An interface for each set of implementations that the tree has, also a
  closed one, as rule 11 of `code.md` allowed. The owner asked for the rule
  on closed sets on 2026-12-30: code under the old rule kept a kind as a
  text, looked its implementation up in a list and asserted that it was
  there.
- A branch that asserts an invariant wherever a case cannot come, as rule 5
  of `code.md` allowed. The owner asked for the narrower type on 2026-12-30:
  such a branch stood in a caller, and its reason in the function called.
- A rule that code explains itself by its names, with no say on what a name
  leaves out. The owner called it "a slippery slope" on 2026-12-30, because
  it "would potentially cause an LLM to write very verbose names". The rule
  on the parts of a value is therefore about the shape of the value, and
  rule 4 of `names.md` takes the repeated words out of a name.
- A limit on the number of words of a name. Both files state kinds and no
  quantities, and a name of a few words can still repeat its surroundings.
- "Public name" or "exported name" for a name that crosses the system.
  "Public name" already means a name that code outside the repository
  reaches, in rule 14 of `code.md`, and "exported" leaves out an option of a
  command, a key of a stored file and a term of a document.
- An owner's answer that binds its words as names, and a port that keeps
  the names of its source because the code carried them. Names that
  described a choice, or that came from another program, reached the tree
  that way without a check for the field's term.
- An error passed up unchanged, a function that does input or output with
  no branch, and no global at all, not even for logging. Rejected by the
  owner on 2026-12-13: each forbade ordinary code, such as wrapping an
  error with context, a retry loop or a logger.
- A behavior tested at the lowest kind that reaches it, with no case
  checked at two levels, and a sketch line that says why the test has its
  level. Rejected by the owner on 2026-12-14: with logic split from input
  and output, it put most tests on internal functions, so a test of the
  pieces passed while their composition was wrong, and an integration test
  could check the wiring and never a result. Three departures from it
  stood within one week, and the owner prefers higher-level tests that each
  check much behavior.
- A test for every costly mistake, also a rare one. The owner turned down
  the test of a failed write on 2026-12-11 and the test of an answer that
  aborts midway on 2026-12-15, because such tests need much set-up.

## Consequences

A plan without a Tests part fails its step check, so a plan written before
this record needs the part, or the word "none", before it is checked again.
A plan whose sketches carry a `level:` line needs a `through:` line in its
place before it is checked again.

A build runs two more audits, and a plan stage two. Each reads one or two
rule files and the lines of one change. The answer of each code audit is
longer by one line per new name that crosses the system. Each plan review is
longer by one line per new name, and a type with its cases takes one line.
The line of a new type, stored value or setting is longer by two cells in
the audit's answer and by a clause in the plan review, and the audit may
ask that such a piece goes or becomes smaller. The sentences on the smallest
form stand both in the shape of a plan and in the task of the code audit.
This departs from rule 9 of `code.md`, one home per rule, because in the
replays a check applied the measure only where its own task held it (owner,
2026-12-30).
No script checks that the audit wrote its list, and a missing list shows
only to a reader of the saved answer. A build that adds no code runs no code
audit, so it writes no list, also where it adds a key of a stored file or a
term of a document.

The form check cannot tell whether a named kind is the right one. That is
for the audits, the attack of record 0006 and the owner.
