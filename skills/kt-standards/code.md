# The rules for code

These rules give the shape of code in any language, in every repository.
`SKILL.md` beside this file says how a standard is applied and how a
repository departs from it. `names.md` holds the rules for names.

A rule that a linter of the language can check, such as formatting, line
length, import order, the case of names or a banned function, lives in the
repository's lint configuration, and the instruction files name the command
that runs it. A rule of that kind that the repository wants and its lint
does not carry is proposed as lint configuration, in a Rationale row of the
plan, and not written as a sentence. Where the language cannot follow a
rule here, such as a definition order that its compiler fixes, the language
wins.

## Functions and files

1. A new file reads from top to bottom. A definition comes before its first
   use, and the entry point comes last. An existing file keeps the order it
   has.
2. A function computes its result from its arguments. Input, output and
   mutable state sit at the edges of the program, in functions that decide
   nothing else. A function that both decides and does input or output is
   split where the two meet.
3. A function gets what it uses, such as a store, a clock or a cancellation
   context, as a parameter, and it reaches for no global. A process-wide
   service that does not change a result, such as logging, metrics or
   tracing, may be reached without a parameter. Mutable state at
   the level of a module or a package says at its definition why it lives
   there.
4. A function works at one level of the problem. It decides, or it does
   input and output, or it composes other functions. A function that mixes
   levels is split where they meet. A function at the edge may branch on
   the outcome of its own input or output, such as a retry or the end of a
   file, and a function that composes may branch to route a result.
   Neither computes the answer to the problem. Its length does not decide
   whether a function is split. A function whose one job is to store or to
   send gets a finished value: a check, a search or a collection that
   prepares the value runs before the call. It runs inside only where two
   calls at once would otherwise lose data or leave a wrong state, which a
   note names; the same short work done twice, or a line written twice, is
   no such harm.
5. Each branch of a function is reached by an input the function can get. A
   branch for a case that only a defect in the code can bring exists where
   the language asks for it or where it asserts an invariant; it stops the
   program, and a note says why the case cannot happen. Such a branch stays
   where its reason stands in the same function. Where the reason stands in
   another function, the type becomes narrower, so that the case does not
   exist: a function that answers two questions becomes two, and each
   returns only the cases of its question. Any other branch that nothing
   reaches is deleted.
6. An error says what failed and carries the value that caused it. A caller
   tells errors apart by their type or their code and not by their text. An
   error is handled where something can be done about it. Until then it is
   passed up, and a layer may wrap it with what that layer was doing, as
   long as the caller can still tell it apart by its type or its code. No
   error is caught and dropped, unless a note at
   that place says why nothing has to be done about it.
7. A call shows what each of its arguments means. A bare `true`, `false`
   or number whose meaning the reader finds only in the signature of the
   function gets a name, as a named argument, a constant or a function of
   its own for each case. A value shows what each of its parts means in the
   same way. Where a comment has to say what the parts of a value are, or
   which of them to read, the value gets a type whose fields or cases say
   it.

## Modules and design

8. A value is checked once, where it enters the program, and becomes a type
   that holds only valid values. Code past that point trusts the type and
   does not check the rule again. No function checks again what code
   before it has already checked, such as a web handler that checks an
   email address which the authentication component checks, or a value
   that a library it calls has checked. An assertion that states an
   invariant is no second check. A second check stays only where it has an
   effect of its own, and a note at it says which. Where the language makes
   a type costly, one parse function is the single place where the value
   is checked. States that exclude one another are one
   type with a case for each, and not several booleans that can also hold
   a combination no state has.
9. A rule, a constant or a conversion has one home. Where a boundary
   between languages or systems forces a second copy, such as a binding or
   a mirrored list of cases, one side is the home, and the other is
   generated from it or pinned to it by a test. Two types that stand for
   the same thing are one type, also where one of them may change later.
   They stay two only where one put in the place of the other would be a
   mistake today, such as the ids of two kinds of things, what a caller
   asks for and what was done, or an old version of a stored form beside
   the current one; more or fewer fields alone are no such difference.
10. Each concern has one convention in a repository. A change that needs a
    second way to do what the tree already does one way, such as a second
    way to report an error or to read configuration, uses the existing way
    or ends it, as rule 15 says.
11. An interface or a generic parameter exists for implementations that
    the tree has, or that a published contract invites from outside it.
    One that only a test implements is a fake, and rule 14 of
    `tests.md` holds for it. Where only the tree adds an implementation,
    and the implementations hold no data and differ only in the values that
    their functions return, the set is closed. A closed set is one type
    with a case for each, in the form that the language has for it, and
    what differs between the cases is a function that branches on the case.
    Code that keeps a kind as its name or its number, finds it again in a
    list and asserts that it is there shows a closed set behind an
    interface.
