# The rules for tests

These rules hold for the tests of every repository. `SKILL.md` beside this
file says how a standard is applied and how a repository departs from it. A
test is code that someone maintains, so `code.md` holds for it, and rule 11
of `comments.md` says how it is commented.

## The kinds

Tests run against real systems. A test reaches a behavior through the real
code and the real dependencies it has in production, such as a live
database, the file system and the services it calls, and never through a
mock, a fake or a simulated environment. Where rule 7 gives a test to a
behavior that touches a dependency, it is an integration test with that
dependency. The kinds below differ only in where the test stands.

1. What a test touches sets its kind. A file that the repository keeps as
   a test's input, such as a hand-written log or a golden file, is input,
   and the test does not touch it. Where each kind lives and how it is run
   are facts of the repository.
2. A unit test runs one piece of logic in the test process and touches
   nothing outside it. It is for logic whose cases a test through the
   caller's interface reaches only slowly or by roundabout inputs, such as
   a parser, an encoder or a state machine, and that logic gets its
   exhaustive tests there.
3. An integration test drives a component through the interface its callers
   use, in the test process, with its real dependencies. A dependency that
   is a system of its own, such as a database, is live, and the fixture
   provides it. An integration test starts no process of the program under
   test.
4. An end-to-end test runs the built program as its user does, from
   outside, against a live install. It is the only kind that starts the
   program. It lives apart from the unit and integration tests, so that a
   run of those starts no program.
5. The kinds a repository has are its own decision, and a change tests with
   the kinds the repository has. The first test of a kind, such as a first
   end-to-end harness, is a Rationale row of the plan marked `proposal`.
6. A behavior is tested through the interface its callers use, with the
   real dependencies it has there, as high as a failing test still names
   what broke. A unit test below that interface is for the logic that rule
   2 names. Only what the process alone shows, such as an exit
   code, the usage text or a signal handler, needs an end-to-end test.
   Where the repository has none, that behavior stays untested, and the
   plan says so.
7. A behavior gets a test only where you can name a mistake that a later
   change could make in it, who meets the result, and what it costs them,
   such as a wrong answer they act on, lost or unreadable data, an action
   wrongly refused or allowed, or work that stops. It gets none where the
   mistake changes only the look or the wording of an output and not what
   it tells the reader, or where the same action, repeated without a
   change, puts it right. It gets none where the same mistake already fails
   another test, the compiler or a run that every change goes through, and
   whoever leaves out or removes a test on this ground names which. A file
   kept from an earlier version of a stored format is no such repeat beside
   a property. Where the only way to provoke the mistake is to make a real
   system fail on demand, to win a race or to run in an environment built
   for this one test, the behavior stays untested, and the plan says so.
   Where you hold that it needs a test all the same, the same line says
   why, by what the mistake would cost, and what the test would take. That
   the behavior has no test otherwise is no reason. Code that forwards,
   wires components or maps fields one to one is glue. Glue gets no unit
   test, and the integration test of its path covers it.
8. A test through the caller's interface may check the results that the
   logic beneath it produces. A table of cases stands in one test, and no
   second test repeats it.

## What a test checks

