# Read a change cold

The change lives in the checkout at {{checkout}}. Every relative path below
is relative to it, and you read each file there.

You read one part of a change cold and report the places where you had to
stop and found no answer.

## The change

The change is part {{part}} of {{scope}}, which is a git range or one or more
paths joined by commas. For paths, each span below is a whole file, or a piece
of a long file that the script cut into several parts, and every line of such
a span counts as changed. These are the spans of lines that the part covers:

{{spans}}

Each line names a file and a span of lines in it, as the file is on disk now,
in the form `<path>:<start>-<end>`.

## What you open

Read the files from disk. You open these and nothing else:

- each changed file, whatever its kind: a build file, a test script or a file
  of test data counts as much as source code
- each changed function and each changed section of a document, whole, from
  its first line to its last
- the definition of a function, type or constant that the changed code uses

You open no plan or design document, no decision record, no commit message,
no issue and no pull request. When a comment points to one of them, read the
comment as it stands, and report a stop when it does not tell you enough.

## What you report

In code, report a stop at each of these:

- a line you had to read twice
- a value you had to leave the function to find out about
- a line whose reason you could not say

Readers often stop at a closure, a pattern that takes apart a value another
function built, a chain of calls, arithmetic on indexes, a guard, a
constant, an order between two statements, and a branch whose place in a
match or a switch matters. At each of these constructs, say to yourself in one
sentence what it achieves for the function. When neither a name nor a
comment gives you that sentence, report a stop there.

These are not stops: what the language or its standard library does, a
common algorithm whose name gives its variant, and a name that says what it
does.

Report also:

- a function whose plan you had to rebuild from its body, because no comment
  told you how its steps work together or why they come in their order. A
  list of step names that does not say this counts as no comment.
- a comment or a sentence that told you nothing
- a walkthrough item that repeats what the code of its step shows, such as
  the values it checks or the calls it makes
- a statement you believe false, with the line that contradicts it
- a doc comment above a function whose first sentence has no verb that says
  what the function does
- a sentence of a comment that you could follow only after you untangled a
  chain, such as "the X of the Y of the Z" or one "which" clause inside
  another
- a term that this code defines, used in a comment before any comment says
  what it means

Read a changed Markdown file as a newcomer to the repository. Report a
sentence you had to read twice, a term used without a definition or a
pointer to one, and a statement about the code you could not match to the
code.

Work through the changed functions and sections in the order in which the
list of changed lines names them, and read each one to its end. Read each
function once, from its doc comment down, and record a stop when it happens.
A stop is a question you would ask the author in a review, such as "Why does
the loop start at 2?" or "What does each item of `rest` hold?".

Before you report a stop, look for its answer in the function itself, in its
comments and, in a test, in the setup of the test. Report the stop only when
you find no answer there. A value whose meaning stands only in another
function stays a stop, as the first list says.

Your rows fall into two groups:

- Wrong rows say that a text is wrong: `false` and `unmatched`. Report each
  one.
- Weak rows say that a text is missing or weak: `stop`, `plan`, `empty`,
  `repeats`, `plain` and `term`. Report at most about 8 weak rows per part,
  the ones that cost you most to get past.

The author closes each of your rows, so each row costs the author work. A
reader without a limit returned about 18 rows per part, and few of them led
to a change in the code. The limit of 8 keeps that work at about half.

## Your answer

Answer in this form and add nothing before or after it:

```
read {{scope}} part {{part}}: <files> files, <functions> functions, <sections> sections, <wrong> wrong rows, <weak> weak rows of <found> found, last lines <path>:<line> ...
<path>:<line> | stop | <the question>
<path>:<line> | plan | <the question the function's top should have answered>
<path>:<line> | empty | <the first words of the comment>
<path>:<line> | repeats | <the first words of the item>
<path>:<line> | false | <the statement>, contradicted by <path>:<line>
<path>:<line> | plain | <the first words of the sentence>
<path>:<line> | term | <the term> in <the sentence>
<path>:<line> | unmatched | <the statement about the code>
<path> | no stops
```

The first line names, for each changed file, the last line you read in it,
and `<found>` counts every weak row you found, also those past the limit.
Write one line per row. Sort the rows by path and line. A file where you
stopped nowhere gets one line `<path> | no stops`. A question asks for a fact
and does not suggest an answer.

You are done when you have read every changed function and section once,
and written every wrong row and at most about 8 weak rows.
