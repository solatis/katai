# Names

Read this before you give a thing a name, in code or in a plan.

A name crosses the system when something outside its own file refers to it:
another file of the repository, code outside the repository, a command
line, a stored file or a document. In a plan, a name crosses the system
where the design has something outside the name's file refer to it. A name
of any kind can do so: a type, a case of an enum, a constructor, a constant,
a field, a function, an option of a command, a key of a stored file, a
module, a file, or a term that a document defines. Rule 1 holds for each
name that crosses the system, and rules 2 to 4 hold for every name. A name
that stays inside one function or one file, such as a local variable or a
helper that only its own file calls, is not held to rule 1.

1. A name is the word that an engineer who knows the field would use for the
   thing. Name a thing in this order:
   - Say in one sentence what kind of thing it is, such as a collection, a
     position, a state, an error, a message or an operation.
   - Ask what the language, its libraries, the protocol or the field of the
     program calls a thing of that kind. Where they have a term, the name is
     that term, and a word of the program beside it says which one where the
     program has several: `JobQueue`, `PriceCache`, `parse_date`.
   - Where they have no term, the name says what sets its thing apart from the
     things beside it: what it holds, how its contents are arranged, or what
     it does, in the words of the program's own domain, as `InvoiceLines`
     does.

   A name fails in two ways. A word that fits any collection or any piece of
   code, such as `Values`, `Items`, `Elements`, `Data`, `Info`, `Manager` or
   `handle`, is never a name on its own. A word or a phrase taken from the
   sentence that describes the thing is no name where the field has a term
   for the thing, because the reader has to translate it back into that
   term. Such a name is often a participle, a preposition, a clause or an
   everyday word in a sense of its own, as `Looked`, `WhereToGoOn`,
   `PaidOrShipped` and `WaitingRoom` are. The test for both failures is a
   reader who knows the field and has not read the description: the name
   alone tells that reader what kind of thing this is. These rows show both
   failures:

   | The thing                                       | Fits anything | Taken from the sentence | An engineer writes |
   | ----------------------------------------------- | ------------- | ----------------------- | ------------------ |
   | jobs that wait for a worker                     | `Data`        | `WaitingRoom`           | `JobQueue`         |
   | prices kept so that no price is looked up twice | `Values`      | `Looked`                | `PriceCache`       |
   | where the next page of a listing starts         | `Info`        | `WhereToGoOn`           | `PageCursor`       |
   | whether an order is open, paid or shipped       | `State`       | `PaidOrShipped`         | `OrderStatus`      |
   | the error of an upload that failed              | `Problem`     | `NotUploaded`           | `UploadError`      |
   | turns the text of a date into a date            | `process()`   | `make_date_from()`      | `parse_date()`     |
   | puts the rows in the order of their keys        | `handle()`    | `bring_into_order()`    | `sort_by_key()`    |
   | the lines of an invoice                         | `Items`       | `BilledThings`          | `InvoiceLines`     |
   | what retries failed uploads                     | `Manager`     | `UploadAgain`           | `UploadRetrier`    |

   The last two things have no term of a wider field, so their names are
   made from the words of the program's own domain. A word that names a kind
   of thing every engineer knows, such as `Error`, `Queue`, `Cache`,
   `Cursor`, `Status` or `Message`, is not a word that fits anything. It
   ends a name whose other word says which one.

2. A concept has one name in a repository. Where the tree calls a thing
   `account`, a change does not call it `user` or `customer`, in a type, a
   field, a parameter or a comment. Two names tell the reader that there
   are two things. The one name is the name that the code of the tree
   carries for the thing. A sentence of a document or a comment that
   describes the thing in other words gives it no second name, and no later
   name is made from those words. Where the language has an optional type
   or a result type, a change declares no type of its own for a value that
   may be absent, or for the answer of a function that returns either a
   value or the reason why there is none; a type of its own stays where it
   names the state that a thing is in, or does what the type of the
   language cannot, such as keep a fixed layout in memory. A name that a
   change brings from somewhere else is a new name where the code of the
   tree does not carry it for the thing. It may come from code that the
   change ports from another program, another branch or another language,
   from the text of a ticket, from a decision record, or from the words in
   which the owner answered a question. Where such a name crosses the
   system, rule 1 names the thing, and the word of the source stays only
   where rule 1 gives the same word. Where the code of the tree already
   carries the name for the same thing and rule 1 gives another, the change
   keeps the tree's name and asks the owner whether the thing is renamed
   everywhere. The owner's answer to a design question settles the design.
   It settles a name only where the question put that name to the owner, and
   a name that a question uses only in an example is not chosen by the
   answer. A new thing gets the name that rule 1 gives it, also where a name
   of the tree stands in its way. The change then renames what the tree has,
   so that the names read as if both things had been there from the start:
   where the tree has a `Parser` and the change adds a second one, they
   become `JsonParser` and `XmlParser`. The change asks the owner before it
   renames a name of the tree, and it gives its own thing no worse name to
   avoid the rename.
3. The verb of a function's name says what the function does. A function
   named `get`, `is`, `find` or `validate` changes nothing and reports. A
   function that changes state, or that returns a new value built from its
   input, is named for that, as `parse_port` and not `validate_port` for a
   function that returns the port. Where the language, its libraries or the
   field have a verb for the operation, the name uses that verb, as `sort`
   and not `bring_into_order`, and `merge` and not `put_together`.
4. A name says what the places that use it do not already say. A field or a
   method is read with the value that it is asked of, a parameter with its
   type and a local name with its function, so a word that repeats one of
   these goes: `record.address` on a `LockRecord`, and not
   `record.lock_record_socket_address`. The word for the kind of thing
   stays, as rule 1 gives it. Where a name seems to need one more word to
   say where its thing belongs or what else it does, the thing stands in the
   wrong place or does two jobs, and it is moved or split before it gets a
   longer name. A local name may be one letter where the function's name
   gives its role: in `(store-user u)` the reader reads "the user". Two
   parameters of the same type whose roles the function's name does not tell
   apart are spelled out, as `transfer(source, target, amount)` and not
   `transfer(a, b, x)`.
