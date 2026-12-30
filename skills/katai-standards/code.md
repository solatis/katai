# Code

Read this before you design or write code. The rules give the shape of code
in any language, and they name no construct of one language. `names.md`
holds the rules for names.

Each rule has a title in bold. `SKILL.md` beside this file says which rule
holds where a repository states another one, and how a departure cites a
title.

## What comes in

- **A new type, stored value or setting needs a ground.** A change brings one
  in on one of four grounds:
  - Something fails without it, and that failure is worse than the code that
    then stays in the tree.
  - It makes a mistake impossible that the language or its tools would
    otherwise let through.
  - The owner asked for it.
  - A planned ticket that is named needs it.

  What the tree, the language, the system or a library of the project
  already has counts as less than a new type, stored value or setting: it
  costs a reader less, because each reader has to learn a new one. It counts
  as less also where the code that uses it is as long as the code with the
  new one would be, or has more parts, and where what exists has to get a
  case or a field more before it serves. So a ground holds only where
  nothing that exists already does what the ground names: prevents the
  failure, makes the mistake impossible, gives the owner what they asked
  for, or serves the ticket. A limit, such as a timeout on a wait, needs one
  of the four grounds too, and a tool that has limits of its own is trusted
  with them. What the requirement excludes is not built, also not in a
  smaller form. A new function needs no ground of its own.

  An importer of bank statements keeps the rule where it adds `Iban`, a type
  that holds only a checked account number, because a text would let an
  unchecked number reach a payment. It breaks the rule where it also adds
  `ImportOptions` with one field that every caller sets alike, and a setting
  for the size of a batch that nobody asked for. The rule is taken too far
  where the importer passes the account number on as a text to save the
  type. A caller then hands in the name of the account's holder where the
  number belongs, and nothing refuses it.

  A download gets a timeout where the owner asked that the nightly job ends
  within the hour. A wait on a child process gets none "to be safe" where
  the supervisor that started the process already ends it after a limit of
  its own.

- **A case that the requirement does not name gets what its harm asks for.**
  A case that a user meets in an everyday action, such as a typing mistake,
  counts as named, unless another part already answers it in words that the
  user can act on. For any other case, the first of these three answers that
  fits decides. Where both the second and the third fit, the third decides:
  - The case gets no code where the system, a library or another part of
    the program already answers it. It gets none where only odd use reaches
    it, it loses or damages no data and no security rests on it. Two calls
    at once are no odd use. It gets none where the work can still be done
    and no harm follows. A harm is lost data, a wrong result that passes for
    a right one, a reach into what is not one's own, or something that waits
    or grows without end. A clumsy message is no such harm, and neither is
    the bare statement that the case can happen.
  - The case gets one error that refuses it, or one warning where the rest
    of the work can go on, where such a harm would follow or the work cannot
    be done in that case.
  - The case gets code that handles it where the requirement cannot be met
    while the case is refused, or where handling the case takes little more
    code than refusing it.

  A command that prints a report gets no code for a user who passes the same
  option twice, because the last value wins and nothing is lost. An export
  refuses with one error where its target file exists, because it would
  overwrite the user's data. An upload of large files resumes after a broken
  connection, because the requirement is that such files arrive.

- **A new type, stored value or setting has its smallest form.** It is
  visible only to the code that needs it, and it carries nothing that its
  ground does not ask for. It replaces no code that works without it, and it
  does not stand beside a type, stored value or setting that the tree
  already has for the same thing.

  `Iban` keeps the rule as a type of the import module with one function
  that checks a text and returns it. It breaks the rule as a public type
  with a default value, a function that formats it for print and a lookup of
  the bank's country that nothing calls, or beside an `AccountNumber` that
  the tree already has for the same numbers.

- **A special case points at its cause.** Where a case needs a special rule
  or an exception to a rule, first look for the decision that causes the
  case. Change that decision where the whole becomes simpler.

  Three functions of a shop each need a branch for an order without lines.
  The cause is the decision that an order may be empty. The change that
  keeps the rule lets an order hold at least one line from where it is made,
  and the three branches go. The change that breaks it adds a fourth branch.

