# Documents

Read this before you write or change a document of the repository, such as a
README, an instruction file, a decision record or a guide. `knowledge.md`
says which document a piece of knowledge belongs in, and `comments.md` holds
the short form of these rules for a comment.

Each rule has a title in bold. `SKILL.md` beside this file says which rule
holds where a repository states another one, and how a departure cites a
title.

Write as you would explain the thing to a colleague. Then read each paragraph
back, and rewrite a sentence that nobody would say aloud. The rewrite keeps
the facts that a reader needs.

- **A sentence says who does what.** It has a subject and a verb, and it
  drops neither. An instruction to the reader needs no subject. A possessive
  does not take the place of a clause. "The importer checks each row against
  the schema" keeps the rule, and "The check is the importer's" breaks it.

- **One idea per sentence.** A colon introduces one example or one list. A
  semicolon joins nothing. Where a sentence holds a second idea, end it and
  start another.

- **A thing is described before its name is used.** In running text, say
  what a thing is and does before you use its name from the code, or in the
  same sentence.

  Right: "Each night a job, `DunningRun`, sends the reminders for unpaid
  invoices." Wrong: "`DunningRun` depends on `InvoiceStore`", as the first
  sentence about either.

- **Plain words come before clever ones.** Give a thing its exact name, and
  use the verb that a colleague would say. Leave out an aphorism, clauses
  that mirror each other, and a word that only adds emphasis. Write "X, not
  Y" only where Y is an alternative that was rejected. A term of the field,
  such as "flush" or "cache", is what a colleague would say. It stays, and no
  description takes its place.

  | Written                                                                       | A colleague writes                                                                                |
  | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
  | The handshake is the version check.                                           | The server checks the client's version when the client connects.                                  |
  | A save is never retried, because it is not a read.                            | `SaveOrder` does not retry, because only reads are safe to run twice.                             |
  | The worker runs j as u in u's own sandbox.                                    | The worker runs the job as the user who sent it, in that user's own sandbox.                      |
  | An empty page is read as the end, not fetched again.                          | An empty page means that no rows remain, so the client does not ask for it again.                 |
  | The logging layer wraps every route; the order is the point.                  | Add the logging layer last, so that it also wraps `/health`.                                      |
  | The status of `o` as a candidate for a refund.                                | The function checks whether an order can still be refunded.                                       |
  | Runs `fn` with `tx` as the transaction of the connection of the pool.         | The function takes a connection from the pool, opens a transaction on it and passes that to `fn`. |
  | A cart that holds an item whose stock holds no unit is refused.               | The checkout rejects a cart when one of its items is out of stock.                                |
  | A stale entry is the entry of a key whose age exceeds the limit of its class. | An entry is stale when it is older than its class allows, such as a session after 30 minutes.     |
  | Seals the batch before the flush.                                             | The writer seals the batch, so that no more rows can be added to it, and then flushes it to disk. |

  Where the right column says more than the left one, its writer read that in
  the code. Add no fact and no reason that you have not read or been told.

- **A document reads as if it had always been so.** When what a text
  describes changes, rewrite each passage that the change touches from the
  new state. Search your text for "previously", "no longer", "used to", "now"
  and "was changed to": each of them often marks a passage that tells the
  history.

  Two kinds of document keep history. A decision record says in its context
  which problem led to the decision, and names an earlier form once under its
  rejected alternatives. A document whose subject is the change itself, such
  as a changelog or an upgrade guide, says what was before.

  Right: a record's decision says "The server sends the page over the
  stream", and its rejected alternatives say "The page asks again every
  second. That loads the server although nothing changed." Wrong: the decision
  says "The server now sends the page over the stream. It first had the page
  ask again every second."
