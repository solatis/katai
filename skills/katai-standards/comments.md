# Comments

Read this before you write or change a comment, in every file that can carry
one: code, a build script, a workflow of the CI or a configuration file.
Write for an engineer who knows the language and the field, and who has read
neither the plan nor the rest of the module.

Each rule has a title in bold. `SKILL.md` beside this file says which rule
holds where a repository states another one, and how a departure cites a
title.

Write comments in three steps:

1. Go through the code that you add or change, from top to bottom, and ask at
   each place the question that its reader has there, from the table below.
2. Where the names and the code answer it, write nothing. Otherwise write the
   answer at that place, in plain words.
3. Hold each sentence against the code and against what you have read. Correct
   or delete what the code contradicts and what nothing that you have read
   supports.

| Place                            | What its reader asks                                                         |
| -------------------------------- | ---------------------------------------------------------------------------- |
| the top of a file                | What is this file for, and what holds for all of it?                         |
| above a function                 | What may I pass, what do I get, and how does it fail?                        |
| on a type, a field or a constant | Which values does it hold, and where does this value come from?              |
| the top of a body                | How does this work as a whole?                                               |
| at a line                        | What does this line achieve, or why is it here?                              |
| at a line of a test              | What does this set up, change or check, and why is the expected value right? |

## Every comment

- **A comment says what the code does not show.** Leave out a comment that
  says the name or the line again in other words, at every place of the table
  above. Leave out one that explains what the language does. A comment is as
  long as what the reader lacks. How long the code is decides nothing.

  - Short and right: "Rounds down, so that a refund is never more than the
    payment" at the one line that rounds.
  - Long and right: six lines at the top of the body of a two-line function
    that takes two locks. They say which lock comes first, which other job
    takes the same two, and what hangs when the order differs.
  - Short and wrong: "Adds the item to the cart" above `add_to_cart(item)`.
  - Long and wrong: twelve lines above a function that retell each branch of
    its body.

- **A comment is in plain words.** A working engineer follows it at the first
  reading. Use the field's term, name the exact kind of thing, and state the
  consequence itself. Explain a term that only this code defines, or leave it
  out, also where the comments nearby use it unexplained.

  | Written                                                                  | Plain                                                                                |
  | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ |
  | The absence of a discount is represented by the unset state of the rate. | `rate` is empty when the customer has no discount.                                   |
  | The recurrence admits no parallel evaluation.                            | This loop cannot run in parallel, because each row needs the total of the row above. |
  | A price is a promise with a clock.                                       | A cached price is at most one minute old.                                            |

  The rule is taken too far where a term of the field gets a description in
  its place, as "writes what is still in memory to the disk" for "flushes".

- **Each fact stands at the code that it is about.** Write it there, and
  write it once. A fact about one line stands at that line, a fact about the
  order of the steps at the top of the body, and a fact that a caller needs
  above the function. Where a decision record holds the full reason, say the
  reason in one clause and cite the record by its number, in the form that
  the project uses.

- **A comment about values gives an example.** Where a comment says which
  values match or how two values combine, add one concrete case, as in "a
  postcode without its space also matches, such as `1012AB`". Give none where
  the line already shows one.

- **A comment describes the code as it is.** Where your change makes a
  comment false, write that comment anew from the new code. Leave out an
  earlier version, a plan, a ticket, a review, a conversation, and who decided
  something or when. There are two exceptions, and `code.md` asks
  for both. One is the note that names the ticket for which code came in, by
  the rule "Code that nothing reaches is deleted". The other is the note
  "Temporary:", by the rule "What a change replaces ends".

  "Sorts by due date, so that the oldest invoice is paid first" keeps the
  rule. "Now sorts by due date instead of by amount, as agreed in the review"
  breaks it.

- **A comment states only what is known.** A reason comes from the code, a
  test, a document, the owner, who is the person that started the work, or
  your own choice in the code that you write. Leave out a reason that you do
  not know. Ask the owner for it only where the next reader could break
  something without it.

  "Waits two seconds, because the server needs that long to start" breaks the
  rule where nobody measured it.

- **A long comment has paragraphs or a list.** Give each subject a paragraph
  or an item of its own. Facts that all concern one line stay together as
  one connected text.

## At the top of a file

- **The top of a file says what the file is for.** Say what a reader has to
  know about the file as a whole. What concerns one function stands at that
  function. A file whose name says it all gets no such comment.

  "Reads the bank's statement files. All amounts are in cents, and a file is
  read whole or not at all" keeps the rule for `statement_import`. "Functions
  for statement import" only says the name again.

## Above a function