- **What a change replaces ends.** A piece that a change replaces ends in
  that change, or in a work item stacked on it. A piece also ends where the
  new code would repeat it, by holding the same steps, the same rule or the
  same list of cases a second time. Its callers move
  to what replaces it, and no alias, wrapper or forwarder stays. Pieces that
  differ only in a value become one piece that takes the value.

  A piece stays beside the new code on three grounds only. A consumer
  outside the repository uses it, and the piece then keeps only the surface
  that the consumer reaches, built on the new code. Or the owner says that
  it stays. Or a written rule of the repository requires it. A piece that
  stays for a time has a note at it that opens with "Temporary:" and names
  what ends the wait.

  A caller inside the repository, a test, a caller that does not exist yet,
  a public name that was never released, the size of the change and the
  scope of the work item keep nothing. Where no ground holds, the piece
  ends. The owner is asked only where a sentence of the instruction files
  describes the piece, or where ending it carries a risk that no test pins.

  A piece that the change does not replace, but that no longer builds, fails
  a test or gives a wrong answer once the requirement holds, is repaired as
  far as that failure needs.

  A change gives the jobs of a queue a priority. It keeps the rule where
  `next_job` ends, its three callers move to `next_by_priority`, and its
  tests go with it. It breaks the rule where `next_job` stays as a wrapper
  that passes priority 0, so that its two tests need no change.

- **Code that nothing reaches is deleted.** So is code that is commented
  out. A public name that nothing inside the repository uses counts as
  reached only where a consumer outside the repository uses it. A piece that
  a change replaces is not reached where only tests call it. Code that came
  in for a named planned ticket, a function included, counts as reached
  while that ticket is open, and a note at the code names the ticket.

## What exists already is used

- **What exists is not written again.** Before you write a function, a
  constant or a mechanism, search for what the language, the operating
  system, the project or one of its libraries offers. Where the language has
  a type for a value that may be absent, or for an answer that can fail, a
  change declares none of its own. A type of its own stays only where it
  names the state that a thing is in, or does what the type of the language
  cannot do, such as keep a fixed layout in memory.

  A change keeps the rule where it joins two parts of a path with the
  function of the standard library. It breaks the rule with a `join_path` of
  its own that puts a slash between two texts, and with a `UserLookup` that
  holds a user and a flag `found`.

- **A library may take the place of code.** A library takes the place of
  code that the project would otherwise maintain.

  A reader of CSV files with quoted fields is a library where the project
  would otherwise keep its own rules for quotes and line ends. Three lines
  that pad a number with zeros are no reason for a dependency.

- **The language's usual way comes before the project's own.** Take the way
  that is usual for the language and the system, and build no way that only
  the project has. Where the tree already has a way of its own, the rule
  "One way per concern" decides: the change uses that way, or ends it for
  the usual one.

  Where the language closes a file at the end of a block, a change opens the
  file in such a block. It does not write a `with_open_file` of the
  project's own, which a new reader has to look up.

- **One way per concern.** A repository has one way to do a thing, such as
  to report an error or to read configuration. A change that needs a second
  way uses the existing way, or ends it as the rule
  "What a change replaces ends" says.

  Where every module returns its errors as values, a new module returns them
  as values too, and does not raise them because its author prefers that.

- **An interface for people has the form of its kind.** A command line, the
  key of a setting or an HTTP path has the form that well-known tools of its
  kind use today, also for a nested case. The plan of the change, which is
  the document that says what the change will do before it is made, names
  the tools or the convention that it follows.

  A command keeps the rule with `--output <file>` and with a subcommand
  `remote add`, as well-known command lines have them. It breaks the rule
  with `-output=file` and `add-remote-new`. An HTTP path keeps it with
  `GET /orders/42/lines`, and breaks it with `/getOrderLines?id=42`.

- **What a linter can check lives in the lint.** A rule that a linter of the
  language can check, such as formatting, the order of imports or a banned
  function, lives in the repository's lint configuration, and no instruction
  file of the repository repeats it as a sentence. Where the language cannot
  follow a rule of this file, such as an order of definitions that its
  compiler fixes, the language wins.

## Versions

- **Versions are pinned.** The version of a dependency, of a tool that the
  build or CI installs, and of an action of a workflow is pinned. A session
  that adds one pins it. The rule holds for the one who adds a version, and
  nothing searches a repository for a version that is not pinned. Where a
  rule or a convention of the project says otherwise, the project's way
  holds.

  A change keeps the rule where it adds a dependency through the project's
  lock file, and a build tool by its exact version. It breaks the rule with
  a download of "the latest" release in a build script. Where every workflow
  of a repository names its actions by a tag, a new workflow does the same.

## One home

