# Names

Read this before you give a thing a name, in code or in a plan. The rules
hold for every name, also a local one: a type, a case of an enum, a constant,
a field, a function, a parameter, a local variable, an option of a command, a
key of a stored file, a module, a file, and a term that a document defines.

Each rule has a title in bold. `SKILL.md` beside this file says which rule
holds where a repository states another one, and how a departure cites a
title.

- **How a name is chosen.** Choose a name in four steps.
  1. Say in one sentence what the thing is, without its name.
  2. Search the project for the word that it already uses for a thing of
     that kind.
  3. Ask what the language, its libraries, the protocol or the field of the
     program calls such a thing.
  4. Pick the word. A word that the owner settled wins, then the project's
     word, then the field's. Where none of the three has a word, the name
     says what sets its thing apart from the things beside it, in the words
     of the program's own domain.

  A name fails in two ways. A word that fits any thing, such as `Data`,
  `Info`, `Items`, `Manager` or `handle`, is no name on its own. A phrase
  taken from the sentence that describes the thing is no name where a term
  exists, because the reader has to translate it back into that term.

  | The thing                                       | Fits any thing | Taken from the sentence | The name        |
  | ----------------------------------------------- | -------------- | ----------------------- | --------------- |
  | jobs that wait for a worker                     | `Data`         | `WaitingRoom`           | `JobQueue`      |
  | prices kept so that no price is looked up twice | `Values`       | `Looked`                | `PriceCache`    |
  | where the next page of a listing starts         | `Info`         | `WhereToGoOn`           | `PageCursor`    |
  | turns the text of a date into a date            | `process()`    | `make_date_from()`      | `parse_date()`  |
  | the things that an invoice bills, one per line  | `Items`        | `BilledThings`          | `InvoiceLines`  |
  | what retries failed uploads                     | `Manager`      | `UploadAgain`           | `UploadRetrier` |

  The last two things have no term of a wider field, so their names are made
  from the words of the program's own domain. `InvoiceLines` takes "invoice"
  and "line", which that domain uses. `BilledThings` describes the same
  lines in words that it does not use. A word for a kind of thing that
  every engineer knows, such as `Queue`, `Cache`, `Cursor` or `Error`, is not
  a word that fits any thing. It ends a name whose other word says which one.

- **One name for one thing.** A thing has one name in a repository, which is
  the name that the code of the tree carries for it. Where the tree calls a
  thing `account`, a change does not call it `user` or `customer`, in a type,
  a field, a parameter or a comment, because two names tell the reader that
  there are two things.

  A name that a change brings from somewhere else is a new name where the
  tree does not carry it for the thing. It may come from a ticket, from a
  decision record, from the words in which the owner answered a question, or
  from code that the change ports. Such a name is chosen as every new name
  is, and the word of its source is only a candidate. The owner, who is the
  person that started the work and answers its questions, has settled a word
  only where a question put that name to them and they chose it. A word that
  the owner merely used in an answer to another question is such a
  candidate.

  A new thing gets its right name also where a name of the tree stands in its
  way. The change then renames what the tree has, so that the names read as
  if both things had always been there. Where the tree has a `Parser` and the
  change adds a second one, they become `JsonParser` and `XmlParser`, and not
  `Parser` and `Parser2`.

- **A name has one reading.** Before you settle a name, ask what else a
  reader could take the word for. Drop a word that already means another
  thing to that reader, a word that a name beside it could also claim, and a
  word that fits only one phase or one part of the thing.

  | The thing                                      | The name breaks the rule                                          | The name keeps it  |
  | ---------------------------------------------- | ----------------------------------------------------------------- | ------------------ |
  | the wait before an upload is tried again       | `timeout`, which a reader takes for the limit on one attempt      | `retry_delay`      |
  | the address to which an order is sent          | `main_address`, which the address of the bill could claim as well | `shipping_address` |
  | an order, from the cart until after it is sent | `PendingOrder`, which fits the order only before it is paid       | `Order`            |

  The rule asks for no word against a reading that no reader of the code
  would have. A `Queue` of jobs in a module that holds nothing else stays
  `JobQueue`, and does not become `PendingBackgroundJobQueue`.

- **A name keeps its noun.** The word for the kind of thing stays in the
  name: `open_orders` and not `open`, `current_page` and not `current`. The
  one exception is the local name of one letter, which the rule
  "A name leaves out what its place says" allows.

- **A name leaves out what its place says.** A field or a method is read with
  the value that it is asked of, a parameter with its type, and a local name
  with its function. A word that repeats one of these goes, as long as the
  name keeps its noun: `invoice.due_date` on an `Invoice`, and not
  `invoice.invoice_due_date`.

  Where a name seems to need one more word to say where its thing belongs or
  what else it does, the thing stands in the wrong place or does two jobs.
  Move it or split it before it gets a longer name. A function that would be
  `load_and_validate_config` becomes `load_config` and `validate_config`.

  A local name may be one letter where the function's name gives its role: in
  `store_user(u)` the reader reads "the user". Two parameters of one type
  whose roles the function's name does not tell apart are spelled out, as
  `transfer(source, target, amount)` and not `transfer(a, b, x)`.

- **A verb says what the function does.** A function named `get`, `is`,
  `find` or `validate` changes nothing and reports. A function that changes
  state, or that builds a new value from its input, is named for that:
  `parse_port` and not `validate_port` for a function that returns the port.
  Where the language, its libraries or the field have a verb for the
  operation, the name uses that verb, as `sort` and not `bring_into_order`.

- **An error's name says what went wrong.** The name of an error, and of each
  case of it, says the failure: `UnknownColumn` or `InsufficientFunds`. A
  name that says only that something differs or is wrong, such as `Mismatch`
  or `InvalidInput`, leaves the reader to open the code that raises it.

- **A poor name is renamed.** The effort of a rename is no reason to keep a
  poor name, however many places carry it. A name that a change makes false
  is renamed in that change: a `fetch_user` that now also creates the user
  does not keep its name. A poor name of the project that you meet near your
  work becomes a cleanup, or a ticket where the rename is large. A new thing
  never takes a worse name because the right one is taken.

- **A rename covers every place.** A rename changes the code, the comments,
  the documents, the decision records, the plans that are in work, and the
  open tickets and milestones. Later work copies the old word from any place
  that still has it.
