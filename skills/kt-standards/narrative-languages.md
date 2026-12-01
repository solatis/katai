# Comments inside functions: examples in languages

`narrative.md` beside this file says how the rules of `comments.md` and
`prose.md` apply, and shows its examples in pseudocode. The examples below
show the same rules in languages, on code that a change writes or changes.
They are illustrations of shape. Do not copy their wording or their
semantics.

## A step that begins inside the step before it, in Rust

```rust
pub fn import(path: &Path) -> Result<Catalog, ImportError> {
    // Importing works as follows:
    //
    // 1. We read the rows of the file. `read_rows` does not fail. A row it
    //    cannot split ends the list in a `Broken` row, and the check reports
    //    it only when it gets there, so errors come in the order of the file.
    // 2. We check the rows against the schema. It gives a catalog, no
    //    catalog, or a refusal such as `UnknownColumn` for a column `pirce`.
    // 3. On a catalog, we resolve the names of the parents. The check holds
    //    each parent as a name, because a row may name a parent that comes
    //    later in the file.
    // 4. Otherwise we build the error from the refusal and from the log of
    //    the column tests. A generic "expected" error first gets two targeted
    //    reasons tried, and neither changes which files are valid.

    // 1. read the rows
    let rows = Rows::new(path, read_rows(path));

    // 2. check the rows
    let refusal = match check(&rows, 0) {
        Ok(Some((mut catalog, _))) => {
            // 3. resolve the names
            resolve(&mut catalog);
            return Ok(catalog);
        }
        // Without a catalog, the log is the only source of the error, as for
        // a file that holds a header and no row.
        Ok(None) => None,
        Err(refusal) => Some(refusal),
    };

    // 4. build the error
    let error = explain(&rows, refusal);
    // A refusal or a reason from `read_rows` already says what is wrong.
    if !matches!(error.reason, Reason::Expected { .. }) {
        return Err(error);
    }
    // A `;` between the columns, as in `a;b;c`, then a header row that comes
    // again further down.
    let targeted = wrong_separator(&rows).or_else(|| repeated_header(&rows));
    Err(targeted.unwrap_or_else(|| with_columns(&rows, error)))
}
```

Step 3 begins inside the arm of step 2 that holds a catalog, so its
back-reference sits at the first line of that arm. Step 2 goes on with the
other two arms, and step 4 begins after the match. The three notes carry no
number, because each explains one line: the arm without a catalog, the guard
and the targeted reasons.

## A doc comment that explains the implementation, in Go

INCORRECT:

```
// Get returns the object stored under key. The circuit gates the call. The
// shard of the key holds the object, loading it from the store on a miss,
// and returns it. The store's IsEvicted and Entry.Release decide from the
// load's error whether the shard keeps the entry. This layer adds two
// decisions, both per store. Only errors that are evidence about the store
// (IsUnavailable) feed the circuit. A read can opt in to one retry after a
// timeout, and a missing key is never retried. A retry after an evicted
// entry runs a fresh load, because the shard dropped the old one. A retry
// after any other timeout may reuse the pending load.
func (c *Cache) Get(ctx context.Context, key string, opts ...GetOption) ([]byte, error) {
```

CORRECT:

```go
// Get returns the object stored under key. It returns a *CircuitOpenError
// while the store is unreachable. WithRetry allows one retry after a
// timeout.
func (c *Cache) Get(ctx context.Context, key string, opts ...GetOption) ([]byte, error) {
	...
		// The caller's own cancellation says nothing about the store.
		if callerLeft(err) {
			return nil, err
		}
		c.recordFailure(err)
		// A second load of a missing key finds it missing again.
		if !o.retry || !isTimeout(err) || errors.Is(err, ErrNotFound) {
```

The first version tells callers how the shards and the circuit work, and each
change to `Get` added a clause to it. The second version tells callers what
they need and puts each reason at the line it explains. The facts about the
shards belong to the shard's own comments.

## A change, in Rust

The code before the change:

```rust
/// Returns the discount on order `o`: 10 percent of its total.
fn discount(o: &Order) -> Money {
    // TODO(pricing): no discount on small orders.
    o.total / 10
}
```

The change adds a threshold. INCORRECT, the old comment patched:

```
/// Returns the discount on order `o`: 10 percent of its total, and now only
/// for a total of 100 or more.
fn discount(o: &Order) -> Money {
    // The threshold replaces the earlier discount on every order.
    if o.total < Money(100) {
        Money(0)
    } else {
        o.total / 10
    }
}
```

CORRECT, the comment written from the new code:

```rust
/// Returns the discount on order `o`: 10 percent of a total of 100 or more,
/// and nothing on a smaller total.
fn discount(o: &Order) -> Money {
    if o.total < Money(100) {
        Money(0)
    } else {
        o.total / 10
    }
}
```

The patched version keeps the words about every order, adds "now", and
explains the history in the body. The rewritten version reads as if the
function had always had the threshold.

## How much a comment says

A comment can be short or long, and either can be right. These four cases
show when.

Short, and right. The line shows everything except where the number came
from, and the comment says that.

```python
# The payment API blocks a client after six failed calls.
MAX_RETRIES = 5
```

Long, and right. A caller cannot use this helper without knowing what happens
to a call that arrives too early, so the doc comment says how it works and
gives a case.

```ts
/**
 * Calls `fn` at most once per `wait` milliseconds. A call that arrives
 * during the wait is not dropped. The last one runs when the wait ends, so
 * a search box still sends the final keystroke.
 */
function throttle<A extends unknown[]>(fn: (...args: A) => void, wait: number);
```

Short, and wrong. The comment has no verb, and it uses "quota", "tenant" and
"plan" as if the reader knew how they relate.

INCORRECT:

```go
// The quota of u as a tenant of the plan.
func quota(u User) int {
```

CORRECT:

```go
// quota returns how many projects user u may create. The limit comes from
// the plan of the user's tenant, and a tenant without a plan gets the free
// limit.
func quota(u User) int {
```

Long, and wrong. The comment repeats the query in words and leaves out what
the query is for.

INCORRECT:

```sql
-- Select the id and the email from users where active is true and
-- created_at is more than 30 days ago, ordered by created_at descending,
-- limited to 100 rows.
SELECT id, email FROM users
WHERE active AND created_at < now() - interval '30 days'
ORDER BY created_at DESC LIMIT 100;
```

CORRECT:

```sql
-- Selects the accounts due for the 30-day follow-up mail, newest first.
-- The mail provider accepts 100 mails per call.
SELECT id, email FROM users
WHERE active AND created_at < now() - interval '30 days'
ORDER BY created_at DESC LIMIT 100;
```

A comment grows when the reader lacks a fact, and it shrinks when the code
already shows the fact. The length of the code does not decide either.