- **One home for a rule or a value.** A rule, a constant or a conversion has
  one home. Where a boundary between languages or systems forces a second
  copy, one side is the home, and the other side is generated from it or
  pinned to it by a test. Two types that stand for the same thing are one
  type, also where one of them may change later. They stay two only where
  one put in the place of the other would be a mistake today, such as the
  ids of two kinds of things, what a caller asks for and what was done, or
  an old version of a stored form beside the current one. More or fewer
  fields alone are no such difference.

  The limit on the length of a name keeps the rule as one constant that the
  form and the store both read. It breaks the rule as `64` in the form and
  `64` in the store, of which a later change raises one.

- **What can be computed is not stored.** A value that the code can compute
  from what it has stored is computed, and not stored a second time. A copy
  is stored only where a reader has to read the value without computing it,
  as the report of the example does.

  The total of an invoice is the sum of its lines and is no field of its
  own. It becomes a column where a report reads the totals of a million
  invoices without their lines.

- **State is kept only where the design needs it.** State that has to be
  kept up, such as a counter, comes in only where the design does not work
  without it.

  The number of open orders is counted when a page asks for it. A counter
  that each of five functions has to raise or lower breaks the rule, and the
  first function that forgets it makes the page wrong.

- **A list that the platform knows is read from there.** A list of values
  that the platform, the toolchain or a dependency knows is read from it.
  Where that cannot be done, a note at the list says why.

  The time zones that a form offers come from the system's own database. A
  list of forty zones that was typed into the code breaks the rule, and it
  is wrong after the next change of a zone.

- **An id has the type of its kind.** The id of each kind of thing has a
  type of its own and is never used as the id of another kind. The name of a
  field says which thing its id points to.

  `refund(order: OrderId, customer: CustomerId)` keeps the rule, and a call
  that swaps the two does not build. `refund(id1: int, id2: int)` breaks it.
  A field `id` on a payment that holds the id of its order breaks it too,
  and `order_id` keeps it.

## Where code stands

- **Code stands with its subject.** A new function or file stands where its
  subject is. It does not go into a file or folder of another subject
  because that is convenient.

  A function that formats a price stands with the prices. It breaks the rule
  in the module of the invoice page because that page was its first caller,
  or in a file `utils` that has no subject.

- **A file is split by subject.** A file that grows is split by subject,
  long before it has thousands of lines.

  A file `orders` that has come to hold the rules for prices, for shipping
  and for refunds becomes three files. A file of two hundred lines on one
  subject stays one file.

- **What nothing outside uses is private.** A function, a type or a field
  that nothing outside its module uses is private. A warning about unused
  code is no reason to make it public.

- **A file reads from top to bottom.** In a new file, a definition comes
  before its first use, and the entry point comes last. An existing file
  keeps the order that it has.

- **A dependency points one way.** A dependency between two modules points
  one way. A function that holds the logic of the problem calls no function
  that does input or output, wherever the two stand. One module may hold
  both the pure functions of a part and the functions that do its input and
  output, such as a parser and the function that reads its file.

  The module of orders uses the module of prices, and the module of prices
  knows nothing of orders. The rule breaks where a function of the prices
  asks the orders for a customer's discount.

## The shape of code

- **Logic and input or output are apart.** A function computes its result
  from its arguments. Input, output and mutable state sit at the edges of
  the program, in functions that decide nothing else. A function that both
  decides and does input or output is split where the two meet.

  One function decides from an entry and a time whether the entry is stale,
  and another reads the clock and deletes what the first one names. The rule
  breaks where one function reads the clock, decides and deletes, so that no
  test reaches the decision without a store and a real clock.

- **A function gets what it uses as a parameter.** A function gets what it
  uses, such as a store or a clock, as a parameter, and it reaches for no
  global. A service of the whole process that changes no result, such as
  logging, metrics or tracing, may be reached without a parameter.

- **A function works at one level.** A function decides, or it does input
  and output, or it composes other functions. A function that mixes levels
  is split where they meet, and its length does not decide that. A function
  at the edge may branch on the outcome of its own input or output, such as
  a retry. A function whose one job is to store or to send gets a finished
  value, so a check or a search that prepares the value runs before the
  call.

  `save_order` keeps the rule where it writes the order that it gets. It
  breaks the rule where it first looks up the customer's discount and
  changes the total.

- **A branch that no input reaches is deleted.** Each branch of a function
  is reached by an input that the function can get. The one exception is the
  branch of the rule "A defect stops the program".

  A function that gets a checked `Quantity` has no branch that handles a
  negative number, because no caller can pass one.