12. A dependency between two modules points one way. A function that
    holds the logic of the problem calls no function that does input or
    output, wherever the two live. One module may hold the pure functions
    of a part and the functions that do its input and output, such as a
    parser and the function that reads its file.
13. A change builds the end state that its requirement implies: the code as
    it would be had the requirement been known when the code it reaches was
    written, with the fewest concepts. The requirement reaches a piece when
    the change's code would hold the piece's steps, rule or list of cases
    again. It also reaches a piece whose work other code does for one of
    its callers after the change, and a piece that cannot meet the
    requirement as it is, because the piece fails to build, fails a test or
    gives a wrong answer under it. A piece that it reaches only in this
    last way changes as far as the failure needs, and a new mechanism for
    it is a question to the owner that recommends the smallest repair. Code
    that the requirement does not reach keeps its shape. Each piece that
    the change adds, such as a check, a mechanism or a stored value, serves
    a part of the requirement that can be named, or the owner asked for it,
    or it meets a case as drawn below. Any other piece waits, such as
    support for a larger size that a new version of a dependency allows. A
    limit on a wait, or on the size or number of what comes from outside,
    needs no further reason, unless a layer below already sets one. Code
    that nothing calls until a later unit comes with that caller. A name, a
    field or a version in a file format or a protocol may come now where a
    planned unit needs it, because a later addition would change what is
    already written. What the requirement excludes is not built in a
    smaller form. What the change leaves out on purpose is recorded where
    the repository records decisions, with the evidence that would bring it
    back.

    For a case that the requirement does not name, the first of these that
    fits decides. A case that a user meets in an everyday action, such as a
    typing mistake, counts as named, unless another part already answers it
    in words the user can act on.
    - No code: the operating system, a library or another part of the
      program already answers the case. Or it arises only where a user or
      an agent does something odd, which two calls at once are not, and it
      loses or damages no data and no security rests on it. Or the work can
      still be done, no data is lost, no wrong result passes for a right
      one, nobody reaches what is not theirs, and nothing waits or grows
      without end. A clumsy message or a repeated line is no such harm, and
      neither is the bare statement that the case can happen.
    - One error that refuses the case, or one warning where the rest of the
      work can go on without it: one of these harms would follow, or the
      work cannot be done in that case, and the plan or a note names it.
    - Code that handles the case: the requirement cannot be met while the
      case is refused, or handling it takes little more code than refusing
      it.

## Limits

14. Code that nothing reaches is deleted, and so is code that is commented
    out. A public name is reached only where the first ground of rule 15
    holds for it. A piece that a change supersedes is unreached when only
    tests call it. Where nothing declares who outside the repository uses a
    public name, the owner is asked once before the name is deleted.
15. A piece that a change supersedes, or whose steps, rule or list of cases
    the change's code would hold again, ends in that change or in a work
    item of the same unit stacked on it. Its callers move to what replaces it,
    its tests go as rule 17 of `tests.md` says, and no alias, wrapper or
    forwarder stays unless a ground below keeps the piece. Pieces that
    differ only in a value become one piece that takes the value as an
    argument. Where one shared piece would need an argument that switches
    its steps, the row is a question to the owner. A piece stays beside the new code only on a ground that its row
    in the table below names with its evidence:
    - `outside:` a consumer outside the repository's tree uses the piece's
      observable contract, as the instruction files or a release show.
      The piece keeps only the surface that the consumer reaches, built on
      the new code.
    - `owner:` the owner states the piece's function, draws a separation,
      or finds the cost of ending it too high, in a sentence quoted with
      its source or in a choice the owner picked whose text named the
      piece. A wait that the owner picked also needs a note at the piece
      that opens with "Temporary:" and names the piece's replacement and
      the condition in the code that ends the wait.
    - `other author:` the piece is another author's code, where the change
      is held to the owner's lines.
    - `rule:` a sentence of the instruction files, quoted with its
      `path:line`, requires the piece, and the files mark the sentence as
      the owner's or it asks for a test or a check that cannot run without
      the piece.

    A caller inside the repository, a test, a caller that does not exist
    yet, an unreleased public name, the size of the change and the scope of
    the work item keep nothing, and a new reason is no ground. Where no ground
    holds, the piece ends. The row is a question to the owner only where
    a sentence of the instruction files describes the piece, or where
    ending it carries a risk that no test pins. A finding that a piece is
    left beside the new code is declined only by the evidence of its
    ground, and a caller that could move to the new code refutes nothing.

