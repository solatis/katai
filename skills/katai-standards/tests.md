# Tests

Read this before you list or write tests. The rules first ask whether a test
is worth having, and then how many tests there are and what form they take.
Test code is code that someone maintains, so `code.md` and `comments.md` hold
for it.

Each rule has a title in bold. `SKILL.md` beside this file says which rule
holds where a repository states another one, and how a departure cites a
title.

## Worth first

- **A test is worth what its failure costs.** Before you write a test, ask
  who meets the failure that it guards against, and what the failure costs
  them. A cost is a wrong answer that they act on, lost or unreadable data,
  an action that is wrongly refused or allowed, or work that stops. A
  behavior gets no test where one of these holds:
  - A mistake changes only the look or the wording of an output.
  - The same action, repeated, puts the mistake right.
  - The same mistake already fails another test, the compiler or a run that
    every change goes through.
  - The code forwards, wires components or maps fields one to one. Such code
    is glue, and the test of its path covers it.

  That nothing else tests the behavior is no reason for a test.

  A shop tests that a used voucher is refused, because a voucher that pays
  twice costs the shop money. It does not test that the links at the foot of
  a page keep their order, because a moved link costs nobody anything. The
  rule is taken too far where the code that sends a refund counts as glue
  because it only forwards the refund, and no test of its path checks which
  customer the refund reaches.

- **A cheap property needs no named failure.** A cheap property over drawn
  inputs has worth without a failure that someone names. It gets no test of
  its own where an existing test can take its check as one more case, as the
  rule "Few tests that each check several aspects" says.

  A round trip is such a property: what the encoder writes for a drawn
  record, the decoder reads back as the same record. A property that starts
  a database for each drawn case is not cheap, and it needs its failure
  named as any other test does.

- **What only a staged failure shows stays untested.** A behavior stays
  untested where only a real system that fails on demand, a race that is
  won, or an environment built for this one test can provoke the mistake.
  The plan of the change, which is the document that says what the change
  will do before it is made, says that the behavior stays untested. Where
  you still want a test for it, the same line of the plan says why, by what
  the mistake would cost, and what the test would take. The test is then
  written only where the plan is approved with that line.

  What an upload does when the disk fills during a write stays untested,
  because the test would need a disk that fills on demand. A test that fills
  a real disk on the machine that runs the tests breaks the rule.

## Then number and form

- **Few tests that each check several aspects.** A few tests that each check
  several aspects of a component are preferred over many tests that each
  check one. A check that an existing or new test could take as a row, a
  step or an assertion gets no test of its own. A test can take a check that
  is another input of the call that it makes, another result of that call,
  or a later state of the thing that it follows.

  Worth is asked first. A check that is not worth a test is dropped, and it
  is not moved into another test. This rule comes before the rule
  "Inputs are drawn where they can be". A check that an existing test takes
  as a row or two stays a row, and no new test with drawn inputs is written
  for it.

  A test creates a record, reads it, deletes it and reads it again, and it
  checks each step. Four tests that each set up the same store and check one
  of the four steps break the rule. So does a new property for a check that
  two more rows of an existing table would hold.

- **Inputs are drawn where they can be.** A test draws its inputs wherever
  one sentence can say what holds for every input of a sort, such as a round
  trip, an invariant or agreement with a simpler model. A new test whose
  cases are a table written by hand is a defect where a valid input can be
  drawn and an invalid one made from it by a small change. A table that
  grows is one too, where its inputs could be drawn. A case that matters on
  its own is a row with a name. Such a case is a boundary, a real sample, a
  file kept from an earlier version of a stored format, a defect that was
  fixed, or a scenario of complex logic that a generator would rarely draw,
  such as the sequence of failures that opens a circuit breaker.

  A parser of dates gets a property that formats a drawn date and parses it
  back. Twenty literal dates with their expected values break the rule. The
  29th of February in a year that is no leap year stays a row with its name.

- **A test holds nothing that a person keeps in step.** A test holds no copy
  of generated output and no numbered list of all cases, because a person
  has to change each by hand with every change of the code.

  A test of a report checks the three figures that a reader relies on. A
  test that compares the whole page with a stored copy breaks the rule, and
  so does a comment "case 14 of 31".

- **One set of tests runs on each backend.** Where the same behavior has to
  hold on several backends or transports, one set of tests takes the backend
  as a parameter and runs in full on each.

  The tests of a store run on the database and on the files, from one body.
  A copy of the tests per backend breaks the rule, and the copies drift.