- **A defect stops the program.** A branch for a case that only a defect in
  the code can bring stops the program, and a note at it says why the case
  cannot happen. Such a branch exists where the language asks for it, or
  where it asserts an invariant. The rule
  "An asserted case becomes a narrower type" says where an assertion stays.

  A lookup of a key that the same function has just put into the map stops
  the program where the key is missing, with a note that says so. It does
  not return an error that every caller would have to handle and that no
  caller could act on.

- **An asserted case becomes a narrower type.** A branch that asserts that a
  case cannot come stays where its reason stands in the same function. Where
  the reason stands in another function, the type becomes narrower, so that
  the case does not exist. A function that answers two questions becomes two
  functions, and each returns only the cases of its question.

  A function returns either a draft or a sent invoice, and five callers each
  assert that theirs is sent. The rule is kept where the function becomes
  `sent_invoice` and `draft_invoice`, and no caller asserts anything.

- **An error says what failed.** An error says what failed and carries the
  value that caused it. A caller tells errors apart by their type or their
  code, and not by their text. An error is handled where something can be
  done about it, and until then it is passed up. No error is caught and
  dropped, unless a note at that place says why nothing has to be done.

  `UnknownColumn("price")` keeps the rule. The text "invalid input" breaks
  it, and so does a caller that searches a message for the word "timeout".

- **A call shows what its arguments mean.** A bare `true`, `false` or number
  whose meaning the reader finds only in the signature gets a name, as a
  named argument, a constant or a function of its own for each case.

  `resize(image, 800, 600, true)` breaks the rule. A call with named
  arguments keeps it, as
  `resize(image, width=800, height=600, keep_ratio=true)` does, and so do
  two functions `resize_keeping_ratio` and `resize_exact`.

- **A value shows what its parts mean.** Where a comment has to say what the
  parts of a value are, or which of them to read, the value gets a type
  whose fields or cases say it.

  A pair of two numbers with the note "the first is the width" breaks the
  rule, and a `Size` with `width` and `height` keeps it. A result with a
  flag and the note "read `error` only where `ok` is false" becomes a type
  with a case for the result and a case for the error.

- **A value is checked once, where it enters.** A value is checked once,
  where it enters the program, and becomes a type that holds only valid
  values. Code past that point trusts the type and does not check again.
  This holds also for what a library that the code calls has checked. An
  assertion that states an invariant is no second check, and the rule
  "An asserted case becomes a narrower type" says where it stays. A second
  check stays only where it has an effect of its own, and a note at it says
  which.

  A handler turns the text of a request into an `EmailAddress`, and every
  function behind it takes that type. The rule breaks where the handler, the
  service and the store each test the text for an `@`.

- **A closed set is one type.** A set of cases that code branches on is a
  type with a case for each, in the form that the language has for it. A
  text or a flag that code compares holds the same set of cases, and so do
  several flags, which can also hold a combination that no state has. Each
  is the set without its type, and it becomes that type. Implementations
  that only the tree adds, that hold no data and that differ only in the
  values that their functions return are such a set, and what differs
  between them is a function that branches on the case. One sign of a closed
  set behind an interface is code that stores which implementation it has as
  a name or a number, looks that up in a list of the implementations, and
  asserts that it is there.

  The state of an order keeps the rule as one type with the cases open, paid
  and shipped. It breaks the rule as two flags `paid` and `shipped`, or as
  the text `"paid"`. Each payment provider as a class without a field behind
  an interface breaks it too, where an order keeps its provider's name as a
  text and the code looks the class up by that name.

- **An interface is for implementations that exist.** An interface or a
  generic parameter exists for implementations that the tree has, or that a
  published contract invites from outside it. The implementations of an
  interface that stays hold data, or they differ in the types that their
  functions take or return, and those that do neither are a closed set, as
  the rule
  "A closed set is one type" says. An interface that only a test implements
  is a fake.

  A `Store` with one implementation for a database and one for files keeps
  the rule. An interface with one implementation, added so that a test can
  write the second, breaks it.

- **A measured hot path keeps its shape.** Where a measurement shows that a
  hot path needs a shape that these rules forbid, such as a buffer that is
  used again across calls, the path keeps that shape, and a note at it names
  the measurement.

- **Vendored and generated code is outside.** These rules do not hold for
  vendored and generated code, nor for a copy of another project's code that
  the repository keeps word for word. The input that a generator reads is
  held to them.