9. A few tests that each check several aspects of a component are preferred
   over many tests that each check one. A check that rule 7 asks for goes
   into an existing test of the same component that has the set-up, as a
   row, a step or an assertion. The set-up is the same where only values
   differ and no new fixture is needed. Rule 7 decides first: a check that
   it gives no test is dropped, and it is not kept as a row, a step or an
   assertion of another test. An existing or new test can take a check that
   is another input of the call it makes, another result of that call, or a
   later state of the thing it follows, such as a record that is created,
   read, deleted and read again. A check stands in a test of its own only
   where no test of the same kind can take it in this way, so two tests
   that a change adds are one test where one can take the other. A failing
   run still shows which row, step or assertion failed, such as by the name
   of the row. Two tests stay apart where they need different fixtures,
   where they draw different inputs, or where one is a property and the
   other an example of a case that it would rarely draw, and not because a
   failed step stops the steps after it or because one name then covers
   several results. A test that stood before the change takes the new
   check, and its other checks stay as they are. One more case is a row of
   the table that stands, also where it could be a property, unless the
   rows then all show the same thing. A test is a property test wherever
   one can state what holds for drawn inputs. It draws its inputs and
   states what holds for each, such as a round trip, an invariant, or
   agreement with a simpler model of the same logic. Where a valid input
   can be drawn, the invalid ones are made from it by a small change, such
   as a part added, left out or replaced by a wrong one, and are no table
   of whole inputs written by hand. Drawn inputs come from a seed that a
   failing run prints. An example test is written only for a case that a
   generator would rarely draw, such as a boundary, a real sample, a file
   kept from an earlier version of a stored format, or a fixed defect, or
   for complex logic whose scenario is hard to simulate, such as the
   sequence of failures that trips a circuit breaker. It is named after
   that case. Rules 6 and 7 say whether a behavior gets a test at all.
10. A test knows its expected value by construction. It builds the input
    from a value it holds and compares what comes back with that value, and
    it does not compute the expected value with a second copy of the logic.
11. A test checks what a caller can rely on, such as a result, a state or
    the kind of an error. It does not check the wording of a message,
    unless the text is the contract, such as usage text or output that
    another program parses.
12. No test checks what a library or the language already guarantees. No
    flag, hook or interface exists only for a test unless a Rationale row
    of the plan names it. Making logic stateless is design and not a change
    for the sake of a test.
13. The name of a test says the behavior it checks, so that a failing run
    names what broke. Cases that differ only in their input and their
    expected value are rows of one table behind one test body, and each
    row has a name.

## Real systems and isolation

14. A test uses the real dependency. A subsystem is anything across a
    process, network or storage boundary, or another component of the
    repository. A fake, mock or stub of a subsystem is a Rationale row of
    the plan that names the subsystem and why the real one cannot serve,
    and a hook that makes a real system fail on demand counts as one. Time
    and randomness are passed in as values and are no subsystem.
15. Each test creates the data it reads and writes, under names no other
    test uses, and removes it. The systems it runs against belong to the
    fixture.

## The language and the existing tests

16. How the language spells a kind, such as the library that draws inputs
    or the command that runs the tests, is what the repository already
    uses, as its dependency manifest, its lint configuration and its tests
    show. Where the tree shows none, the plan proposes one in a Rationale
    row.
17. A change holds the tests it adds or rewrites to these rules and leaves
    the others as they are. A test of a piece that the change ends or
    merges goes with the piece. It moves to the piece that replaces it only
    where it pins a behavior that no test of that piece pins. A new case in
    an existing structure, such as a table of cases behind one fixture,
    continues that structure, and the plan names the structure. No change
    rewrites existing tests only to bring them under these rules. That is
    work of its own.

Correct: a change adds a decoder and a route that stores what it decodes.
The plan sketches a property test that decodes drawn values after encoding
them, with the kind `unit`, and one test that stores a record through the
real router and reads it back unchanged from the real database, with the
kind `integration`.

Incorrect: a change adds a route, and the plan sketches tests of the kind
`integration` that start the program from the test framework to call the
route. The router reaches the route in the test process. A test that
starts the program is end-to-end, the repository has no such tests, and
nothing the change adds is shown by the process alone. Or: the plan
sketches a unit test against a fake store for each handler that copies a
request into a store call. The handlers are glue, and no Rationale row
names the fake. Or: the test through the router copies the decoder's
table of cases, so each case is written twice. Or: a test compares an
error's text with a string, so a reworded message fails a test whose
contract did not change. Or: a shop tests that the links at the foot of a
page keep their order. A moved link costs nobody anything. A voucher that
pays twice costs the shop money, so the test that a used voucher is refused
is worth writing.