- **A test knows its expected value by construction.** A test builds its
  input from a value that it holds, and compares what comes back with that
  value. It does not compute the expected value with a second copy of the
  logic. A simpler model that a drawn test compares the code with is no such
  copy, because it reaches the answer in another way.

  A test of a tax builds an order whose total it chose, and expects the
  amount that it wrote down. A test that computes the expected amount with
  the same formula as the code breaks the rule. A drawn test of an index
  that compares each lookup with a search through every entry keeps it.

- **A test checks what a caller relies on.** A test checks a result, a state
  or the kind of an error. It checks the wording of a message only where the
  text is the contract, such as output that another program parses. No test
  checks what a library or the language guarantees.

  A test expects the error `InsufficientFunds`. A test that compares the
  error's text with a sentence fails when the message is reworded, although
  no caller is worse off. A test that sorts a list with the library's
  function and asserts that the list is sorted checks the library.

- **A test's name says the behavior.** The name of a test, and of each row
  of a table, says the behavior that it checks, so that a failing run names
  what broke.

  `a_used_voucher_is_refused` keeps the rule, and `test_voucher_2` breaks
  it.

## Values written by hand

- **A value by hand is one that a real user would have.** A value that is
  written by hand, in a test or an example, is one that a real user would
  have. An odd value stands there only where the test is about it, and no
  feature of the program is designed around an odd value.

  A test of an address book uses a name such as "Maria Okafor". The name
  `"a"` or a name of ten thousand letters stands only in the test of the
  limits of a name.

## What a test touches

- **A test uses the real files and services.** A test reaches a behavior
  through the real code and the real dependencies, such as the file system,
  a live database and the services that the code calls. A fake of a
  subsystem needs the owner's yes. The approval of a plan that names the
  fake gives it, and where no plan names the fake, you ask. Time and
  randomness are passed in as values and are no subsystem.

  A test of a store writes to a real database that was started for the
  tests. A test against a list in memory that stands in for the database
  breaks the rule, unless the owner agreed to that fake.

- **Each test has data of its own.** A test creates what it reads and
  writes, under names that no other test uses, so that no test changes the
  result of another.

  Each test of the orders creates its own customer. Two tests that both
  count the orders of the customer "test" break the rule, and each fails
  when the other ran first.

- **A test changes nothing of the machine's user.** A test changes no
  configuration of the person who runs it, no program that they installed
  and no repository of theirs.

  A test of a command that writes settings points the command at a settings
  file in a temporary folder. A test that writes the settings file in the
  user's home folder breaks the rule.

- **A test works in a folder and on services of its own.** A test works in a
  temporary folder, and on services that were started for the tests.

  A test starts a database for the run, or takes the one that the test setup
  started. A test that connects to the database of the team's staging system
  breaks the rule.

## Where a test stands

- **A test stands with its subject.** A test stands in the files and folders
  where a good project in that language keeps its tests. It does not go into
  a test of another subject because that is convenient. Where a change
  deletes a piece of the program, it deletes the tests of that piece too.

  The test of the price rules stands with the price rules. An assertion on a
  price in the test of the login page, added because that test already had a
  customer, breaks the rule.

- **A behavior is tested through what its caller uses.** A behavior is
  tested through the interface that its callers use, as high as a failing
  test still names what broke, and in full at one level only. Logic whose
  cases the caller's function reaches only slowly or by roundabout inputs,
  such as a parser, has its cases at its own level.

  The refusal of a used voucher is tested through the function that the
  checkout calls. The parser of voucher codes has its table of cases in a
  test of its own, and the test of the checkout does not repeat that table.

- **Only an end-to-end test starts the program.** Only an end-to-end test
  starts the program as a process. A test in the test process drives a
  component with its real dependencies and starts no program.

  A test of a route calls the router in the test process. It breaks the rule
  where it starts the server and sends a request for a behavior that the
  call reaches. The exit code of the program is a behavior that only a start
  of the program shows.

## Support code

- **Support code is smaller than what it checks.** The helpers, fixtures and
  stand-ins of a test are smaller than the code of the program that the test
  checks, and simple enough to need no test of their own.

  A helper of five lines that builds an order keeps the rule. A parser of
  the program's output that only one test uses, and that would need a test
  of its own, breaks it.

- **What only tests use stands with the tests.** Types, data and helpers
  that only tests use stand with the tests, and each is named as what it is.

  A file of sample invoices lies in the folder of the tests and is named
  `sample_invoices`. A stand-in in the program's own folder under a name
  that reads like a real part of the program breaks the rule.

- **The program gives way to no test.** The program accepts no value, drops
  no check and opens no access because a test would then be easier.
  Stateless logic is design, and it is no change for the sake of a test.

  A function is split so that its decision takes its inputs as values, and
  the test calls the decision. A flag `skip_signature_check` that only the
  tests set breaks the rule, and so does a private field that was made
  public for an assertion.