- **The comment above a function is for its caller.** A function whose name
  and types tell its caller everything gets none. For any other, say what the
  function does and what it is for, as far as the name leaves it open. Open
  with a verb, or as the convention of the language asks, such as with the
  name of the function in Go. Name what comes out
  by what uses it: "Turns an order into the list that the warehouse packs
  from", and not "Normalizes an order for its warehouse". Then say, where the
  types do not show it:
  - which arguments are valid, with the unit of each number
  - what the caller has to do before the call
  - what the function returns and how it fails

  Write one of these only where a caller who does not know it would write the
  call wrong, or would handle its result wrong. Give its reason in one clause
  at most. Name an error alone where its name says when it comes. Say how the
  function works only where a caller needs that, as for a macro. Everything
  else about how it works stands inside the body.

  Right: "Reserves stock for an order until the payment arrives. `quantity`
  counts full boxes. Call it inside the transaction of the order. Fails with
  `OutOfStock` and then reserves nothing."

  Too much: "Loads the shelf, locks its row, compares the quantity, writes
  the reservation and releases the lock. The lock is a row lock, because..."
  A caller can use none of it.

  Also too much: "Call it inside the transaction of the order. Otherwise the
  reservation stays when the order is rolled back, and the next order finds
  less stock than there is. Fails with `OutOfStock` when the stock is too
  small." One clause is enough for the reason, and the name of the error says
  when it comes.

  Too little: "Reserves stock." A caller cannot tell what `quantity` counts,
  or what is left behind after a failure.

## On a type, a field or a constant

- **The comment on a type says which values it holds.** Say it where the name
  leaves it open, with a case: "A fare that the customer pays. The deposit
  for a card is no fare." In the same way, a field says its unit and what an
  absent value means, and a case of an error says when it comes.

- **A constant says where its value comes from.** Say it where the name does
  not show it. The value comes from a measurement, a derivation or a limit
  from outside, such as "the bank refuses files above 10 MB". Where you know
  that someone picked the value, yourself included, say that it is a choice.
  Give a reason for it only where whoever picked it had one that you know.
  Where you do not know its origin, write nothing about it.

  Right: "Thirty days is this project's choice", on how long an invoice stays
  open. Wrong: "Thirty days gives customers enough time", where nobody knows
  that.

## In a body

- **A line gets a note where a reader would stop.** A reader stops to work
  out what a line does, or to ask why it is there. You know what each line
  does and do not see where a reader stops, so ask the question at each of
  these places:
  - a closure, or a chain of calls
  - a pattern that takes apart a value which another function built
  - arithmetic on indexes
  - a guard
  - a branch whose place among the others matters

  A place that answers the question itself, such as a guard
  `if items.is_empty()`, needs no note. Neither does a function that only
  forwards or maps fields one to one. A note says what the line achieves in
  the terms of the problem, or why it is there.

  Where `i` is the header row, `rows[i + 1..]` gets "Skips the header row,
  which the bank repeats on each page." It does not get "Takes the slice from
  i + 1 to the end."

- **The top of a body says what no single line shows.** Where a reader who
  goes through the lines in order still does not see how the function works
  as a whole, say it at the top of its body. The preferred form is a numbered
  list of the steps. Each item says what its step achieves and, where a
  reader would ask, why it comes at its place, and the number comes back with
  a few words at the line where the step starts. Those few words are the one
  repetition that a comment may hold. Begin with the list itself.
  A line above it is there only for something about the order as a whole.
  The list is a preference: plain prose that explains the approach serves as
  well, and a function that has another form is not changed for it.

  ```
  def transfer(source, target, amount):
      # 1. Lock both accounts in the order of their numbers, so that two
      #    transfers cannot deadlock.
      # 2. Read the balance under the lock, because another transfer can
      #    change it until then.
      # 3. Write both sides in one transaction, so that a failure between
      #    them loses no money.

      # 1. lock in the order of the numbers
      ...
      # 2. balance under the lock
      ...
      # 3. both sides at once
      ...
  ```

  A standard algorithm is named with its variant and with what always holds
  in it, as "binary search for the first match: every row before `low` is too
  old". In a chain of cases, such as the branches of a match, each case whose
  place matters has a note that says why. Only steps carry numbers, so a list
  in any other comment has dashes.

- **A line that looks wrong says why it is right.** Name the alternative that
  was dropped, where a reader of that line would propose it: "Compares the
  text and not the parsed date, because the bank signs the text."

## In a test

- **A test tells its story at its lines.** Put a note where the test sets up,
  changes or checks a state and the line does not show what that state is
  for. Above the test stands what it checks and why, where its name does not
  say it. A test has no numbered list, because its story stands at the lines.
  A check whose expected value is not obvious
  says why the value is right: "30, because the voucher takes 10 off before
  the tax is added."

  "The second payment arrives while the first is still open" above
  `pay(order)` keeps the rule. "Creates an order" above `create_order()`
  breaks it.