16. Where a measurement shows that a hot path needs a shape these rules
    forbid, such as a buffer reused across calls, the path keeps it, and a
    note at it names the measurement.
17. Vendored and generated code is outside these rules, and so is a copy
    of another project's code that the repository keeps word for word. The
    input that a generator reads is held to them.
18. A change holds the functions it adds or rewrites to these rules, and a
    piece that its plan merges into another is one it rewrites. A departure
    that the change finds in code it only calls, or in the rest of a piece
    it edits, goes into the report or the plan as a remark and is not
    repaired, because that repair is work of its own.

Correct: a handler parses a request into a type that cannot hold an empty
name, calls a function that decides what to store from that type alone, and
passes the result to the store it was given.

Incorrect: a function reads the clock, decides whether an entry is stale
and deletes it, so that no test reaches the decision without a store and a
real clock. Or: a second module checks the same field again, with a second
copy of the limit. Or: an interface with one implementation is added so
that a test can implement the other. Or: each payment provider is a class
without a field behind an interface, an order keeps its provider's name as a
text, and the code looks the class up by that name and stops the program
where none has it.

## The pieces a change meets

Before the steps of a change are written, its design names each existing
piece that the requirement reaches, as rule 13 says, and gives it a
verdict. A piece is a function, a type, a route, a table, a test helper, a
list of cases, a rule written in the code, a document or a decision record,
named with its `path:line`. A row names the smallest piece that the
requirement reaches, such as a method and not its type. Where new code
would make the same calls in the same order as an existing function, the
row is that function whole. The seed report
holds the table per work item in its Existing pieces section, and each plan's
Design opens with it.

| piece | after the change | verdict | because |

- "After the change" names the code, new or existing, that does the
  piece's work for one of its callers after the change or holds its steps,
  rule or list of cases, and says what the two share and what differs. A
  body that forwards to new code is work that the new code does. Where no
  other code does either, the cell says "nothing else" and no other word,
  so a cell that names a second piece is no such cell.
- A row that names other code is `ended`, `merged into <piece>` or
  `kept beside`. A row that says "nothing else" is `changed`,
  `renamed to <name>` or `moved to <place>`. "Unchanged", "as it is",
  "untouched" and "stays" are no verdict, and "as `<piece>` does" describes
  no design.
- "Because" says where the callers and tests of an `ended` or `merged into`
  piece go. It opens a `kept beside` row with the form of a ground of rule
  15 and its evidence. For any other verdict it names the part of the
  requirement that forces it.
- A piece that the new code only calls, on a contract that stays, gets no
  row. The line "Called on their contract:" below the table names these
  pieces, and the line "Searched:" names the searches that found the
  pieces. A change that meets no piece writes the "Searched:" line alone.
  A short idiom, and a hand copy of a list that the repository does not
  control, repeat nothing.
- A finding that a piece has no row closes by a row, by the line "Called
  on their contract:" with the `path:line` of the call, or by the
  `path:line` that shows that the requirement does not reach the piece.
- The owner is asked about a piece once in a unit, and the answer is the
  ground or the verdict of its row.

Correct: the unit adds priorities to a job queue.

| piece                          | after the change                                                                | verdict                     | because                                                                                                                                |
| ------------------------------ | ------------------------------------------------------------------------------- | --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `schedule` (api.py:14)         | `schedule_with` queues a job for every caller, and `schedule` takes no priority | kept beside                 | outside: release 2.3 of the package carries it, and it calls `schedule_with` with priority 0                                           |
| `sort_for_listing` (cli.py:40) | the new `Queue.ordered` holds the same ordering rule                            | merged into `Queue.ordered` | the `list` command calls `Queue.ordered`                                                                                               |
| `next_job` (queue.py:30)       | `next_by_priority` returns the same job when every priority is 0                | ended                       | its three callers move to `next_by_priority`, and its two tests go with it, because the tests of `next_by_priority` pin both behaviors |

Called on their contract: `Store.load` (store.py:12).
Searched: `grep -rn "next_job\|sort\|schedule"`.

Incorrect: `next_job` is `kept beside`, so that its two tests stay
untouched. Or: its row says "nothing else" and `changed`, and its body
calls `next_by_priority`. Or: the row of `sort_for_listing` says "nothing
else; the `list` command keeps its own ordering beside `Queue.ordered`".
Or: the new `top` command lists jobs "as `list`
does", and `list` has no row. Or, toward more: the unit also splits
`Worker.run`, which only calls `next_by_priority`, or it lets a job carry a
deadline, which no requirement asks for.
