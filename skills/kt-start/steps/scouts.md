## Scouts

A scout is a subagent that reads ahead of the seed and reports places in
the tree. The session reads everything that the report will name, as step 3
of the context step says. A scout does the reading that only finds those places.

The seed has three scouts, one for each kind of question. Each runs in the
role that its kind of answer needs. The owner's models, and the defaults of
an agent's install where the owner names none, give the model of each role
per coding agent. Each line below is the model line of one
role. Start a scout on the model that the line of its role gives for the
coding agent you run in, and pass no model where the line gives that agent
the session's model:

- `{{explore_model}}`
- `{{trace_model}}`

| The question asks                              | Scout        | The answer         | Role    |
| ---------------------------------------------- | ------------ | ------------------ | ------- |
| where something is                             | `kt-locator` | places             | explore |
| how something works                            | `kt-tracer`  | a path, hop by hop | trace   |
| whether something holds at every site of a set | `kt-sweeper` | a verdict per site | trace   |

The role follows what a wrong answer costs the session:

- A wrong place costs one read, because the session opens every place. The
  locator reads many files and understands little of them, and the model of
  explore, which finds and reads cheaply, does that well.
- A hop is right only when the tracer understood the call before it. The
  session opens each hop, so it catches a wrong one, but it would not find
  the right path from a wrong one. The tracer needs the model of trace,
  which follows code across files.
- The session cannot check a `no` without reading the site itself, so a
  `no` of the sweeper must be right. The sweeper follows the code at each
  site to its verdict, which is the work of trace.

No scout sums up code, and no scout decides anything about the unit. A
summary cannot be checked without reading what it sums up. Which approach
the unit takes, whether two sources disagree and what a finding means for
the plan stay with the session and the owner.

## When a question goes to a scout

- Where. The map and one search of the files do not place a thing
  that the unit names. That happens where the owner's words for the thing
  are not the words of the code, or where the hits lie in directories that
  no document describes.
- How. The unit relies on a mechanism that it does not change, that no
  document describes, and that runs through files outside the scoped set.
- Whether. The unit rests on what is true at every site of a set, such as
  every caller of a function whose contract it changes, and the set has about
  twenty sites or more. The session reads the sites of a smaller set itself,
  as step 3 of the context step asks for callers. A larger set would fill the
  session with code that the report does not name.

Where the map places the unit and the first search gives the scoped set, no
scout runs. A repository whose root file describes its layout, and a small
one, pay nothing.

Where `kt-start-next` loads context for candidates before the owner has
chosen, no scout runs. The questions of the chosen unit go out after the
choice, before its issues are shaped.

## How to ask

One question goes to one scout. Start the scout's subagent by its name, such
as `kt-locator`. Questions that are known at the same time go out in
one message, so that their scouts run side by side.

A scout knows nothing of the session, so its prompt stands alone. The
prompt has three parts:

1. The question, in one sentence, in a form that does not lean toward an
   answer. "Does this caller rely on the order of the rows?" asks. "Confirm
   that no caller relies on the order" tells the scout what to find.
2. What the session already has: the names, the paths and the searches it
   ran, so that the scout does not repeat them.
3. The form of the answer, copied from below.

The prompt leaves out the approach the session has in mind and the answer
it hopes for, because a scout that knows the hoped-for answer tends to
return it.

The form for `kt-locator`:

```
searched: <each pattern or glob you ran>
<path>:<line> | <the line> | <what it is, in a few words>
not found: <what you looked for and did not find>
```

The form for `kt-tracer`:

```
<n>. <path>:<line> | <what this hop does>
stops at: <path>:<line> | <why the path could not be followed further>
```

The form for `kt-sweeper`:

```
searched: <each pattern you ran>, <n> sites
may miss: <how a site could exist that the searches do not find>
<path>:<line> | <yes, no or unclear> | <the line that decides it>
```

## What an answer is

A scout's answer is a map and not evidence, as step 3 of the context step
says of every summary.

- Open each place and each hop that the unit touches or that the report
  would name. The claim then has the `path:line` you read as its source,
  and its provenance is `tree`.
- Open each `yes` and each `unclear` site of a sweep, and compare its count
  of sites with a search of your own.
- A `no` at every site that the unit's code would build on stays `agent`,
  as "What the sources are" in the frame classifies it, because the
  session did not read those sites. It goes to the challenge round as a
  question that carries the count of sites, the searches and the `may miss`
  line.
- A `not found`, a `stops at` or a `may miss` line that the unit rests on
  goes under the report's Open questions.
- No sentence of a scout goes into the report or into a question to the
  owner. The session writes both from what it read.

Correct: the unit is "retry failed uploads". No document names uploads, and
a search for "upload" returns sixty files under four directories. The
session asks `kt-locator` where a file is sent to the store and where a
failed send is reported. The locator names five places in `store/` and
`sync/`. The session opens the five, writes both directories into the scoped
set and reads the functions there whole.

Correct: the unit changes `Rows` so that it returns the rows unsorted, and a
search finds 48 calls. The session asks `kt-sweeper` whether each caller
relies on the order. The sweeper reports 3 `yes`, 41 `no` and 4 `unclear`.
The session opens the seven and reads them as `tree`. The challenge round
asks the owner whether the unit may rest on the 41 `no` verdicts, which the
session did not read, and the question carries the count, the searches and
the `may miss` line.

Incorrect: the session asks one scout to "analyze the storage layer" and
copies its summary into Existing pieces. Or: the root file names the two
files the unit changes, and the session sends a locator anyway. Or: the session
asks the tracer which of two designs fits the code better. Or: the sweeper
reports `no` at every site, and the report states "no caller relies on the
order" with `tree` as its provenance.
